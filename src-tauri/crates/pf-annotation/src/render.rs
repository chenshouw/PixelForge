//! 将矢量标注栅格化到 RGBA 图像。
//!
//! 本模块不读取图片文件、不访问 GPU，也不依赖浏览器 Canvas。调用方可以
//! 在工作图像副本上反复渲染预览或导出图；普通标注不会修改原图。

use crate::style::{parse_style, prepare_layer, LayerStyle, MAX_LAYERS};
use ab_glyph::{Font, FontVec, Glyph, PxScale, ScaleFont};
use pf_core::{Layer, LayerKind, PfError, PfResult, PixelImage, PixelRect};
use std::path::PathBuf;

const REFERENCE_HEIGHT: f32 = 1000.0;

#[derive(Debug, Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
}

impl Point {
    fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

struct Painter<'a> {
    image: &'a mut PixelImage,
    scale: f32,
}

impl Painter<'_> {
    fn width(&self) -> u32 {
        self.image.width()
    }

    fn height(&self) -> u32 {
        self.image.height()
    }

    fn blend_pixel(&mut self, x: i32, y: i32, color: [u8; 4]) {
        if x < 0 || y < 0 || x as u32 >= self.width() || y as u32 >= self.height() {
            return;
        }
        if color[3] == 0 {
            return;
        }
        let x = x as u32;
        let y = y as u32;
        let Some(destination) = self.image.pixel(x, y) else { return };
        let alpha = color[3] as u32;
        let inverse = 255 - alpha;
        let mut blended = [0u8; 4];
        for channel in 0..3 {
            blended[channel] = (((color[channel] as u32 * alpha)
                + (destination[channel] as u32 * inverse)
                + 127)
                / 255) as u8;
        }
        blended[3] = 255;
        self.image.set_pixel_unchecked(x, y, blended);
    }

    fn fill_box(&mut self, x: i32, y: i32, width: i32, height: i32, color: [u8; 4]) {
        if width <= 0 || height <= 0 {
            return;
        }
        let start_x = x.max(0);
        let start_y = y.max(0);
        let end_x = (x.saturating_add(width)).min(self.width() as i32);
        let end_y = (y.saturating_add(height)).min(self.height() as i32);
        for py in start_y..end_y {
            for px in start_x..end_x {
                self.blend_pixel(px, py, color);
            }
        }
    }

    fn disc(&mut self, center: Point, radius: f32, color: [u8; 4]) {
        if radius <= 0.0 {
            return;
        }
        let min_x = (center.x - radius).floor() as i32;
        let max_x = (center.x + radius).ceil() as i32;
        let min_y = (center.y - radius).floor() as i32;
        let max_y = (center.y + radius).ceil() as i32;
        // 采样使用像素中心；外扩半个像素，避免 radius=0.5 时一个像素也不覆盖。
        let radius_squared = (radius + 0.5) * (radius + 0.5);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let dx = x as f32 + 0.5 - center.x;
                let dy = y as f32 + 0.5 - center.y;
                if dx * dx + dy * dy <= radius_squared {
                    self.blend_pixel(x, y, color);
                }
            }
        }
    }

    fn line(&mut self, start: Point, end: Point, thickness: f32, color: [u8; 4]) {
        let distance = (end.x - start.x).hypot(end.y - start.y);
        let steps = distance.ceil().max(1.0) as i32;
        let radius = (thickness.max(1.0) / 2.0).max(0.5);
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            self.disc(
                Point::new(start.x + (end.x - start.x) * t, start.y + (end.y - start.y) * t),
                radius,
                color,
            );
        }
    }

    fn rect_pixels(&self, rect: pf_core::NormalizedRect) -> PfResult<PixelRect> {
        PixelRect::from_normalized(rect, self.width(), self.height())
    }

    fn draw_rectangle(&mut self, layer: &Layer, style: &LayerStyle) -> PfResult<()> {
        let rect = self.rect_pixels(layer.rect)?;
        let color = rgba(style);
        if let Some(fill) = style.fill {
            self.fill_box(
                rect.x as i32,
                rect.y as i32,
                rect.width as i32,
                rect.height as i32,
                rgba_value(fill),
            );
        }
        let thickness = (style.stroke_width * self.scale).round().max(1.0) as i32;
        let right = rect.x + rect.width;
        let bottom = rect.y + rect.height;
        self.fill_box(rect.x as i32, rect.y as i32, rect.width as i32, thickness, color);
        self.fill_box(rect.x as i32, bottom as i32 - thickness, rect.width as i32, thickness, color);
        self.fill_box(rect.x as i32, rect.y as i32, thickness, rect.height as i32, color);
        self.fill_box(right as i32 - thickness, rect.y as i32, thickness, rect.height as i32, color);
        Ok(())
    }

    fn draw_arrow(&mut self, layer: &Layer, style: &LayerStyle) {
        let start = Point::new(
            layer.points[0].x * self.width() as f32,
            layer.points[0].y * self.height() as f32,
        );
        let end = Point::new(
            layer.points[1].x * self.width() as f32,
            layer.points[1].y * self.height() as f32,
        );
        let thickness = (style.stroke_width * self.scale).max(1.0);
        let color = rgba(style);
        self.line(start, end, thickness, color);
        let angle = (end.y - start.y).atan2(end.x - start.x);
        let length = (end.x - start.x).hypot(end.y - start.y);
        if length < f32::EPSILON {
            self.disc(end, thickness, color);
            return;
        }
        let head = (thickness * 4.0).min(length * 0.45).max(thickness * 1.5);
        for offset in [2.55, -2.55] {
            self.line(
                end,
                Point::new(
                    end.x + (angle + offset).cos() * head,
                    end.y + (angle + offset).sin() * head,
                ),
                thickness,
                color,
            );
        }
    }

    fn draw_brush(&mut self, layer: &Layer, style: &LayerStyle) {
        let thickness = (style.stroke_width * self.scale).max(1.0);
        let color = rgba(style);
        let points: Vec<Point> = layer
            .points
            .iter()
            .map(|point| Point::new(point.x * self.width() as f32, point.y * self.height() as f32))
            .collect();
        if points.len() == 1 {
            self.disc(points[0], thickness / 2.0, color);
        }
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], thickness, color);
        }
    }

    fn draw_mosaic(&mut self, layer: &Layer, style: &LayerStyle) -> PfResult<()> {
        let rect = self.rect_pixels(layer.rect)?;
        let block = ((style.block_size * self.scale).round() as u32).clamp(2, 100).min(rect.width).min(rect.height).max(1);
        let end_x = rect.x + rect.width;
        let end_y = rect.y + rect.height;
        let mut block_y = rect.y;
        while block_y < end_y {
            let bottom = (block_y + block).min(end_y);
            let mut block_x = rect.x;
            while block_x < end_x {
                let right = (block_x + block).min(end_x);
                let mut sums = [0u64; 4];
                let mut count = 0u64;
                for y in block_y..bottom {
                    for x in block_x..right {
                        let pixel = self.image.pixel(x, y).expect("马赛克块已裁剪到图像范围");
                        for channel in 0..4 {
                            sums[channel] += pixel[channel] as u64;
                        }
                        count += 1;
                    }
                }
                let average = [
                    (sums[0] / count) as u8,
                    (sums[1] / count) as u8,
                    (sums[2] / count) as u8,
                    255,
                ];
                for y in block_y..bottom {
                    for x in block_x..right {
                        self.image.set_pixel_unchecked(x, y, average);
                    }
                }
                block_x = right;
            }
            block_y = bottom;
        }
        Ok(())
    }
}

