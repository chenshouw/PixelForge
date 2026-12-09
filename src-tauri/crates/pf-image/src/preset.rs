//! 四种固定场景预设的参数、布局与像素合成。
//!
//! 预设通过扩展画布实现，不拉伸原图。所有长度以原图短边的千分比
//! 存储，渲染时换算为像素，使同一参数在不同分辨率下保持比例。

use pf_core::{PfError, PfResult, PixelImage};

const MAX_EDGE: u32 = 16_384;
const MAX_PIXELS: u64 = 100_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenePreset {
    Blog,
    Readme,
    Ppt,
    Chat,
}

impl ScenePreset {
    /// 从 IPC 模板 ID 解析；未知或空白 ID 返回明确错误。
    pub fn parse(value: &str) -> PfResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "blog" => Ok(Self::Blog),
            "readme" => Ok(Self::Readme),
            "ppt" => Ok(Self::Ppt),
            "chat" => Ok(Self::Chat),
            other => Err(PfError::InvalidInput(format!(
                "未知场景预设 {other}；仅支持 blog/readme/ppt/chat"
            ))),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Blog => "blog",
            Self::Readme => "readme",
            Self::Ppt => "ppt",
            Self::Chat => "chat",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PresetStyle {
    pub background: [u8; 4],
    pub border_color: [u8; 4],
    /// 外留白，原图短边的千分比。
    pub padding: f32,
    /// 原图圆角半径，原图短边的千分比。
    pub radius: f32,
    /// 阴影模糊/扩散强度，原图短边的千分比。
    pub shadow: f32,
    /// 边框宽度，原图短边的千分比。
    pub border_width: f32,
    pub watermark: bool,
    pub watermark_text: String,
    pub watermark_position: String,
    pub watermark_opacity: f32,
}

impl PresetStyle {
    /// 返回四种模板的默认参数；`strength` 会线性缩放留白、圆角、
    /// 阴影和边框，范围 0.5..=1.5。
    pub fn defaults(preset: ScenePreset) -> Self {
        let (background, border_color, padding, radius, shadow, border_width) = match preset {
            ScenePreset::Blog => ([24, 32, 48, 255], [55, 65, 81, 255], 90.0, 22.0, 28.0, 2.0),
            ScenePreset::Readme => ([246, 248, 251, 255], [209, 213, 219, 255], 36.0, 8.0, 0.0, 1.0),
            ScenePreset::Ppt => ([15, 23, 42, 255], [37, 99, 235, 255], 110.0, 14.0, 36.0, 8.0),
            ScenePreset::Chat => ([238, 242, 247, 255], [203, 213, 225, 255], 54.0, 16.0, 8.0, 1.0),
        };
        Self {
            background,
            border_color,
            padding,
            radius,
            shadow,
            border_width,
            watermark: false,
            watermark_text: String::new(),
            watermark_position: "bottom_right".into(),
            watermark_opacity: 0.55,
        }
    }

    /// 将 UI 的 0.5..=1.5 强度应用到几何参数；水印单独控制。
    pub fn with_strength(mut self, strength: f32) -> PfResult<Self> {
        if !strength.is_finite() || !(0.5..=1.5).contains(&strength) {
            return Err(PfError::InvalidInput("预设强度必须在 0.5 至 1.5 之间".into()));
        }
        self.padding *= strength;
        self.radius *= strength;
        self.shadow *= strength;
        self.border_width *= strength;
        self.validate()?;
        Ok(self)
    }

