//! SDD 3.5.1 定义的 24 条命令。所有副作用经此边界，前端不直接访问文件系统。

use crate::dto::{
    CommandResult, DetectionDto, ImageDocDto, IntoCommandResult, LayerDto,
    LocalMetricsDto, OperationResultDto, OutputDto, RecipeDto, RectDto,
};
use crate::events;
use crate::AppState;
use pf_codec::{DetectedProtection, ProtectedPayload, ProtectionSource};
use pf_core::{
    ImageDoc, ImageFormat, Layer, LayerKind, NormalizedRect, Operation, OperationResult,
    OperationType, PfError, PfResult, PixelBounds, PixelImage, PixelRect, ProtectionTag, Recipe,
};
use serde::Deserialize;
use serde_json::{json, Value as JsonValue};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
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
    /// `auto`（默认，优先内嵌，必要时侧车）、`always`（额外写侧车）或 `never`（不写侧车；可内嵌格式仍内嵌）。
    sidecar: Option<String>,
    /// 有保护区域时是否明确允许导出无跨会话标记的成品，默认 false。
    allow_unprotected: Option<bool>,
    /// 是否确认把可见马赛克图层烘焙为不可逆像素覆盖，默认 false。
    bake_mosaic: Option<bool>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct PresetOptions {
    strength: Option<f32>,
    padding: Option<f32>,
    radius: Option<f32>,
    shadow: Option<f32>,
    border_width: Option<f32>,
    background: Option<String>,
    border_color: Option<String>,
    watermark: Option<bool>,
    watermark_text: Option<String>,
    watermark_position: Option<String>,
    watermark_opacity: Option<f32>,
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

fn parse_preset_color(value: &str) -> PfResult<[u8; 4]> {
    let text = value.trim();
    let hex = text.strip_prefix('#').unwrap_or(text);
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(PfError::InvalidInput("预设颜色必须是 #RRGGBB 或 #RRGGBBAA 格式".into()));
    }
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&hex[range], 16)
            .map_err(|error| PfError::InvalidInput(format!("预设颜色无效：{error}")))
    };
    Ok([
        channel(0..2)?,
        channel(2..4)?,
        channel(4..6)?,
        if hex.len() == 8 { channel(6..8)? } else { 255 },
    ])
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

/// 校验随文件恢复的整数保护边界是否与公开归一化矩形一致。
///
/// 仅接受两种由本应用生成的形式：
/// 1. 普通打码：整数边界等于原始选区的保守 floor/ceil 量化；
/// 2. 预设/裁剪：归一化矩形由该整数边界精确换算，要求逐值相等。
///
/// 不使用宽松浮点容差，以免在整数边界附近接受被同步微调的 rect。
/// 校验失败时调用方应丢弃补充边界并回退到归一化量化。
fn valid_protection_pixel_bounds(
    tag: &ProtectionTag,
    image_width: u32,
    image_height: u32,
) -> bool {
    let Some(bounds) = tag.pixel_bounds else { return false };
    if bounds.canvas_width != image_width || bounds.canvas_height != image_height {
        return false;
    }
    let actual = PixelRect {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: bounds.height,
    };
    if PixelRect::from_normalized(tag.rect, image_width, image_height)
        .is_ok_and(|conservative| conservative == actual)
    {
        return true;
    }
    actual
        .to_normalized(image_width, image_height)
        .is_ok_and(|exact| exact == tag.rect)
}

fn detect_protection_for_open(path: &std::path::Path, bytes: &[u8], format: ImageFormat) -> DetectedProtection {
    let mut result = DetectedProtection::default();
    let embedded = pf_codec::metadata::extract(bytes, format);
    let mut embedded_valid = false;
    match embedded {
        Ok(Some(payload)) => {
            result.tags = payload.regions;
            result.source = ProtectionSource::Embedded;
            embedded_valid = true;
        }
        Ok(None) => {}
        Err(error) => result.warnings.push(format!(
            "图片内的 PixelForge 保护标记损坏或无法解析：{error}；将尝试同名侧车恢复"
        )),
    }

    let sidecar = pf_codec::read_sidecar(path);
    match sidecar {
        Ok(Some(payload)) => {
            if embedded_valid {
                // 内嵌标记随图片复制，优先级高于可能过期的侧车，避免侧车
                // 凭空扩大保护范围；仅在两者不一致时提示用户检查。
                if payload.regions != result.tags {
                    result.warnings.push(
                        "内嵌保护标记与侧车不一致，已采用随图片移动的内嵌标记".into(),
                    );
                }
            } else {
                result.tags = payload.regions;
                result.source = if result.warnings.is_empty() {
                    ProtectionSource::Sidecar
                } else {
                    ProtectionSource::EmbeddedWithSidecar
                };
                result.warnings.push("已从同名 .pfprotect 侧车恢复保护区域；移动图片时请同时携带侧车".into());
            }
        }
        Ok(None) => {
            if embedded_valid {
                // 内嵌有效时无需侧车。
            } else if !result.warnings.is_empty() {
                result.warnings.push("侧车也不存在，保护区域无法恢复；去水印前请人工复核".into());
            } else {
                result.warnings.push("未检测到打码保护标记；去水印前请人工确认该区域未被本产品打码".into());
            }
        }
        Err(error) => result.warnings.push(format!("保护侧车读取失败：{error}")),
    }
    result
}