fn rgba(style: &LayerStyle) -> [u8; 4] {
    rgba_value(style.color)
}

fn rgba_value(color: crate::style::Rgba) -> [u8; 4] {
    [color.r, color.g, color.b, color.a]
}

fn font_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(path) = std::env::var_os("PIXELFORGE_FONT_PATH") {
        paths.push(PathBuf::from(path));
    }
    paths.extend([
        // Windows 优先使用单文件黑体，避免部分 ab_glyph 版本对 TTC 集合的支持差异。
        PathBuf::from(r"C:\Windows\Fonts\simhei.ttf"),
        PathBuf::from(r"C:\Windows\Fonts\msyh.ttc"),
        PathBuf::from(r"C:\Windows\Fonts\arial.ttf"),
        PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
        PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"),
        PathBuf::from("/System/Library/Fonts/Supplemental/Arial Unicode.ttf"),
        PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"),
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
    ]);
    paths
}

fn load_system_font() -> PfResult<Vec<u8>> {
    let mut errors = Vec::new();
    for path in font_candidates() {
        if !path.is_file() {
            continue;
        }
        match std::fs::read(&path) {
            Ok(bytes) if bytes.len() <= 64 * 1024 * 1024 => return Ok(bytes),
            Ok(_) => errors.push(format!("{}：字体超过 64 MiB 限制", path.display())),
            Err(error) => errors.push(format!("{}：{error}", path.display())),
        }
    }
    Err(PfError::UnsupportedFormat(format!(
        "未找到可用文字字体；可设置 PIXELFORGE_FONT_PATH 指向 TTF/TTC 字体。{}",
        errors.join("；")
    )))
}

