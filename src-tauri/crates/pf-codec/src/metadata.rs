//! PNG/JPEG/WebP 私有保护元数据的字节级读写。
//!
//! 这里只插入/提取 PixelForge 自己的小块，不解析或复制源图 EXIF、GPS 和
//! 用户 XMP。标记损坏与“没有标记”通过 `Ok(None)` / `Err` 明确区分。

use crate::protection::{ProtectedPayload, MAX_PAYLOAD_BYTES, PNG_KEYWORD, XMP_TAG_NAME};
use pf_core::{ImageFormat, PfError, PfResult};

const XMP_HEADER: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const XMP_NAMESPACE: &str = "https://pixelforge.local/protected/1/";

fn invalid(message: impl Into<String>) -> PfError {
    PfError::InvalidInput(message.into())
}

fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?))
}

fn chunk(chunk_type: &[u8], data: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(12 + data.len());
    output.extend_from_slice(&(data.len() as u32).to_be_bytes());
    output.extend_from_slice(chunk_type);
    output.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    output.extend_from_slice(&crc32fast::hash(&crc_input).to_be_bytes());
    output
}

/// 向 PNG 字节插入私有 tEXt 块。
///
/// # 参数
/// - `png`：已编码的完整 PNG 字节。
/// - `payload`：待写入的合法标记。
///
/// # 返回
/// 在 IHDR 后、IDAT 前插入标记块的新 PNG 字节。
///
/// # 异常
/// PNG 签名缺失、IHDR 被截断或标记过大时返回 [`PfError::InvalidInput`]。
pub fn embed_png(png: &[u8], payload: &ProtectedPayload) -> PfResult<Vec<u8>> {
    payload.validate()?;
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(invalid("PNG 签名无效，无法写入保护标记"));
    }
    let ihdr_length = be_u32(png, 8).ok_or_else(|| invalid("PNG IHDR 长度缺失"))? as usize;
    let first_chunk_end = 8usize
        .checked_add(12)
        .and_then(|value| value.checked_add(ihdr_length))
        .ok_or_else(|| invalid("PNG IHDR 长度溢出"))?;
    if png.len() < first_chunk_end || png.get(12..16) != Some(b"IHDR") {
        return Err(invalid("PNG IHDR 不完整"));
    }
    let json = payload.to_json()?;
    let mut text = Vec::with_capacity(PNG_KEYWORD.len() + 1 + json.len());
    text.extend_from_slice(PNG_KEYWORD.as_bytes());
    text.push(0);
    text.extend_from_slice(&json);
    if text.len() > u32::MAX as usize {
        return Err(invalid("PNG tEXt 块过大"));
    }
    let mut output = Vec::with_capacity(png.len() + text.len() + 12);
    output.extend_from_slice(&png[..first_chunk_end]);
    output.extend_from_slice(&chunk(b"tEXt", &text));
    output.extend_from_slice(&png[first_chunk_end..]);
    Ok(output)
}

/// 扫描 PNG/APNG 的全部 chunk，并对每个块调用回调。
///
/// 回调参数为 `(chunk_type, chunk_data)`。该函数只验证长度和边界，不验证
/// CRC；保护标记损坏与图片像素数据损坏应分别处理。
pub(crate) fn walk_png_chunks(
    png: &[u8],
    mut visit: impl FnMut(&[u8], &[u8]) -> PfResult<()>,
) -> PfResult<()> {
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(());
    }
    let mut offset = 8usize;
    let mut saw_iend = false;
    while offset + 12 <= png.len() {
        let length = be_u32(png, offset).unwrap_or(0) as usize;
        let kind_start = offset + 4;
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(length)
            .ok_or_else(|| invalid("PNG chunk 长度溢出"))?;
        let chunk_end = data_end
            .checked_add(4)
            .ok_or_else(|| invalid("PNG chunk 长度溢出"))?;
        if chunk_end > png.len() || kind_start + 4 > data_start {
            return Err(invalid("PNG 块被截断，无法探测保护标记"));
        }
        let kind = &png[kind_start..kind_start + 4];
        let data = &png[data_start..data_end];
        visit(kind, data)?;
        if kind == b"IEND" {
            saw_iend = true;
            break;
        }
        offset = chunk_end;
    }
    if !saw_iend && offset != png.len() {
        return Err(invalid("PNG 未在预期位置结束，无法完整探测保护标记"));
    }
    Ok(())
}

