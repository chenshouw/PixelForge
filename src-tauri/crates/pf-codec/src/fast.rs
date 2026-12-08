//! image crate 快速通道：负责常见格式的首帧解码与静态图编码。

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageEncoder, ImageFormat as ImageCrateFormat, RgbaImage};
use pf_core::{ImageFormat, PfError, PfResult, PixelImage};
use std::fs::File;
use std::io::{BufWriter, Cursor, Write};
use std::path::{Path, PathBuf};

/// 编码参数。`quality` 对 PNG 忽略，对 JPEG/WebP 使用 1..=100。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EncodeOptions {
    pub quality: u8,
    /// JPEG 遇到透明像素时使用的底色，RGBA 顺序。
    pub matte: [u8; 4],
}

impl Default for EncodeOptions {
    fn default() -> Self {
        Self { quality: 90, matte: [255, 255, 255, 255] }
    }
}

/// 判断当前快速通道是否真正支持解码该格式。
pub fn supports_decode(format: ImageFormat) -> bool {
    matches!(
        format,
        ImageFormat::Png
            | ImageFormat::Apng
            | ImageFormat::Jpeg
            | ImageFormat::Webp
            | ImageFormat::Gif
            | ImageFormat::Bmp
            | ImageFormat::Tiff
            | ImageFormat::Ico
    )
}

/// 判断当前快速通道是否支持编码该格式。
pub fn supports_encode(format: ImageFormat) -> bool {
    matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Webp | ImageFormat::Bmp)
}

fn map_image_error(error: image::ImageError, format: ImageFormat) -> PfError {
    match error {
        image::ImageError::Unsupported(_) => {
            PfError::DecoderMissing(format!("{format:?} 快速通道编码器"))
        }
        other => PfError::InvalidInput(format!("图像解码/编码失败：{other}")),
    }
}

/// 从文件完整解码首帧为 RGBA。
///
/// # 参数
/// - `path`：待读取的图片路径。
///
/// # 返回
/// 解码后的统一 RGBA 图像。
///
/// # 异常
/// 文件不存在返回 [`PfError::IoError`]；格式未接入或数据损坏分别返回
/// [`PfError::DecoderMissing`] / [`PfError::InvalidInput`]。
pub fn decode_path(path: &Path) -> PfResult<(ImageFormat, PixelImage)> {
    let format = ImageFormat::from_extension(
        path.extension().and_then(|value| value.to_str()).unwrap_or(""),
    );
    let bytes = std::fs::read(path)?;
    decode_bytes_auto(&bytes, format)
}

/// 按文件签名自动识别格式并完整解码首帧。
///
/// # 参数
/// - `bytes`：完整图片字节。
/// - `fallback`：签名无法识别时使用的格式提示（通常来自扩展名）。
///
/// # 返回
/// 探测到的实际格式及 RGBA 图像；签名可纠正错误扩展名。
///
/// # 异常
/// 不支持的格式返回 `DecoderMissing`，损坏数据返回 `InvalidInput`。
pub fn decode_bytes_auto(bytes: &[u8], fallback: ImageFormat) -> PfResult<(ImageFormat, PixelImage)> {
    // 扩展名只作为初始提示；image 的签名探测可纠正改名图片，并允许未知扩展名
    // 的常见格式文件被打开。无法识别签名时仍按扩展名给出明确的解码器错误。
    let detected = image::guess_format(bytes)
        .ok()
        .and_then(from_image_format)
        .unwrap_or(fallback);
    let detected = if detected == ImageFormat::Png && crate::metadata::is_apng(bytes)? {
        ImageFormat::Apng
    } else {
        detected
    };
    if !supports_decode(detected) {
        return Err(PfError::DecoderMissing(format!(
            "{detected:?}；当前版本仅支持 PNG/JPEG/WebP/GIF/BMP/TIFF/ICO"
        )));
    }
    decode_bytes(bytes, detected)
}

fn from_image_format(format: ImageCrateFormat) -> Option<ImageFormat> {
    match format {
        ImageCrateFormat::Png => Some(ImageFormat::Png),
        ImageCrateFormat::Jpeg => Some(ImageFormat::Jpeg),
        ImageCrateFormat::WebP => Some(ImageFormat::Webp),
        ImageCrateFormat::Gif => Some(ImageFormat::Gif),
        ImageCrateFormat::Bmp => Some(ImageFormat::Bmp),
        ImageCrateFormat::Tiff => Some(ImageFormat::Tiff),
        ImageCrateFormat::Ico => Some(ImageFormat::Ico),
        _ => None,
    }
}

