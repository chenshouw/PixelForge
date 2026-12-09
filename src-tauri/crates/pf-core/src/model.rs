use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::collections::BTreeMap;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
    Avif,
    Heic,
    Jxl,
    Jp2,
    Tiff,
    Gif,
    Apng,
    Ico,
    Svg,
    Pdf,
    Raw,
    Bmp,
    Unknown,
}

impl ImageFormat {
    pub fn from_extension(ext: &str) -> Self {
        match ext.to_ascii_lowercase().as_str() {
            "png" => Self::Png,
            "jpg" | "jpeg" => Self::Jpeg,
            "webp" => Self::Webp,
            "avif" => Self::Avif,
            "heic" | "heif" => Self::Heic,
            "jxl" => Self::Jxl,
            "jp2" | "j2k" => Self::Jp2,
            "tif" | "tiff" => Self::Tiff,
            "gif" => Self::Gif,
            "apng" => Self::Apng,
            "ico" => Self::Ico,
            "svg" => Self::Svg,
            "pdf" => Self::Pdf,
            "raw" | "cr2" | "nef" | "arw" | "dng" => Self::Raw,
            "bmp" => Self::Bmp,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    Rectangle,
    Arrow,
    Number,
    Brush,
    Text,
    Mosaic,
}

/// 归一化矩形：x/y/width/height 均在 0..=1，相对原图尺寸。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalizedRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl NormalizedRect {
    pub fn is_valid(&self) -> bool {
        let finite = self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite();
        finite
            && (0.0..=1.0).contains(&self.x)
            && (0.0..=1.0).contains(&self.y)
            && self.width > 0.0
            && self.height > 0.0
            && self.x + self.width <= 1.0
            && self.y + self.height <= 1.0
    }
}

/// 相对图像尺寸的归一化顶点，x/y 均位于 `0..=1`。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalizedPoint {
    pub x: f32,
    pub y: f32,
}

impl NormalizedPoint {
    /// 判断顶点是否为有限值且位于图像范围内。
    pub fn is_valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && (0.0..=1.0).contains(&self.x)
            && (0.0..=1.0).contains(&self.y)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: Uuid,
    pub kind: LayerKind,
    pub rect: NormalizedRect,
    /// 箭头端点或画笔轨迹；矩形、序号、文字和马赛克通常为空。
    /// 旧版本 JSON 没有该字段，反序列化时按空数组处理。
    #[serde(default)]
    pub points: Vec<NormalizedPoint>,
    pub style: JsonValue,
    /// 字号/线宽的参考图像高度。None 表示使用当前图像高度；
    /// 画布扩展后保留旧值，避免同一标注因新图变高而被放大或换行。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_reference_height: Option<u32>,
    pub z_order: u32,
    pub visible: bool,
}

/// 打码保护标记：归一化坐标、可选的精确整数边界与版本信息。
///
/// `pixel_bounds` 是可选的整数精度补充数据，随保护标记序列化。它必须
/// 与 `canvas_width/height` 一起解释；打开不同尺寸的图像或旧数据没有
/// 该字段时，回退到归一化矩形的保守 floor/ceil 量化。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProtectionTag {
    pub rect: NormalizedRect,
    pub format_version: u32,
    pub app_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_bounds: Option<PixelBounds>,
}

/// 与当前画布绑定的保护区域整数像素边界，右/下边界采用排他坐标。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelBounds {
    /// 该整数边界对应的画布尺寸；尺寸不一致时必须回退到归一化坐标。
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationType {
    Mask,
    Crop,
    Resize,
    Annotate,
    Preset,
    Inpaint,
    SuperResolve,
    Matting,
    Animation,
    Convert,
    Rename,
    ClearMetadata,
}

impl OperationType {
    /// PRD 4.4 定义的十二类操作，顺序与文档一致。
    pub const ALL: [OperationType; 12] = [
        Self::Mask,
        Self::Crop,
        Self::Resize,
        Self::Annotate,
        Self::Preset,
        Self::Inpaint,
        Self::SuperResolve,
        Self::Matting,
        Self::Animation,
        Self::Convert,
        Self::Rename,
        Self::ClearMetadata,
    ];

