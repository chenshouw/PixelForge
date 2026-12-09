//! 标注样式与图层边界的统一校验。
//!
//! 样式中的线宽、字号和马赛克块大小使用“1000 像素参考高度”下的数值。
//! 渲染时按当前图像高度等比换算，使同一归一化方案跨尺寸仍保持相同比例。

use pf_core::{Layer, LayerKind, NormalizedPoint, NormalizedRect, PfError, PfResult};
use serde_json::{json, Map, Value as JsonValue};

/// 单个文档最多允许的图层数量，避免恶意文档无限增加渲染负担。
pub const MAX_LAYERS: usize = 500;
/// 单个画笔图层最多保留的顶点数。
pub const MAX_BRUSH_POINTS: usize = 20_000;
/// 文字图层最大字符数（按 Unicode 字符计）。
pub const MAX_TEXT_CHARS: usize = 2_000;
/// 归一化几何的最小跨度，仅用于零宽度/高度的点类图层包围盒。
pub const MIN_BOUNDS: f32 = 0.002;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }
}

/// 规范化后的六类图层样式。未知 JSON 字段不会进入规范化结果。
#[derive(Debug, Clone, PartialEq)]
pub struct LayerStyle {
    pub color: Rgba,
    pub fill: Option<Rgba>,
    pub stroke_width: f32,
    pub font_size: f32,
    pub number: u32,
    pub text: String,
    pub block_size: f32,
}

impl LayerStyle {
    /// 将样式转回稳定的 JSON 结构，供文档和前端复用。
    pub fn to_json(&self) -> JsonValue {
        json!({
            "color": self.color.to_hex(),
            "fill": self.fill.map(|color| color.to_hex()),
            "stroke_width": self.stroke_width,
            "font_size": self.font_size,
            "number": self.number,
            "text": self.text,
            "block_size": self.block_size,
        })
    }
}

fn parse_hex_color(value: &JsonValue, field: &str) -> PfResult<Rgba> {
    let text = value
        .as_str()
        .ok_or_else(|| PfError::InvalidInput(format!("样式字段 {field} 必须是颜色字符串")))?;
    let hex = text.trim().trim_start_matches('#');
    // 必须先验证 ASCII 十六进制，再按字节切片。直接对含多字节 UTF-8
    // 字符的输入使用 `0..2` 可能落在字符边界内并触发 panic。
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(PfError::InvalidInput(format!(
            "颜色 {text} 无效，应为 #RRGGBB 或 #RRGGBBAA"
        )));
    }
    let channels = match hex.len() {
        6 => {
            let mut values = [0u8; 4];
            for index in 0..3 {
                values[index] = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16)
                    .map_err(|_| PfError::InvalidInput(format!("颜色 {text} 无效，应为 #RRGGBB")))?;
            }
            values[3] = 255;
            values
        }
        8 => {
            let mut values = [0u8; 4];
            for index in 0..4 {
                values[index] = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16)
                    .map_err(|_| PfError::InvalidInput(format!("颜色 {text} 无效，应为 #RRGGBBAA")))?;
            }
            values
        }
        _ => {
            return Err(PfError::InvalidInput(format!(
                "颜色 {text} 无效，应为 #RRGGBB 或 #RRGGBBAA"
            )))
        }
    };
    Ok(Rgba { r: channels[0], g: channels[1], b: channels[2], a: channels[3] })
}

fn read_number(object: &Map<String, JsonValue>, field: &str, default: f32, range: std::ops::RangeInclusive<f32>) -> PfResult<f32> {
    let Some(value) = object.get(field) else { return Ok(default) };
    let number = value
        .as_f64()
        .ok_or_else(|| PfError::InvalidInput(format!("样式字段 {field} 必须是数字")))? as f32;
    if !number.is_finite() || !range.contains(&number) {
        return Err(PfError::InvalidInput(format!(
            "样式字段 {field} 必须在 {} 至 {} 之间",
            range.start(),
            range.end()
        )));
    }
    Ok(number)
}

