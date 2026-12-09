//! 能力层：无状态的几何计算与像素级图像操作。
//!
//! 所有函数只处理调用方传入的内存图像，不读写文件、不访问 SQLite，
//! 也不依赖其它能力层 crate。

use image::imageops::FilterType;
use image::RgbaImage;
pub mod preset;

pub use preset::{compose as compose_preset, layout as preset_layout, PresetLayout, PresetStyle, ScenePreset};

use pf_core::{NormalizedRect, PfError, PfResult, PixelImage, PixelRect};

/// 将归一化矩形映射到像素坐标，并裁剪到画布边界。
///
/// # 参数
/// - `canvas_width` / `canvas_height`：当前图像尺寸。
/// - `rect`：相对当前图像的归一化矩形，必须位于 `0..=1`。
///
/// # 返回
/// `(x, y, width, height)`，其中右边界和下边界向上取整，避免选区过小被吞掉。
///
/// # 异常
/// 矩形越界、尺寸为零或映射后为空时返回 [`PfError::InvalidInput`]。
pub fn crop_rect(
    canvas_width: u32,
    canvas_height: u32,
    rect: NormalizedRect,
) -> PfResult<(u32, u32, u32, u32)> {
    let pixel = PixelRect::from_normalized(rect, canvas_width, canvas_height)?;
    Ok((pixel.x, pixel.y, pixel.width, pixel.height))
}

/// 缩放尺寸推导：只给一边时保持纵横比。
///
/// # 参数
/// - `width` / `height`：原图尺寸。
/// - `target_width` / `target_height`：至少提供一个非零目标边长；两者都给定时不保持比例。
///
/// # 返回
/// 有效的 `(width, height)`，单边推导结果至少为 1 像素。
///
/// # 异常
/// 原图尺寸为零或目标边长全部缺失/为零时返回 [`PfError::InvalidInput`]。
pub fn resize_dimensions(
    width: u32,
    height: u32,
    target_width: Option<u32>,
    target_height: Option<u32>,
) -> PfResult<(u32, u32)> {
    if width == 0 || height == 0 {
        return Err(PfError::InvalidInput("原图尺寸无效".into()));
    }
    /// 限制单条边和 RGBA 缓冲总量，防止恶意参数在缩放前触发巨量分配。
    const MAX_EDGE: u32 = 16_384;
    const MAX_PIXELS: u64 = 100_000_000;
    let validate = |w: u32, h: u32| -> PfResult<(u32, u32)> {
        if w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE {
            return Err(PfError::InvalidInput(format!(
                "缩放边长必须在 1 至 {MAX_EDGE} 像素之间"
            )));
        }
        if w as u64 * h as u64 > MAX_PIXELS {
            return Err(PfError::InvalidInput(format!(
                "缩放后像素总数不能超过 {MAX_PIXELS}"
            )));
        }
        Ok((w, h))
    };
    match (target_width, target_height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => validate(w, h),
        (Some(w), None) if w > 0 => {
            let h = ((height as u64 * w as u64) / width as u64).max(1);
            let h = u32::try_from(h)
                .map_err(|_| PfError::InvalidInput("推导高度超出 u32 范围".into()))?;
            validate(w, h)
        }
        (None, Some(h)) if h > 0 => {
            let w = ((width as u64 * h as u64) / height as u64).max(1);
            let w = u32::try_from(w)
                .map_err(|_| PfError::InvalidInput("推导宽度超出 u32 范围".into()))?;
            validate(w, h)
        }
        _ => Err(PfError::InvalidInput("目标尺寸无效".into())),
    }
}

fn to_rgba(image: &PixelImage) -> RgbaImage {
    RgbaImage::from_raw(image.width(), image.height(), image.as_rgba().to_vec())
        .expect("PixelImage 已校验尺寸和缓冲区")
}

fn from_rgba(image: RgbaImage) -> PfResult<PixelImage> {
    let (width, height) = image.dimensions();
    PixelImage::from_rgba(width, height, image.into_raw())
}

/// 按归一化矩形真实裁剪图像。
///
/// # 参数
/// - `source`：当前工作图像，不会被修改。
/// - `rect`：相对当前图像的裁剪区域。
///
/// # 返回
/// 新的裁剪后图像；原图保持不变。
///
/// # 异常
/// 区域无效或映射后为空时返回 [`PfError::InvalidInput`]。
pub fn crop(image: &PixelImage, rect: NormalizedRect) -> PfResult<PixelImage> {
    let (x, y, width, height) = crop_rect(image.width(), image.height(), rect)?;
    let rgba = to_rgba(image);
    from_rgba(image::imageops::crop_imm(&rgba, x, y, width, height).to_image())
}

