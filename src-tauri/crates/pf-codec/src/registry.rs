use pf_core::{ImageFormat, PfError, PfResult};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatCapability {
    pub read: bool,
    pub write: bool,
    pub note: &'static str,
}

pub trait Decoder: Send + Sync {
    fn name(&self) -> &'static str;
    fn formats(&self) -> &[ImageFormat];
    fn decode_meta(&self, path: &Path) -> PfResult<(u32, u32)>;
}

struct FastDecoder;

impl Decoder for FastDecoder {
    fn name(&self) -> &'static str {
        "builtin-fast"
    }

    fn formats(&self) -> &[ImageFormat] {
        &[
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Webp,
            ImageFormat::Gif,
            ImageFormat::Bmp,
            ImageFormat::Tiff,
            ImageFormat::Ico,
            ImageFormat::Apng,
        ]
    }

    fn decode_meta(&self, path: &Path) -> PfResult<(u32, u32)> {
        let (_, image) = crate::fast::decode_path(path)?;
        Ok((image.width(), image.height()))
    }
}

pub struct CodecRegistry {
    decoders: Vec<Box<dyn Decoder>>,
    capabilities: HashMap<ImageFormat, FormatCapability>,
}

impl Default for CodecRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl CodecRegistry {
    pub fn new() -> Self {
        let mut capabilities = HashMap::new();
        // 可写标记只代表当前版本已接通的编码器；其余格式按开发阶段逐步开放。
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Webp,
            ImageFormat::Bmp,
        ] {
            capabilities.insert(format, FormatCapability { read: true, write: true, note: "内置快速通道" });
        }
        for format in [ImageFormat::Tiff, ImageFormat::Gif, ImageFormat::Ico, ImageFormat::Apng] {
            capabilities.insert(format, FormatCapability { read: true, write: false, note: "首帧解码与原生保护标记已接入；动画/静态编码待后续任务" });
        }
        for format in [
            ImageFormat::Avif,
            ImageFormat::Heic,
            ImageFormat::Jxl,
            ImageFormat::Jp2,
            ImageFormat::Svg,
        ] {
            capabilities.insert(format, FormatCapability { read: false, write: false, note: "扩展解码器待接入" });
        }
        for format in [ImageFormat::Pdf, ImageFormat::Raw] {
            capabilities.insert(format, FormatCapability { read: true, write: false, note: "PDF 仅选页转图 / RAW 走 libraw" });
        }
        capabilities.insert(ImageFormat::Unknown, FormatCapability { read: false, write: false, note: "未识别" });

        let mut registry = Self { decoders: Vec::new(), capabilities };
        registry.register(Box::new(FastDecoder));
        registry
    }

    /// 插件化扩展点：新增解码器只需注册，无需改动上层。
    pub fn register(&mut self, decoder: Box<dyn Decoder>) {
        for format in decoder.formats() {
            self.capabilities
                .entry(*format)
                .and_modify(|cap| cap.read = true)
                .or_insert(FormatCapability { read: true, write: false, note: decoder.name() });
        }
        self.decoders.push(decoder);
    }

    pub fn capability(&self, format: ImageFormat) -> Option<FormatCapability> {
        self.capabilities.get(&format).copied()
    }

    pub fn can_write(&self, format: ImageFormat) -> bool {
        self.capability(format).map(|cap| cap.write).unwrap_or(false)
    }

    /// SDD 5.1 解码决策树：快速通道 → 扩展注册表 → 长尾兜底。
    ///
    /// 当前 `builtin-fast` 解码器直接完整解码首帧，因此返回的是实际像素尺寸；
    /// 扩展格式未注册时携带能力矩阵中的解码器名称，而不是笼统“不支持”。
    pub fn decode_meta(&self, path: &Path) -> PfResult<(u32, u32)> {
        let format = ImageFormat::from_extension(
            path.extension().and_then(|ext| ext.to_str()).unwrap_or(""),
        );
        if format == ImageFormat::Unknown {
            return Err(PfError::UnsupportedFormat(format!("{:?}", path.file_name())));
        }
        let cap = self.capability(format).ok_or_else(|| {
            PfError::DecoderMissing(format!("{format:?}"))
        })?;
        self.decoders
            .iter()
            .find(|d| d.formats().contains(&format))
            .ok_or_else(|| PfError::DecoderMissing(format!("{}（{format:?}）", cap.note)))
            .and_then(|decoder| decoder.decode_meta(path))
    }

    pub fn decoder_names(&self) -> Vec<&'static str> {
        self.decoders.iter().map(|d| d.name()).collect()
    }
}

