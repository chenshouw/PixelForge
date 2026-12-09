//! 标注图层的移动、缩放与裁剪坐标变换。

use crate::style::{bounds_for_points, prepare_layer};
use crate::style::MAX_LAYERS;
use pf_core::{
    Layer, LayerKind, NormalizedPoint, NormalizedRect, PfError, PfResult, PixelBounds, PixelRect,
    ProtectionTag,
};
use uuid::Uuid;

fn shifted(value: f32, delta: f32, size: f32) -> PfResult<f32> {
    if !delta.is_finite() {
        return Err(PfError::InvalidInput("移动距离必须是有限数值".into()));
    }
    Ok((value + delta).clamp(0.0, 1.0 - size))
}

/// 在图像范围内整体移动图层及其全部顶点。
///
/// # 参数
/// - `layer`：待移动图层，函数原地修改。
/// - `dx` / `dy`：相对原图宽高的归一化位移；超出边界的部分会被钳制。
///
/// # 异常
/// 原矩形无效或位移非有限值时返回 [`PfError::InvalidInput`]。
pub fn move_layer(layer: &mut Layer, dx: f32, dy: f32) -> PfResult<()> {
    if !layer.rect.is_valid() {
        return Err(PfError::InvalidInput("图层矩形无效，无法移动".into()));
    }
    let new_x = shifted(layer.rect.x, dx, layer.rect.width)?;
    let new_y = shifted(layer.rect.y, dy, layer.rect.height)?;
    let actual_dx = new_x - layer.rect.x;
    let actual_dy = new_y - layer.rect.y;
    layer.rect.x = new_x;
    layer.rect.y = new_y;
    for point in &mut layer.points {
        point.x = (point.x + actual_dx).clamp(0.0, 1.0);
        point.y = (point.y + actual_dy).clamp(0.0, 1.0);
    }
    Ok(())
}

/// 将图层从当前外框缩放到新外框，并对箭头/画笔顶点做相同的仿射变换。
///
/// # 参数
/// - `layer`：待缩放图层。
/// - `new_rect`：新的归一化外框，必须完整位于 `0..=1`。
///
/// # 异常
/// 新旧外框无效、宽高为零或变换后顶点越界时返回错误。调用方应通过
/// 前端最小尺寸约束避免无法操作的微小外框。
pub fn scale_layer(layer: &mut Layer, new_rect: NormalizedRect) -> PfResult<()> {
    if !layer.rect.is_valid() || !new_rect.is_valid() {
        return Err(PfError::InvalidInput("缩放前后的图层矩形均须有效".into()));
    }
    let old = layer.rect;
    let map_x = |x: f32| new_rect.x + (x - old.x) / old.width * new_rect.width;
    let map_y = |y: f32| new_rect.y + (y - old.y) / old.height * new_rect.height;
    for point in &mut layer.points {
        point.x = map_x(point.x).clamp(0.0, 1.0);
        point.y = map_y(point.y).clamp(0.0, 1.0);
        if !point.is_valid() {
            return Err(PfError::InvalidInput("缩放后的图层顶点无效".into()));
        }
    }
    layer.rect = new_rect;
    if matches!(layer.kind, LayerKind::Arrow | LayerKind::Brush) {
        layer.rect = bounds_for_points(&layer.points)?;
    }
    Ok(())
}

fn map_intersection(intersection: PixelRect, crop: PixelRect) -> NormalizedRect {
    let x = (intersection.x - crop.x) as f32 / crop.width as f32;
    let y = (intersection.y - crop.y) as f32 / crop.height as f32;
    let width = intersection.width as f32 / crop.width as f32;
    let height = intersection.height as f32 / crop.height as f32;
    NormalizedRect {
        x,
        y,
        width: width.min(1.0 - x),
        height: height.min(1.0 - y),
    }
}

