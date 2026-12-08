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

fn extract_png(png: &[u8]) -> PfResult<Option<ProtectedPayload>> {
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(None);
    }
    let mut offset = 8usize;
    let mut found = None;
    while offset + 12 <= png.len() {
        let length = be_u32(png, offset).unwrap_or(0) as usize;
        let chunk_start = offset + 4;
        let data_start = offset + 8;
        let data_end = data_start.saturating_add(length);
        let chunk_end = data_end.saturating_add(4);
        if chunk_end > png.len() || data_end < data_start {
            return Err(invalid("PNG 块被截断，无法探测保护标记"));
        }
        let kind = png.get(chunk_start..chunk_start + 4).unwrap_or_default();
        if kind == b"tEXt" {
            let data = &png[data_start..data_end];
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
        if kind == b"IEND" {
            break;
        }
        offset = chunk_end;
    }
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
        ImageFormat::Png => embed_png(bytes, payload),
        ImageFormat::Jpeg => embed_jpeg(bytes, payload),
        ImageFormat::Webp => embed_webp(bytes, payload),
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
        ImageFormat::Png => extract_png(bytes),
        ImageFormat::Jpeg => extract_jpeg(bytes),
        ImageFormat::Webp => extract_webp(bytes),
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