/// 解析并校验指定图层类型的样式。
///
/// # 参数
/// - `kind`：图层类型，决定文字/序号等字段是否必填。
/// - `value`：样式 JSON；`null` 或缺少字段时使用该类型默认值。
///
/// # 返回
/// 规范化后的样式；颜色统一为小写十六进制，缺省填充按类型决定。
///
/// # 异常
/// JSON 不是对象、颜色格式错误、数值越界、文字为空或超长时返回
/// [`PfError::InvalidInput`]。
pub fn parse_style(kind: LayerKind, value: &JsonValue) -> PfResult<LayerStyle> {
    let defaults = json!({});
    let object = if value.is_null() {
        defaults.as_object().expect("空 JSON 对象")
    } else {
        value
            .as_object()
            .ok_or_else(|| PfError::InvalidInput("图层 style 必须是 JSON 对象".into()))?
    };
    let color = match object.get("color") {
        Some(value) => parse_hex_color(value, "color")?,
        None => Rgba { r: 255, g: 77, b: 79, a: 255 },
    };
    let fill = match object.get("fill") {
        None if kind == LayerKind::Number => Some(color),
        None => None,
        Some(JsonValue::Null) => None,
        Some(value) => Some(parse_hex_color(value, "fill")?),
    };
    let stroke_width = read_number(object, "stroke_width", 4.0, 0.5..=100.0)?;
    let font_size = read_number(object, "font_size", 32.0, 6.0..=240.0)?;
    let block_size = read_number(object, "block_size", 16.0, 2.0..=100.0)?;
    let number = match object.get("number") {
        None => 1,
        Some(value) => {
            let number = value
                .as_u64()
                .ok_or_else(|| PfError::InvalidInput("序号必须是正整数".into()))?;
            if !(1..=9999).contains(&number) {
                return Err(PfError::InvalidInput("序号必须在 1 至 9999 之间".into()));
            }
            number as u32
        }
    };
    let text = match object.get("text") {
        None if kind == LayerKind::Text => {
            return Err(PfError::InvalidInput("文字图层的 text 不能为空".into()))
        }
        None => String::new(),
        Some(value) => value
            .as_str()
            .ok_or_else(|| PfError::InvalidInput("文字样式 text 必须是字符串".into()))?
            .to_string(),
    };
    if kind == LayerKind::Text && text.trim().is_empty() {
        return Err(PfError::InvalidInput("文字图层的 text 不能为空白".into()));
    }
    if text.chars().count() > MAX_TEXT_CHARS || text.len() > 64 * 1024 {
        return Err(PfError::InvalidInput(format!(
            "文字最多允许 {MAX_TEXT_CHARS} 个字符且不超过 64 KiB"
        )));
    }
    if text.chars().any(|character| character.is_control() && character != '\n' && character != '\t') {
        return Err(PfError::InvalidInput("文字包含不支持的控制字符".into()));
    }
    Ok(LayerStyle { color, fill, stroke_width, font_size, number, text, block_size })
}

/// 由点集构造合法的最小包围盒。
///
/// 水平箭头、竖直箭头和单点画笔的真实跨度可能为零，但通用
/// [`NormalizedRect`] 要求宽高均大于零。这里扩展一个很小的命中框，
/// 使选择和缩放仍有可操作区域；顶点本身不会被改写。
pub fn bounds_for_points(points: &[NormalizedPoint]) -> PfResult<NormalizedRect> {
    if points.is_empty() {
        return Err(PfError::InvalidInput("点类图层至少需要一个顶点".into()));
    }
    let min_x = points.iter().map(|point| point.x).fold(1.0f32, f32::min);
    let max_x = points.iter().map(|point| point.x).fold(0.0f32, f32::max);
    let min_y = points.iter().map(|point| point.y).fold(1.0f32, f32::min);
    let max_y = points.iter().map(|point| point.y).fold(0.0f32, f32::max);
    let width = (max_x - min_x).max(MIN_BOUNDS);
    let height = (max_y - min_y).max(MIN_BOUNDS);
    let x = min_x.min(1.0 - width);
    let y = min_y.min(1.0 - height);
    let rect = NormalizedRect { x, y, width, height };
    if rect.is_valid() {
        Ok(rect)
    } else {
        Err(PfError::InvalidInput("顶点包围盒无效".into()))
    }
}

fn default_points(kind: LayerKind, rect: NormalizedRect) -> Vec<NormalizedPoint> {
    match kind {
        LayerKind::Arrow => vec![
            NormalizedPoint { x: rect.x, y: rect.y + rect.height },
            NormalizedPoint { x: rect.x + rect.width, y: rect.y },
        ],
        LayerKind::Brush => vec![
            NormalizedPoint { x: rect.x, y: rect.y + rect.height / 2.0 },
            NormalizedPoint { x: rect.x + rect.width, y: rect.y + rect.height / 2.0 },
        ],
        _ => Vec::new(),
    }
}

