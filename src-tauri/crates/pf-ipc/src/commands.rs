//! SDD 3.5.1 定义的 22 条命令。所有副作用经此边界，前端不直接访问文件系统。

use crate::dto::{
    CommandResult, DetectionDto, ImageDocDto, IntoCommandResult, LayerDto,
    LocalMetricsDto, OperationResultDto, OutputDto, RecipeDto, RectDto,
};
use crate::events;
use crate::AppState;
use pf_core::{
    ImageDoc, ImageFormat, Layer, NormalizedRect, Operation, OperationResult, OperationType,
    PfError, PfResult, PixelImage, ProtectionTag, Recipe,
};
use serde::Deserialize;
use serde_json::{json, Value as JsonValue};
use std::collections::BTreeMap;
use std::path::PathBuf;
use tauri::{AppHandle, State};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct DecodeBytesArgs {
    pub bytes: Vec<u8>,
    pub format_hint: String,
}

#[derive(Debug, Deserialize)]
pub struct ResizeArgs {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub algorithm: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ConvertArgs {
    pub target: String,
    pub options: Option<JsonValue>,
}

/// 转换选项；全部可选，未知字段由 serde 默认忽略以保持向前兼容。
#[derive(Debug, Deserialize, Default)]
struct ConvertOptions {
    /// 完整输出文件路径；省略时写入应用数据目录的 exports。
    output_path: Option<String>,
    /// JPEG/WebP 质量，范围 1..=100，默认 90。
    quality: Option<u8>,
    /// 是否允许覆盖已存在的非源文件，默认 false。
    overwrite: Option<bool>,
    /// JPEG 透明像素铺底色，支持 `#RRGGBB`，默认白色。
    matte: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct InpaintArgs {
    pub regions: Vec<RectDto>,
    pub mode: String,
}

#[derive(Debug, Deserialize)]
pub struct BatchArgs {
    pub recipe_id: String,
    pub inputs: Vec<String>,
    pub options: Option<JsonValue>,
}

fn parse_hex_color(value: &str) -> PfResult<[u8; 4]> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(PfError::InvalidInput("铺底色必须是 #RRGGBB 格式".into()));
    }
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&hex[range], 16)
            .map_err(|error| PfError::InvalidInput(format!("铺底色无效：{error}")))
    };
    Ok([channel(0..2)?, channel(2..4)?, channel(4..6)?, 255])
}

fn parse_uuid(value: &str) -> PfResult<Uuid> {
    Uuid::parse_str(value).map_err(|e| PfError::InvalidInput(format!("ID 格式无效：{e}")))
}

fn load_doc(state: &AppState, doc_id: &str) -> PfResult<ImageDoc> {
    state.get_doc(parse_uuid(doc_id)?)
}

fn save_doc(state: &AppState, doc: ImageDoc) -> PfResult<()> {
    state.put_doc(doc)
}

/// 获取编辑事务锁。
///
/// 所有会修改文档或工作像素的命令必须在读取快照前持有该锁，并一直持有到
/// 写回完成。底层 HashMap 锁只保护单次存取，无法阻止两个命令同时克隆旧快照。
fn lock_edits(state: &AppState) -> PfResult<std::sync::MutexGuard<'_, ()>> {
    state
        .edit_lock
        .lock()
        .map_err(|_| PfError::Storage("编辑事务锁已损坏".into()))
}

fn open_path(state: &AppState, path: &PathBuf) -> PfResult<ImageDoc> {
    let _transaction = lock_edits(state)?;
    if !path.is_file() {
        return Err(PfError::IoError(format!("文件不存在：{}", path.display())));
    }
    let (format, image) = pf_codec::decode_path(path)?;
    let doc = ImageDoc::new(
        Uuid::new_v4(),
        path.clone(),
        format,
        image.width(),
        image.height(),
    );
    state.put_image(doc.id, image)?;
    save_doc(state, doc.clone())?;
    Ok(doc)
}