    pub fn is_async(&self) -> bool {
        matches!(self, Self::Inpaint | Self::SuperResolve | Self::Matting | Self::Animation)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Operation {
    pub op_type: OperationType,
    pub params: JsonValue,
}

/// 一次编辑会话的文档标识。从不持有被修改后的像素副本。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageDoc {
    pub id: Uuid,
    pub source_path: PathBuf,
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer>,
    pub operations: Vec<Operation>,
    pub protection_tags: Vec<ProtectionTag>,
    /// 标记来源：none/embedded/sidecar/embedded_with_sidecar。
    pub protection_source: String,
    /// 打开时探测到的损坏、缺失或恢复提示，不含文件路径。
    pub protection_warnings: Vec<String>,
    pub created_at: DateTime<Utc>,
}

impl ImageDoc {
    pub fn new(id: Uuid, source_path: PathBuf, format: ImageFormat, width: u32, height: u32) -> Self {
        Self {
            id,
            source_path,
            format,
            width,
            height,
            layers: Vec::new(),
            operations: Vec::new(),
            protection_tags: Vec::new(),
            protection_source: "none".into(),
            protection_warnings: Vec::new(),
            created_at: Utc::now(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Detection {
    pub kind: String,
    pub text: String,
    pub rect: NormalizedRect,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationResult {
    pub doc_id: Uuid,
    pub output_path: Option<PathBuf>,
    pub message: String,
    /// 操作完成后的工作图像宽度，供前端同步画布状态。
    pub width: u32,
    /// 操作完成后的工作图像高度，供前端同步画布状态。
    pub height: u32,
    /// 当前图层快照，供删除、裁剪和马赛克烘焙后同步前端。
    pub layers: Vec<Layer>,
    /// 最新保护区域，避免操作后前端状态落后于后端。
    pub protection_tags: Vec<ProtectionTag>,
    pub protection_source: String,
    pub protection_warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionField {
    Width,
    Height,
    Format,
    SizeBytes,
    FileName,
    Exif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConditionOperator {
    Eq,
    Ne,
    Gt,
    Lt,
    Contains,
    Regex,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub field: ConditionField,
    pub operator: ConditionOperator,
    pub value: JsonValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Logic {
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConditionGroup {
    pub logic: Logic,
    pub conditions: Vec<Condition>,
    /// SDD 4.3：仅支持嵌套一层。
    pub groups: Vec<ConditionGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recipe {
    pub id: Uuid,
    pub name: String,
    pub tags: Vec<String>,
    pub version: u32,
    pub conditions: ConditionGroup,
    pub operations: Vec<Operation>,
    pub variables: BTreeMap<String, String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Waiting,
    Running,
    Succeeded,
    Failed,
    Skipped,
}

impl JobStatus {
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Succeeded | Self::Skipped)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobInfo {
    pub id: Uuid,
    pub kind: String,
    pub status: JobStatus,
    pub progress: u8,
    pub stage: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobItem {
    pub id: Uuid,
    pub job_id: Uuid,
    pub input_path: PathBuf,
    pub output_path: Option<PathBuf>,
    pub status: JobStatus,
    pub error: Option<String>,
    pub retries: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalMetrics {
    pub date: String,
    pub counters: BTreeMap<String, u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_types_cover_prd_list() {
        assert_eq!(OperationType::ALL.len(), 12);
        assert_eq!(OperationType::ALL[0], OperationType::Mask);
        assert!(OperationType::SuperResolve.is_async());
        assert!(!OperationType::Mask.is_async());
    }

    #[test]
    fn protection_pixel_bounds_roundtrip_without_changing_rect() {
        let json = serde_json::json!({
            "rect": { "x": 0.1, "y": 0.1, "width": 0.2, "height": 0.2 },
            "format_version": 1,
            "app_version": "test",
            "pixel_bounds": {
                "canvas_width": 100, "canvas_height": 100,
                "x": 10, "y": 10, "width": 20, "height": 20
            }
        });
        let tag: ProtectionTag = serde_json::from_value(json.clone()).unwrap();
        assert!(tag.pixel_bounds.is_some());
        let serialized = serde_json::to_value(&tag).unwrap();
        assert!(serialized.get("pixel_bounds").is_some());
        let rect: NormalizedRect = serde_json::from_value(serialized["rect"].clone()).unwrap();
        assert_eq!(rect, tag.rect);

        let legacy: ProtectionTag = serde_json::from_value(serde_json::json!({
            "rect": { "x": 0.1, "y": 0.1, "width": 0.2, "height": 0.2 },
            "format_version": 1,
            "app_version": "test"
        })).unwrap();
        assert_eq!(legacy.pixel_bounds, None);
    }

    #[test]
    fn normalized_rect_validation() {
        let ok = NormalizedRect { x: 0.1, y: 0.2, width: 0.3, height: 0.4 };
        assert!(ok.is_valid());
        let bad = NormalizedRect { x: 0.9, y: 0.0, width: 0.2, height: 0.4 };
        assert!(!bad.is_valid());
    }
}