/// 校验并规范化一个待保存的图层。
///
/// # 参数
/// - `layer`：调用方提交的图层，`rect`、`points`、`style` 均会被检查。
///
/// # 返回
/// 可安全持久化和渲染的新图层。箭头恰好两个顶点，画笔 1..=20,000 个顶点；
/// 其它类型不允许顶点。点类图层的外框以顶点包围盒为准并保留最小命中尺寸。
///
/// # 异常
/// 矩形或顶点越界、顶点数量不符、样式非法时返回 [`PfError::InvalidInput`]。
pub fn prepare_layer(mut layer: Layer) -> PfResult<Layer> {
    if !layer.rect.is_valid() {
        return Err(PfError::InvalidInput("图层归一化矩形无效".into()));
    }
    for point in &layer.points {
        if !point.is_valid() {
            return Err(PfError::InvalidInput("图层顶点必须是 0..=1 的有限数值".into()));
        }
    }
    match layer.kind {
        LayerKind::Arrow => {
            if layer.points.is_empty() {
                layer.points = default_points(layer.kind, layer.rect);
            }
            if layer.points.len() != 2 {
                return Err(PfError::InvalidInput("箭头必须恰好包含两个端点".into()));
            }
            layer.rect = bounds_for_points(&layer.points)?;
        }
        LayerKind::Brush => {
            if layer.points.is_empty() {
                layer.points = default_points(layer.kind, layer.rect);
            }
            if layer.points.len() > MAX_BRUSH_POINTS {
                return Err(PfError::InvalidInput(format!(
                    "画笔最多允许 {MAX_BRUSH_POINTS} 个顶点"
                )));
            }
            layer.rect = bounds_for_points(&layer.points)?;
        }
        _ => {
            if !layer.points.is_empty() {
                return Err(PfError::InvalidInput("仅箭头和画笔允许顶点数据".into()));
            }
        }
    }
    let style = parse_style(layer.kind, &layer.style)?;
    layer.style = style.to_json();
    Ok(layer)
}

/// 校验整个图层集合，防止绕过单图层入口后一次保存过多对象。
pub fn prepare_layers(layers: Vec<Layer>) -> PfResult<Vec<Layer>> {
    if layers.len() > MAX_LAYERS {
        return Err(PfError::InvalidInput(format!("单个文档最多允许 {MAX_LAYERS} 个图层")));
    }
    layers.into_iter().map(prepare_layer).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn layer(kind: LayerKind, style: JsonValue) -> Layer {
        Layer {
            id: Uuid::new_v4(),
            kind,
            rect: NormalizedRect { x: 0.1, y: 0.1, width: 0.2, height: 0.2 },
            points: Vec::new(),
            style_reference_height: None,
            style,
            z_order: 1,
            visible: true,
        }
    }

    #[test]
    fn defaults_and_hex_colors_are_normalized() {
        let rect = prepare_layer(layer(LayerKind::Rectangle, json!({"color": "#FF000080"}))).unwrap();
        let style = parse_style(LayerKind::Rectangle, &rect.style).unwrap();
        assert_eq!(style.color, Rgba { r: 255, g: 0, b: 0, a: 128 });
        assert_eq!(style.stroke_width, 4.0);
        assert_eq!(style.fill, None);
        let number = prepare_layer(layer(LayerKind::Number, json!({"number": 3}))).unwrap();
        assert_eq!(parse_style(LayerKind::Number, &number.style).unwrap().fill, Some(Rgba { r: 255, g: 77, b: 79, a: 255 }));
    }

    #[test]
    fn invalid_style_and_text_are_rejected() {
        assert!(parse_style(LayerKind::Rectangle, &json!({"color": "red"})).is_err());
        assert!(parse_style(LayerKind::Rectangle, &json!({"color": "aéxxx"})).is_err());
        assert!(parse_style(LayerKind::Rectangle, &json!({"color": "#中文颜色值"})).is_err());
        assert!(parse_style(LayerKind::Rectangle, &json!({"color": "#FF000080"})).is_ok());
        assert!(parse_style(LayerKind::Rectangle, &json!({"stroke_width": 0})).is_err());
        assert!(parse_style(LayerKind::Text, &json!({"text": "  \n"})).is_err());
        assert!(parse_style(LayerKind::Number, &json!({"number": 0})).is_err());
        assert!(parse_style(LayerKind::Text, &json!({"text": "x".repeat(MAX_TEXT_CHARS + 1)})).is_err());
    }

    #[test]
    fn arrow_gets_default_points_and_zero_height_bounds() {
        let mut arrow = layer(LayerKind::Arrow, json!({}));
        arrow.rect = NormalizedRect { x: 0.2, y: 0.5, width: 0.4, height: 0.0 };
        // 直接构造时零高度矩形本身无效；先使用有效外框，再用水平顶点覆盖。
        arrow.rect.height = 0.1;
        arrow.points = vec![NormalizedPoint { x: 0.2, y: 0.5 }, NormalizedPoint { x: 0.6, y: 0.5 }];
        let prepared = prepare_layer(arrow).unwrap();
        assert!((prepared.rect.height - MIN_BOUNDS).abs() < f32::EPSILON);
        assert!(prepared.rect.is_valid());
        assert_eq!(prepared.points.len(), 2);
    }

    #[test]
    fn brush_rejects_too_many_or_invalid_points() {
        let mut brush = layer(LayerKind::Brush, json!({}));
        brush.points = vec![NormalizedPoint { x: f32::NAN, y: 0.0 }];
        assert!(prepare_layer(brush.clone()).is_err());
        brush.points = vec![NormalizedPoint { x: 0.0, y: 0.0 }; MAX_BRUSH_POINTS + 1];
        assert!(prepare_layer(brush).is_err());
    }
}