/// 判断 PNG 字节是否含 APNG 动画控制块 `acTL`。
///
/// 普通 PNG 返回 false；chunk 截断时返回错误，由打开流程决定是否阻止解码。
pub fn is_apng(bytes: &[u8]) -> PfResult<bool> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(false);
    }
    let mut animated = false;
    walk_png_chunks(bytes, |kind, _| {
        if kind == b"acTL" {
            animated = true;
        }
        Ok(())
    })?;
    Ok(animated)
}

fn extract_png(png: &[u8]) -> PfResult<Option<ProtectedPayload>> {
    let mut found = None;
    walk_png_chunks(png, |kind, data| {
        if kind == b"tEXt" {
            if let Some(separator) = data.iter().position(|byte| *byte == 0) {
                if &data[..separator] == PNG_KEYWORD.as_bytes() {
                    if found.is_some() {
                        return Err(invalid("PNG 含多个重复保护标记块"));
                    }
                    let json = &data[separator + 1..];
                    found = Some(ProtectedPayload::from_json(json)?);
                }
            }
        }
        Ok(())
    })?;
    Ok(found)
}

fn xmp_packet(json: &[u8]) -> PfResult<Vec<u8>> {
    let json_text = std::str::from_utf8(json).map_err(|_| invalid("标记 JSON 不是 UTF-8"))?;
    // JSON 中的引号在 XML 属性里转义；区域只含数字，应用版本也限制长度，
    // 这里仍执行完整转义，避免未来字段扩展破坏 XMP。
    let escaped = json_text
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let xml = format!(
        concat!(
            "<?xpacket begin=\"\u{FEFF}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n",
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n",
            " <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n",
            "  <rdf:Description rdf:about=\"\" xmlns:pixelforge=\"{}\" {}=\"{}\"/>\n",
            " </rdf:RDF>\n",
            "</x:xmpmeta>\n",
            "<?xpacket end=\"w\"?>"
        ),
        XMP_NAMESPACE, XMP_TAG_NAME, escaped
    );
    Ok(xml.into_bytes())
}

fn xmp_from_payload(payload: &ProtectedPayload) -> PfResult<Vec<u8>> {
    let mut data = XMP_HEADER.to_vec();
    data.extend_from_slice(&xmp_packet(&payload.to_json()?)?);
    if data.len() > u32::MAX as usize {
        return Err(invalid("XMP 数据包过大"));
    }
    Ok(data)
}

pub(crate) fn parse_xmp_for_protection(packet: &[u8]) -> PfResult<Option<ProtectedPayload>> {
    parse_xmp_packet(packet)
}

pub(crate) fn xmp_xml(payload: &ProtectedPayload) -> PfResult<Vec<u8>> {
    xmp_packet(&payload.to_json()?)
}

fn parse_xmp_packet(packet: &[u8]) -> PfResult<Option<ProtectedPayload>> {
    let text = std::str::from_utf8(packet)
        .map_err(|_| invalid("XMP 不是 UTF-8"))?;
    let marker = format!("{XMP_TAG_NAME}=\"");
    let Some(start) = text.find(&marker) else {
        return Ok(None);
    };
    let value_start = start + marker.len();
    let rest = text.get(value_start..).ok_or_else(|| invalid("XMP 标记起点无效"))?;
    let end = rest.find('"').ok_or_else(|| invalid("XMP 保护属性未结束"))?;
    let encoded = &rest[..end];
    let decoded = encoded
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    Ok(Some(ProtectedPayload::from_json(decoded.as_bytes())?))
}

fn embed_jpeg(jpeg: &[u8], payload: &ProtectedPayload) -> PfResult<Vec<u8>> {
    if jpeg.len() < 2 || jpeg[0] != 0xff || jpeg[1] != 0xd8 {
        return Err(invalid("JPEG SOI 签名无效"));
    }
    let xmp = xmp_from_payload(payload)?;
    if xmp.len() + 2 > u16::MAX as usize {
        return Err(invalid("JPEG XMP 段超过 64 KiB"));
    }
    let mut segment = vec![0xff, 0xe1];
    let length = (xmp.len() + 2) as u16;
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(&xmp);
    let mut output = Vec::with_capacity(jpeg.len() + segment.len());
    output.extend_from_slice(&jpeg[..2]);
    output.extend_from_slice(&segment);
    output.extend_from_slice(&jpeg[2..]);
    Ok(output)
}

