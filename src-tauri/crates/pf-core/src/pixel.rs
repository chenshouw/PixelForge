use crate::{NormalizedRect, PfError, PfResult};

/// 整数像素矩形，右边界和下边界以 `x + width` / `y + height` 表示。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl PixelRect {
    /// 将归一化矩形映射为实际像素覆盖范围。
    ///
    /// 左/上边界向下取整，右/下边界向上取整，并裁剪到画布内。该函数是
    /// 裁剪、打码保护判定和坐标重映射的唯一口径，避免不同模块因浮点
    /// 取整方式不同而漏掉同一像素。
    ///
    /// # 参数
    /// - `rect`：合法的 0..=1 归一化矩形。
    /// - `canvas_width` / `canvas_height`：当前图像尺寸。
    ///
    /// # 返回
    /// 非空的整数像素矩形。
    ///
    /// # 异常
    /// 输入无效、画布为零或映射结果为空时返回 [`PfError::InvalidInput`]。
    pub fn from_normalized(
        rect: NormalizedRect,
        canvas_width: u32,
        canvas_height: u32,
    ) -> PfResult<Self> {
        if !rect.is_valid() || canvas_width == 0 || canvas_height == 0 {
            return Err(PfError::InvalidInput("归一化区域或画布尺寸无效".into()));
        }
        let x = (rect.x * canvas_width as f32).floor() as u32;
        let y = (rect.y * canvas_height as f32).floor() as u32;
        let right = ((rect.x + rect.width) * canvas_width as f32).ceil() as u32;
        let bottom = ((rect.y + rect.height) * canvas_height as f32).ceil() as u32;
        let right = right.min(canvas_width);
        let bottom = bottom.min(canvas_height);
        if x >= right || y >= bottom {
            return Err(PfError::InvalidInput("区域映射后为空".into()));
        }
        Ok(Self { x, y, width: right - x, height: bottom - y })
    }

    /// 将当前整数像素边界转换为合法的归一化矩形。
    ///
    /// # 参数
    /// - `canvas_width` / `canvas_height`：该像素矩形所属画布的尺寸。
    ///
    /// # 返回
    /// 右/下边界钳制到 `0..=1` 的归一化矩形。
    ///
    /// # 异常
    /// 画布为零、矩形为空或超出画布时返回 [`PfError::InvalidInput`]。
    /// 调用方应保留原始 [`PixelRect`]，避免再次量化时扩大保护范围。
    pub fn to_normalized(
        self,
        canvas_width: u32,
        canvas_height: u32,
    ) -> PfResult<NormalizedRect> {
        if canvas_width == 0
            || canvas_height == 0
            || self.width == 0
            || self.height == 0
            || self.x >= canvas_width
            || self.y >= canvas_height
            || self.x.saturating_add(self.width) > canvas_width
            || self.y.saturating_add(self.height) > canvas_height
        {
            return Err(PfError::InvalidInput("整数像素矩形超出画布或为空".into()));
        }
        let x = self.x as f32 / canvas_width as f32;
        let y = self.y as f32 / canvas_height as f32;
        let right = (self.x + self.width) as f32 / canvas_width as f32;
        let bottom = (self.y + self.height) as f32 / canvas_height as f32;
        let rect = NormalizedRect {
            x,
            y,
            width: (right - x).min(1.0 - x),
            height: (bottom - y).min(1.0 - y),
        };
        if rect.is_valid() {
            Ok(rect)
        } else {
            Err(PfError::InvalidInput("像素矩形转换后无效".into()))
        }
    }

    /// 返回两个像素矩形的交集；没有实际重叠像素时返回 `None`。
    pub fn intersection(self, other: Self) -> Option<Self> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        if left >= right || top >= bottom {
            None
        } else {
            Some(Self { x: left, y: top, width: right - left, height: bottom - top })
        }
    }
}

/// 能力层共用的 8 位 RGBA 像素缓冲区。
///
/// 该类型不持有文件路径、会话状态或原图副本，因此编解码与图像变换可以
/// 独立测试，并避免 pf-codec 与 pf-image 两个能力层 crate 相互依赖。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl PixelImage {
    /**
     * 从紧密排列的 RGBA 字节创建图像。
     *
     * # 参数
     * - `width` / `height`：图像宽高，必须大于零。
     * - `rgba`：长度必须恰好为 `width * height * 4` 的像素数据。
     *
     * # 返回
     * 校验成功后的 [`PixelImage`]。
     *
     * # 异常
     * 尺寸为零、乘法溢出或缓冲区长度不匹配时返回
     * [`PfError::InvalidInput`]。
     */
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> PfResult<Self> {
        if width == 0 || height == 0 {
            return Err(PfError::InvalidInput("图像宽高必须大于零".into()));
        }
        let expected = (width as u64)
            .checked_mul(height as u64)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| PfError::InvalidInput("图像尺寸溢出".into()))?;
        if expected > usize::MAX as u64 || rgba.len() as u64 != expected {
            return Err(PfError::InvalidInput(format!(
                "RGBA 缓冲区长度应为 {expected}，实际为 {}",
                rgba.len()
            )));
        }
        Ok(Self { width, height, rgba })
    }

    /// 返回图像宽度（像素）。
    pub fn width(&self) -> u32 {
        self.width
    }

    /// 返回图像高度（像素）。
    pub fn height(&self) -> u32 {
        self.height
    }

    /// 返回紧密排列的 RGBA 字节切片。
    pub fn as_rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// 返回可变的 RGBA 字节切片；仅供已经完成区域校验的像素算法使用。
    pub fn as_rgba_mut(&mut self) -> &mut [u8] {
        &mut self.rgba
    }

    /// 读取指定像素的 RGBA 值；越界时返回 `None`。
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = self.offset(x, y);
        Some([
            self.rgba[offset],
            self.rgba[offset + 1],
            self.rgba[offset + 2],
            self.rgba[offset + 3],
        ])
    }

    /// 覆盖指定像素。
    ///
    /// 与 [`PixelImage::pixel`] 不同，此方法不返回 `Option`，用于算法内层循环
    /// 减少重复边界检查；调用方必须保证 `x < width` 且 `y < height`。
    ///
    /// # 异常
    /// 坐标越界时可能因缓冲区索引失败而 panic，不会造成内存安全问题。
    pub fn set_pixel_unchecked(&mut self, x: u32, y: u32, pixel: [u8; 4]) {
        let offset = self.offset(x, y);
        self.rgba[offset..offset + 4].copy_from_slice(&pixel);
    }

    fn offset(&self, x: u32, y: u32) -> usize {
        (y as usize * self.width as usize + x as usize) * 4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_buffer() {
        assert!(PixelImage::from_rgba(0, 1, Vec::new()).is_err());
        assert!(PixelImage::from_rgba(2, 2, vec![0; 15]).is_err());
        assert!(PixelImage::from_rgba(2, 2, vec![0; 16]).is_ok());
    }

    #[test]
    fn pixel_access_uses_rgba_order() {
        let mut image = PixelImage::from_rgba(1, 1, vec![1, 2, 3, 4]).unwrap();
        assert_eq!(image.pixel(0, 0), Some([1, 2, 3, 4]));
        assert_eq!(image.pixel(1, 0), None);
        image.set_pixel_unchecked(0, 0, [9, 8, 7, 6]);
        assert_eq!(image.pixel(0, 0), Some([9, 8, 7, 6]));
    }
}