    pub fn validate(&self) -> PfResult<()> {
        for (name, value, max) in [
            ("padding", self.padding, 300.0),
            ("radius", self.radius, 200.0),
            ("shadow", self.shadow, 200.0),
            ("border_width", self.border_width, 80.0),
            ("watermark_opacity", self.watermark_opacity, 1.0),
        ] {
            let minimum = if name == "watermark_opacity" { 0.0 } else { 0.0 };
            if !value.is_finite() || value < minimum || value > max {
                return Err(PfError::InvalidInput(format!("预设参数 {name} 超出合法范围")));
            }
        }
        if !matches!(
            self.watermark_position.as_str(),
            "bottom_right" | "bottom_left" | "top_right" | "top_left"
        ) {
            return Err(PfError::InvalidInput("水印位置无效".into()));
        }
        if self.watermark {
            let chars = self.watermark_text.chars().count();
            if self.watermark_text.trim().is_empty() || chars > 120 || self.watermark_text.len() > 4096 {
                return Err(PfError::InvalidInput("水印文本必须为 1 至 120 个非空字符".into()));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresetLayout {
    pub output_width: u32,
    pub output_height: u32,
    /// 原图在新画布中的左上角与尺寸（整数像素）。
    pub content_x: u32,
    pub content_y: u32,
    pub content_width: u32,
    pub content_height: u32,
    pub padding_pixels: u32,
    pub radius_pixels: u32,
    pub shadow_pixels: u32,
    pub border_pixels: u32,
}

/// 计算预设输出尺寸与原图内容区域。
///
/// # 参数
/// - `width` / `height`：原图尺寸，必须大于零。
/// - `style`：已校验的模板参数。
///
/// # 异常
/// 尺寸溢出、超过单边/总像素预算或留白映射后无法容纳原图时返回错误。
pub fn layout(width: u32, height: u32, style: &PresetStyle) -> PfResult<PresetLayout> {
    if width == 0 || height == 0 {
        return Err(PfError::InvalidInput("原图尺寸无效".into()));
    }
    style.validate()?;
    let short = width.min(height) as f32;
    let scale = |value: f32| ((value / 1000.0) * short).round().max(0.0) as u32;
    let padding_pixels = scale(style.padding);
    let radius_pixels = scale(style.radius);
    let shadow_pixels = scale(style.shadow);
    let border_pixels = scale(style.border_width);
    // 阴影需要额外空间，但不能挤占原图；将其计入总外边界。
    let shadow_margin = shadow_pixels.saturating_mul(2);
    let horizontal = padding_pixels
        .saturating_mul(2)
        .saturating_add(border_pixels.saturating_mul(2))
        .saturating_add(shadow_margin);
    let vertical = horizontal;
    let output_width = width
        .checked_add(horizontal)
        .ok_or_else(|| PfError::InvalidInput("预设输出宽度溢出".into()))?;
    let output_height = height
        .checked_add(vertical)
        .ok_or_else(|| PfError::InvalidInput("预设输出高度溢出".into()))?;
    if output_width > MAX_EDGE || output_height > MAX_EDGE {
        return Err(PfError::InvalidInput(format!(
            "预设输出边长不能超过 {MAX_EDGE}px"
        )));
    }
    if output_width as u64 * output_height as u64 > MAX_PIXELS {
        return Err(PfError::InvalidInput("预设输出总像素超过 1 亿".into()));
    }
    let content_x = padding_pixels
        .saturating_add(border_pixels)
        .saturating_add(shadow_pixels);
    let content_y = content_x;
    if content_x >= output_width || content_y >= output_height {
        return Err(PfError::InvalidInput("预设留白超出输出画布".into()));
    }
    Ok(PresetLayout {
        output_width,
        output_height,
        content_x,
        content_y,
        content_width: width,
        content_height: height,
        padding_pixels,
        radius_pixels,
        shadow_pixels,
        border_pixels,
    })
}

fn blend(destination: [u8; 4], source: [u8; 4]) -> [u8; 4] {
    blend_with_coverage(destination, source, 1.0)
}

/// 按额外覆盖率执行 standard source-over 混合。
///
/// `coverage` 来自圆角 SDF，范围会被钳制到 0..=1；源像素自身 alpha 与
/// 目标 alpha 都参与计算。背景可以是透明或半透明，因此输出 alpha 由
/// 合成结果决定，而不是强制写为 255。
fn blend_with_coverage(destination: [u8; 4], source: [u8; 4], coverage: f32) -> [u8; 4] {
    let coverage = coverage.clamp(0.0, 1.0) as f64;
    let source_alpha = source[3] as f64 / 255.0 * coverage;
    let destination_alpha = destination[3] as f64 / 255.0;
    let output_alpha = source_alpha + destination_alpha * (1.0 - source_alpha);
    if output_alpha <= f64::EPSILON {
        return [0, 0, 0, 0];
    }
    let mut result = [0u8; 4];
    for channel in 0..3 {
        let weighted = source[channel] as f64 * source_alpha
            + destination[channel] as f64 * destination_alpha * (1.0 - source_alpha);
        result[channel] = (weighted / output_alpha).round().clamp(0.0, 255.0) as u8;
    }
    result[3] = (output_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    result
}

/// 圆角矩形的有向距离场（SDF）。
///
/// 坐标系使用像素中心，矩形右/下边界为排他的连续坐标。返回值为负表示
/// 在形状内部，正值表示到形状边缘的欧氏距离。圆角半径会被钳制到宽高
/// 的一半，避免极小图出现负尺寸。
fn rounded_rect_distance(
    x: f32,
    y: f32,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    radius: f32,
) -> f32 {
    let half_width = (right - left) * 0.5;
    let half_height = (bottom - top) * 0.5;
    let radius = radius.max(0.0).min(half_width).min(half_height);
    let center_x = (left + right) * 0.5;
    let center_y = (top + bottom) * 0.5;
    let qx = (x - center_x).abs() - (half_width - radius);
    let qy = (y - center_y).abs() - (half_height - radius);
    let outside_x = qx.max(0.0);
    let outside_y = qy.max(0.0);
    outside_x.hypot(outside_y) + qx.max(qy).min(0.0) - radius
}

/// 把 SDF 距离转换为约一像素宽的平滑边缘覆盖率。
fn edge_coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

/// 计算内容区像素中心的源图覆盖率；远离圆角的区域直接完整复制。
fn source_coverage(x: f32, y: f32, layout: &PresetLayout, radius: f32) -> f32 {
    let left = layout.content_x as f32;
    let top = layout.content_y as f32;
    let right = left + layout.content_width as f32;
    let bottom = top + layout.content_height as f32;
    let r = radius
        .min(layout.content_width as f32 * 0.5)
        .min(layout.content_height as f32 * 0.5);
    if x >= left + r && x < right - r || y >= top + r && y < bottom - r {
        if x >= left && x < right && y >= top && y < bottom {
            return 1.0;
        }
    }
    edge_coverage(rounded_rect_distance(x, y, left, top, right, bottom, r))
}

/// 将原图合成到预设背景上。
///
/// # 返回
/// 新的 RGBA 图像；输入 `source` 保持不变。原图像素按 1:1 复制到内容区，
/// 仅圆角外的像素由背景/阴影替代，边框绘制在内容区外缘。
pub fn compose(source: &PixelImage, style: &PresetStyle, layout: PresetLayout) -> PfResult<PixelImage> {
    let expected = self::layout(source.width(), source.height(), style)?;
    if expected != layout {
        return Err(PfError::InvalidInput("预设布局与模板尺寸计算不一致".into()));
    }
    if layout.content_width != source.width() || layout.content_height != source.height() {
        return Err(PfError::InvalidInput("预设布局与原图尺寸不一致".into()));
    }
    let mut output = PixelImage::from_rgba(
        layout.output_width,
        layout.output_height,
        vec![0; layout.output_width as usize * layout.output_height as usize * 4],
    )?;
    for y in 0..layout.output_height {
        for x in 0..layout.output_width {
            output.set_pixel_unchecked(x, y, style.background);
        }
    }

    // 阴影按 SDF 距离连续衰减。每个像素只混合一次，避免多层矩形叠加
    // 产生同心色带；向下偏移少量像素，形成自然的投影方向。
    if layout.shadow_pixels > 0 {
        let spread = layout.shadow_pixels as f32;
        let radius = layout.radius_pixels as f32;
        let left = layout.content_x as f32;
        let top = layout.content_y as f32;
        let right = left + layout.content_width as f32;
        let bottom = top + layout.content_height as f32;
        let margin = spread.ceil() as i32 + 4;
        let min_x = (left as i32 - margin).max(0);
        let max_x = (right as i32 + margin).min(layout.output_width as i32);
        let min_y = (top as i32 - margin + 2).max(0);
        let max_y = (bottom as i32 + margin + 4).min(layout.output_height as i32);
        for y in min_y..max_y {
            for x in min_x..max_x {
                let distance = rounded_rect_distance(
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    left,
                    top + 2.0,
                    right,
                    bottom + 2.0,
                    radius,
                );
                if distance <= 0.0 {
                    continue;
                }
                // 近端较深、远端平滑归零；1.65 次幂让阴影中心更聚拢。
                let t = (1.0 - distance / spread).clamp(0.0, 1.0);
                let alpha = 72.0 * t.powf(1.65);
                if alpha < 0.05 {
                    continue;
                }
                let global_x = x as u32;
                let global_y = y as u32;
                let current = output.pixel(global_x, global_y).expect("范围已裁剪");
                let shadow = [0, 0, 0, alpha.round().clamp(0.0, 255.0) as u8];
                output.set_pixel_unchecked(global_x, global_y, blend(current, shadow));
            }
        }
    }

    let left = layout.content_x as f32;
    let top = layout.content_y as f32;
    let right = left + layout.content_width as f32;
    let bottom = top + layout.content_height as f32;
    let radius = layout.radius_pixels as f32;
    for y in 0..layout.content_height {
        for x in 0..layout.content_width {
            let global_x = layout.content_x + x;
            let global_y = layout.content_y + y;
            let coverage = source_coverage(
                global_x as f32 + 0.5,
                global_y as f32 + 0.5,
                &layout,
                radius,
            );
            if coverage <= 0.0 {
                continue;
            }
            let pixel = source.pixel(x, y).expect("源坐标已遍历");
            let background = output.pixel(global_x, global_y).expect("目标在画布内");
            output.set_pixel_unchecked(
                global_x,
                global_y,
                blend_with_coverage(background, pixel, coverage),
            );
        }
    }

    if layout.border_pixels > 0 {
        let thickness = layout.border_pixels as f32;
        // 边框位于原图边缘内侧，与内容共用同一圆角 SDF。对每个像素计算
        // 到外边缘和内边缘的距离，取两条平滑覆盖率的较小值形成环带。
        let inner_left = left + thickness;
        let inner_top = top + thickness;
        let inner_right = right - thickness;
        let inner_bottom = bottom - thickness;
        let inner_radius = (radius - thickness).max(0.0);
        for y in layout.content_y..(layout.content_y + layout.content_height) {
            for x in layout.content_x..(layout.content_x + layout.content_width) {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let outer_distance = rounded_rect_distance(
                    px, py, left, top, right, bottom, radius,
                );
                let outer = edge_coverage(outer_distance);
                if outer <= 0.0 {
                    continue;
                }
                let inner_distance = if inner_right > inner_left && inner_bottom > inner_top {
                    rounded_rect_distance(
                        px,
                        py,
                        inner_left,
                        inner_top,
                        inner_right,
                        inner_bottom,
                        inner_radius,
                    )
                } else {
                    1.0
                };
                let ring = (1.0 - edge_coverage(inner_distance)).clamp(0.0, 1.0);
                let coverage = outer * ring;
                if coverage <= 0.0 {
                    continue;
                }
                let current = output.pixel(x, y).expect("边框坐标在内容区");
                output.set_pixel_unchecked(
                    x,
                    y,
                    blend_with_coverage(current, style.border_color, coverage),
                );
            }
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textured(width: u32, height: u32) -> PixelImage {
        let mut image = PixelImage::from_rgba(width, height, vec![0; width as usize * height as usize * 4]).unwrap();
        for y in 0..height {
            for x in 0..width {
                image.set_pixel_unchecked(x, y, [(x * 13) as u8, (y * 17) as u8, 90, 255]);
            }
        }
        image
    }

    #[test]
    fn four_presets_have_distinct_layouts_and_backgrounds() {
        let source = textured(80, 60);
        let mut signatures = Vec::new();
        for preset in [ScenePreset::Blog, ScenePreset::Readme, ScenePreset::Ppt, ScenePreset::Chat] {
            let style = PresetStyle::defaults(preset);
            let layout = layout(80, 60, &style).unwrap();
            let output = compose(&source, &style, layout).unwrap();
            assert!(output.width() > 80 && output.height() > 60);
            let right_margin = layout.output_width as i64 - layout.content_x as i64 - layout.content_width as i64;
            assert_eq!(layout.content_x as i64, right_margin, "内容应水平居中");
            assert_eq!(layout.content_y as i64, right_margin, "本模板四边使用同一外边界");
            assert_eq!(output.pixel(0, 0).unwrap(), style.background);
            signatures.push((output.width(), output.height(), style.background));
        }
        assert_eq!(signatures.iter().collect::<std::collections::HashSet<_>>().len(), 4);
    }

    #[test]
    fn source_pixels_are_copied_one_to_one_in_content_area() {
        let source = textured(40, 30);
        let mut style = PresetStyle::defaults(ScenePreset::Readme);
        style.radius = 0.0;
        style.border_width = 0.0;
        let layout = layout(40, 30, &style).unwrap();
        let output = compose(&source, &style, layout).unwrap();
        for y in 0..30 {
            for x in 0..40 {
                assert_eq!(
                    output.pixel(layout.content_x + x, layout.content_y + y),
                    source.pixel(x, y)
                );
            }
        }
    }

    #[test]
    fn transparent_and_semitransparent_background_keep_alpha_consistent() {
        let source = textured(40, 30);
        for (background, expected_alpha) in [([0, 0, 0, 0], 0), ([10, 20, 30, 128], 128)] {
            let mut style = PresetStyle::defaults(ScenePreset::Chat);
            style.background = background;
            style.shadow = 0.0;
            style.border_width = 0.0;
            style.radius = 0.0;
            let layout = layout(40, 30, &style).unwrap();
            let output = compose(&source, &style, layout).unwrap();
            assert_eq!(output.pixel(0, 0).unwrap()[3], expected_alpha);
            assert_eq!(output.pixel(0, 0).unwrap(), background);
        }
    }

    #[test]
    fn rounded_corners_have_partial_coverage_without_square_residue() {
        let source = textured(80, 60);
        let mut style = PresetStyle::defaults(ScenePreset::Blog);
        style.shadow = 0.0;
        style.border_width = 0.0;
        style.radius = 20.0;
        let layout = layout(80, 60, &style).unwrap();
        let output = compose(&source, &style, layout).unwrap();
        let mut partial = 0;
        for y in layout.content_y..layout.content_y + 22 {
            for x in layout.content_x..layout.content_x + 22 {
                let pixel = output.pixel(x, y).unwrap();
                let original = source.pixel(x - layout.content_x, y - layout.content_y).unwrap();
                if pixel != style.background && pixel != original {
                    partial += 1;
                }
            }
        }
        assert!(partial > 0, "圆角边缘应存在与背景混合的过渡像素");
        assert_eq!(output.pixel(0, 0).unwrap(), style.background);
        assert!(edge_coverage(-0.25) > 0.7 && edge_coverage(0.25) < 0.3);
    }

    #[test]
    fn tiny_and_extreme_sizes_are_checked_without_overflow() {
        for (width, height) in [(1, 1), (1, 100), (100, 1)] {
            let style = PresetStyle::defaults(ScenePreset::Chat);
            let layout = layout(width, height, &style).unwrap();
            assert!(layout.output_width >= width && layout.output_height >= height);
        }
        let mut huge = PresetStyle::defaults(ScenePreset::Blog);
        huge.padding = 300.0;
        assert!(layout(16_000, 16_000, &huge).is_err());
        huge.padding = 90.0;
        assert!(layout(u32::MAX, 1, &huge).is_err());
        let mut invalid = PresetStyle::defaults(ScenePreset::Chat);
        invalid.watermark = true;
        invalid.watermark_text = "   ".into();
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn strength_and_unknown_ids_are_validated() {
        assert!(ScenePreset::parse("blog").is_ok());
        assert!(ScenePreset::parse(" unknown ").is_err());
        assert!(PresetStyle::defaults(ScenePreset::Ppt).with_strength(1.2).is_ok());
        assert!(PresetStyle::defaults(ScenePreset::Ppt).with_strength(0.0).is_err());
    }
}