fn extract_jpeg(jpeg: &[u8]) -> PfResult<Option<ProtectedPayload>> {
    if jpeg.len() < 4 || jpeg[0] != 0xff || jpeg[1] != 0xd8 {
        return Ok(None);
    }
    let mut offset = 2usize;
    let mut found = None;
    while offset + 4 <= jpeg.len() {
        if jpeg[offset] != 0xff {
            return Ok(found);
        }
        let marker = jpeg[offset + 1];
        if marker == 0xda || marker == 0xd9 {
            break;
        }
        if matches!(marker, 0x01 | 0xd0..=0xd7) {
            offset += 2;
            continue;
        }
        let length = be_u32(&[0, 0, jpeg[offset + 2], jpeg[offset + 3]], 0).unwrap_or(0) as usize;
        if length < 2 || offset + 2 + length > jpeg.len() {
            return Err(invalid("JPEG 段长度无效，无法探测保护标记"));
        }
        if marker == 0xe1 {
            let data = &jpeg[offset + 4..offset + 2 + length];
            if data.starts_with(XMP_HEADER) {
                if let Some(payload) = parse_xmp_packet(&data[XMP_HEADER.len()..])? {
                    if found.is_some() {
                        return Err(invalid("JPEG 含多个保护 XMP 段"));
                    }
                    found = Some(payload);
                }
            }
        }
        offset += 2 + length;
    }
    Ok(found)
}

fn riff_chunks(bytes: &[u8]) -> PfResult<Vec<(&[u8], &[u8])>> {
    if bytes.len() < 12 || !bytes.starts_with(b"RIFF") || bytes.get(8..12) != Some(b"WEBP") {
        return Ok(Vec::new());
    }
    let mut offset = 12usize;
    let mut chunks = Vec::new();
    while offset + 8 <= bytes.len() {
        let kind = &bytes[offset..offset + 4];
        let length = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let start = offset + 8;
        let end = start.saturating_add(length);
        let padded = end.saturating_add(length & 1);
        if end > bytes.len() || padded > bytes.len() {
            return Err(invalid("WebP chunk 被截断，无法探测保护标记"));
        }
        chunks.push((kind, &bytes[start..end]));
        offset = padded;
    }
    Ok(chunks)
}

fn embed_webp(webp: &[u8], payload: &ProtectedPayload) -> PfResult<Vec<u8>> {
    if webp.len() < 12 || !webp.starts_with(b"RIFF") || webp.get(8..12) != Some(b"WEBP") {
        return Err(invalid("WebP RIFF 签名无效"));
    }
    let xmp = xmp_from_payload(payload)?;
    if xmp.len() > u32::MAX as usize {
        return Err(invalid("WebP XMP 过大"));
    }
    let mut chunk = Vec::with_capacity(8 + xmp.len() + (xmp.len() & 1));
    chunk.extend_from_slice(b"XMP ");
    chunk.extend_from_slice(&(xmp.len() as u32).to_le_bytes());
    chunk.extend_from_slice(&xmp);
    if xmp.len() & 1 == 1 {
        chunk.push(0);
    }
    let mut output = Vec::with_capacity(webp.len() + chunk.len());
    output.extend_from_slice(&webp[..12]);
    output.extend_from_slice(&webp[12..]);
    output.extend_from_slice(&chunk);
    let riff_size = (output.len() - 8) as u32;
    output[4..8].copy_from_slice(&riff_size.to_le_bytes());
    Ok(output)
}

fn extract_webp(webp: &[u8]) -> PfResult<Option<ProtectedPayload>> {
    let mut found = None;
    for (kind, data) in riff_chunks(webp)? {
        if kind == b"XMP " && data.starts_with(XMP_HEADER) {
            if let Some(payload) = parse_xmp_packet(&data[XMP_HEADER.len()..])? {
                if found.is_some() {
                    return Err(invalid("WebP 含多个保护 XMP chunk"));
                }
                found = Some(payload);
            }
        }
    }
    Ok(found)
}

