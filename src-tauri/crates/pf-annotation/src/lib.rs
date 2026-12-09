//! 能力层：标注样式/几何/栅格化与打码保护区域判定。无状态、不持久化。

mod geometry;
mod render;
mod style;

pub use geometry::{
    move_layer, remap_for_canvas_extension, remap_layers_for_crop, scale_layer,
};
pub use render::{
    default_font_candidates, draw_watermark, mosaic_block_size, render_layer, render_layers,
    render_layers_with_font,
};
pub use style::{
    bounds_for_points, parse_style, prepare_layer, prepare_layers, LayerStyle, MAX_BRUSH_POINTS,
    MAX_LAYERS, MAX_TEXT_CHARS, MIN_BOUNDS,
};

use pf_core::{
    Layer, LayerKind, NormalizedRect, PfError, PfResult, ProtectionTag, PixelBounds, PixelRect,
};

pub fn denormalize(rect: NormalizedRect, width: u32, height: u32) -> PfResult<(f32, f32, f32, f32)> {
    if !rect.is_valid() || width == 0 || height == 0 {
        return Err(PfError::InvalidInput("标注坐标或画布尺寸无效".into()));
    }
    Ok((
        rect.x * width as f32,
        rect.y * height as f32,
        rect.width * width as f32,
        rect.height * height as f32,
    ))
}

fn overlaps(a: PixelRect, b: PixelRect) -> bool {
    a.intersection(b).is_some()
}

/// 返回保护标签在指定画布上的实际整数像素覆盖范围。
///
/// 优先使用与当前尺寸匹配的精确边界；尺寸不符或旧数据没有边界时，回退到
/// 归一化矩形的保守 floor/ceil 量化。这样会话内平移不会因浮点往返扩大
/// 保护区，而从文件恢复的旧标记仍保持原有覆盖口径。
///
/// # 参数
/// - `tag`：待解释的保护标签。
/// - `canvas_width` / `canvas_height`：当前工作图像尺寸。
///
/// # 异常
/// 归一化区域无效、精确边界越界或区域映射为空时返回 [`PfError`]。
pub fn protection_pixels(
    tag: &ProtectionTag,
    canvas_width: u32,
    canvas_height: u32,
) -> PfResult<PixelRect> {
    if let Some(bounds) = tag.pixel_bounds {
        if bounds.canvas_width == canvas_width && bounds.canvas_height == canvas_height {
            let rect = PixelRect {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
            };
            if rect.width > 0
                && rect.height > 0
                && rect.x < canvas_width
                && rect.y < canvas_height
                && rect.x.saturating_add(rect.width) <= canvas_width
                && rect.y.saturating_add(rect.height) <= canvas_height
            {
                return Ok(rect);
            }
            return Err(PfError::InvalidInput("保护标签的精确像素边界越界".into()));
        }
    }
    PixelRect::from_normalized(tag.rect, canvas_width, canvas_height)
}

/// 为当前画布上的整数保护区构造会话内精确边界。
///
/// 归一化 `rect` 同步更新，供 DTO 与持久化使用；`pixel_bounds` 额外保留
/// 原始整数边界，避免下一次读取时再次向外取整。
fn tag_with_pixels(
    tag: &ProtectionTag,
    pixels: PixelRect,
    canvas_width: u32,
    canvas_height: u32,
) -> PfResult<ProtectionTag> {
    Ok(ProtectionTag {
        rect: pixels.to_normalized(canvas_width, canvas_height)?,
        pixel_bounds: Some(PixelBounds {
            canvas_width,
            canvas_height,
            x: pixels.x,
            y: pixels.y,
            width: pixels.width,
            height: pixels.height,
        }),
        ..tag.clone()
    })
}

/// SDD 3.5.5：任何像素改写操作都必须先查询保护标记。
///
/// 判定使用与打码算法相同的整数像素映射。仅比较归一化浮点值会漏掉
/// “数值不相交但取整后覆盖同一像素”的小区域。
///
/// # 参数
/// - `rect`：即将改写的归一化区域。
/// - `tags`：当前图像中的保护标记。
/// - `canvas_width` / `canvas_height`：当前工作图像尺寸。
///
/// # 异常
/// 区域无效返回 `InvalidInput`；与任一保护区域存在实际像素重叠时返回
/// [`PfError::ProtectionViolation`]。
pub fn assert_unprotected(
    rect: NormalizedRect,
    tags: &[ProtectionTag],
    canvas_width: u32,
    canvas_height: u32,
) -> PfResult<()> {
    let target = PixelRect::from_normalized(rect, canvas_width, canvas_height)?;
    for tag in tags {
        let protected = protection_pixels(tag, canvas_width, canvas_height)?;
        if overlaps(target, protected) {
            return Err(PfError::ProtectionViolation(
                "区域含打码保护标记，不可还原或覆盖".into(),
            ));
        }
    }
    Ok(())
}