fn ensure_glyphs(font: &FontVec, text: &str) -> PfResult<()> {
    let missing: Vec<char> = text
        .chars()
        .filter(|character| !character.is_whitespace() && font.glyph_id(*character).0 == 0)
        .take(8)
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(PfError::UnsupportedFormat(format!(
            "当前字体缺少文字字形：{}；请通过 PIXELFORGE_FONT_PATH 指定包含这些字符的中文字体",
            missing.into_iter().collect::<String>()
        )))
    }
}

fn draw_text(
    painter: &mut Painter<'_>,
    font: &FontVec,
    text: &str,
    color: [u8; 4],
    box_rect: PixelRect,
    font_size: f32,
    centered: bool,
) -> PfResult<()> {
    ensure_glyphs(font, text)?;
    let scale = PxScale::from(font_size.max(6.0));
    let scaled = font.as_scaled(scale);
    // 使用与前端 layoutTextInPixels 相同的字号倍数，而不是字体的
    // ascent/descent 度量；不同字体的 height 不应改变可见行数。
    let line_height = font_size * 1.25;
    let max_width = box_rect.width as f32;
    let mut lines: Vec<String> = Vec::new();
    for explicit_line in text.split('\n') {
        if explicit_line.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut current_width = 0.0f32;
        for character in explicit_line.chars() {
            let advance = scaled.h_advance(scaled.glyph_id(character));
            // 与前端 layoutText 相同，采用逐字符换行，保证中文长句和
            // 连续 ASCII 字符串在预览/导出中的断行位置一致。
            if !current.is_empty() && current_width + advance > max_width {
                lines.push(current);
                current = String::new();
                current_width = 0.0;
            }
            current.push(character);
            current_width += advance;
        }
        lines.push(current);
    }

    if !centered {
        // 与前端 layoutNormalizedText 完全相同：先把归一化外框映射为
        // 整数 PixelRect，再仅保留能完整放入的整行。
        let max_lines = (box_rect.height as f32 / line_height).floor().max(0.0) as usize;
        lines.truncate(max_lines);
    }
    let total_height = lines.len() as f32 * line_height;
    let mut pen_y = if centered {
        box_rect.y as f32 + (box_rect.height as f32 - total_height) / 2.0 + scaled.ascent()
    } else {
        box_rect.y as f32 + scaled.ascent()
    };
    let clip_right = box_rect.x + box_rect.width;
    let clip_bottom = box_rect.y + box_rect.height;
    for line in lines {
        if centered && pen_y - scaled.ascent() + line_height > clip_bottom as f32 {
            break;
        }
        let line_width = line.chars().map(|character| scaled.h_advance(scaled.glyph_id(character))).sum::<f32>();
        let mut pen_x = if centered {
            box_rect.x as f32 + (box_rect.width as f32 - line_width).max(0.0) / 2.0
        } else {
            box_rect.x as f32
        };
        for character in line.chars() {
            let glyph_id = scaled.glyph_id(character);
            let advance = scaled.h_advance(glyph_id);
            let glyph: Glyph = glyph_id.with_scale_and_position(
                scale,
                ab_glyph::point(pen_x, pen_y),
            );
            if let Some(outlined) = scaled.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                outlined.draw(|x, y, coverage| {
                    if coverage <= 0.01 {
                        return;
                    }
                    let px = bounds.min.x.floor() as i32 + x as i32;
                    let py = bounds.min.y.floor() as i32 + y as i32;
                    if px < box_rect.x as i32
                        || py < box_rect.y as i32
                        || px >= clip_right as i32
                        || py >= clip_bottom as i32
                    {
                        return;
                    }
                    let mut modulated = color;
                    modulated[3] = ((color[3] as f32 * coverage).round() as u8).min(255);
                    painter.blend_pixel(px, py, modulated);
                });
            }
            pen_x += advance;
        }
        pen_y += line_height;
    }
    Ok(())
}

