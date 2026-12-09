//! 跨 IPC 边界的数据传输对象。前端 types/ipc.ts 与此一一对应。

use pf_core::{
    Detection, ImageDoc, JobInfo, Layer, LayerKind, LocalMetrics, NormalizedPoint, NormalizedRect,
    PfError, PfResult, Recipe,
};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::collections::BTreeMap;

pub type CommandResult<T> = Result<T, pf_core::ErrorPayload>;

pub trait IntoCommandResult<T> {
    fn cmd(self) -> CommandResult<T>;
}

impl<T> IntoCommandResult<T> for PfResult<T> {
    fn cmd(self) -> CommandResult<T> {
        self.map_err(|error| error.payload())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RectDto {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl From<NormalizedRect> for RectDto {
    fn from(value: NormalizedRect) -> Self {
        Self { x: value.x, y: value.y, width: value.width, height: value.height }
    }
}

impl TryFrom<RectDto> for NormalizedRect {
    type Error = PfError;

    fn try_from(value: RectDto) -> PfResult<Self> {
        let rect = Self { x: value.x, y: value.y, width: value.width, height: value.height };
        if !rect.is_valid() {
            return Err(PfError::InvalidInput("归一化区域无效".into()));
        }
        Ok(rect)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PointDto {
    pub x: f32,
    pub y: f32,
}

impl From<NormalizedPoint> for PointDto {
    fn from(value: NormalizedPoint) -> Self {
        Self { x: value.x, y: value.y }
    }
}

impl TryFrom<PointDto> for NormalizedPoint {
    type Error = PfError;

    fn try_from(value: PointDto) -> PfResult<Self> {
        let point = Self { x: value.x, y: value.y };
        if !point.is_valid() {
            return Err(PfError::InvalidInput("归一化顶点必须是 0..=1 的有限数值".into()));
        }
        Ok(point)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerDto {
    pub id: String,
    pub kind: String,
    pub rect: RectDto,
    #[serde(default)]
    pub points: Vec<PointDto>,
    pub style: JsonValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_reference_height: Option<u32>,
    pub z_order: u32,
    pub visible: bool,
}

impl TryFrom<&Layer> for LayerDto {
    type Error = PfError;

    fn try_from(value: &Layer) -> PfResult<Self> {
        let kind = match value.kind {
            LayerKind::Rectangle => "rectangle",
            LayerKind::Arrow => "arrow",
            LayerKind::Number => "number",
            LayerKind::Brush => "brush",
            LayerKind::Text => "text",
            LayerKind::Mosaic => "mosaic",
        };
        Ok(Self {
            id: value.id.to_string(),
            kind: kind.to_string(),
            rect: value.rect.into(),
            points: value.points.iter().copied().map(Into::into).collect(),
            style: value.style.clone(),
            style_reference_height: value.style_reference_height,
            z_order: value.z_order,
            visible: value.visible,
        })
    }
}

impl TryFrom<&LayerDto> for Layer {
    type Error = PfError;

    fn try_from(value: &LayerDto) -> PfResult<Self> {
        let kind = match value.kind.as_str() {
            "rectangle" => LayerKind::Rectangle,
            "arrow" => LayerKind::Arrow,
            "number" => LayerKind::Number,
            "brush" => LayerKind::Brush,
            "text" => LayerKind::Text,
            "mosaic" => LayerKind::Mosaic,
            other => return Err(PfError::InvalidInput(format!("未知图层类型：{other}"))),
        };
        let points = value
            .points
            .iter()
            .copied()
            .map(NormalizedPoint::try_from)
            .collect::<PfResult<Vec<_>>>()?;
        Ok(Self {
            id: uuid::Uuid::parse_str(&value.id).map_err(|e| PfError::InvalidInput(e.to_string()))?,
            kind,
            rect: value.rect.try_into()?,
            points,
            style: value.style.clone(),
            style_reference_height: value.style_reference_height,
            z_order: value.z_order,
            visible: value.visible,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageDocDto {
    pub id: String,
    pub source_path: String,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub layers: Vec<LayerDto>,
    pub operations: Vec<JsonValue>,
    pub protection_tags: Vec<JsonValue>,
    pub protection_source: String,
    pub protection_warnings: Vec<String>,
    pub created_at: String,
}

impl TryFrom<&ImageDoc> for ImageDocDto {
    type Error = PfError;

    fn try_from(value: &ImageDoc) -> PfResult<Self> {
        let layers = value.layers.iter().map(LayerDto::try_from).collect::<PfResult<Vec<_>>>()?;
        let format = serde_json::to_value(value.format)?
            .as_str()
            .unwrap_or("unknown")
            .to_string();
        Ok(Self {
            id: value.id.to_string(),
            source_path: value.source_path.to_string_lossy().to_string(),
            format,
            width: value.width,
            height: value.height,
            layers,
            operations: value
                .operations
                .iter()
                .map(serde_json::to_value)
                .collect::<Result<Vec<_>, _>>()?,
            protection_tags: value
                .protection_tags
                .iter()
                .map(serde_json::to_value)
                .collect::<Result<Vec<_>, _>>()?,
            protection_source: value.protection_source.clone(),
            protection_warnings: value.protection_warnings.clone(),
            created_at: value.created_at.to_rfc3339(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectionDto {
    pub kind: String,
    pub text: String,
    pub rect: RectDto,
    pub confidence: f32,
}

impl From<&Detection> for DetectionDto {
    fn from(value: &Detection) -> Self {
        Self {
            kind: value.kind.clone(),
            text: value.text.clone(),
            rect: value.rect.into(),
            confidence: value.confidence,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationResultDto {
    pub doc_id: String,
    pub output_path: Option<String>,
    pub message: String,
    pub width: u32,
    pub height: u32,
    pub layers: Vec<LayerDto>,
    pub protection_tags: Vec<JsonValue>,
    pub protection_source: String,
    pub protection_warnings: Vec<String>,
}

impl TryFrom<&pf_core::OperationResult> for OperationResultDto {
    type Error = PfError;

    fn try_from(value: &pf_core::OperationResult) -> PfResult<Self> {
        let layers = value.layers.iter().map(LayerDto::try_from).collect::<PfResult<Vec<_>>>()?;
        Ok(Self {
            doc_id: value.doc_id.to_string(),
            output_path: value.output_path.as_ref().map(|p| p.to_string_lossy().to_string()),
            message: value.message.clone(),
            width: value.width,
            height: value.height,
            layers,
            protection_tags: value
                .protection_tags
                .iter()
                .map(serde_json::to_value)
                .collect::<Result<Vec<_>, _>>()?,
            protection_source: value.protection_source.clone(),
            protection_warnings: value.protection_warnings.clone(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputDto {
    pub format: String,
    pub output_path: Option<String>,
    pub message: String,
    /// 成功导出并完成马赛克烘焙后的最新图层；普通导出也返回当前快照。
    pub layers: Vec<LayerDto>,
    pub protection_tags: Vec<JsonValue>,
    pub protection_source: String,
    pub protection_warnings: Vec<String>,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobDto {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub progress: u8,
    pub stage: String,
    pub created_at: String,
}

impl TryFrom<&JobInfo> for JobDto {
    type Error = PfError;

    fn try_from(value: &JobInfo) -> PfResult<Self> {
        let status = serde_json::to_value(value.status)?
            .as_str()
            .unwrap_or("waiting")
            .to_string();
        Ok(Self {
            id: value.id.to_string(),
            kind: value.kind.clone(),
            status,
            progress: value.progress,
            stage: value.stage.clone(),
            created_at: value.created_at.to_rfc3339(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeDto {
    pub id: String,
    pub name: String,
    pub tags: Vec<String>,
    pub version: u32,
    pub conditions: JsonValue,
    pub operations: Vec<JsonValue>,
    pub variables: BTreeMap<String, String>,
    pub created_at: String,
}

impl TryFrom<&Recipe> for RecipeDto {
    type Error = PfError;

    fn try_from(value: &Recipe) -> PfResult<Self> {
        Ok(Self {
            id: value.id.to_string(),
            name: value.name.clone(),
            tags: value.tags.clone(),
            version: value.version,
            conditions: serde_json::to_value(&value.conditions)?,
            operations: value
                .operations
                .iter()
                .map(serde_json::to_value)
                .collect::<Result<Vec<_>, _>>()?,
            variables: value.variables.clone(),
            created_at: value.created_at.to_rfc3339(),
        })
    }
}

impl TryFrom<&RecipeDto> for Recipe {
    type Error = PfError;

    fn try_from(value: &RecipeDto) -> PfResult<Self> {
        let payload = serde_json::to_value(value)?;
        serde_json::from_value(payload).map_err(Into::into)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalMetricsDto {
    pub date: String,
    pub counters: BTreeMap<String, u64>,
}

impl From<&LocalMetrics> for LocalMetricsDto {
    fn from(value: &LocalMetrics) -> Self {
        Self { date: value.date.clone(), counters: value.counters.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_dto_roundtrip() {
        let layer = Layer {
            id: uuid::Uuid::nil(),
            kind: LayerKind::Mosaic,
            rect: NormalizedRect { x: 0.1, y: 0.1, width: 0.2, height: 0.2 },
            points: Vec::new(),
            style_reference_height: None,
            style: serde_json::json!({"style": "pixel"}),
            z_order: 1,
            visible: true,
        };
        let dto = LayerDto::try_from(&layer).unwrap();
        let restored = Layer::try_from(&dto).unwrap();
        assert_eq!(restored, layer);
    }
}