/// 从内存字节解码首帧。
///
/// # 参数
/// - `bytes`：完整图片文件字节。
/// - `format`：调用方根据扩展名或文件头得到的格式提示。
///
/// # 返回
/// 实际格式（当前与提示一致）及 RGBA 图像。
///
/// # 异常
/// 数据截断、签名错误或不支持的格式会返回明确错误。
pub fn decode_bytes(bytes: &[u8], format: ImageFormat) -> PfResult<(ImageFormat, PixelImage)> {
    if !supports_decode(format) {
        return Err(PfError::DecoderMissing(format!("{format:?} 解码器")));
    }
    let image = image::load_from_memory_with_format(bytes, to_image_format(format)?)
        .map_err(|error| map_image_error(error, format))?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok((format, PixelImage::from_rgba(width, height, rgba.into_raw())?))
}

fn to_image_format(format: ImageFormat) -> PfResult<ImageCrateFormat> {
    match format {
        ImageFormat::Png | ImageFormat::Apng => Ok(ImageCrateFormat::Png),
        ImageFormat::Jpeg => Ok(ImageCrateFormat::Jpeg),
        ImageFormat::Webp => Ok(ImageCrateFormat::WebP),
        ImageFormat::Gif => Ok(ImageCrateFormat::Gif),
        ImageFormat::Bmp => Ok(ImageCrateFormat::Bmp),
        ImageFormat::Tiff => Ok(ImageCrateFormat::Tiff),
        ImageFormat::Ico => Ok(ImageCrateFormat::Ico),
        _ => Err(PfError::DecoderMissing(format!("{format:?} 快速通道"))),
    }
}

fn flatten_alpha(image: &PixelImage, matte: [u8; 4]) -> RgbaImage {
    let mut output = Vec::with_capacity(image.as_rgba().len());
    for pixel in image.as_rgba().chunks_exact(4) {
        let alpha = pixel[3] as u16;
        let inverse = 255 - alpha;
        let composite = |channel: usize| {
            ((pixel[channel] as u16 * alpha + matte[channel] as u16 * inverse + 127) / 255)
                as u8
        };
        output.extend_from_slice(&[composite(0), composite(1), composite(2), 255]);
    }
    RgbaImage::from_raw(image.width(), image.height(), output)
        .expect("RGBA 缓冲区长度已在 PixelImage 中校验")
}

/// 将图像编码到内存。
///
/// # 参数
/// - `image`：待编码的 RGBA 图像。
/// - `format`：目标格式，目前支持 PNG/JPEG/WebP/BMP。
/// - `options`：质量与 JPEG 透明铺底参数。
///
/// # 返回
/// 完整编码文件字节。
///
/// # 异常
/// 不支持的目标格式返回 [`PfError::UnsupportedFormat`]；编码失败返回
/// [`PfError::InvalidInput`]。
pub fn encode_memory(
    image: &PixelImage,
    format: ImageFormat,
    options: EncodeOptions,
) -> PfResult<Vec<u8>> {
    if !supports_encode(format) {
        return Err(PfError::UnsupportedFormat(format!("{format:?} 暂不支持写入")));
    }
    let mut buffer = Cursor::new(Vec::new());
    let rgba = RgbaImage::from_raw(
        image.width(),
        image.height(),
        image.as_rgba().to_vec(),
    )
    .expect("RGBA 缓冲区长度已在 PixelImage 中校验");

    match format {
        ImageFormat::Jpeg => {
            let flattened = flatten_alpha(image, options.matte);
            let mut encoder = JpegEncoder::new_with_quality(&mut buffer, options.quality.clamp(1, 100));
            encoder
                .encode_image(&DynamicImage::ImageRgba8(flattened))
                .map_err(|error| map_image_error(error, format))?;
        }
        ImageFormat::Webp => {
            // image 0.25 的内置 WebP 编码器仅支持无损；这里通过 libwebp
            // 保留 PRD 要求的有损质量参数，避免 quality 被静默忽略。
            let encoded = webp::Encoder::from_rgba(
                image.as_rgba(),
                image.width(),
                image.height(),
            )
            .encode(options.quality.clamp(1, 100) as f32);
            buffer.write_all(&encoded)?;
        }
        ImageFormat::Png => {
            let encoder = image::codecs::png::PngEncoder::new(&mut buffer);
            encoder
                .write_image(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                    image::ExtendedColorType::Rgba8,
                )
                .map_err(|error| map_image_error(error, format))?;
        }
        ImageFormat::Bmp => {
            DynamicImage::ImageRgba8(rgba)
                .write_to(&mut buffer, ImageCrateFormat::Bmp)
                .map_err(|error| map_image_error(error, format))?;
        }
        _ => unreachable!("supports_encode 已过滤"),
    }
    Ok(buffer.into_inner())
}