const GIF_XMP_ID: &[u8; 11] = b"XMP DataXMP";

fn gif_logical_screen_end(gif: &[u8]) -> PfResult<usize> {
    if gif.len() < 13 || !gif.starts_with(b"GIF87a") && !gif.starts_with(b"GIF89a") {
        return Err(invalid("GIF 逻辑屏幕头无效"));
    }
    let packed = gif[10];
    let global_table = packed & 0x80 != 0;
    let table_size = if global_table {
        3usize * (1usize << ((packed & 0x07) + 1))
    } else {
        0
    };
    13usize
        .checked_add(table_size)
        .filter(|end| *end <= gif.len())
        .ok_or_else(|| invalid("GIF 全局色表被截断"))
}

fn gif_xmp_extension(xmp: &[u8]) -> Vec<u8> {
    // XMP 在 GIF 中按 255 字节子块写入；与标准 XMP 应用扩展一致，
    // 不附加 GIF 阅读器用于兼容 Pascal 字符串的 257 字节 ramp。
    let mut out = Vec::with_capacity(xmp.len() + xmp.len() / 255 + 16);
    out.extend_from_slice(&[0x21, 0xff, 0x0b]);
    out.extend_from_slice(GIF_XMP_ID);
    for chunk in xmp.chunks(255) {
        out.push(chunk.len() as u8);
        out.extend_from_slice(chunk);
    }
    out.push(0);
    out
}

fn embed_gif(gif: &[u8], payload: &ProtectedPayload) -> PfResult<Vec<u8>> {
    let position = gif_logical_screen_end(gif)?;
    let xmp = xmp_xml(payload)?;
    let extension = gif_xmp_extension(&xmp);
    let mut output = Vec::with_capacity(gif.len() + extension.len());
    output.extend_from_slice(&gif[..position]);
    output.extend_from_slice(&extension);
    output.extend_from_slice(&gif[position..]);
    Ok(output)
}

fn extract_gif(gif: &[u8]) -> PfResult<Option<ProtectedPayload>> {
    let mut offset = gif_logical_screen_end(gif)?;
    let mut found = None;
    while offset < gif.len() {
        match gif[offset] {
            0x3b => break, // Trailer
            0x21 => {
                if offset + 2 > gif.len() {
                    return Err(invalid("GIF 扩展头被截断"));
                }
                let label = gif[offset + 1];
                let mut cursor = offset + 2;
                let mut xmp_data = Vec::new();
                let mut is_xmp = false;
                let mut first_block = true;
                loop {
                    if cursor >= gif.len() {
                        return Err(invalid("GIF 扩展子块未结束"));
                    }
                    let len = gif[cursor] as usize;
                    cursor += 1;
                    if len == 0 {
                        break;
                    }
                    let end = cursor
                        .checked_add(len)
                        .ok_or_else(|| invalid("GIF 子块长度溢出"))?;
                    if end > gif.len() {
                        return Err(invalid("GIF 扩展子块被截断"));
                    }
                    let data = &gif[cursor..end];
                    if first_block && label == 0xff {
                        is_xmp = data == GIF_XMP_ID;
                        if is_xmp && found.is_some() {
                            return Err(invalid("GIF 含多个 XMP 保护扩展"));
                        }
                        first_block = false;
                    } else if is_xmp {
                        if xmp_data.len() + data.len() > MAX_PAYLOAD_BYTES * 8 {
                            return Err(invalid("GIF XMP 数据过大"));
                        }
                        xmp_data.extend_from_slice(data);
                    }
                    cursor = end;
                }
                if is_xmp {
                    if let Some(payload) = parse_xmp_for_protection(&xmp_data)? {
                        found = Some(payload);
                    }
                }
                offset = cursor;
            }
            0x2c => {
                // 跳过图像描述符、局部色表和 LZW 最小代码长度，再跳过数据子块。
                let descriptor_end = offset
                    .checked_add(10)
                    .filter(|end| *end <= gif.len())
                    .ok_or_else(|| invalid("GIF 图像描述符被截断"))?;
                let packed = gif[offset + 9];
                let local_table = if packed & 0x80 != 0 {
                    3usize * (1usize << ((packed & 7) + 1))
                } else {
                    0
                };
                let mut cursor = descriptor_end
                    .checked_add(local_table)
                    .filter(|end| *end < gif.len())
                    .ok_or_else(|| invalid("GIF 局部色表或 LZW 数据被截断"))?;
                cursor += 1; // LZW minimum code size
                loop {
                    if cursor >= gif.len() {
                        return Err(invalid("GIF 图像数据子块未结束"));
                    }
                    let len = gif[cursor] as usize;
                    cursor += 1 + len;
                    if cursor > gif.len() {
                        return Err(invalid("GIF 图像数据子块被截断"));
                    }
                    if len == 0 {
                        break;
                    }
                }
                offset = cursor;
            }
            other => return Err(invalid(format!("GIF 含未知块 0x{other:02x}"))),
        }
    }
    Ok(found)
}