/// 使用 Liang-Barsky 算法裁剪二维线段。
///
/// 输入为原图像素坐标，输出为裁剪框内的两个端点。返回 `None` 表示线段
/// 完全在框外；位于边界上的线段按可见处理。
fn clip_segment(
    start: (f32, f32),
    end: (f32, f32),
    bounds: PixelRect,
) -> Option<((f32, f32), (f32, f32))> {
    let left = bounds.x as f32;
    let top = bounds.y as f32;
    let right = left + bounds.width as f32;
    let bottom = top + bounds.height as f32;
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let mut t0 = 0.0f32;
    let mut t1 = 1.0f32;
    for (p, q) in [
        (-dx, start.0 - left),
        (dx, right - start.0),
        (-dy, start.1 - top),
        (dy, bottom - start.1),
    ] {
        if p.abs() < f32::EPSILON {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let ratio = q / p;
        if p < 0.0 {
            if ratio > t1 {
                return None;
            }
            t0 = t0.max(ratio);
        } else {
            if ratio < t0 {
                return None;
            }
            t1 = t1.min(ratio);
        }
    }
    Some((
        (start.0 + t0 * dx, start.1 + t0 * dy),
        (start.0 + t1 * dx, start.1 + t1 * dy),
    ))
}

fn to_new_normalized(point: (f32, f32), crop: PixelRect) -> NormalizedPoint {
    NormalizedPoint {
        x: ((point.0 - crop.x as f32) / crop.width as f32).clamp(0.0, 1.0),
        y: ((point.1 - crop.y as f32) / crop.height as f32).clamp(0.0, 1.0),
    }
}

fn remap_point_layer(
    layer: &Layer,
    crop: PixelRect,
    canvas_width: u32,
    canvas_height: u32,
    remaining_budget: usize,
) -> PfResult<Vec<Layer>> {
    let points: Vec<(f32, f32)> = layer
        .points
        .iter()
        .map(|point| (point.x * canvas_width as f32, point.y * canvas_height as f32))
        .collect();
    let mut segments: Vec<Vec<NormalizedPoint>> = Vec::new();
    let mut current: Vec<NormalizedPoint> = Vec::new();

    if points.len() == 1 {
        let point = points[0];
        if point.0 >= crop.x as f32
            && point.0 <= (crop.x + crop.width) as f32
            && point.1 >= crop.y as f32
            && point.1 <= (crop.y + crop.height) as f32
        {
            current.push(to_new_normalized(point, crop));
        }
    }

    for pair in points.windows(2) {
        let Some((a, b)) = clip_segment(pair[0], pair[1], crop) else {
            if !current.is_empty() {
                if segments.len() >= remaining_budget {
                    return Err(PfError::InvalidInput(format!(
                        "画笔裁剪分段超过图层上限 {MAX_LAYERS}"
                    )));
                }
                segments.push(std::mem::take(&mut current));
            }
            continue;
        };
        let a = to_new_normalized(a, crop);
        let b = to_new_normalized(b, crop);
        if current.is_empty() {
            current.push(a);
        } else {
            let last = current.last().expect("当前段非空");
            if (last.x - a.x).abs() > 1e-5 || (last.y - a.y).abs() > 1e-5 {
                if segments.len() >= remaining_budget {
                    return Err(PfError::InvalidInput(format!(
                        "画笔裁剪分段超过图层上限 {MAX_LAYERS}"
                    )));
                }
                segments.push(std::mem::take(&mut current));
                current.push(a);
            }
        }
        current.push(b);
    }
    if !current.is_empty() {
        if segments.len() >= remaining_budget {
            return Err(PfError::InvalidInput(format!(
                "画笔裁剪分段超过图层上限 {MAX_LAYERS}"
            )));
        }
        segments.push(current);
    }

    let mut result = Vec::new();
    for (index, segment) in segments.into_iter().enumerate() {
        if result.len() >= remaining_budget {
            return Err(PfError::InvalidInput(format!(
                "裁剪后的画笔分段超过当前文档图层上限 {}；请先简化画笔轨迹",
                crate::style::MAX_LAYERS
            )));
        }
        if segment.is_empty() || (layer.kind == LayerKind::Arrow && segment.len() != 2) {
            continue;
        }
        if layer.kind == LayerKind::Arrow {
            let a = segment[0];
            let b = segment[1];
            if (a.x - b.x).abs() < f32::EPSILON && (a.y - b.y).abs() < f32::EPSILON {
                continue;
            }
        }
        let mut cloned = layer.clone();
        if index > 0 {
            cloned.id = Uuid::new_v4();
        }
        cloned.points = segment;
        cloned.rect = bounds_for_points(&cloned.points)?;
        result.push(prepare_layer(cloned)?);
    }
    Ok(result)
}

/// 裁剪后重映射全部普通标注。
///
/// 矩形、序号、文字和马赛克按整数像素交集求交；箭头裁剪为一条可见线段；
/// 画笔在离开裁剪框时拆成多个连续图层。完全位于框外的对象会被移除。
/// 拆分出的后续段分配新 UUID，避免文档中出现重复 ID。
///
/// # 参数
/// - `layers`：裁剪前的图层集合。
/// - `crop`：相对裁剪前图像的归一化裁剪框。
/// - `canvas_width` / `canvas_height`：裁剪前工作图像尺寸。
///
/// # 返回
/// 新坐标系下的图层集合，保持原相对顺序和 z_order。
///
/// # 异常
/// 裁剪框、画布或原图层无效时返回 [`PfError::InvalidInput`]。
pub fn remap_layers_for_crop(
    layers: &[Layer],
    crop: NormalizedRect,
    canvas_width: u32,
    canvas_height: u32,
) -> PfResult<Vec<Layer>> {
    let crop_pixels = PixelRect::from_normalized(crop, canvas_width, canvas_height)?;
    let mut result = Vec::new();
    for layer in layers {
        if matches!(layer.kind, LayerKind::Arrow | LayerKind::Brush) {
            let remaining = crate::style::MAX_LAYERS.saturating_sub(result.len());
            result.extend(remap_point_layer(
                layer,
                crop_pixels,
                canvas_width,
                canvas_height,
                remaining,
            )?);
            continue;
        }
        let rect = PixelRect::from_normalized(layer.rect, canvas_width, canvas_height)?;
        let Some(intersection) = rect.intersection(crop_pixels) else {
            continue;
        };
        let mut cloned = layer.clone();
        cloned.rect = map_intersection(intersection, crop_pixels);
        if cloned.rect.is_valid() {
            result.push(prepare_layer(cloned)?);
        }
    }
    if result.len() > crate::style::MAX_LAYERS {
        return Err(PfError::InvalidInput(format!(
            "裁剪后的画笔分段产生 {} 个图层，超过上限 {}；请先简化画笔轨迹",
            result.len(),
            crate::style::MAX_LAYERS
        )));
    }
    Ok(result)
}

/// 预设扩展画布后，把旧图像归一化坐标映射到新内容区域。
///
/// # 参数
/// - `layers` / `tags`：旧画布上的图层和保护标签。
/// - `content_x` / `content_y` / `content_width` / `content_height`：
///   原图在新画布中的整数内容矩形。
/// - `output_width` / `output_height`：新画布尺寸。
///
/// # 返回
/// 新坐标系下的图层和保护标签；ID、样式、版本等字段保持不变。
/// 箭头/画笔顶点与矩形使用同一仿射变换。
///
/// # 异常
/// 内容区域或输出尺寸非法、映射后矩形无效时返回 [`PfError::InvalidInput`]。
/// 映射不会把旧坐标扩展到新增留白中。
pub fn remap_for_canvas_extension(
    layers: &[Layer],
    tags: &[ProtectionTag],
    old_width: u32,
    old_height: u32,
    content_x: u32,
    content_y: u32,
    content_width: u32,
    content_height: u32,
    output_width: u32,
    output_height: u32,
) -> PfResult<(Vec<Layer>, Vec<ProtectionTag>)> {
    if old_width == 0
        || old_height == 0
        || content_width != old_width
        || content_height != old_height
        || output_width == 0
        || output_height == 0
        || content_x >= output_width
        || content_y >= output_height
        || content_x.saturating_add(content_width) > output_width
        || content_y.saturating_add(content_height) > output_height
    {
        return Err(PfError::InvalidInput("画布扩展的内容区域无效".into()));
    }
    let map_rect = |rect: NormalizedRect| -> PfResult<NormalizedRect> {
        let x = (content_x as f32 + rect.x * old_width as f32) / output_width as f32;
        let y = (content_y as f32 + rect.y * old_height as f32) / output_height as f32;
        let right = (content_x as f32 + (rect.x + rect.width) * old_width as f32)
            / output_width as f32;
        let bottom = (content_y as f32 + (rect.y + rect.height) * old_height as f32)
            / output_height as f32;
        let mapped = NormalizedRect {
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
            width: (right - x).max(f32::EPSILON),
            height: (bottom - y).max(f32::EPSILON),
        };
        let mapped = NormalizedRect {
            width: mapped.width.min(1.0 - mapped.x),
            height: mapped.height.min(1.0 - mapped.y),
            ..mapped
        };
        if mapped.is_valid() {
            Ok(mapped)
        } else {
            Err(PfError::InvalidInput("画布扩展后的图层矩形无效".into()))
        }
    };
    let mut mapped_layers = Vec::with_capacity(layers.len());
    for layer in layers {
        let mut cloned = layer.clone();
        if cloned.style_reference_height.is_none() {
            cloned.style_reference_height = Some(old_height);
        }
        cloned.rect = map_rect(layer.rect)?;
        for point in &mut cloned.points {
            point.x = ((content_x as f32 + point.x * old_width as f32)
                / output_width as f32)
                .clamp(0.0, 1.0);
            point.y = ((content_y as f32 + point.y * old_height as f32)
                / output_height as f32)
                .clamp(0.0, 1.0);
            if !point.is_valid() {
                return Err(PfError::InvalidInput("画布扩展后的顶点无效".into()));
            }
        }
        if matches!(layer.kind, LayerKind::Arrow | LayerKind::Brush) {
            cloned.rect = bounds_for_points(&cloned.points)?;
        }
        mapped_layers.push(prepare_layer(cloned)?);
    }
    let mapped_tags = tags
        .iter()
        .map(|tag| {
            // 直接平移旧整数像素边界，不再经过归一化往返。旧标记没有精确
            // 边界时才按旧画布量化；新留白不会因重复 floor/ceil 被误保护。
            let old = crate::protection_pixels(tag, old_width, old_height)?;
            let pixels = PixelRect {
                x: content_x + old.x,
                y: content_y + old.y,
                width: old.width,
                height: old.height,
            };
            let rect = pixels.to_normalized(output_width, output_height)?;
            Ok(ProtectionTag {
                rect,
                pixel_bounds: Some(PixelBounds {
                    canvas_width: output_width,
                    canvas_height: output_height,
                    x: pixels.x,
                    y: pixels.y,
                    width: pixels.width,
                    height: pixels.height,
                }),
                ..tag.clone()
            })
        })
        .collect::<PfResult<Vec<_>>>()?;
    Ok((mapped_layers, mapped_tags))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rect_layer(kind: LayerKind, rect: NormalizedRect) -> Layer {
        Layer {
            id: Uuid::new_v4(),
            kind,
            rect,
            points: Vec::new(),
            style_reference_height: None,
            style: json!({}),
            z_order: 1,
            visible: true,
        }
    }

    fn point_layer(kind: LayerKind, points: Vec<(f32, f32)>) -> Layer {
        let points = points.into_iter().map(|(x, y)| NormalizedPoint { x, y }).collect();
        let mut layer = rect_layer(kind, NormalizedRect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 });
        layer.points = points;
        prepare_layer(layer).unwrap()
    }

    #[test]
    fn move_and_scale_keep_points_inside_canvas() {
        let mut arrow = point_layer(LayerKind::Arrow, vec![(0.2, 0.2), (0.6, 0.6)]);
        move_layer(&mut arrow, 2.0, -2.0).unwrap();
        assert!(arrow.rect.x + arrow.rect.width <= 1.0 + f32::EPSILON);
        assert!(arrow.points.iter().all(|point| point.is_valid()));
        scale_layer(&mut arrow, NormalizedRect { x: 0.0, y: 0.0, width: 0.5, height: 0.5 }).unwrap();
        assert_eq!(arrow.points[0].x, 0.0);
        assert_eq!(arrow.points[1].x, 0.5);
        assert!(arrow.rect.is_valid());
    }

    #[test]
    fn canvas_extension_maps_layers_points_and_protection_tags() {
        let rect = NormalizedRect { x: 0.25, y: 0.25, width: 0.5, height: 0.5 };
        let layers = vec![
            rect_layer(LayerKind::Rectangle, rect),
            point_layer(LayerKind::Arrow, vec![(0.0, 1.0), (1.0, 0.0)]),
        ];
        let tags = vec![ProtectionTag {
            rect,
            format_version: 1,
            app_version: "test".into(),
            pixel_bounds: None,
        }];
        let (mapped_layers, mapped_tags) = remap_for_canvas_extension(
            &layers, &tags, 100, 50, 20, 10, 100, 50, 140, 70,
        ).unwrap();
        let mapped = mapped_layers[0].rect;
        assert!((mapped.x - 45.0 / 140.0).abs() < 1e-6);
        assert!((mapped.y - 22.5 / 70.0).abs() < 1e-6);
        assert!((mapped.width - 0.35714286).abs() < 1e-5);
        assert!((mapped.height - 0.35714286).abs() < 1e-5);
        let arrow = &mapped_layers[1].points;
        assert!((arrow[0].x - 20.0 / 140.0).abs() < 1e-6);
        assert!((arrow[0].y - 60.0 / 70.0).abs() < 1e-6);
        assert!((arrow[1].x - 120.0 / 140.0).abs() < 1e-6);
        assert!((arrow[1].y - 10.0 / 70.0).abs() < 1e-6);
        assert_eq!(mapped_tags[0].format_version, 1);
        let tag = mapped_tags[0].rect;
        assert!(tag.x <= mapped.x && tag.y <= mapped.y);
        assert!(tag.x + tag.width >= mapped.x + mapped.width);
        assert!(tag.y + tag.height >= mapped.y + mapped.height);
        assert!(mapped_layers.iter().all(|layer| layer.rect.is_valid()));
    }

    #[test]
    fn canvas_extension_protection_covers_original_integer_pixels_at_large_size() {
        let old_width = 2850;
        let old_height = 1600;
        let rect = NormalizedRect {
            x: 0.69824558,
            y: 0.98940516,
            width: 0.06670861,
            height: 0.00337704,
        };
        let old_pixels = PixelRect::from_normalized(rect, old_width, old_height).unwrap();
        let tag = ProtectionTag {
            rect,
            format_version: 1,
            app_version: "test".into(),
            pixel_bounds: None,
        };
        let (_, mapped) = remap_for_canvas_extension(
            &[], &[tag], old_width, old_height, 60, 60, old_width, old_height,
            old_width + 120, old_height + 120,
        ).unwrap();
        let new_rect = PixelRect::from_normalized(mapped[0].rect, old_width + 120, old_height + 120).unwrap();
        assert!(new_rect.x <= old_pixels.x + 60);
        assert!(new_rect.y <= old_pixels.y + 60);
        assert!(new_rect.x + new_rect.width >= old_pixels.x + old_pixels.width + 60);
        assert!(new_rect.y + new_rect.height >= old_pixels.y + old_pixels.height + 60);
    }

    #[test]
    fn canvas_extension_keeps_small_tag_out_of_new_padding() {
        let old_width = 31;
        let old_height = 31;
        let rect = NormalizedRect { x: 0.0, y: 0.0, width: 0.2, height: 0.2 };
        let tag = ProtectionTag {
            rect,
            format_version: 1,
            app_version: "test".into(),
            pixel_bounds: None,
        };
        let (_, mapped) = remap_for_canvas_extension(
            &[], &[tag], old_width, old_height, 3, 3, old_width, old_height, 37, 37,
        ).unwrap();
        let protected = crate::protection_pixels(&mapped[0], 37, 37).unwrap();
        assert_eq!((protected.x, protected.y), (3, 3));
        assert_eq!((protected.width, protected.height), (7, 7));
        // 3/37 在 f32 乘法中可能略小于 3；若重新 floor 归一化值，x 会退回 2，
        // 把左侧新增留白误纳入保护。这里必须保持精确整数原点。
        let margin = NormalizedRect { x: 0.0, y: 0.0, width: 2.0 / 37.0, height: 2.0 / 37.0 };
        assert!(crate::assert_unprotected(margin, &mapped, 37, 37).is_ok());
    }

    #[test]
    fn canvas_extension_freezes_missing_layer_reference_height() {
        let layer = rect_layer(
            LayerKind::Rectangle,
            NormalizedRect { x: 0.2, y: 0.2, width: 0.3, height: 0.3 },
        );
        let (mapped, _) = remap_for_canvas_extension(
            &[layer], &[], 100, 50, 20, 10, 100, 50, 140, 70,
        ).unwrap();
        assert_eq!(mapped[0].style_reference_height, Some(50));
    }

    #[test]
    fn crop_intersects_and_drops_rectangle_layers() {
        let layers = vec![
            rect_layer(LayerKind::Rectangle, NormalizedRect { x: 0.25, y: 0.25, width: 0.5, height: 0.5 }),
            rect_layer(LayerKind::Text, NormalizedRect { x: 0.0, y: 0.0, width: 0.1, height: 0.1 }),
        ];
        let mut text = layers[1].clone();
        text.style = json!({"text": "示例"});
        let layers = vec![layers[0].clone(), text];
        let crop = NormalizedRect { x: 0.5, y: 0.5, width: 0.5, height: 0.5 };
        // 第一个矩形与裁剪框相交；第二个在框外。
        let mapped = remap_layers_for_crop(&layers, crop, 100, 100).unwrap();
        assert_eq!(mapped.len(), 1);
        assert!((mapped[0].rect.width - 0.5).abs() < 1e-6);
        assert!((mapped[0].rect.x - 0.0).abs() < 1e-6);
    }

    #[test]
    fn crop_rejects_more_than_max_layers_before_writeback() {
        let rect = NormalizedRect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };
        let layers = (0..=crate::style::MAX_LAYERS)
            .map(|_| rect_layer(LayerKind::Rectangle, rect))
            .collect::<Vec<_>>();
        let crop = NormalizedRect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };
        let error = remap_layers_for_crop(&layers, crop, 100, 100).unwrap_err();
        assert!(error.to_string().contains("超过上限"));
    }

    #[test]
    fn jagged_brush_stops_generating_segments_at_layer_budget() {
        let mut points = Vec::new();
        for index in 0..(crate::style::MAX_LAYERS + 2) {
            let y = if index % 2 == 0 { 0.05 } else { 0.95 };
            points.push((0.45, y));
            points.push((0.55, y));
        }
        let brush = point_layer(LayerKind::Brush, points);
        let crop = NormalizedRect { x: 0.4, y: 0.4, width: 0.2, height: 0.2 };
        let result = remap_layers_for_crop(&[brush], crop, 100, 100);
        assert!(result.is_err(), "超过 500 个独立分段必须在预算处失败");
    }

    #[test]
    fn arrow_and_brush_are_clipped_to_crop() {
        let arrow = point_layer(LayerKind::Arrow, vec![(0.1, 0.8), (0.9, 0.2)]);
        let brush = point_layer(
            LayerKind::Brush,
            vec![(0.1, 0.1), (0.9, 0.1), (0.1, 0.9), (0.9, 0.9)],
        );
        let crop = NormalizedRect { x: 0.4, y: 0.0, width: 0.2, height: 1.0 };
        let mapped = remap_layers_for_crop(&[arrow, brush], crop, 100, 100).unwrap();
        assert!(mapped.iter().all(|layer| layer.rect.x >= 0.0 && layer.rect.x + layer.rect.width <= 1.0 + 1e-6));
        assert!(mapped.iter().any(|layer| layer.kind == LayerKind::Arrow));
        assert!(mapped.iter().filter(|layer| layer.kind == LayerKind::Brush).count() >= 1);
        let ids: std::collections::HashSet<_> = mapped.iter().map(|layer| layer.id).collect();
        assert_eq!(ids.len(), mapped.len(), "拆分后的图层 ID 不得重复");
    }
}