/// 原子写入图片文件。
///
/// 临时文件位于目标同目录，命名为 `.{文件名}.{进程ID}.tmp`。编码字节先完整
/// 写入临时文件并同步，再替换目标；失败时尝试删除临时文件，避免半成品。
///
/// # 参数
/// - `destination`：目标文件路径；其父目录必须存在。
/// - `bytes`：已经完整编码的文件内容。
/// - `source_path`：可选源图路径；与目标相同时拒绝覆盖。
///
/// # 返回
/// 规范化前的目标路径 [`PathBuf`]。
///
/// # 异常
/// 目标等于源文件、目录无效、写入/同步/重命名失败时返回 [`PfError`]。
pub fn write_atomic(
    destination: &Path,
    bytes: &[u8],
    source_path: Option<&Path>,
) -> PfResult<PathBuf> {
    if destination.as_os_str().is_empty() {
        return Err(PfError::InvalidInput("输出路径不能为空".into()));
    }
    if let Some(source) = source_path {
        if paths_equivalent(destination, source) {
            return Err(PfError::InvalidInput("为保护原图，导出路径不能覆盖源文件".into()));
        }
    }
    let parent = destination.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(PfError::InvalidInput(format!("输出目录不存在：{}", parent.display())));
    }
    let file_name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| PfError::InvalidInput("输出文件名无效".into()))?;
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temp_path = parent.join(format!(
        ".{file_name}.{}.{unique}.tmp",
        std::process::id()
    ));

    let result = (|| -> PfResult<()> {
        let mut file = BufWriter::new(File::create(&temp_path)?);
        file.write_all(bytes)?;
        file.flush()?;
        file.get_ref().sync_all()?;
        drop(file);
        std::fs::rename(&temp_path, destination)?;
        Ok(())
    })();

    if result.is_err() {
        let _ = std::fs::remove_file(&temp_path);
    }
    result?;
    Ok(destination.to_path_buf())
}

/// 判断两个路径是否指向同一位置。
///
/// 优先使用规范化后的真实路径；文件尚不存在时退化为绝对路径比较。
/// 用于同时保护源图片和源侧车不被导出覆盖。
pub fn paths_equivalent(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => {
            let absolute_a = if a.is_absolute() { a.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(a) };
            let absolute_b = if b.is_absolute() { b.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(b) };
            absolute_a == absolute_b
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PixelImage {
        PixelImage::from_rgba(
            2,
            1,
            vec![255, 0, 0, 255, 0, 255, 0, 128],
        )
        .unwrap()
    }

    #[test]
    fn png_and_jpeg_roundtrip() {
        let image = sample();
        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            let bytes = encode_memory(&image, format, EncodeOptions::default()).unwrap();
            let (_, decoded) = decode_bytes(&bytes, format).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (2, 1));
        }
    }

    #[test]
    fn webp_roundtrip() {
        let bytes = encode_memory(&sample(), ImageFormat::Webp, EncodeOptions::default()).unwrap();
        let (_, decoded) = decode_bytes(&bytes, ImageFormat::Webp).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (2, 1));
    }

    #[test]
    fn invalid_bytes_are_rejected() {
        assert!(matches!(
            decode_bytes(b"not an image", ImageFormat::Png),
            Err(PfError::InvalidInput(_))
        ));
        assert!(matches!(
            decode_bytes(b"x", ImageFormat::Heic),
            Err(PfError::DecoderMissing(_))
        ));
    }

    #[test]
    fn atomic_write_blocks_source_overwrite_and_cleans_temp() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.png");
        std::fs::write(&source, b"original").unwrap();
        assert!(write_atomic(&source, b"changed", Some(&source)).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"original");

        let output = temp.path().join("out.png");
        write_atomic(&output, b"result", Some(&source)).unwrap();
        assert_eq!(std::fs::read(&output).unwrap(), b"result");
        let leftovers = std::fs::read_dir(temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(leftovers, 0);
    }
}