fn be_u32(buf: &[u8], offset: usize) -> Option<u32> {
    let bytes = buf.get(offset..offset + 4)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn le_u32(buf: &[u8], offset: usize) -> Option<u32> {
    let bytes = buf.get(offset..offset + 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn png_dimensions(buf: &[u8]) -> PfResult<(u32, u32)> {
    if !buf.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(PfError::InvalidInput("PNG 签名无效".into()));
    }
    let width = be_u32(buf, 16).ok_or_else(|| PfError::InvalidInput("PNG 头截断".into()))?;
    let height = be_u32(buf, 20).ok_or_else(|| PfError::InvalidInput("PNG 头截断".into()))?;
    Ok((width, height))
}

fn gif_dimensions(buf: &[u8]) -> PfResult<(u32, u32)> {
    if !buf.starts_with(b"GIF8") {
        return Err(PfError::InvalidInput("GIF 签名无效".into()));
    }
    let width = u16::from_le_bytes([buf[6], buf[7]]) as u32;
    let height = u16::from_le_bytes([buf[8], buf[9]]) as u32;
    Ok((width, height))
}

fn bmp_dimensions(buf: &[u8]) -> PfResult<(u32, u32)> {
    if !buf.starts_with(b"BM") {
        return Err(PfError::InvalidInput("BMP 签名无效".into()));
    }
    let width = le_u32(buf, 18).ok_or_else(|| PfError::InvalidInput("BMP 头截断".into()))?;
    let height = le_u32(buf, 22).ok_or_else(|| PfError::InvalidInput("BMP 头截断".into()))?;
    Ok((width, height))
}

fn webp_dimensions(buf: &[u8]) -> PfResult<(u32, u32)> {
    if buf.len() < 30 || !buf.starts_with(b"RIFF") || buf.get(8..12) != Some(&b"WEBP"[..]) {
        return Err(PfError::InvalidInput("WebP 签名无效".into()));
    }
    match &buf[12..16] {
        [b'V', b'P', b'8', b'X'] => {
            let width = u32::from_le_bytes([buf[24], buf[25], buf[26], 0]) + 1;
            let height = u32::from_le_bytes([buf[27], buf[28], buf[29], 0]) + 1;
            Ok((width, height))
        }
        [b'V', b'P', b'8', b' '] => {
            let width = u16::from_le_bytes([buf[26], buf[27]]) as u32 & 0x3fff;
            let height = u16::from_le_bytes([buf[28], buf[29]]) as u32 & 0x3fff;
            Ok((width, height))
        }
        _ => Err(PfError::DecoderMissing("WebP VP8L 解码器".into())),
    }
}

fn jpeg_dimensions(buf: &[u8]) -> PfResult<(u32, u32)> {
    if buf.len() < 4 || buf[0] != 0xff || buf[1] != 0xd8 {
        return Err(PfError::InvalidInput("JPEG 签名无效".into()));
    }
    let mut i = 2usize;
    while i + 3 < buf.len() {
        if buf[i] != 0xff {
            i += 1;
            continue;
        }
        let marker = buf[i + 1];
        if matches!(marker, 0xd8 | 0xd9 | 0x01 | 0xd0..=0xd7) {
            i += 2;
            continue;
        }
        let len = u16::from_be_bytes([buf[i + 2], buf[i + 3]]) as usize;
        if len < 2 || i + 2 + len > buf.len() {
            break;
        }
        let is_sof = (0xc0..=0xcf).contains(&marker)
            && !matches!(marker, 0xc4 | 0xc8 | 0xcc);
        if is_sof {
            let height = u16::from_be_bytes([buf[i + 5], buf[i + 6]]) as u32;
            let width = u16::from_be_bytes([buf[i + 7], buf[i + 8]]) as u32;
            return Ok((width, height));
        }
        i += 2 + len;
    }
    Err(PfError::InvalidInput("未找到 JPEG SOF 标记".into()))
}

/// 仅读取文件头，不做像素解码；用于 P0 阶段建立 ImageDoc 元信息。
pub fn probe_dimensions(path: &Path) -> PfResult<(ImageFormat, u32, u32)> {
    let format = ImageFormat::from_extension(
        path.extension().and_then(|ext| ext.to_str()).unwrap_or(""),
    );
    if format == ImageFormat::Unknown {
        return Err(PfError::UnsupportedFormat(format!("{:?}", path.file_name())));
    }
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 262_144];
    let read = file.read(&mut buf)?;
    let buf = &buf[..read];
    let (width, height) = match format {
        ImageFormat::Png => png_dimensions(buf)?,
        ImageFormat::Jpeg => jpeg_dimensions(buf)?,
        ImageFormat::Gif | ImageFormat::Apng => gif_dimensions(buf)?,
        ImageFormat::Bmp => bmp_dimensions(buf)?,
        ImageFormat::Webp => webp_dimensions(buf)?,
        // 扩展格式在 P0 阶段由注册表占位，实际解码在 P2 接入。
        _ => (0, 0),
    };
    Ok((format, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_header_probe() {
        let mut buf = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
        buf.extend_from_slice(&[0, 0, 0, 13]);
        buf.extend_from_slice(b"IHDR");
        buf.extend_from_slice(&1920u32.to_be_bytes());
        buf.extend_from_slice(&1080u32.to_be_bytes());
        assert_eq!(png_dimensions(&buf).unwrap(), (1920, 1080));
    }

    #[test]
    fn pdf_is_read_only() {
        let registry = CodecRegistry::new();
        let cap = registry.capability(ImageFormat::Pdf).unwrap();
        assert!(cap.read);
        assert!(!cap.write);
    }

    #[test]
    fn extension_formats_do_not_depend_on_each_other() {
        let registry = CodecRegistry::new();
        assert_eq!(registry.decoder_names(), vec!["builtin-fast"]);
    }
}