/// 将保护标记嵌入指定格式的编码字节。
///
/// # 参数
/// - `bytes`：不含源元数据的新编码图片。
/// - `format`：仅支持 PNG/JPEG/WebP。
/// - `payload`：合法保护信封。
///
/// # 返回
/// 插入私有标记后的完整图片字节；不支持的格式返回
/// [`PfError::UnsupportedFormat`]，调用方应改用侧车。
pub fn embed(bytes: &[u8], format: ImageFormat, payload: &ProtectedPayload) -> PfResult<Vec<u8>> {
    if payload.to_json()?.len() > MAX_PAYLOAD_BYTES {
        return Err(invalid("保护标记过大"));
    }
    match format {
        ImageFormat::Png | ImageFormat::Apng => embed_png(bytes, payload),
        ImageFormat::Jpeg => embed_jpeg(bytes, payload),
        ImageFormat::Webp => embed_webp(bytes, payload),
        ImageFormat::Gif => embed_gif(bytes, payload),
        ImageFormat::Tiff => {
            let xmp = xmp_xml(payload)?;
            crate::tiff_metadata::embed_xmp(bytes, &xmp)
        }
        _ => Err(PfError::UnsupportedFormat(format!("{format:?} 不支持内嵌保护标记"))),
    }
}

/// 从指定格式字节中提取 PixelForge 保护标记。
///
/// # 返回
/// 未找到私有标记为 `Ok(None)`；找到但 JSON/版本/矩形损坏时返回 `Err`，
/// 以便上层保留图片并提示警告、尝试侧车恢复。
pub fn extract(bytes: &[u8], format: ImageFormat) -> PfResult<Option<ProtectedPayload>> {
    match format {
        ImageFormat::Png | ImageFormat::Apng => extract_png(bytes),
        ImageFormat::Jpeg => extract_jpeg(bytes),
        ImageFormat::Webp => extract_webp(bytes),
        ImageFormat::Gif => extract_gif(bytes),
        ImageFormat::Tiff => crate::tiff_metadata::extract_protection(bytes),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pf_core::{NormalizedRect, PixelImage};

    fn payload() -> ProtectedPayload {
        ProtectedPayload::from_tags(
            vec![pf_core::ProtectionTag {
                rect: NormalizedRect { x: 0.1, y: 0.2, width: 0.3, height: 0.4 },
                format_version: 1,
                app_version: "1.0.0".into(),
                pixel_bounds: None,
            }],
            "1.0.0",
        )
    }

    fn png() -> Vec<u8> {
        let image = PixelImage::from_rgba(4, 4, vec![40; 64]).unwrap();
        crate::encode_memory(&image, ImageFormat::Png, Default::default()).unwrap()
    }

    #[test]
    fn png_embed_extract_and_decode() {
        let original = png();
        let marked = embed(&original, ImageFormat::Png, &payload()).unwrap();
        assert_eq!(extract(&marked, ImageFormat::Png).unwrap(), Some(payload()));
        let (_, decoded) = crate::decode_bytes(&marked, ImageFormat::Png).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (4, 4));
        assert!(extract(&original, ImageFormat::Png).unwrap().is_none());
    }

    #[test]
    fn jpeg_and_webp_embed_extract_and_decode() {
        let image = PixelImage::from_rgba(6, 4, vec![80; 96]).unwrap();
        for format in [ImageFormat::Jpeg, ImageFormat::Webp] {
            let original = crate::encode_memory(&image, format, Default::default()).unwrap();
            let marked = embed(&original, format, &payload()).unwrap();
            assert_eq!(extract(&marked, format).unwrap(), Some(payload()));
            let (_, decoded) = crate::decode_bytes(&marked, format).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (6, 4));
            assert!(extract(&original, format).unwrap().is_none());
        }
    }

    #[test]
    fn gif_xmp_roundtrip_preserves_image_and_extension_bytes() {
        let image = PixelImage::from_rgba(4, 4, vec![90; 64]).unwrap();
        let mut cursor = std::io::Cursor::new(Vec::new());
        let rgba = image::RgbaImage::from_raw(4, 4, image.as_rgba().to_vec()).unwrap();
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut cursor);
        encoder.encode_frame(image::Frame::new(rgba)).unwrap();
        drop(encoder);
        let original = cursor.into_inner();
        let marked = embed(&original, ImageFormat::Gif, &payload()).unwrap();
        assert_eq!(extract(&marked, ImageFormat::Gif).unwrap(), Some(payload()));
        let (_, decoded) = crate::decode_bytes(&marked, ImageFormat::Gif).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (4, 4));
        // 原 GIF 的图像数据和 trailer 仍完整保留在插入点之后。
        let position = gif_logical_screen_end(&original).unwrap();
        assert!(marked.windows(original.len() - position).any(|window| window == &original[position..]));
        assert!(extract(&original, ImageFormat::Gif).unwrap().is_none());

        let mut truncated = marked.clone();
        truncated.truncate(truncated.len() - 3);
        assert!(extract_gif(&truncated).is_err());
    }

    #[test]
    fn apng_text_roundtrip_preserves_animation_chunks() {
        let original = png();
        let mut apng = Vec::new();
        apng.extend_from_slice(&original[..33]); // 签名 + IHDR 完整 chunk（25 字节）。
        apng.extend_from_slice(&chunk(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]));
        let mut fctl = [0u8; 26];
        fctl[4..8].copy_from_slice(&4u32.to_be_bytes());
        fctl[8..12].copy_from_slice(&4u32.to_be_bytes());
        apng.extend_from_slice(&chunk(b"fcTL", &fctl));
        apng.extend_from_slice(&original[33..]);
        assert!(is_apng(&apng).unwrap());
        let before: Vec<(Vec<u8>, Vec<u8>)> = apng_chunks(&apng, &[b"acTL", b"fcTL"]);
        let marked = embed(&apng, ImageFormat::Apng, &payload()).unwrap();
        assert_eq!(extract(&marked, ImageFormat::Apng).unwrap(), Some(payload()));
        let after = apng_chunks(&marked, &[b"acTL", b"fcTL"]);
        assert_eq!(before, after);
        assert!(is_apng(&marked).unwrap());
        let (_, decoded) = crate::decode_bytes(&marked, ImageFormat::Apng).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (4, 4));
    }

    fn apng_chunks(bytes: &[u8], kinds: &[&[u8]]) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut result = Vec::new();
        walk_png_chunks(bytes, |kind, data| {
            if kinds.iter().any(|wanted| *wanted == kind) {
                result.push((kind.to_vec(), data.to_vec()));
            }
            Ok(())
        })
        .unwrap();
        result
    }

    #[test]
    fn corrupted_marker_is_distinct_from_missing() {
        let mut marked = embed(&png(), ImageFormat::Png, &payload()).unwrap();
        let needle = PNG_KEYWORD.as_bytes();
        let position = marked.windows(needle.len()).position(|window| window == needle).unwrap();
        // 定位 JSON 的第一个字符并破坏它，保留块结构和 CRC；解析仍应拒绝。
        let json_start = position + needle.len() + 1;
        assert_eq!(marked[json_start], b'{');
        marked[json_start] = b'x';
        assert!(extract(&marked, ImageFormat::Png).is_err());
    }
}