/// 裁剪后重映射保护区域。
///
/// 打码标记使用相对图像的归一化坐标；裁剪会改变坐标系，因此必须将每个旧
/// 标记与裁剪框求交，再换算为相对新图像的坐标。完全位于裁剪框外的标记
/// 随被裁掉的内容一并移除，仍在图内的部分继续受保护。
///
/// # 参数
/// - `tags`：裁剪前的保护标记。
/// - `crop`：本次裁剪的归一化矩形，调用前需通过有效性校验。
///
/// # 返回
/// 新坐标系下的保护标记列表；可能为空，但不会包含无效矩形。
pub fn remap_protection_tags_for_crop(
    tags: &[ProtectionTag],
    crop: NormalizedRect,
    canvas_width: u32,
    canvas_height: u32,
) -> PfResult<Vec<ProtectionTag>> {
    let crop_pixels = PixelRect::from_normalized(crop, canvas_width, canvas_height)?;
    let mut result = Vec::new();
    for tag in tags {
        let protected = protection_pixels(tag, canvas_width, canvas_height)?;
        let Some(intersection) = protected.intersection(crop_pixels) else {
            continue;
        };
        let cropped = PixelRect {
            x: intersection.x - crop_pixels.x,
            y: intersection.y - crop_pixels.y,
            width: intersection.width,
            height: intersection.height,
        };
        result.push(tag_with_pixels(tag, cropped, crop_pixels.width, crop_pixels.height)?);
    }
    Ok(result)
}

/// 马赛克图层的烘焙检查。烘焙后移除图层并写入不可逆标记，由业务层登记。
pub fn check_mosaic_bake(layer: &Layer) -> PfResult<()> {
    if layer.kind != LayerKind::Mosaic {
        return Err(PfError::InvalidInput("仅马赛克图层需要烘焙".into()));
    }
    if !layer.visible || !layer.rect.is_valid() {
        return Err(PfError::InvalidInput("马赛克图层不可见或区域无效".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_region_is_rejected() {
        let tag = ProtectionTag {
            rect: NormalizedRect { x: 0.2, y: 0.2, width: 0.2, height: 0.2 },
            format_version: 1,
            app_version: "0.1.0".into(),
            pixel_bounds: None,
        };
        let tags = vec![tag];
        let inside = NormalizedRect { x: 0.25, y: 0.25, width: 0.1, height: 0.1 };
        assert!(assert_unprotected(inside, &tags, 100, 100).is_err());
        let outside = NormalizedRect { x: 0.6, y: 0.6, width: 0.1, height: 0.1 };
        assert!(assert_unprotected(outside, &tags, 100, 100).is_ok());
    }

    #[test]
    fn crop_remaps_intersected_tags() {
        let tag = ProtectionTag {
            rect: NormalizedRect { x: 0.25, y: 0.25, width: 0.5, height: 0.5 },
            format_version: 1,
            app_version: "test".into(),
            pixel_bounds: None,
        };
        let crop = NormalizedRect { x: 0.5, y: 0.5, width: 0.5, height: 0.5 };
        let mapped = remap_protection_tags_for_crop(&[tag], crop, 100, 100).unwrap();
        assert_eq!(mapped.len(), 1);
        let rect = mapped[0].rect;
        assert!((rect.x - 0.0).abs() < f32::EPSILON);
        assert!((rect.y - 0.0).abs() < f32::EPSILON);
        assert!((rect.width - 0.5).abs() < 1e-6);
        assert!((rect.height - 0.5).abs() < 1e-6);

        let outside = NormalizedRect { x: 0.7, y: 0.7, width: 0.1, height: 0.1 };
        assert!(remap_protection_tags_for_crop(&mapped, outside, 100, 100).unwrap().is_empty());
    }

    #[test]
    fn stale_pixel_bounds_fall_back_to_normalized_rect() {
        let rect = NormalizedRect { x: 0.1, y: 0.1, width: 0.2, height: 0.2 };
        let tag = ProtectionTag {
            rect,
            format_version: 1,
            app_version: "test".into(),
            pixel_bounds: Some(PixelBounds {
                canvas_width: 100,
                canvas_height: 100,
                x: 10,
                y: 10,
                width: 20,
                height: 20,
            }),
        };
        let pixels = protection_pixels(&tag, 80, 60).unwrap();
        assert_eq!(pixels, PixelRect::from_normalized(rect, 80, 60).unwrap());
    }

    #[test]
    fn tiny_regions_overlap_after_pixel_mapping() {
        let tag = ProtectionTag {
            rect: NormalizedRect { x: 0.15, y: 0.15, width: 0.3, height: 0.3 },
            format_version: 1,
            app_version: "test".into(),
            pixel_bounds: None,
        };
        // 在 10px 画布上，该区域与标记的浮点区间不相交，但都会覆盖像素 (1,1)。
        let tiny = NormalizedRect { x: 0.1, y: 0.1, width: 0.05, height: 0.05 };
        assert!(tiny.x + tiny.width <= tag.rect.x);
        assert!(assert_unprotected(tiny, &[tag], 10, 10).is_err());
    }
}