fn operation_result(doc: &ImageDoc, message: impl Into<String>) -> PfResult<OperationResultDto> {
    OperationResultDto::try_from(&OperationResult {
        doc_id: doc.id,
        output_path: None,
        message: message.into(),
        width: doc.width,
        height: doc.height,
    })
}

/// 将当前工作图像缩放到指定宽度并编码为可直接显示的 PNG data URL。
///
/// 预览只在内存中生成，不写入源文件；宽度不超过原图时保持原尺寸，避免
/// 小图被无谓放大。返回 `data:image/png;base64,...`，前端无需额外 IPC 取图。
fn render_preview_data_url(image: &PixelImage, requested_width: u32) -> PfResult<String> {
    let target_width = requested_width.clamp(1, 8192).min(image.width());
    let preview = if target_width == image.width() {
        image.clone()
    } else {
        let target_height = ((image.height() as u64 * target_width as u64)
            / image.width() as u64)
            .max(1) as u32;
        pf_image::resize(image, target_width, target_height, "triangle")?
    };
    let bytes = pf_codec::encode_memory(&preview, ImageFormat::Png, Default::default())?;
    use base64::Engine;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

#[tauri::command(rename_all = "snake_case")]
pub fn open_image(path: String, state: State<'_, AppState>) -> CommandResult<ImageDocDto> {
    let doc = open_path(&state, &PathBuf::from(path)).cmd()?;
    ImageDocDto::try_from(&doc).cmd()
}

#[tauri::command(rename_all = "snake_case")]
pub fn decode_bytes(args: DecodeBytesArgs, state: State<'_, AppState>) -> CommandResult<ImageDocDto> {
    let format = ImageFormat::from_extension(&args.format_hint);
    let extension = match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Bmp => "bmp",
        _ => "img",
    };
    let dir = state
        .config
        .lock()
        .map_err(|_| PfError::Config("配置锁已损坏".into()))?
        .get()
        .data_dir
        .join("cache")
        .join("temp");
    std::fs::create_dir_all(&dir).map_err(PfError::from)?;
    let path = dir.join(format!("clipboard-{}.{}", Uuid::new_v4(), extension));
    std::fs::write(&path, args.bytes).map_err(PfError::from)?;
    let doc = open_path(&state, &path).cmd()?;
    ImageDocDto::try_from(&doc).cmd()
}

#[tauri::command(rename_all = "snake_case")]
pub fn detect_sensitive(
    app: AppHandle,
    state: State<'_, AppState>,
    doc_id: String,
    _options: Option<JsonValue>,
) -> CommandResult<Vec<DetectionDto>> {
    let doc = load_doc(&state, &doc_id).cmd()?;
    // P1 接入 OCR 与规则识别；P0 返回空清单并推送完成事件。
    let detections: Vec<DetectionDto> = Vec::new();
    events::emit_detect_complete(&app, doc.id, Vec::new());
    Ok(detections)
}