/// 使用指定采样算法缩放图像。
///
/// # 参数
/// - `source`：当前工作图像。
/// - `width` / `height`：目标尺寸，必须大于零。
/// - `algorithm`：`nearest`、`triangle`、`catmull-rom`、`gaussian` 或 `lanczos`；
///   未知值返回错误，避免用户以为使用了所选算法。
///
/// # 返回
/// 缩放后的新图像。
///
/// # 异常
/// 尺寸为零或算法名未知时返回 [`PfError::InvalidInput`]。
pub fn resize(
    image: &PixelImage,
    width: u32,
    height: u32,
    algorithm: &str,
) -> PfResult<PixelImage> {
    // 与 resize_dimensions 使用相同的资源上限；批量执行器直接调用 resize 时
    // 也不能绕过校验。
    let _ = resize_dimensions(image.width(), image.height(), Some(width), Some(height))?;
    let filter = match algorithm.to_ascii_lowercase().as_str() {
        "nearest" => FilterType::Nearest,
        "triangle" | "linear" => FilterType::Triangle,
        "catmull-rom" | "cubic" => FilterType::CatmullRom,
        "gaussian" => FilterType::Gaussian,
        "lanczos" => FilterType::Lanczos3,
        other => return Err(PfError::InvalidInput(format!("未知缩放算法：{other}"))),
    };
    let rgba = to_rgba(image);
    from_rgba(image::imageops::resize(&rgba, width, height, filter))
}

/// 打码样式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskStyle {
    /// 将区域划分为方块，并以方块内平均色覆盖。
    Pixel,
    /// 使用不透明纯色覆盖。
    Solid,
}

impl MaskStyle {
    /// 从 IPC 字符串解析样式；未知样式返回 `None`。
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "pixel" | "mosaic" => Some(Self::Pixel),
            "solid" | "color" => Some(Self::Solid),
            _ => None,
        }
    }
}

/// 在指定区域执行不可逆像素覆盖。
///
/// 马赛克以约 12 像素的块大小计算块内 RGBA 平均值；不足一个块的边缘区域
/// 单独求平均。纯色模式使用 `color`，未提供时为不透明黑色。函数只修改
/// 目标矩形内部，矩形外的像素字节保持不变。
///
/// # 参数
/// - `image`：待修改的工作副本，函数直接改写其像素。
/// - `rect`：相对当前图像的目标区域。
/// - `style`：马赛克或纯色。
/// - `color`：纯色模式的 RGBA 值；马赛克模式忽略。
///
/// # 返回
/// 实际覆盖的像素矩形 `(x, y, width, height)`。
///
/// # 异常
/// 区域无效或为空时返回 [`PfError::InvalidInput`]。
///
/// # 安全与隐私说明
/// 本函数不会保留被覆盖区域的原始像素副本；调用方不得在其它缓冲区中继续
/// 保留同一区域的可逆图层。
pub fn apply_mask(
    image: &mut PixelImage,
    rect: NormalizedRect,
    style: MaskStyle,
    color: [u8; 4],
) -> PfResult<(u32, u32, u32, u32)> {
    apply_mask_with_block(image, rect, style, color, 12)
}