/// 将单个图层渲染到图像上。
///
/// # 参数
/// - `image`：待修改的 RGBA 图像；越界部分自动裁剪。
/// - `layer`：合法且可见的图层；隐藏图层直接返回。
///
/// # 异常
/// 图层/样式无效、文字为空、字体缺失或字体不含所需字形时返回错误。
pub fn render_layer(image: &mut PixelImage, layer: &Layer) -> PfResult<()> {
    render_layers_with_font(image, std::slice::from_ref(layer), None)
}

/// 按 z_order 渲染全部可见图层。
///
/// # 参数
/// - `image`：目标 RGBA 图像。调用方若需保留可编辑底图，应先克隆。
/// - `layers`：任意图层顺序；内部按 `z_order` 稳定排序。
///
/// # 异常
/// 图层超过 500 个、任一图层非法或文字无法栅格化时返回错误；错误发生时
/// 图像可能已经绘制了排在前面的图层，因此导出必须在副本上调用并在成功后
/// 才提交或写盘。
pub fn render_layers(image: &mut PixelImage, layers: &[Layer]) -> PfResult<()> {
    render_layers_with_font(image, layers, None)
}

/// 使用调用方提供的字体字节渲染图层，主要用于测试和嵌入自定义字体。
///
/// `font_bytes=None` 时按平台候选路径及 `PIXELFORGE_FONT_PATH` 查找字体。
pub fn render_layers_with_font(
    image: &mut PixelImage,
    layers: &[Layer],
    font_bytes: Option<&[u8]>,
) -> PfResult<()> {
    if layers.len() > MAX_LAYERS {
        return Err(PfError::InvalidInput(format!("单个文档最多允许 {MAX_LAYERS} 个图层")));
    }
    let mut prepared = Vec::with_capacity(layers.len());
    for layer in layers {
        if layer.visible {
            prepared.push(prepare_layer(layer.clone())?);
        }
    }
    // 马赛克是底图像素操作，不是覆盖在普通矢量对象上的独立顶层图形。
    // 先处理全部马赛克，再按 z_order 绘制普通标注；IPC 导出使用同一语义。
    prepared.sort_by_key(|layer| {
        (layer.kind != LayerKind::Mosaic, layer.z_order)
    });
    let needs_font = prepared.iter().any(|layer| {
        layer.kind == LayerKind::Text || layer.kind == LayerKind::Number
    });
    let owned_font;
    let font_data = if needs_font {
        match font_bytes {
            Some(bytes) => bytes,
            None => {
                owned_font = load_system_font()?;
                &owned_font
            }
        }
    } else {
        &[]
    };
    let font = if needs_font {
        Some(FontVec::try_from_vec(font_data.to_vec()).map_err(|_| {
            PfError::UnsupportedFormat("标注字体解析失败；请通过 PIXELFORGE_FONT_PATH 指定有效 TTF/TTC 字体".into())
        })?)
    } else {
        None
    };
    let scale = image.height() as f32 / REFERENCE_HEIGHT;
    let mut painter = Painter { image, scale };
    for layer in &prepared {
        let style = parse_style(layer.kind, &layer.style)?;
        match layer.kind {
            LayerKind::Rectangle => painter.draw_rectangle(layer, &style)?,
            LayerKind::Arrow => painter.draw_arrow(layer, &style),
            LayerKind::Brush => painter.draw_brush(layer, &style),
            LayerKind::Mosaic => painter.draw_mosaic(layer, &style)?,
            LayerKind::Number => {
                let rect = painter.rect_pixels(layer.rect)?;
                let center = Point::new(
                    rect.x as f32 + rect.width as f32 / 2.0,
                    rect.y as f32 + rect.height as f32 / 2.0,
                );
                let radius = rect.width.min(rect.height) as f32 / 2.0;
                painter.disc(center, radius, rgba(&style));
                let font = font.as_ref().expect("序号需要字体");
                let diameter = rect.width.min(rect.height);
                let mut text_rect = rect;
                text_rect.x = center.x as u32 - diameter / 2;
                text_rect.y = center.y as u32 - diameter / 2;
                text_rect.width = diameter;
                text_rect.height = diameter;
                draw_text(
                    &mut painter,
                    font,
                    &style.number.to_string(),
                    [255, 255, 255, 255],
                    text_rect,
                    diameter as f32 * 0.58,
                    true,
                )?;
            }
            LayerKind::Text => {
                let rect = painter.rect_pixels(layer.rect)?;
                draw_text(
                    &mut painter,
                    font.as_ref().expect("文字需要字体"),
                    &style.text,
                    rgba(&style),
                    rect,
                    style.font_size * scale,
                    false,
                )?;
            }
        }
    }
    Ok(())
}