fn apply_mask_service(
    state: &AppState,
    doc_id: &str,
    regions: Vec<RectDto>,
    style: String,
) -> PfResult<OperationResultDto> {
    let _transaction = lock_edits(state)?;
    if regions.is_empty() {
        return Err(PfError::InvalidInput("打码区域不能为空".into()));
    }
    if regions.len() > 10_000 {
        return Err(PfError::InvalidInput("单次打码区域过多".into()));
    }
    let mask_style = pf_image::MaskStyle::parse(&style).ok_or_else(|| {
        PfError::InvalidInput("打码样式仅支持 pixel（马赛克）或 solid（纯色）".into())
    })?;
    let mut doc = load_doc(state, doc_id)?;
    let mut image = state.get_image(doc.id)?;
    let mut normalized_regions = Vec::with_capacity(regions.len());
    for region in &regions {
        let rect = NormalizedRect::try_from(*region)?;
        pf_annotation::assert_unprotected(rect, &doc.protection_tags, image.width(), image.height())?;
        normalized_regions.push(rect);
    }
    // 所有区域先完成校验和保护检查，再统一改写像素，避免部分成功部分失败。
    let mut new_tags = Vec::with_capacity(normalized_regions.len());
    for rect in &normalized_regions {
        pf_image::apply_mask(&mut image, *rect, mask_style, [0, 0, 0, 255])?;
        new_tags.push(ProtectionTag {
            rect: *rect,
            format_version: 1,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
        });
    }
    state.put_image(doc.id, image)?;
    doc.protection_tags.extend(new_tags);
    doc.operations.push(Operation {
        op_type: OperationType::Mask,
        params: json!({ "regions": regions, "style": style }),
    });
    let result = operation_result(&doc, "打码已直接覆盖像素；原始文件未修改，此操作不可撤销")?;
    save_doc(state, doc)?;
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn apply_mask(
    state: State<'_, AppState>,
    doc_id: String,
    regions: Vec<RectDto>,
    style: String,
) -> CommandResult<OperationResultDto> {
    apply_mask_service(&state, &doc_id, regions, style).cmd()
}

fn add_annotation_service(
    state: &AppState,
    doc_id: &str,
    layer: LayerDto,
) -> PfResult<LayerDto> {
    let _transaction = lock_edits(state)?;
    let mut doc = load_doc(state, doc_id)?;
    let id = if layer.id.is_empty() { Uuid::new_v4() } else { parse_uuid(&layer.id)? };
    let layer_dto = LayerDto { id: id.to_string(), ..layer };
    let layer = Layer::try_from(&layer_dto)?;
    doc.layers.push(layer.clone());
    save_doc(state, doc)?;
    LayerDto::try_from(&layer)
}

#[tauri::command(rename_all = "snake_case")]
pub fn add_annotation(
    state: State<'_, AppState>,
    doc_id: String,
    layer: LayerDto,
) -> CommandResult<LayerDto> {
    add_annotation_service(&state, &doc_id, layer).cmd()
}

fn crop_image_service(
    state: &AppState,
    doc_id: &str,
    rect: RectDto,
) -> PfResult<OperationResultDto> {
    let _transaction = lock_edits(state)?;
    let mut doc = load_doc(state, doc_id)?;
    let normalized = NormalizedRect::try_from(rect)?;
    let image = state.get_image(doc.id)?;
    let (x, y, width, height) = pf_image::crop_rect(image.width(), image.height(), normalized)?;
    let cropped = pf_image::crop(&image, normalized)?;
    let protection_tags = pf_annotation::remap_protection_tags_for_crop(
        &doc.protection_tags,
        normalized,
        image.width(),
        image.height(),
    )?;
    state.put_image(doc.id, cropped)?;
    doc.width = width;
    doc.height = height;
    doc.protection_tags = protection_tags;
    doc.operations.push(Operation {
        op_type: OperationType::Crop,
        params: json!({ "x": x, "y": y, "width": width, "height": height }),
    });
    let result = operation_result(&doc, format!("已裁剪为 {width}×{height}"))?;
    save_doc(state, doc)?;
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn crop_image(
    state: State<'_, AppState>,
    doc_id: String,
    rect: RectDto,
) -> CommandResult<OperationResultDto> {
    crop_image_service(&state, &doc_id, rect).cmd()
}

fn resize_image_service(
    state: &AppState,
    doc_id: &str,
    args: ResizeArgs,
) -> PfResult<OperationResultDto> {
    let _transaction = lock_edits(state)?;
    let mut doc = load_doc(state, doc_id)?;
    let image = state.get_image(doc.id)?;
    let (width, height) = pf_image::resize_dimensions(
        image.width(),
        image.height(),
        args.width,
        args.height,
    )?;
    let algorithm = args.algorithm.unwrap_or_else(|| "lanczos".into());
    let resized = pf_image::resize(&image, width, height, &algorithm)?;
    state.put_image(doc.id, resized)?;
    doc.width = width;
    doc.height = height;
    doc.operations.push(Operation {
        op_type: OperationType::Resize,
        params: json!({
            "width": width,
            "height": height,
            "algorithm": algorithm
        }),
    });
    let result = operation_result(&doc, format!("已缩放至 {width}×{height}"))?;
    save_doc(state, doc)?;
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn resize_image(
    state: State<'_, AppState>,
    doc_id: String,
    args: ResizeArgs,
) -> CommandResult<OperationResultDto> {
    resize_image_service(&state, &doc_id, args).cmd()
}

#[tauri::command(rename_all = "snake_case")]
pub fn apply_preset(
    state: State<'_, AppState>,
    doc_id: String,
    preset_id: String,
) -> CommandResult<OperationResultDto> {
    if preset_id.trim().is_empty() {
        return PfError::InvalidInput("预设 ID 不能为空".into()).payload().into_result();
    }
    let _transaction = lock_edits(&state)?;
    let mut doc = load_doc(&state, &doc_id).cmd()?;
    doc.operations.push(Operation {
        op_type: OperationType::Preset,
        params: json!({ "preset_id": preset_id }),
    });
    let result = operation_result(&doc, "预设已登记")?;
    save_doc(&state, doc)?;
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn render_preview(
    state: State<'_, AppState>,
    doc_id: String,
    width: u32,
) -> CommandResult<String> {
    if width == 0 {
        return PfError::InvalidInput("预览宽度必须大于 0".into()).payload().into_result();
    }
    let doc = load_doc(&state, &doc_id).cmd()?;
    let image = state.get_image(doc.id)?;
    render_preview_data_url(&image, width).cmd()
}

fn convert_service(
    state: &AppState,
    doc_id: &str,
    args: ConvertArgs,
) -> PfResult<OutputDto> {
    // 导出也读取一致的工作副本和操作历史，避免与并发裁剪/打码交错。
    let _transaction = lock_edits(state)?;
    let mut doc = load_doc(state, doc_id)?;
    let format = ImageFormat::from_extension(&args.target);
    if format == ImageFormat::Unknown || !state.registry.can_write(format) {
        return Err(PfError::UnsupportedFormat(format!(
            "{}；当前可导出 PNG/JPEG/WebP/BMP",
            args.target
        )));
    }
    let options: ConvertOptions = match args.options {
        Some(value) => serde_json::from_value(value)?,
        None => ConvertOptions::default(),
    };
    if let Some(quality) = options.quality {
        if !(1..=100).contains(&quality) {
            return Err(PfError::InvalidInput("图像质量必须在 1 至 100 之间".into()));
        }
    }
    let encode_options = pf_codec::EncodeOptions {
        quality: options.quality.unwrap_or(90),
        matte: options.matte.as_deref().map(parse_hex_color).transpose()?.unwrap_or([255, 255, 255, 255]),
    };
    let image = state.get_image(doc.id)?;
    let bytes = pf_codec::encode_memory(&image, format, encode_options)?;

    let normalized_format = serde_json::to_value(format)?
        .as_str()
        .unwrap_or("unknown")
        .to_string();
    let extension = if format == ImageFormat::Jpeg {
        "jpg".to_string()
    } else {
        normalized_format.clone()
    };
    let destination = match options.output_path.as_ref() {
        Some(path) if !path.trim().is_empty() => PathBuf::from(path),
        Some(_) => return Err(PfError::InvalidInput("输出路径不能为空白".into())),
        None => {
            let data_dir = state
                .config
                .lock()
                .map_err(|_| PfError::Config("配置锁已损坏".into()))?
                .get()
                .data_dir
                .clone();
            let stem = doc
                .source_path
                .file_stem()
                .map(|value| value.to_string_lossy().into_owned())
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| format!("image-{}", doc.id));
            data_dir.join("exports").join(format!("{stem}-pf.{extension}"))
        }
    };
    if options.output_path.is_some() {
        let expected = match format {
            ImageFormat::Jpeg => &["jpg", "jpeg"][..],
            ImageFormat::Png => &["png"][..],
            ImageFormat::Webp => &["webp"][..],
            ImageFormat::Bmp => &["bmp"][..],
            _ => &[],
        };
        let actual = destination
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !expected.contains(&actual.as_str()) {
            return Err(PfError::InvalidInput(format!(
                "输出路径 {} 的扩展名与目标格式不一致，应使用 .{}",
                destination.display(),
                expected.first().copied().unwrap_or("img")
            )));
        }
    }
    if destination.exists() && options.overwrite != Some(true) {
        return Err(PfError::InvalidInput(format!(
            "输出文件已存在：{}；请更换路径或明确允许覆盖",
            destination.display()
        )));
    }
    let output_path = pf_codec::write_atomic(&destination, &bytes, Some(&doc.source_path))?;
    doc.operations.push(Operation {
        op_type: OperationType::Convert,
        params: json!({
            "target": args.target,
            "output_path": output_path,
            "quality": encode_options.quality,
        }),
    });
    save_doc(state, doc)?;
    Ok(OutputDto {
        format: normalized_format,
        output_path: Some(output_path.to_string_lossy().into_owned()),
        message: format!("已导出 {}×{} 图像", image.width(), image.height()),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn convert(
    state: State<'_, AppState>,
    doc_id: String,
    args: ConvertArgs,
) -> CommandResult<OutputDto> {
    convert_service(&state, &doc_id, args).cmd()
}

#[tauri::command(rename_all = "snake_case")]
pub fn clear_metadata(
    state: State<'_, AppState>,
    doc_id: String,
    scope: String,
) -> CommandResult<OperationResultDto> {
    let _transaction = lock_edits(&state)?;
    let mut doc = load_doc(&state, &doc_id).cmd()?;
    doc.operations.push(Operation {
        op_type: OperationType::ClearMetadata,
        params: json!({ "scope": scope }),
    });
    let result = operation_result(&doc, "EXIF/GPS 将在导出重编码时移除；私有标记持久化协议待 T-015 接入")?;
    save_doc(&state, doc)?;
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn infer_superres(
    state: State<'_, AppState>,
    doc_id: String,
    scale: u32,
    model_id: String,
) -> CommandResult<String> {
    if !(2..=4).contains(&scale) {
        return PfError::InvalidInput("超分倍率仅支持 2 至 4".into()).payload().into_result();
    }
    let doc = load_doc(&state, &doc_id).cmd()?;
    let job_id = state.scheduler.submit("infer_superres");
    let _ = (doc, model_id);
    Ok(job_id.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub fn inpaint(
    state: State<'_, AppState>,
    args: InpaintArgs,
    doc_id: String,
) -> CommandResult<String> {
    let doc = load_doc(&state, &doc_id).cmd()?;
    let image = state.get_image(doc.id).cmd()?;
    for region in &args.regions {
        let rect = NormalizedRect::try_from(*region)?;
        pf_annotation::assert_unprotected(rect, &doc.protection_tags, image.width(), image.height())?;
    }
    if args.mode.trim().is_empty() {
        return PfError::InvalidInput("修复模式不能为空".into()).payload().into_result();
    }
    let job_id = state.scheduler.submit("inpaint");
    Ok(job_id.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub fn matting(
    state: State<'_, AppState>,
    doc_id: String,
    options: Option<JsonValue>,
) -> CommandResult<String> {
    let _doc = load_doc(&state, &doc_id).cmd()?;
    let job_id = state.scheduler.submit("matting");
    let _ = options;
    Ok(job_id.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub fn build_animation(
    state: State<'_, AppState>,
    frames: Vec<String>,
    timeline: JsonValue,
    output: String,
) -> CommandResult<String> {
    if frames.len() < 2 {
        return PfError::InvalidInput("动图至少需要两帧".into()).payload().into_result();
    }
    if output.trim().is_empty() {
        return PfError::InvalidInput("输出路径不能为空".into()).payload().into_result();
    }
    let job_id = state.scheduler.submit("build_animation");
    let _ = timeline;
    Ok(job_id.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub fn run_batch(state: State<'_, AppState>, args: BatchArgs) -> CommandResult<String> {
    let recipe_id = parse_uuid(&args.recipe_id)?;
    pf_rules::load_recipe(&state.db, recipe_id)?;
    if args.inputs.is_empty() {
        return PfError::InvalidInput("批量输入不能为空".into()).payload().into_result();
    }
    let job_id = state.scheduler.submit("run_batch");
    Ok(job_id.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub fn cancel_job(state: State<'_, AppState>, job_id: String) -> bool {
    match parse_uuid(&job_id) {
        Ok(id) => state.scheduler.cancel(id),
        Err(_) => false,
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_recipe(state: State<'_, AppState>, recipe: RecipeDto) -> CommandResult<String> {
    let recipe = Recipe::try_from(&recipe)?;
    pf_rules::validate_recipe(&recipe)?;
    let id = recipe.id.to_string();
    state.db.save_recipe(&recipe)?;
    Ok(id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_recipes(state: State<'_, AppState>) -> CommandResult<Vec<RecipeDto>> {
    state
        .db
        .list_recipes()?
        .iter()
        .map(RecipeDto::try_from)
        .collect::<PfResult<Vec<_>>>()
        .cmd()
}

#[tauri::command(rename_all = "snake_case")]
pub fn rename_output(
    state: State<'_, AppState>,
    doc_id: String,
    pattern: String,
) -> CommandResult<String> {
    let doc = load_doc(&state, &doc_id).cmd()?;
    let mut variables = BTreeMap::new();
    variables.insert(
        "name".into(),
        doc.source_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
    );
    variables.insert("width".into(), doc.width.to_string());
    variables.insert("height".into(), doc.height.to_string());
    variables.insert("date".into(), chrono::Utc::now().format("%Y%m%d").to_string());
    Ok(pf_rules::substitute(&pattern, &variables))
}

#[tauri::command(rename_all = "snake_case")]
pub fn download_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> CommandResult<String> {
    if model_id.trim().is_empty() {
        return PfError::InvalidInput("模型 ID 不能为空".into()).payload().into_result();
    }
    let job_id = state.scheduler.submit("download_model");
    events::emit_model_progress(&app, &model_id, 0);
    Ok(job_id.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub fn export_metrics(state: State<'_, AppState>) -> CommandResult<LocalMetricsDto> {
    Ok(LocalMetricsDto::from(&state.db.export_metrics()?))
}

/// 仅供契约测试使用：确认同步命令与异步命令的错误返回值类型一致。
#[cfg(test)]
mod tests {
    use super::*;
    use pf_storage::Database;

    #[test]
    fn error_payload_converts_to_command_result() {
        let result: CommandResult<()> = PfError::Cancelled.payload().into_result();
        assert_eq!(result.unwrap_err().code, "Cancelled");
    }

    #[test]
    fn database_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Database>();
    }

    fn test_state(temp: &tempfile::TempDir) -> AppState {
        let data_dir = temp.path().join("data");
        // AppState::new 会读取该配置；提前写入隔离目录，避免测试写入真实 LOCALAPPDATA。
        let config = pf_core::config::AppConfig {
            data_dir: data_dir.clone(),
            ..Default::default()
        };
        let config_text = toml::to_string(&config).unwrap();
        let config_path = temp.path().join("config.toml");
        std::fs::write(&config_path, config_text).unwrap();
        AppState::new(config_path).unwrap()
    }

    fn write_source(temp: &tempfile::TempDir) -> PathBuf {
        let image = PixelImage::from_rgba(
            8,
            6,
            (0..8 * 6).flat_map(|_| [30u8, 80, 140, 255]).collect(),
        )
        .unwrap();
        let bytes = pf_codec::encode_memory(&image, ImageFormat::Png, Default::default()).unwrap();
        let path = temp.path().join("source.png");
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn single_image_service_workflow_exports_real_files() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let original_bytes = std::fs::read(&source).unwrap();
        let doc = open_path(&state, &source).unwrap();
        assert_eq!((doc.width, doc.height), (8, 6));

        let preview = render_preview_data_url(&state.get_image(doc.id).unwrap(), 4).unwrap();
        assert!(preview.starts_with("data:image/png;base64,"));
        use base64::Engine;
        let preview_bytes = base64::engine::general_purpose::STANDARD
            .decode(preview.trim_start_matches("data:image/png;base64,"))
            .unwrap();
        let preview_image = image::load_from_memory(&preview_bytes).unwrap().to_rgba8();
        assert_eq!((preview_image.width(), preview_image.height()), (4, 3));

        let region = RectDto { x: 0.1, y: 0.1, width: 0.3, height: 0.3 };
        apply_mask_service(&state, &doc.id.to_string(), vec![region], "pixel".into()).unwrap();
        let protected = apply_mask_service(
            &state,
            &doc.id.to_string(),
            vec![RectDto { x: 0.15, y: 0.15, width: 0.1, height: 0.1 }],
            "solid".into(),
        );
        assert!(matches!(protected, Err(PfError::ProtectionViolation(_))));

        crop_image_service(
            &state,
            &doc.id.to_string(),
            RectDto { x: 0.0, y: 0.0, width: 1.0, height: 1.0 },
        )
        .unwrap();
        resize_image_service(
            &state,
            &doc.id.to_string(),
            ResizeArgs { width: Some(16), height: None, algorithm: Some("nearest".into()) },
        )
        .unwrap();

        for target in ["png", "jpeg", "webp"] {
            let output = temp.path().join(format!("result.{target}"));
            let result = convert_service(
                &state,
                &doc.id.to_string(),
                ConvertArgs {
                    target: target.into(),
                    options: Some(json!({
                        "output_path": output.to_string_lossy(),
                        "quality": 85,
                        "overwrite": true
                    })),
                },
            )
            .unwrap();
            let output_path = PathBuf::from(result.output_path.unwrap());
            assert!(output_path.is_file());
            let bytes = std::fs::read(&output_path).unwrap();
            let format = match target {
                "jpeg" => ImageFormat::Jpeg,
                "webp" => ImageFormat::Webp,
                _ => ImageFormat::Png,
            };
            let (_, decoded) = pf_codec::decode_bytes(&bytes, format).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (16, 12));
        }
        assert_eq!(std::fs::read(&source).unwrap(), original_bytes);
    }

    #[test]
    fn jpeg_open_and_preview_return_real_png() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let image = PixelImage::from_rgba(
            6,
            4,
            (0..6 * 4).flat_map(|_| [220u8, 80, 40, 255]).collect(),
        )
        .unwrap();
        let bytes = pf_codec::encode_memory(&image, ImageFormat::Jpeg, Default::default()).unwrap();
        let source = temp.path().join("photo.jpg");
        std::fs::write(&source, bytes).unwrap();
        let doc = open_path(&state, &source).unwrap();
        assert_eq!((doc.width, doc.height), (6, 4));
        let data_url = render_preview_data_url(&state.get_image(doc.id).unwrap(), 3).unwrap();
        let encoded = data_url.strip_prefix("data:image/png;base64,").unwrap();
        use base64::Engine;
        let preview_bytes = base64::engine::general_purpose::STANDARD.decode(encoded).unwrap();
        assert!(preview_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let preview = image::load_from_memory(&preview_bytes).unwrap().to_rgba8();
        assert_eq!((preview.width(), preview.height()), (3, 2));
    }

    #[test]
    fn failed_convert_leaves_no_output_or_temp_file() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        let missing_dir = temp.path().join("missing").join("result.png");
        let result = convert_service(
            &state,
            &doc.id.to_string(),
            ConvertArgs {
                target: "png".into(),
                options: Some(json!({ "output_path": missing_dir.to_string_lossy() })),
            },
        );
        assert!(matches!(result, Err(PfError::InvalidInput(_))));
        assert!(!missing_dir.exists());
        assert!(!missing_dir.parent().unwrap().exists());

        let bad_extension = temp.path().join("result.jpg");
        let result = convert_service(
            &state,
            &doc.id.to_string(),
            ConvertArgs {
                target: "png".into(),
                options: Some(json!({ "output_path": bad_extension.to_string_lossy() })),
            },
        );
        assert!(result.is_err());
        assert!(!bad_extension.exists());
        let temp_count = std::fs::read_dir(temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(temp_count, 0);
    }

    #[test]
    fn convert_rejects_existing_file_and_source_overwrite() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        let args = |path: &PathBuf| ConvertArgs {
            target: "png".into(),
            options: Some(json!({ "output_path": path.to_string_lossy() })),
        };
        assert!(matches!(
            convert_service(&state, &doc.id.to_string(), args(&source)),
            Err(PfError::InvalidInput(_))
        ));
        let existing = temp.path().join("existing.png");
        std::fs::write(&existing, b"keep").unwrap();
        assert!(matches!(
            convert_service(&state, &doc.id.to_string(), args(&existing)),
            Err(PfError::InvalidInput(_))
        ));
        assert_eq!(std::fs::read(existing).unwrap(), b"keep");
    }

    #[test]
    fn new_annotation_id_is_returned_and_saved() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        let dto = LayerDto {
            id: String::new(),
            kind: "rectangle".into(),
            rect: RectDto { x: 0.1, y: 0.1, width: 0.2, height: 0.2 },
            style: json!({"color": "#ff0000"}),
            z_order: 1,
            visible: true,
        };
        let saved = add_annotation_service(&state, &doc.id.to_string(), dto).unwrap();
        assert!(!saved.id.is_empty());
        let stored = state.get_doc(doc.id).unwrap();
        assert_eq!(stored.layers.len(), 1);
        assert_eq!(stored.layers[0].id.to_string(), saved.id);
    }

    #[test]
    fn concurrent_mask_transactions_do_not_lost_updates() {
        let temp = tempfile::tempdir().unwrap();
        let state = std::sync::Arc::new(test_state(&temp));
        let source = temp.path().join("wide.png");
        let image = PixelImage::from_rgba(40, 10, vec![20u8; 40 * 10 * 4]).unwrap();
        let bytes = pf_codec::encode_memory(&image, ImageFormat::Png, Default::default()).unwrap();
        std::fs::write(&source, bytes).unwrap();
        let doc = open_path(&state, &source).unwrap();
        let doc_id = doc.id.to_string();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let mut handles = Vec::new();
        for rect in [
            RectDto { x: 0.05, y: 0.2, width: 0.1, height: 0.6 },
            RectDto { x: 0.8, y: 0.2, width: 0.1, height: 0.6 },
        ] {
            let state = state.clone();
            let doc_id = doc_id.clone();
            let barrier = barrier.clone();
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                apply_mask_service(&state, &doc_id, vec![rect], "solid".into())
            }));
        }
        barrier.wait();
        for handle in handles {
            handle.join().unwrap().unwrap();
        }
        let stored = state.get_doc(doc.id).unwrap();
        assert_eq!(stored.operations.len(), 2);
        assert_eq!(stored.protection_tags.len(), 2);
    }
}