/// 与 [`apply_mask`] 相同，但允许指定马赛克块大小。
///
/// # 参数
/// - `block_size`：马赛克块的目标边长（像素），必须大于零；实际边缘块
///   会按区域宽高缩小。纯色模式忽略该参数。
///
/// # 异常
/// 区域无效、映射为空或块大小为零时返回 [`PfError::InvalidInput`]。
pub fn apply_mask_with_block(
    image: &mut PixelImage,
    rect: NormalizedRect,
    style: MaskStyle,
    color: [u8; 4],
    block_size: u32,
) -> PfResult<(u32, u32, u32, u32)> {
    if block_size == 0 {
        return Err(PfError::InvalidInput("马赛克块大小必须大于零".into()));
    }
    let (x, y, width, height) = crop_rect(image.width(), image.height(), rect)?;
    let end_x = x + width;
    let end_y = y + height;
    match style {
        MaskStyle::Solid => {
            for py in y..end_y {
                for px in x..end_x {
                    image.set_pixel_unchecked(px, py, color);
                }
            }
        }
        MaskStyle::Pixel => {
            let block = block_size.min(width).min(height).max(1);
            let mut block_y = y;
            while block_y < end_y {
                let block_bottom = (block_y + block).min(end_y);
                let mut block_x = x;
                while block_x < end_x {
                    let block_right = (block_x + block).min(end_x);
                    let mut sums = [0u64; 4];
                    let mut count = 0u64;
                    for py in block_y..block_bottom {
                        for px in block_x..block_right {
                            let pixel = image.pixel(px, py).expect("块范围已裁剪");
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
                        (sums[3] / count) as u8,
                    ];
                    for py in block_y..block_bottom {
                        for px in block_x..block_right {
                            image.set_pixel_unchecked(px, py, average);
                        }
                    }
                    block_x = block_right;
                }
                block_y = block_bottom;
            }
        }
    }
    Ok((x, y, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_image(width: u32, height: u32, color: [u8; 4]) -> PixelImage {
        PixelImage::from_rgba(width, height, vec![0; (width * height * 4) as usize])
            .map(|mut image| {
                for y in 0..height {
                    for x in 0..width {
                        image.set_pixel_unchecked(x, y, color);
                    }
                }
                image
            })
            .unwrap()
    }

    #[test]
    fn crop_is_clamped_and_changes_pixels() {
        let rect = NormalizedRect { x: 0.5, y: 0.5, width: 0.8, height: 0.8 };
        assert!(matches!(crop_rect(100, 100, rect), Err(PfError::InvalidInput(_))));
        let ok = NormalizedRect { x: 0.25, y: 0.25, width: 0.5, height: 0.5 };
        assert_eq!(crop_rect(100, 100, ok).unwrap(), (25, 25, 50, 50));

        let image = solid_image(4, 4, [10, 20, 30, 255]);
        let cropped = crop(
            &image,
            NormalizedRect { x: 0.25, y: 0.25, width: 0.5, height: 0.5 },
        )
        .unwrap();
        assert_eq!((cropped.width(), cropped.height()), (2, 2));
        assert_eq!(cropped.pixel(0, 0), Some([10, 20, 30, 255]));
    }

    #[test]
    fn resize_keeps_aspect_ratio_and_changes_dimensions() {
        assert_eq!(resize_dimensions(1920, 1080, Some(960), None).unwrap(), (960, 540));
        assert_eq!(resize_dimensions(1920, 1080, None, Some(540)).unwrap(), (960, 540));
        assert_eq!(resize_dimensions(1920, 1080, Some(100), Some(100)).unwrap(), (100, 100));
        let image = solid_image(8, 4, [1, 2, 3, 255]);
        let resized = resize(&image, 4, 2, "nearest").unwrap();
        assert_eq!((resized.width(), resized.height()), (4, 2));
        assert_eq!(resized.pixel(0, 0), Some([1, 2, 3, 255]));
        assert!(resize(&image, 4, 2, "unknown").is_err());
        assert!(resize_dimensions(2, 1, Some(u32::MAX), None).is_err());
        assert!(resize(&image, u32::MAX, 2, "nearest").is_err());
    }

    #[test]
    fn solid_mask_changes_only_requested_area() {
        let mut image = solid_image(4, 4, [1, 2, 3, 255]);
        let rect = NormalizedRect { x: 0.25, y: 0.25, width: 0.5, height: 0.5 };
        apply_mask(&mut image, rect, MaskStyle::Solid, [0, 0, 0, 255]).unwrap();
        assert_eq!(image.pixel(1, 1), Some([0, 0, 0, 255]));
        assert_eq!(image.pixel(2, 2), Some([0, 0, 0, 255]));
        assert_eq!(image.pixel(0, 0), Some([1, 2, 3, 255]));
        assert_eq!(image.pixel(3, 3), Some([1, 2, 3, 255]));
    }

    #[test]
    fn mosaic_replaces_content_outside_unchanged() {
        let mut image = solid_image(20, 20, [200, 100, 50, 255]);
        image.set_pixel_unchecked(5, 5, [0, 255, 0, 255]);
        let rect = NormalizedRect { x: 0.2, y: 0.2, width: 0.3, height: 0.3 };
        let before_outside = image.pixel(0, 0);
        apply_mask(&mut image, rect, MaskStyle::Pixel, [0; 4]).unwrap();
        assert_eq!(image.pixel(0, 0), before_outside);
        assert_ne!(image.pixel(5, 5), Some([0, 255, 0, 255]));
        assert!(MaskStyle::parse("pixel").is_some());
        assert!(MaskStyle::parse("unknown").is_none());
    }
}