/// 返回平台默认字体的候选路径，供文档和诊断使用。
pub fn default_font_candidates() -> Vec<PathBuf> {
    font_candidates()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Rgba;
    use pf_core::{NormalizedPoint, NormalizedRect};
    use serde_json::json;
    use uuid::Uuid;

    fn image(width: u32, height: u32) -> PixelImage {
        PixelImage::from_rgba(width, height, vec![255; (width * height * 4) as usize]).unwrap()
    }

    fn layer(kind: LayerKind, rect: NormalizedRect, style: serde_json::Value) -> Layer {
        Layer {
            id: Uuid::new_v4(),
            kind,
            rect,
            points: Vec::new(),
            style,
            z_order: 1,
            visible: true,
        }
    }

    fn patterned_image(width: u32, height: u32) -> PixelImage {
        let mut image = image(width, height);
        for y in 0..height {
            for x in 0..width {
                image.set_pixel_unchecked(
                    x,
                    y,
                    [((x * 17 + y * 3) % 256) as u8, ((x * 5 + y * 11) % 256) as u8, ((x + y * 7) % 256) as u8, 255],
                );
            }
        }
        image
    }

    fn changed_pixels(before: &PixelImage, after: &PixelImage) -> usize {
        before
            .as_rgba()
            .chunks_exact(4)
            .zip(after.as_rgba().chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count()
    }

    #[test]
    fn each_shape_changes_target_pixels_and_hidden_layer_is_skipped() {
        let rect = NormalizedRect { x: 0.1, y: 0.1, width: 0.6, height: 0.6 };
        let cases = [
            layer(LayerKind::Rectangle, rect, json!({"color": "#ff0000", "stroke_width": 8})),
            layer(LayerKind::Mosaic, rect, json!({"block_size": 8})),
            layer(LayerKind::Brush, rect, json!({"color": "#00aa00", "stroke_width": 8})),
        ];
        for layer in cases {
            let before = patterned_image(80, 80);
            let mut after = before.clone();
            render_layer(&mut after, &layer).unwrap();
            assert!(changed_pixels(&before, &after) > 0, "{:?} 应产生像素变化", layer.kind);
        }

        let mut arrow = layer(LayerKind::Arrow, rect, json!({"color": "#0000ff"}));
        arrow.points = vec![NormalizedPoint { x: 0.1, y: 0.7 }, NormalizedPoint { x: 0.7, y: 0.1 }];
        let before = image(80, 80);
        let mut after = before.clone();
        render_layer(&mut after, &arrow).unwrap();
        assert!(changed_pixels(&before, &after) > 0);

        let mut hidden = arrow.clone();
        hidden.visible = false;
        let mut hidden_image = before.clone();
        render_layer(&mut hidden_image, &hidden).unwrap();
        assert_eq!(hidden_image, before);
    }

    #[test]
    fn text_and_number_render_with_system_font_or_report_missing_font() {
        let rect = NormalizedRect { x: 0.05, y: 0.2, width: 0.9, height: 0.6 };
        let text = layer(LayerKind::Text, rect, json!({"text": "Test 123", "font_size": 48}));
        let number = layer(LayerKind::Number, rect, json!({"number": 7}));
        for layer in [text, number] {
            let before = image(100, 100);
            let mut after = before.clone();
            match render_layer(&mut after, &layer) {
                Ok(()) => assert!(changed_pixels(&before, &after) > 0),
                Err(PfError::UnsupportedFormat(message)) => assert!(message.contains("字体")),
                Err(other) => panic!("不应出现其它错误：{other}"),
            }
        }
    }

    #[test]
    fn mosaic_is_rendered_before_ordinary_layers_regardless_of_z_order() {
        let rect = NormalizedRect { x: 0.1, y: 0.1, width: 0.8, height: 0.8 };
        let mut mosaic = layer(LayerKind::Mosaic, rect, json!({"block_size": 8}));
        let mut rectangle = layer(
            LayerKind::Rectangle,
            rect,
            json!({"color": "#ff0000", "fill": "#ff000080", "stroke_width": 2}),
        );
        mosaic.z_order = 100;
        rectangle.z_order = 1;
        let mut image = patterned_image(80, 80);
        render_layers(&mut image, &[mosaic, rectangle]).unwrap();
        // 填充中心是普通红色矢量层；若马赛克后绘制，会覆盖该红色。
        let pixel = image.pixel(40, 40).unwrap();
        assert!(pixel[0] > pixel[1] + 60 && pixel[0] > pixel[2] + 60, "中心应保留红色普通标注: {pixel:?}");
    }

    #[test]
    fn text_requires_at_least_one_complete_line_height() {
        let shallow = layer(LayerKind::Text, NormalizedRect { x: 0.0, y: 0.0, width: 1.0, height: 0.02 }, json!({"text": "A", "font_size": 32}));
        let before = image(1000, 1000);
        let mut after = before.clone();
        match render_layer(&mut after, &shallow) {
            // 首行顶部约为 ascent，行高约 40px；20px 高的框不能完整容纳一行。
            Ok(()) => assert_eq!(after, before),
            Err(PfError::UnsupportedFormat(message)) => assert!(message.contains("字体")),
            Err(other) => panic!("不应出现其它错误：{other}"),
        }
    }

    #[test]
    fn normalized_text_height_uses_integer_pixel_quantization() {
        for (height, expected_change) in [(0.0391f32, true), (0.0390f32, false)] {
            let layer = layer(
                LayerKind::Text,
                NormalizedRect { x: 0.0, y: 0.0, width: 0.5, height },
                json!({"text": "A", "font_size": 32}),
            );
            let before = image(1000, 1000);
            let mut after = before.clone();
            match render_layer(&mut after, &layer) {
                Ok(()) => assert_eq!(changed_pixels(&before, &after) > 0, expected_change, "height={height}"),
                Err(PfError::UnsupportedFormat(message)) => assert!(message.contains("字体")),
                Err(other) => panic!("不应出现其它错误：{other}"),
            }
        }
    }

    #[test]
    fn nonzero_y_f32_boundary_matches_frontend_text_visibility() {
        let rect = NormalizedRect { x: 0.0, y: 0.2, width: 0.5, height: 0.039 };
        let pixels = PixelRect::from_normalized(rect, 1000, 1000).unwrap();
        assert_eq!((pixels.y, pixels.height), (200, 39));
        let layer = layer(LayerKind::Text, rect, json!({"text": "A", "font_size": 32}));
        let before = image(1000, 1000);
        let mut after = before.clone();
        match render_layer(&mut after, &layer) {
            Ok(()) => assert_eq!(after, before, "39px 框高不足以显示 40px 行高"),
            Err(PfError::UnsupportedFormat(message)) => assert!(message.contains("字体")),
            Err(other) => panic!("不应出现其它错误：{other}"),
        }
    }

    #[test]
    fn invalid_text_and_extreme_geometry_do_not_panic() {
        let empty = layer(LayerKind::Text, NormalizedRect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 }, json!({"text": ""}));
        assert!(render_layer(&mut image(20, 20), &empty).is_err());
        let mut arrow = layer(LayerKind::Arrow, NormalizedRect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 }, json!({}));
        arrow.points = vec![NormalizedPoint { x: 0.0, y: 0.0 }, NormalizedPoint { x: 1.0, y: 1.0 }];
        for size in [1, 2, 7, 31] {
            render_layer(&mut image(size, size), &arrow).unwrap();
        }
    }

    #[test]
    fn alpha_blending_helper_matches_source_over() {
        let mut image = PixelImage::from_rgba(1, 1, vec![0, 0, 255, 255]).unwrap();
        let mut painter = Painter { image: &mut image, scale: 1.0 };
        painter.blend_pixel(0, 0, [255, 0, 0, 128]);
        let pixel = painter.image.pixel(0, 0).unwrap();
        assert!(pixel[0] > 100 && pixel[2] > 100);
        assert_eq!(pixel[3], 255);
        assert_eq!(Rgba { r: 1, g: 2, b: 3, a: 255 }.to_hex(), "#010203");
    }
}