fn open_path(state: &AppState, path: &PathBuf) -> PfResult<ImageDoc> {
    let _transaction = lock_edits(state)?;
    if !path.is_file() {
        return Err(PfError::IoError(format!("文件不存在：{}", path.display())));
    }
    let bytes = std::fs::read(path)?;
    let fallback = ImageFormat::from_extension(
        path.extension().and_then(|value| value.to_str()).unwrap_or(""),
    );
    let (format, image) = pf_codec::decode_bytes_auto(&bytes, fallback)?;
    let mut protection = detect_protection_for_open(path, &bytes, format);
    for tag in &mut protection.tags {
        // 补充像素边界只在画布尺寸一致、且与归一化矩形相互吻合时可信。
        // 图片被外部缩放/编辑或标记局部损坏时，丢弃该字段并回退到旧有的
        // 保守 floor/ceil 量化，避免错误边界缩小保护范围。
        let valid = valid_protection_pixel_bounds(tag, image.width(), image.height());
        if tag.pixel_bounds.is_some() && !valid {
            tag.pixel_bounds = None;
            protection.warnings.push(
                "部分保护标记的像素精度与归一化区域或图片尺寸不一致，已按归一化坐标恢复".into(),
            );
        }
    }
    let mut doc = ImageDoc::new(Uuid::new_v4(), path.clone(), format, image.width(), image.height());
    doc.protection_tags = protection.tags;
    doc.protection_source = serde_json::to_value(protection.source)?
        .as_str()
        .unwrap_or("none")
        .to_string();
    doc.protection_warnings = protection.warnings;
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
        layers: doc.layers.clone(),
        protection_tags: doc.protection_tags.clone(),
        protection_source: doc.protection_source.clone(),
        protection_warnings: doc.protection_warnings.clone(),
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
        let covered = pf_image::apply_mask(&mut image, *rect, mask_style, [0, 0, 0, 255])?;
        let pixels = PixelRect { x: covered.0, y: covered.1, width: covered.2, height: covered.3 };
        new_tags.push(ProtectionTag {
            // 公开归一化坐标保留用户选区原值；精确整数边界只供当前会话
            // 判定使用，不改变既有文件标记的序列化内容。
            rect: *rect,
            format_version: 1,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            pixel_bounds: Some(PixelBounds {
                canvas_width: image.width(),
                canvas_height: image.height(),
                x: pixels.x,
                y: pixels.y,
                width: pixels.width,
                height: pixels.height,
            }),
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
    if doc.layers.len() >= pf_annotation::MAX_LAYERS {
        return Err(PfError::InvalidInput(format!(
            "单个文档最多允许 {} 个图层",
            pf_annotation::MAX_LAYERS
        )));
    }
    let id = if layer.id.is_empty() { Uuid::new_v4() } else { parse_uuid(&layer.id)? };
    if doc.layers.iter().any(|existing| existing.id == id) {
        return Err(PfError::InvalidInput(format!("图层 {id} 已存在，请使用更新命令")));
    }
    let z_order = doc
        .layers
        .iter()
        .map(|existing| existing.z_order)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| PfError::InvalidInput("图层层级已达上限".into()))?;
    let layer_dto = LayerDto { id: id.to_string(), z_order, ..layer };
    let mut layer = pf_annotation::prepare_layer(Layer::try_from(&layer_dto)?)?;
    if layer.style_reference_height.is_none() {
        layer.style_reference_height = Some(doc.height);
    }
    doc.layers.push(layer.clone());
    doc.operations.push(Operation {
        op_type: OperationType::Annotate,
        params: json!({ "action": "add", "layer_id": id }),
    });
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

/// 更新一个已有标注的几何、样式、层级或可见性。
///
/// 路径中的 `layer.id` 是唯一定位依据；不允许借更新替换成另一个 UUID，
/// 也不允许通过该接口新增图层。
fn update_annotation_service(
    state: &AppState,
    doc_id: &str,
    layer: LayerDto,
) -> PfResult<LayerDto> {
    let _transaction = lock_edits(state)?;
    let mut doc = load_doc(state, doc_id)?;
    let id = parse_uuid(&layer.id)?;
    let index = doc
        .layers
        .iter()
        .position(|existing| existing.id == id)
        .ok_or_else(|| PfError::InvalidInput(format!("待更新图层 {id} 不存在")))?;
    let previous = doc.layers[index].clone();
    let mut updated = Layer::try_from(&layer)?;
    updated.id = previous.id;
    updated.z_order = previous.z_order;
    // 前端可能不传参考高度；保留服务端原值，避免更新样式时突然缩放。
    updated.style_reference_height = previous.style_reference_height.or(Some(doc.height));
    updated = pf_annotation::prepare_layer(updated)?;
    doc.layers[index] = updated.clone();
    doc.operations.push(Operation {
        op_type: OperationType::Annotate,
        params: json!({ "action": "update", "layer_id": id }),
    });
    save_doc(state, doc)?;
    LayerDto::try_from(&updated)
}

#[tauri::command(rename_all = "snake_case")]
pub fn update_annotation(
    state: State<'_, AppState>,
    doc_id: String,
    layer: LayerDto,
) -> CommandResult<LayerDto> {
    update_annotation_service(&state, &doc_id, layer).cmd()
}

/// 删除一个普通标注图层；不会改动工作像素或保护区域。
fn delete_annotation_service(
    state: &AppState,
    doc_id: &str,
    layer_id: &str,
) -> PfResult<OperationResultDto> {
    let _transaction = lock_edits(state)?;
    let mut doc = load_doc(state, doc_id)?;
    let id = parse_uuid(layer_id)?;
    let index = doc
        .layers
        .iter()
        .position(|existing| existing.id == id)
        .ok_or_else(|| PfError::InvalidInput(format!("待删除图层 {id} 不存在")))?;
    let removed = doc.layers.remove(index);
    doc.operations.push(Operation {
        op_type: OperationType::Annotate,
        params: json!({ "action": "delete", "layer_id": id, "kind": removed.kind }),
    });
    let result = operation_result(&doc, "标注图层已删除；原图像素和保护区域未改变")?;
    save_doc(state, doc)?;
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_annotation(
    state: State<'_, AppState>,
    doc_id: String,
    layer_id: String,
) -> CommandResult<OperationResultDto> {
    delete_annotation_service(&state, &doc_id, &layer_id).cmd()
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
    let layers = pf_annotation::remap_layers_for_crop(
        &doc.layers,
        normalized,
        image.width(),
        image.height(),
    )?;
    state.put_image(doc.id, cropped)?;
    doc.width = width;
    doc.height = height;
    doc.protection_tags = protection_tags;
    doc.layers = layers;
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
    // 缩放会改变所有归一化图层对应的实际像素尺寸。同步缩放样式参考高度，
    // 保持此前“字号/线宽随图像高度等比变化”的行为；预设扩展画布不会走这里。
    let height_scale = height as f32 / image.height() as f32;
    for layer in &mut doc.layers {
        let reference = layer.style_reference_height.unwrap_or(image.height());
        layer.style_reference_height = Some(
            (reference as f32 * height_scale)
                .round()
                .max(1.0)
                .min(u32::MAX as f32) as u32,
        );
    }
    // 旧整数边界绑定缩放前尺寸；清除后由归一化矩形按新尺寸重新量化。
    for tag in &mut doc.protection_tags {
        tag.pixel_bounds = None;
    }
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

fn apply_preset_service(
    state: &AppState,
    doc_id: &str,
    preset_id: &str,
    options: Option<JsonValue>,
) -> PfResult<OperationResultDto> {
    let _transaction = lock_edits(state)?;
    let preset = pf_image::ScenePreset::parse(preset_id)?;
    let options: PresetOptions = match options {
        Some(value) => {
            if let Some(object) = value.as_object() {
                if let Some(field) = object.iter().find_map(|(key, value)| value.is_null().then_some(key)) {
                    return Err(PfError::InvalidInput(format!("预设选项 {field} 不能为 null；请省略该字段或提供有效值")));
                }
            }
            serde_json::from_value(value)?
        }
        None => PresetOptions::default(),
    };
    let mut style = pf_image::PresetStyle::defaults(preset);
    // strength 只缩放模板默认值；显式提供的几何字段是用户最终值，在强度
    // 计算之后覆盖，避免“前端发送默认绝对值”导致滑块失效或重复相乘。
    if let Some(strength) = options.strength {
        style = style.with_strength(strength)?;
    }
    if let Some(value) = options.padding { style.padding = value; }
    if let Some(value) = options.radius { style.radius = value; }
    if let Some(value) = options.shadow { style.shadow = value; }
    if let Some(value) = options.border_width { style.border_width = value; }
    if let Some(value) = options.background { style.background = parse_preset_color(&value)?; }
    if let Some(value) = options.border_color { style.border_color = parse_preset_color(&value)?; }
    if let Some(value) = options.watermark { style.watermark = value; }
    if let Some(value) = options.watermark_text { style.watermark_text = value; }
    if let Some(value) = options.watermark_position { style.watermark_position = value; }
    if let Some(value) = options.watermark_opacity { style.watermark_opacity = value; }
    style.validate()?;

    let mut doc = load_doc(state, doc_id)?;
    let image = state.get_image(doc.id)?;
    let layout = pf_image::preset_layout(image.width(), image.height(), &style)?;
    let mut output = pf_image::compose_preset(&image, &style, layout)?;
    if style.watermark {
        let short = image.width().min(image.height()) as f32;
        let margin = ((style.padding * 0.35 / 1000.0) * short).round().max(6.0) as u32;
        let font_size = ((short * 0.028).round().max(12.0)).min(96.0);
        let luminance = (style.background[0] as u32 * 299
            + style.background[1] as u32 * 587
            + style.background[2] as u32 * 114)
            / 1000;
        let watermark_color = if luminance > 160 {
            [31, 41, 55, (255.0 * style.watermark_opacity) as u8]
        } else {
            [255, 255, 255, (255.0 * style.watermark_opacity) as u8]
        };
        pf_annotation::draw_watermark(
            &mut output,
            &style.watermark_text,
            &style.watermark_position,
            watermark_color,
            margin,
            font_size,
        )?;
    }
    let (layers, protection_tags) = pf_annotation::remap_for_canvas_extension(
        &doc.layers,
        &doc.protection_tags,
        image.width(),
        image.height(),
        layout.content_x,
        layout.content_y,
        layout.content_width,
        layout.content_height,
        layout.output_width,
        layout.output_height,
    )?;
    let normalized_options = json!({
        "preset_id": preset.id(),
        "background": style.background,
        "border_color": style.border_color,
        "padding": style.padding,
        "radius": style.radius,
        "shadow": style.shadow,
        "border_width": style.border_width,
        "watermark": style.watermark,
        "watermark_text": style.watermark_text,
        "watermark_position": style.watermark_position,
        "watermark_opacity": style.watermark_opacity,
        "output_width": layout.output_width,
        "output_height": layout.output_height,
        "content_rect": {
            "x": layout.content_x,
            "y": layout.content_y,
            "width": layout.content_width,
            "height": layout.content_height
        }
    });
    doc.width = layout.output_width;
    doc.height = layout.output_height;
    doc.layers = layers;
    doc.protection_tags = protection_tags;
    doc.operations.push(Operation {
        op_type: OperationType::Preset,
        params: normalized_options,
    });
    let result = operation_result(&doc, format!(
        "已应用 {} 场景预设，输出 {}×{}",
        preset.id(), layout.output_width, layout.output_height
    ))?;
    // 所有可能失败的渲染、字体、坐标和 DTO 转换完成后，才提交工作图像。
    state.put_image(doc.id, output)?;
    save_doc(state, doc)?;
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn apply_preset(
    state: State<'_, AppState>,
    doc_id: String,
    preset_id: String,
    options: Option<JsonValue>,
) -> CommandResult<OperationResultDto> {
    apply_preset_service(&state, &doc_id, &preset_id, options).cmd()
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
    let original_image = state.get_image(doc.id)?;
    // baked_image 只包含不可逆马赛克覆盖，成功后才成为新的可编辑底图；
    // export_image 还会合成普通矢量标注，绝不能反向写回工作副本。
    let mut baked_image = original_image.clone();
    let mosaic_layers: Vec<Layer> = doc
        .layers
        .iter()
        .filter(|layer| layer.visible && layer.kind == LayerKind::Mosaic)
        .cloned()
        .collect();
    if !mosaic_layers.is_empty() && options.bake_mosaic != Some(true) {
        return Err(PfError::ConfirmationRequired(format!(
            "导出包含 {} 个可见马赛克图层；继续将不可逆覆盖其下方像素并登记保护区域",
            mosaic_layers.len()
        )));
    }
    // 所有马赛克先完成保护校验和像素烘焙，再合成普通标注。任何失败都只
    // 影响导出副本，AppState 中的工作图像要等文件成功写入后才提交。
    for layer in &mosaic_layers {
        pf_annotation::prepare_layer(layer.clone())?;
        pf_annotation::assert_unprotected(
            layer.rect,
            &doc.protection_tags,
            original_image.width(),
            original_image.height(),
        )?;
        let block = pf_annotation::mosaic_block_size(layer, original_image.height())?;
        pf_image::apply_mask_with_block(
            &mut baked_image,
            layer.rect,
            pf_image::MaskStyle::Pixel,
            [0, 0, 0, 255],
            block,
        )?;
    }
    let mut export_image = baked_image.clone();
    let ordinary_layers: Vec<Layer> = doc
        .layers
        .iter()
        .filter(|layer| layer.kind != LayerKind::Mosaic)
        .cloned()
        .collect();
    pf_annotation::render_layers(&mut export_image, &ordinary_layers)?;
    let mut bytes = pf_codec::encode_memory(&export_image, format, encode_options)?;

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
    let sidecar_mode = options.sidecar.as_deref().unwrap_or("auto").to_ascii_lowercase();
    if !matches!(sidecar_mode.as_str(), "auto" | "always" | "never") {
        return Err(PfError::InvalidInput("sidecar 仅支持 auto/always/never".into()));
    }
    let new_protection_tags: Vec<ProtectionTag> = mosaic_layers
        .iter()
        .map(|layer| {
            let pixels = PixelRect::from_normalized(
                layer.rect,
                original_image.width(),
                original_image.height(),
            )?;
            Ok(ProtectionTag {
                rect: layer.rect,
                format_version: 1,
                app_version: env!("CARGO_PKG_VERSION").to_string(),
                pixel_bounds: Some(PixelBounds {
                    canvas_width: original_image.width(),
                    canvas_height: original_image.height(),
                    x: pixels.x,
                    y: pixels.y,
                    width: pixels.width,
                    height: pixels.height,
                }),
            })
        })
        .collect::<PfResult<Vec<_>>>()?;
    let mut effective_tags = doc.protection_tags.clone();
    effective_tags.extend(new_protection_tags.clone());
    let has_tags = !effective_tags.is_empty();
    let can_embed = matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Webp);
    // sidecar 选项只控制侧车，不关闭格式本身可用的内嵌能力：
    // auto=可内嵌则内嵌、不能内嵌则侧车；always=始终额外写侧车；
    // never=不写侧车，但 PNG/JPEG/WebP 仍默认内嵌。
    let embed_tags = has_tags && can_embed;
    let write_sidecar = has_tags
        && (sidecar_mode == "always" || (sidecar_mode == "auto" && !can_embed));
    let explicitly_unprotected = has_tags && !embed_tags && !write_sidecar;
    if explicitly_unprotected && options.allow_unprotected != Some(true) {
        return Err(PfError::ProtectionViolation(
            "当前导出不会写入内嵌标记或侧车；如确认导出无跨会话保护的成品，请明确允许无标记导出"
                .into(),
        ));
    }
    let sidecar_destination = pf_codec::sidecar_path(&destination);
    if pf_codec::paths_equivalent(&sidecar_destination, &pf_codec::sidecar_path(&doc.source_path))
        || pf_codec::paths_equivalent(&sidecar_destination, &doc.source_path)
    {
        return Err(PfError::InvalidInput("导出侧车路径不能覆盖源图片或源保护侧车".into()));
    }
    if destination.exists() && options.overwrite != Some(true) {
        return Err(PfError::InvalidInput(format!(
            "输出文件已存在：{}；请更换路径或明确允许覆盖",
            destination.display()
        )));
    }
    if sidecar_destination.exists() && options.overwrite != Some(true) {
        return Err(PfError::InvalidInput(format!(
            "保护侧车已存在：{}；请明确允许覆盖",
            sidecar_destination.display()
        )));
    }

    let payload = ProtectedPayload::from_tags(
        effective_tags.clone(),
        env!("CARGO_PKG_VERSION").to_string(),
    );
    if embed_tags {
        bytes = pf_codec::metadata::embed(&bytes, format, &payload)?;
    }

    // 覆盖导出可能同时替换图片和侧车。先备份旧文件，使后续侧车写入/旧侧车
    // 清理失败时能够恢复，避免“新图被删、旧图也丢失”。
    let overwrite_requested = options.overwrite == Some(true);
    let backup_dir = if overwrite_requested && (destination.exists() || sidecar_destination.exists()) {
        let dir = destination.parent().unwrap_or_else(|| Path::new(".")).join(format!(
            ".pf-backup-{}-{}",
            std::process::id(),
            Uuid::new_v4()
        ));
        std::fs::create_dir(&dir)?;
        Some(dir)
    } else {
        None
    };
    let backup_file = |path: &Path, name: &str| -> PfResult<Option<PathBuf>> {
        if !path.exists() {
            return Ok(None);
        }
        let backup = backup_dir.as_ref().expect("存在旧文件时已创建备份目录").join(name);
        std::fs::copy(path, &backup)?;
        Ok(Some(backup))
    };
    let image_backup = match backup_file(&destination, "image") {
        Ok(path) => path,
        Err(error) => {
            if let Some(dir) = &backup_dir { let _ = std::fs::remove_dir_all(dir); }
            return Err(error);
        }
    };
    let sidecar_backup = match backup_file(&sidecar_destination, "sidecar") {
        Ok(path) => path,
        Err(error) => {
            if let Some(dir) = &backup_dir { let _ = std::fs::remove_dir_all(dir); }
            return Err(error);
        }
    };
    let destination_existed = image_backup.is_some();
    let sidecar_existed = sidecar_backup.is_some();

    let rollback = || -> Vec<String> {
        let mut failures = Vec::new();
        if let Some(backup) = &image_backup {
            // 优先 rename 原子还原；跨设备或占用导致失败时退回复制。
            if std::fs::rename(backup, &destination).is_err() {
                if let Err(error) = std::fs::copy(backup, &destination) {
                    failures.push(format!("旧图片恢复失败：{error}；备份保留在 {}", backup.display()));
                }
            }
        } else if !destination_existed {
            if let Err(error) = std::fs::remove_file(&destination) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    failures.push(format!("清理本次新图片失败：{error}"));
                }
            }
        }
        if let Some(backup) = &sidecar_backup {
            if std::fs::rename(backup, &sidecar_destination).is_err() {
                if let Err(error) = std::fs::copy(backup, &sidecar_destination) {
                    failures.push(format!("旧侧车恢复失败：{error}；备份保留在 {}", backup.display()));
                }
            }
        } else if !sidecar_existed {
            if let Err(error) = std::fs::remove_file(&sidecar_destination) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    failures.push(format!("清理本次新侧车失败：{error}"));
                }
            }
        }
        failures
    };

    let output_path = match pf_codec::write_atomic(&destination, &bytes, Some(&doc.source_path)) {
        Ok(path) => path,
        Err(error) => {
            let restore_failures = rollback();
            if restore_failures.is_empty() {
                if let Some(dir) = &backup_dir {
                    let _ = std::fs::remove_dir_all(dir);
                }
                return Err(error);
            }
            return Err(PfError::IoError(format!(
                "{error}；另外导出回滚未完全成功：{}",
                restore_failures.join("；")
            )));
        }
    };
    let mut protection_message = if embed_tags {
        "保护标记已内嵌".to_string()
    } else if write_sidecar {
        "保护侧车将随图片写入".to_string()
    } else if explicitly_unprotected {
        "警告：已确认导出无跨会话保护的成品".to_string()
    } else {
        "当前图片没有保护标记".to_string()
    };

    if write_sidecar {
        if let Err(error) = pf_codec::write_sidecar(&output_path, &payload) {
            let restore_failures = rollback();
            if restore_failures.is_empty() {
                if let Some(dir) = &backup_dir {
                    let _ = std::fs::remove_dir_all(dir);
                }
                return Err(PfError::IoError(format!("保护侧车写入失败，已恢复导出前文件状态：{error}")));
            }
            return Err(PfError::IoError(format!(
                "保护侧车写入失败：{error}；导出回滚未完全成功：{}",
                restore_failures.join("；")
            )));
        }
    } else if overwrite_requested && sidecar_destination.exists() {
        // 覆盖旧成品且新成品改为内嵌/无标记时，必须移除旧侧车，否则重新打开
        // 会恢复过时区域。删除失败会恢复旧图片与旧侧车并明确提示。
        if let Err(error) = std::fs::remove_file(&sidecar_destination) {
            let restore_failures = rollback();
            if restore_failures.is_empty() {
                if let Some(dir) = &backup_dir {
                    let _ = std::fs::remove_dir_all(dir);
                }
                return Err(PfError::IoError(format!("清理旧保护侧车失败，已恢复导出前状态：{error}")));
            }
            return Err(PfError::IoError(format!(
                "清理旧保护侧车失败：{error}；导出回滚未完全成功：{}",
                restore_failures.join("；")
            )));
        }
    }
    if let Some(dir) = &backup_dir {
        let _ = std::fs::remove_dir_all(dir);
    }

    if !mosaic_layers.is_empty() {
        let baked_ids: std::collections::HashSet<Uuid> =
            mosaic_layers.iter().map(|layer| layer.id).collect();
        doc.layers.retain(|layer| !baked_ids.contains(&layer.id));
        doc.protection_tags = effective_tags;
        // 旧警告描述的是打开源图时的探测结果；烘焙后的新区域已按本次
        // 导出策略处理，不能继续显示“未检测到标记/侧车不存在”。
        doc.protection_warnings.clear();
        doc.protection_source = if embed_tags && write_sidecar {
            "embedded_with_sidecar".into()
        } else if embed_tags {
            "embedded".into()
        } else if write_sidecar {
            "sidecar".into()
        } else {
            "none".into()
        };
        state.put_image(doc.id, baked_image)?;
    }
    doc.operations.push(Operation {
        op_type: if mosaic_layers.is_empty() {
            OperationType::Convert
        } else {
            OperationType::Mask
        },
        params: json!({
            "target": args.target,
            "output_path": output_path,
            "quality": encode_options.quality,
            "protection": protection_message,
            "baked_mosaic_layers": mosaic_layers.iter().map(|layer| layer.id).collect::<Vec<_>>(),
        }),
    });
    let layers = doc.layers.iter().map(LayerDto::try_from).collect::<PfResult<Vec<_>>>()?;
    let protection_tags = doc
        .protection_tags
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<_>, _>>()?;
    let protection_source = doc.protection_source.clone();
    let protection_warnings = doc.protection_warnings.clone();
    save_doc(state, doc)?;
    if embed_tags || write_sidecar {
        protection_message = format!("{protection_message}；重新打开成品即可恢复保护区域");
    }
    if !mosaic_layers.is_empty() {
        protection_message = format!("{protection_message}；{} 个马赛克图层已不可逆烘焙", mosaic_layers.len());
    }
    Ok(OutputDto {
        format: normalized_format,
        output_path: Some(output_path.to_string_lossy().into_owned()),
        message: format!("已导出 {}×{} 图像；{protection_message}", original_image.width(), original_image.height()),
        layers,
        protection_tags,
        protection_source,
        protection_warnings,
        width: original_image.width(),
        height: original_image.height(),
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
    let result = operation_result(&doc, "EXIF/GPS 将在导出重编码时移除；PixelForge 私有保护标记会按当前格式策略保留")?;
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

    fn mask_first_region(state: &AppState, doc_id: Uuid) {
        apply_mask_service(
            state,
            &doc_id.to_string(),
            vec![RectDto { x: 0.1, y: 0.1, width: 0.2, height: 0.2 }],
            "solid".into(),
        )
        .unwrap();
    }

    fn export_to(
        state: &AppState,
        doc_id: Uuid,
        target: &str,
        output: &Path,
        extra: JsonValue,
    ) -> PfResult<OutputDto> {
        let mut options = json!({
            "output_path": output.to_string_lossy(),
            "overwrite": true
        });
        if let (Some(object), Some(extra_object)) = (options.as_object_mut(), extra.as_object()) {
            object.extend(extra_object.clone());
        }
        convert_service(
            state,
            &doc_id.to_string(),
            ConvertArgs { target: target.into(), options: Some(options) },
        )
    }

    #[test]
    fn embedded_protection_survives_reopen_for_png_jpeg_webp() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        mask_first_region(&state, doc.id);

        for target in ["png", "jpeg", "webp"] {
            let output = temp.path().join(format!("protected.{target}"));
            let result = export_to(&state, doc.id, target, &output, json!({})).unwrap();
            assert!(result.message.contains("保护标记已内嵌"));
            assert!(!pf_codec::sidecar_path(&output).exists());

            // never 只关闭侧车，不得关闭可内嵌格式的私有标记。
            let never_extension = if target == "jpeg" { "jpg" } else { target };
            let never_output = temp.path().join(format!("never-{target}.{never_extension}"));
            export_to(
                &state,
                doc.id,
                target,
                &never_output,
                json!({ "sidecar": "never" }),
            )
            .unwrap();
            let never_bytes = std::fs::read(&never_output).unwrap();
            assert!(pf_codec::metadata::extract(
                &never_bytes,
                ImageFormat::from_extension(target)
            )
            .unwrap()
            .is_some());

            let reopened = open_path(&state, &output).unwrap();
            assert_eq!(reopened.protection_tags.len(), 1);
            assert_eq!(reopened.protection_source, "embedded");
            assert_eq!(
                reopened.protection_tags[0].rect,
                NormalizedRect { x: 0.1, y: 0.1, width: 0.2, height: 0.2 }
            );
            let rejected = apply_mask_service(
                &state,
                &reopened.id.to_string(),
                vec![RectDto { x: 0.12, y: 0.12, width: 0.05, height: 0.05 }],
                "solid".into(),
            );
            assert!(matches!(rejected, Err(PfError::ProtectionViolation(_))));
        }
    }

    #[test]
    fn bmp_sidecar_restores_protection_across_sessions() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        mask_first_region(&state, doc.id);
        let output = temp.path().join("protected.bmp");
        let result = export_to(&state, doc.id, "bmp", &output, json!({})).unwrap();
        assert!(result.message.contains("保护侧车"));
        assert!(pf_codec::sidecar_path(&output).is_file());

        let reopened = open_path(&state, &output).unwrap();
        assert_eq!(reopened.protection_tags.len(), 1);
        assert_eq!(reopened.protection_source, "sidecar");
    }

    #[test]
    fn corrupted_embedded_marker_falls_back_to_sidecar() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        mask_first_region(&state, doc.id);
        let output = temp.path().join("both.png");
        export_to(&state, doc.id, "png", &output, json!({ "sidecar": "always" })).unwrap();

        let mut bytes = std::fs::read(&output).unwrap();
        let keyword = pf_codec::PNG_KEYWORD.as_bytes();
        let keyword_pos = bytes.windows(keyword.len()).position(|window| window == keyword).unwrap();
        let json_start = keyword_pos + keyword.len() + 1;
        bytes[json_start] = b'x';
        // 重新计算 tEXt chunk CRC，确保损坏只影响标记解析而不影响图片解码。
        // keyword 前 4 字节是 tEXt 类型，再前 4 字节是块长度。
        let kind_pos = keyword_pos - 4;
        let length_pos = kind_pos - 4;
        let mut length_bytes = [0u8; 4];
        length_bytes.copy_from_slice(&bytes[length_pos..kind_pos]);
        let length = u32::from_be_bytes(length_bytes) as usize;
        let crc_pos = keyword_pos - 8 + 8 + length; // length_pos + 8 + length
        let crc = crc32fast::hash(&bytes[kind_pos..crc_pos]);
        bytes[crc_pos..crc_pos + 4].copy_from_slice(&crc.to_be_bytes());
        std::fs::write(&output, bytes).unwrap();

        let reopened = open_path(&state, &output).unwrap();
        assert_eq!(reopened.protection_tags.len(), 1);
        assert_eq!(reopened.protection_source, "embedded_with_sidecar");
        assert!(reopened.protection_warnings.iter().any(|warning| warning.contains("损坏")));
    }

    #[test]
    fn unprotected_export_requires_confirmation_and_clears_stale_sidecar() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        mask_first_region(&state, doc.id);
        let output = temp.path().join("no-marker.bmp");
        let rejected = export_to(&state, doc.id, "bmp", &output, json!({ "sidecar": "never" }));
        assert!(matches!(rejected, Err(PfError::ProtectionViolation(_))));
        assert!(!output.exists());

        let confirmed = export_to(
            &state,
            doc.id,
            "bmp",
            &output,
            json!({ "sidecar": "never", "allow_unprotected": true }),
        )
        .unwrap();
        assert!(confirmed.message.contains("无跨会话保护"));
        assert!(!confirmed.message.contains("重新打开成品即可恢复"));
        assert!(!pf_codec::sidecar_path(&output).exists());

        // 先产生侧车，再模拟用户移除全部标签并覆盖同一成品，旧侧车必须删除。
        let tagged_output = temp.path().join("replace.bmp");
        export_to(&state, doc.id, "bmp", &tagged_output, json!({})).unwrap();
        assert!(pf_codec::sidecar_path(&tagged_output).exists());
        let mut stored = state.get_doc(doc.id).unwrap();
        stored.protection_tags.clear();
        state.put_doc(stored).unwrap();
        export_to(&state, doc.id, "bmp", &tagged_output, json!({})).unwrap();
        assert!(!pf_codec::sidecar_path(&tagged_output).exists());
    }

    #[test]
    fn sidecar_destination_cannot_overwrite_source_image() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp); // source.png
        let doc = open_path(&state, &source).unwrap();
        mask_first_region(&state, doc.id);

        // 构造合法源图 x.bmp.pfprotect；导出 x.bmp 时侧车路径恰好等于该源图。
        let odd_source = temp.path().join("odd.bmp.pfprotect");
        let image = state.get_image(doc.id).unwrap();
        let bytes = pf_codec::encode_memory(&image, ImageFormat::Bmp, Default::default()).unwrap();
        std::fs::write(&odd_source, bytes).unwrap();
        let odd_doc = open_path(&state, &odd_source).unwrap();
        let target = temp.path().join("odd.bmp");
        let result = export_to(&state, odd_doc.id, "bmp", &target, json!({}));
        assert!(matches!(result, Err(PfError::InvalidInput(_))));
        assert!(!target.exists());
        assert!(odd_source.is_file());
    }

    #[test]
    fn failed_sidecar_write_restores_previous_output_on_overwrite() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        mask_first_region(&state, doc.id);
        let output = temp.path().join("stable.bmp");
        let old_image = b"previous-image-content";
        std::fs::write(&output, old_image).unwrap();
        // 侧车目标是目录，原子写临时文件可创建但 rename 到目录会失败。
        let sidecar = pf_codec::sidecar_path(&output);
        std::fs::create_dir(&sidecar).unwrap();

        let result = export_to(&state, doc.id, "bmp", &output, json!({}));
        assert!(result.is_err());
        assert_eq!(std::fs::read(&output).unwrap(), old_image);
        assert!(sidecar.is_dir());
        let backups = std::fs::read_dir(temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains(".pf-backup-"))
            .count();
        assert_eq!(backups, 0);
    }

    #[test]
    fn native_tiff_gif_apng_markers_restore_on_open() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let payload = ProtectedPayload::from_tags(
            vec![ProtectionTag {
                rect: NormalizedRect { x: 0.1, y: 0.1, width: 0.2, height: 0.2 },
                format_version: 1,
                app_version: "test".into(),
                pixel_bounds: None,
            }],
            "test",
        );
        let image = PixelImage::from_rgba(4, 4, vec![80; 64]).unwrap();

        let mut tiff = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(
            image::RgbaImage::from_raw(4, 4, image.as_rgba().to_vec()).unwrap(),
        )
        .write_to(&mut tiff, image::ImageFormat::Tiff)
        .unwrap();
        let tiff_path = temp.path().join("marked.tif");
        let tiff_marked = pf_codec::metadata::embed(&tiff.into_inner(), ImageFormat::Tiff, &payload).unwrap();
        std::fs::write(&tiff_path, tiff_marked).unwrap();

        let mut gif = std::io::Cursor::new(Vec::new());
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut gif);
        encoder
            .encode_frame(image::Frame::new(
                image::RgbaImage::from_raw(4, 4, image.as_rgba().to_vec()).unwrap(),
            ))
            .unwrap();
        drop(encoder);
        let gif_path = temp.path().join("marked.gif");
        let gif_marked = pf_codec::metadata::embed(&gif.into_inner(), ImageFormat::Gif, &payload).unwrap();
        std::fs::write(&gif_path, gif_marked).unwrap();

        let png = pf_codec::encode_memory(&image, ImageFormat::Png, Default::default()).unwrap();
        let mut apng = Vec::new();
        apng.extend_from_slice(&png[..33]);
        apng.extend_from_slice(&[
            0, 0, 0, 8, b'a', b'c', b'T', b'L', 0, 0, 0, 1, 0, 0, 0, 0,
        ]);
        apng.extend_from_slice(&[0, 0, 0, 0]); // acTL CRC，探测阶段不校验。
        let mut fctl = [0u8; 26];
        fctl[4..8].copy_from_slice(&4u32.to_be_bytes());
        fctl[8..12].copy_from_slice(&4u32.to_be_bytes());
        let fctl_chunk = [
            0, 0, 0, 26, b'f', b'c', b'T', b'L',
        ];
        apng.extend_from_slice(&fctl_chunk);
        apng.extend_from_slice(&fctl);
        apng.extend_from_slice(&[0, 0, 0, 0]);
        apng.extend_from_slice(&png[33..]);
        let apng_path = temp.path().join("marked.png");
        let apng_marked = pf_codec::metadata::embed(&apng, ImageFormat::Apng, &payload).unwrap();
        std::fs::write(&apng_path, apng_marked).unwrap();

        for (path, expected_format) in [
            (&tiff_path, ImageFormat::Tiff),
            (&gif_path, ImageFormat::Gif),
            (&apng_path, ImageFormat::Apng),
        ] {
            let reopened = open_path(&state, path).unwrap();
            assert_eq!(reopened.format, expected_format);
            assert_eq!(reopened.protection_tags.len(), 1);
            assert_eq!(reopened.protection_source, "embedded");
            assert!(reopened.protection_warnings.is_empty());
        }
    }

    #[test]
    fn open_without_marker_sets_manual_review_warning() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        assert!(doc.protection_tags.is_empty());
        assert_eq!(doc.protection_source, "none");
        assert!(doc.protection_warnings.iter().any(|warning| warning.contains("人工确认")));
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
            points: Vec::new(),
            style_reference_height: None,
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

    fn annotation_dto(kind: &str, rect: RectDto, style: JsonValue) -> LayerDto {
        LayerDto {
            id: String::new(),
            kind: kind.into(),
            rect,
            points: Vec::new(),
            style_reference_height: None,
            style,
            z_order: 0,
            visible: true,
        }
    }

    #[test]
    fn scene_presets_render_and_map_annotations_and_protection() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = temp.path().join("preset-source.png");
        let image = PixelImage::from_rgba(80, 60, vec![40; 80 * 60 * 4]).unwrap();
        let bytes = pf_codec::encode_memory(&image, ImageFormat::Png, Default::default()).unwrap();
        std::fs::write(&source, bytes).unwrap();
        let doc = open_path(&state, &source).unwrap();
        mask_first_region(&state, doc.id);
        let rectangle = add_annotation_service(
            &state,
            &doc.id.to_string(),
            annotation_dto("rectangle", RectDto { x: 0.2, y: 0.2, width: 0.3, height: 0.3 }, json!({})),
        )
        .unwrap();

        let original_doc_id = doc.id;
        for preset in ["blog", "readme", "ppt", "chat"] {
            // 每个模板使用独立文档，避免重复套用导致尺寸叠加。
            let reopened = open_path(&state, &source).unwrap();
            let target_id = if preset == "blog" { original_doc_id } else { reopened.id };
            let result = apply_preset_service(
                &state,
                &target_id.to_string(),
                preset,
                Some(json!({"watermark": true, "watermark_text": "Test", "watermark_position": "bottom_right"})),
            )
            .unwrap();
            assert!(result.width > 80 && result.height > 60);
            let stored = state.get_doc(target_id).unwrap();
            assert_eq!((stored.width, stored.height), (result.width, result.height));
            assert_eq!(stored.layers.len(), result.layers.len());
            if preset == "blog" {
                assert_eq!(stored.protection_tags.len(), 1);
                let old = NormalizedRect { x: 0.1, y: 0.1, width: 0.2, height: 0.2 };
                let mapped = stored.protection_tags[0].rect;
                assert!(mapped.x > old.x && mapped.y > old.y);
                assert!(mapped.x + mapped.width < 0.9);
                assert_eq!(stored.layers[0].id.to_string(), rectangle.id);
                assert!(stored.operations.iter().any(|op| op.op_type == OperationType::Preset));
                let output = temp.path().join("preset-blog.png");
                export_to(&state, target_id, "png", &output, json!({})).unwrap();
                assert!(output.is_file());
                let mapped_tag = stored.protection_tags[0].rect;
                assert!(pf_annotation::assert_unprotected(
                    mapped_tag,
                    &stored.protection_tags,
                    stored.width,
                    stored.height,
                ).is_err());
            }
        }
    }

    #[test]
    fn protection_bounds_reject_ulp_level_rect_tampering() {
        let pixels = PixelRect { x: 10, y: 10, width: 20, height: 20 };
        let exact = pixels.to_normalized(100, 100).unwrap();
        let mut tag = ProtectionTag {
            rect: exact,
            format_version: 1,
            app_version: "test".into(),
            pixel_bounds: Some(PixelBounds {
                canvas_width: 100,
                canvas_height: 100,
                x: pixels.x,
                y: pixels.y,
                width: pixels.width,
                height: pixels.height,
            }),
        };
        assert!(valid_protection_pixel_bounds(&tag, 100, 100));
        tag.rect.x = 0.099999;
        assert!(!valid_protection_pixel_bounds(&tag, 100, 100));
        // 回退后必须按被调大的 rect 量化到 x=9，而不能继续使用 x=10。
        assert_eq!(
            PixelRect::from_normalized(tag.rect, 100, 100).unwrap().x,
            9,
        );
    }

    #[test]
    fn ordinary_mask_pixel_bounds_survive_reopen_without_false_warning() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = temp.path().join("small-mask.png");
        let image = PixelImage::from_rgba(31, 31, vec![40; 31 * 31 * 4]).unwrap();
        let bytes = pf_codec::encode_memory(&image, ImageFormat::Png, Default::default()).unwrap();
        std::fs::write(&source, bytes).unwrap();
        let doc = open_path(&state, &source).unwrap();
        apply_mask_service(
            &state,
            &doc.id.to_string(),
            vec![RectDto { x: 0.1, y: 0.1, width: 0.2, height: 0.2 }],
            "solid".into(),
        )
        .unwrap();
        let output = temp.path().join("small-mask-protected.png");
        export_to(&state, doc.id, "png", &output, json!({})).unwrap();
        let reopened = open_path(&state, &output).unwrap();
        let tag = &reopened.protection_tags[0];
        assert!(tag.pixel_bounds.is_some(), "原始选区的保守量化边界应被接受");
        assert!(reopened.protection_warnings.is_empty());
        let pixels = pf_annotation::protection_pixels(tag, reopened.width, reopened.height).unwrap();
        assert_eq!((pixels.x, pixels.y, pixels.width, pixels.height), (3, 3, 7, 7));
    }

    #[test]
    fn preset_protection_bounds_survive_export_reopen_without_covering_margin() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = temp.path().join("small-preset-protection.png");
        let image = PixelImage::from_rgba(31, 31, vec![40; 31 * 31 * 4]).unwrap();
        let bytes = pf_codec::encode_memory(&image, ImageFormat::Png, Default::default()).unwrap();
        std::fs::write(&source, bytes).unwrap();
        let doc = open_path(&state, &source).unwrap();
        let tag = ProtectionTag {
            rect: NormalizedRect { x: 0.0, y: 0.0, width: 0.2, height: 0.2 },
            format_version: 1,
            app_version: "test".into(),
            pixel_bounds: None,
        };
        state.docs.lock().unwrap().get_mut(&doc.id).unwrap().protection_tags = vec![tag];
        let applied = apply_preset_service(
            &state,
            &doc.id.to_string(),
            "chat",
            Some(json!({"padding": 100, "border_width": 0, "shadow": 0, "radius": 0})),
        )
        .unwrap();
        let output = temp.path().join("small-preset-protected.png");
        export_to(&state, doc.id, "png", &output, json!({})).unwrap();
        let reopened = open_path(&state, &output).unwrap();
        let stored = &reopened.protection_tags[0];
        let pixels = pf_annotation::protection_pixels(stored, reopened.width, reopened.height).unwrap();
        let expected_x = applied.width - 31;
        assert_eq!(pixels.x, expected_x / 2);
        assert_eq!(pixels.y, expected_x / 2);
        let margin = NormalizedRect {
            x: 0.0,
            y: 0.0,
            width: (pixels.x.saturating_sub(1)) as f32 / reopened.width as f32,
            height: (pixels.y.saturating_sub(1)) as f32 / reopened.height as f32,
        };
        if margin.width > 0.0 && margin.height > 0.0 {
            assert!(pf_annotation::assert_unprotected(
                margin,
                &reopened.protection_tags,
                reopened.width,
                reopened.height,
            ).is_ok());
        }
    }

    #[test]
    fn resize_scales_saved_style_reference_with_image_height() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = temp.path().join("resize-reference.png");
        let image = PixelImage::from_rgba(800, 600, vec![245; 800 * 600 * 4]).unwrap();
        let bytes = pf_codec::encode_memory(&image, ImageFormat::Png, Default::default()).unwrap();
        std::fs::write(&source, bytes).unwrap();
        let doc = open_path(&state, &source).unwrap();
        add_annotation_service(
            &state,
            &doc.id.to_string(),
            annotation_dto("rectangle", RectDto { x: 0.1, y: 0.1, width: 0.2, height: 0.2 }, json!({})),
        )
        .unwrap();
        let result = resize_image_service(
            &state,
            &doc.id.to_string(),
            ResizeArgs { width: Some(400), height: Some(300), algorithm: None },
        )
        .unwrap();
        assert_eq!(result.layers[0].style_reference_height, Some(300));
    }

    #[test]
    fn preset_keeps_existing_text_reference_height_and_rejects_null() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = temp.path().join("text-source.png");
        let image = PixelImage::from_rgba(800, 600, vec![245; 800 * 600 * 4]).unwrap();
        let bytes = pf_codec::encode_memory(&image, ImageFormat::Png, Default::default()).unwrap();
        std::fs::write(&source, bytes).unwrap();
        let doc = open_path(&state, &source).unwrap();
        let mut text = annotation_dto(
            "text",
            RectDto { x: 0.1, y: 0.1, width: 0.6, height: 0.05 },
            json!({"text": "Visible", "font_size": 32}),
        );
        text.style_reference_height = Some(600);
        add_annotation_service(&state, &doc.id.to_string(), text).unwrap();
        let result = apply_preset_service(&state, &doc.id.to_string(), "blog", Some(json!({}))).unwrap();
        assert_eq!(result.layers[0].style_reference_height, Some(600));
        assert!(result.height > 600);
        let rejected = apply_preset_service(
            &state,
            &doc.id.to_string(),
            "blog",
            Some(json!({"padding": null})),
        );
        assert!(rejected.is_err());
    }

    #[test]
    fn preset_strength_scales_defaults_but_not_explicit_geometry() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        let result = apply_preset_service(
            &state,
            &doc.id.to_string(),
            "blog",
            Some(json!({
                "strength": 1.5,
                "padding": 120
            })),
        )
        .unwrap();
        let operation = state
            .get_doc(doc.id)
            .unwrap()
            .operations
            .iter()
            .find(|operation| operation.op_type == OperationType::Preset)
            .unwrap()
            .params
            .clone();
        assert_eq!(operation["padding"].as_f64(), Some(120.0));
        assert_eq!(operation["radius"].as_f64(), Some(33.0));
        assert_eq!(operation["shadow"].as_f64(), Some(42.0));
        assert_eq!(operation["border_width"].as_f64(), Some(3.0));
        assert!(result.width > doc.width);
    }

    #[test]
    fn invalid_preset_or_watermark_does_not_mutate_document() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        let before_image = state.get_image(doc.id).unwrap();
        let before_doc = state.get_doc(doc.id).unwrap();
        for (id, options) in [
            ("unknown", json!({})),
            ("blog", json!({"padding": -1})),
            ("blog", json!({"background": "not-a-color"})),
            ("blog", json!({"watermark": true, "watermark_text": "  "})),
            ("blog", json!({"watermark_position": "center"})),
            ("blog", json!({"watermark_opacity": 2})),
            ("blog", json!({"unknown_field": 1})),
        ] {
            let result = apply_preset_service(
                &state,
                &doc.id.to_string(),
                id,
                Some(options),
            );
            assert!(result.is_err(), "应当拒绝 {id} / 非法选项");
        }
        assert_eq!(state.get_image(doc.id).unwrap(), before_image);
        let after = state.get_doc(doc.id).unwrap();
        assert_eq!(after.width, before_doc.width);
        assert_eq!(after.height, before_doc.height);
        assert_eq!(after.operations.len(), before_doc.operations.len());
        assert_eq!(after.layers.len(), before_doc.layers.len());
        assert_eq!(after.protection_tags.len(), before_doc.protection_tags.len());
    }

    #[test]
    fn annotation_update_delete_and_crop_keep_document_consistent() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        let first = add_annotation_service(
            &state,
            &doc.id.to_string(),
            annotation_dto("rectangle", RectDto { x: 0.1, y: 0.1, width: 0.2, height: 0.2 }, json!({})),
        )
        .unwrap();
        let second = add_annotation_service(
            &state,
            &doc.id.to_string(),
            annotation_dto("number", RectDto { x: 0.6, y: 0.6, width: 0.2, height: 0.2 }, json!({"number": 2})),
        )
        .unwrap();
        assert_eq!(first.z_order + 1, second.z_order);

        let mut update = first.clone();
        update.rect = RectDto { x: 0.2, y: 0.2, width: 0.3, height: 0.3 };
        update.visible = false;
        let updated = update_annotation_service(&state, &doc.id.to_string(), update).unwrap();
        assert_eq!(updated.rect.x, 0.2);
        assert!(!updated.visible);
        assert_eq!(updated.z_order, first.z_order);
        assert!(update_annotation_service(
            &state,
            &doc.id.to_string(),
            LayerDto { id: Uuid::new_v4().to_string(), ..first.clone() },
        )
        .is_err());

        let cropped = crop_image_service(
            &state,
            &doc.id.to_string(),
            RectDto { x: 0.0, y: 0.0, width: 0.5, height: 0.5 },
        )
        .unwrap();
        assert_eq!(cropped.layers.len(), 1, "序号位于裁剪框外，应被移除");
        assert_eq!(cropped.layers[0].id, first.id);
        // 8×6 底图上，裁剪框右/下边界分别向上取整为 4×3；图层覆盖
        // x=1..4，因此重映射后的 x=0.25、width=0.75。
        assert!((cropped.layers[0].rect.x - 0.25).abs() < 1e-5);
        assert!((cropped.layers[0].rect.width - 0.75).abs() < 1e-5);

        let deleted = delete_annotation_service(&state, &doc.id.to_string(), &first.id).unwrap();
        assert!(deleted.layers.is_empty());
        assert!(delete_annotation_service(&state, &doc.id.to_string(), &first.id).is_err());
        assert!(state.get_image(doc.id).is_ok(), "删除标注不得清除工作图像");
    }

    #[test]
    fn convert_renders_all_ordinary_annotations_into_real_png() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        let specs = [
            ("rectangle", json!({"color": "#ff0000"})),
            ("arrow", json!({"color": "#00ff00"})),
            ("number", json!({"number": 1})),
            ("brush", json!({"color": "#0000ff"})),
            ("text", json!({"text": "Test"})),
        ];
        for (index, (kind, style)) in specs.into_iter().enumerate() {
            let mut dto = annotation_dto(
                kind,
                RectDto { x: 0.05 + index as f32 * 0.15, y: 0.2, width: 0.12, height: 0.3 },
                style,
            );
            if kind == "arrow" || kind == "brush" {
                dto.points = vec![
                    crate::dto::PointDto { x: 0.05 + index as f32 * 0.15, y: 0.5 },
                    crate::dto::PointDto { x: 0.17 + index as f32 * 0.15, y: 0.25 },
                ];
            }
            add_annotation_service(&state, &doc.id.to_string(), dto).unwrap();
        }
        let output = temp.path().join("annotated.png");
        let result = export_to(&state, doc.id, "png", &output, json!({})).unwrap();
        assert_eq!(result.layers.len(), 5, "普通标注导出后仍可继续编辑");
        let bytes = std::fs::read(&output).unwrap();
        let (_, decoded) = pf_codec::decode_bytes(&bytes, ImageFormat::Png).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (8, 6));
        assert!(decoded.as_rgba().chunks_exact(4).any(|pixel| pixel[0] > 150 && pixel[1] < 120), "导出图应包含标注颜色");
    }

    #[test]
    fn mosaic_export_requires_confirmation_and_commits_protection_after_write() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = temp.path().join("textured-source.png");
        let pixels: Vec<u8> = (0..8 * 6)
            .flat_map(|index| {
                let x = index % 8;
                let y = index / 8;
                [((x * 29 + y * 7) % 256) as u8, ((x * 11 + y * 31) % 256) as u8, ((x * 7 + y * 13) % 256) as u8, 255]
            })
            .collect();
        let textured = PixelImage::from_rgba(8, 6, pixels).unwrap();
        let source_bytes = pf_codec::encode_memory(&textured, ImageFormat::Png, Default::default()).unwrap();
        std::fs::write(&source, source_bytes).unwrap();
        let doc = open_path(&state, &source).unwrap();
        let original_image = state.get_image(doc.id).unwrap();
        let mosaic = add_annotation_service(
            &state,
            &doc.id.to_string(),
            annotation_dto("mosaic", RectDto { x: 0.1, y: 0.1, width: 0.3, height: 0.3 }, json!({"block_size": 4})),
        )
        .unwrap();
        let output = temp.path().join("baked.png");
        let rejected = export_to(&state, doc.id, "png", &output, json!({}));
        assert!(matches!(rejected, Err(PfError::ConfirmationRequired(_))));
        assert!(!output.exists());
        assert_eq!(state.get_doc(doc.id).unwrap().layers.len(), 1);
        assert_eq!(state.get_image(doc.id).unwrap(), original_image);

        let confirmed = export_to(
            &state,
            doc.id,
            "png",
            &output,
            json!({ "bake_mosaic": true }),
        )
        .unwrap();
        assert!(confirmed.layers.is_empty());
        assert_eq!(confirmed.protection_tags.len(), 1);
        let stored = state.get_doc(doc.id).unwrap();
        assert!(stored.layers.is_empty());
        assert_eq!(stored.protection_tags.len(), 1);
        assert_ne!(state.get_image(doc.id).unwrap(), original_image);

        let reopened = open_path(&state, &output).unwrap();
        assert_eq!(reopened.protection_tags.len(), 1);
        assert_eq!(reopened.protection_source, "embedded");
        let rejected = apply_mask_service(
            &state,
            &reopened.id.to_string(),
            vec![RectDto { x: 0.12, y: 0.12, width: 0.1, height: 0.1 }],
            "solid".into(),
        );
        assert!(matches!(rejected, Err(PfError::ProtectionViolation(_))));
        assert!(delete_annotation_service(&state, &doc.id.to_string(), &mosaic.id).is_err());
    }

    #[test]
    fn overlapping_mosaic_is_rejected_before_export() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        mask_first_region(&state, doc.id);
        let before = state.get_image(doc.id).unwrap();
        add_annotation_service(
            &state,
            &doc.id.to_string(),
            annotation_dto("mosaic", RectDto { x: 0.15, y: 0.15, width: 0.2, height: 0.2 }, json!({})),
        )
        .unwrap();
        let output = temp.path().join("overlap.png");
        let result = export_to(
            &state,
            doc.id,
            "png",
            &output,
            json!({ "bake_mosaic": true }),
        );
        assert!(matches!(result, Err(PfError::ProtectionViolation(_))));
        assert!(!output.exists());
        assert_eq!(state.get_image(doc.id).unwrap(), before);
        assert_eq!(state.get_doc(doc.id).unwrap().protection_tags.len(), 1);
    }

    #[test]
    fn baking_does_not_flatten_ordinary_annotations_into_working_image() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = temp.path().join("large.png");
        let image = PixelImage::from_rgba(64, 64, vec![220; 64 * 64 * 4]).unwrap();
        let bytes = pf_codec::encode_memory(&image, ImageFormat::Png, Default::default()).unwrap();
        std::fs::write(&source, bytes).unwrap();
        let doc = open_path(&state, &source).unwrap();
        add_annotation_service(
            &state,
            &doc.id.to_string(),
            annotation_dto("rectangle", RectDto { x: 0.6, y: 0.1, width: 0.2, height: 0.2 }, json!({"color": "#ff000080", "stroke_width": 8})),
        )
        .unwrap();
        add_annotation_service(
            &state,
            &doc.id.to_string(),
            annotation_dto("mosaic", RectDto { x: 0.1, y: 0.1, width: 0.2, height: 0.2 }, json!({})),
        )
        .unwrap();
        let output = temp.path().join("once.png");
        export_to(&state, doc.id, "png", &output, json!({ "bake_mosaic": true })).unwrap();
        let after_first = state.get_image(doc.id).unwrap();
        let second_output = temp.path().join("twice.png");
        export_to(&state, doc.id, "png", &second_output, json!({})).unwrap();
        assert_eq!(state.get_image(doc.id).unwrap(), after_first, "普通标注只能合成到导出副本");
        let first_bytes = std::fs::read(&output).unwrap();
        let second_bytes = std::fs::read(&second_output).unwrap();
        let first = pf_codec::decode_bytes(&first_bytes, ImageFormat::Png).unwrap().1;
        let second = pf_codec::decode_bytes(&second_bytes, ImageFormat::Png).unwrap().1;
        assert_eq!(first.as_rgba(), second.as_rgba(), "半透明普通标注只能合成一次；若写入工作底图，第二次会更深");
    }

    #[test]
    fn failed_mosaic_export_does_not_commit_image_layers_or_tags() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        let original_image = state.get_image(doc.id).unwrap();
        add_annotation_service(
            &state,
            &doc.id.to_string(),
            annotation_dto("mosaic", RectDto { x: 0.1, y: 0.1, width: 0.3, height: 0.3 }, json!({})),
        )
        .unwrap();
        // 目标是一个已存在目录，原子替换必然失败；不启用覆盖以直接触发路径错误。
        let output = temp.path().join("directory-target.png");
        std::fs::create_dir(&output).unwrap();
        let result = export_to(
            &state,
            doc.id,
            "png",
            &output,
            json!({ "bake_mosaic": true, "overwrite": true }),
        );
        assert!(result.is_err());
        let stored = state.get_doc(doc.id).unwrap();
        assert_eq!(stored.layers.len(), 1);
        assert!(stored.protection_tags.is_empty());
        assert_eq!(state.get_image(doc.id).unwrap(), original_image);
    }

    #[test]
    fn failed_crop_does_not_replace_image_or_layers() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(&temp);
        let source = write_source(&temp);
        let doc = open_path(&state, &source).unwrap();
        let before_image = state.get_image(doc.id).unwrap();
        let rect = RectDto { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };
        let mut before_doc = state.get_doc(doc.id).unwrap();
        // 绕过新增接口的 500 上限，构造旧版本或批量恢复可能留下的超限文档，
        // 专门验证裁剪失败时不会部分写回。
        for index in 0..=pf_annotation::MAX_LAYERS {
            before_doc.layers.push(Layer {
                id: Uuid::new_v4(),
                kind: LayerKind::Rectangle,
                rect: NormalizedRect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 },
                points: Vec::new(),
                style_reference_height: None,
                style: json!({}),
                z_order: index as u32 + 1,
                visible: true,
            });
        }
        state.put_doc(before_doc.clone()).unwrap();
        let result = crop_image_service(&state, &doc.id.to_string(), rect);
        assert!(result.is_err());
        assert_eq!(state.get_image(doc.id).unwrap(), before_image);
        assert_eq!(state.get_doc(doc.id).unwrap().layers.len(), before_doc.layers.len());
        assert_eq!(state.get_doc(doc.id).unwrap().width, before_doc.width);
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
