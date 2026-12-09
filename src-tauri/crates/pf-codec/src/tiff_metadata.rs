//! 经典 TIFF（非 BigTIFF）首个 IFD 的 Tag 700 XMP 读写。
//!
//! 写入采用“复制目录到文件末尾”的方式：旧像素条带、其它数据偏移和下一
//! IFD 均保持原值，只把 TIFF 头中的首 IFD 指针指向新目录。这样无需重排
//! 整张图片，也不会误改 StripOffsets 等绝对地址。

use crate::protection::{ProtectedPayload, MAX_PAYLOAD_BYTES};
use pf_core::{PfError, PfResult};

const TAG_XML_PACKET: u16 = 700;
const TYPE_BYTE: u16 = 1;
const TYPE_UNDEFINED: u16 = 7;
const ENTRY_LEN: usize = 12;

#[derive(Debug, Clone, Copy)]
struct Endian {
    little: bool,
}

impl Endian {
    fn u16(self, bytes: &[u8]) -> Option<u16> {
        let raw: [u8; 2] = bytes.get(..2)?.try_into().ok()?;
        Some(if self.little { u16::from_le_bytes(raw) } else { u16::from_be_bytes(raw) })
    }

    fn u32(self, bytes: &[u8]) -> Option<u32> {
        let raw: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
        Some(if self.little { u32::from_le_bytes(raw) } else { u32::from_be_bytes(raw) })
    }

    fn put_u16(self, output: &mut [u8], value: u16) {
        output.copy_from_slice(&if self.little { value.to_le_bytes() } else { value.to_be_bytes() });
    }

    fn put_u32(self, output: &mut [u8], value: u32) {
        output.copy_from_slice(&if self.little { value.to_le_bytes() } else { value.to_be_bytes() });
    }
}

fn invalid(message: impl Into<String>) -> PfError {
    PfError::InvalidInput(message.into())
}

fn checked_range(start: usize, len: usize, total: usize, what: &str) -> PfResult<std::ops::Range<usize>> {
    let end = start
        .checked_add(len)
        .ok_or_else(|| invalid(format!("TIFF {what} 偏移溢出")))?;
    if end > total {
        return Err(invalid(format!("TIFF {what} 超出文件范围")));
    }
    Ok(start..end)
}

fn header(bytes: &[u8]) -> PfResult<(Endian, u32)> {
    if bytes.len() < 8 {
        return Err(invalid("TIFF 文件头被截断"));
    }
    let little = match &bytes[..2] {
        b"II" => true,
        b"MM" => false,
        _ => return Err(invalid("TIFF 字节序签名无效")),
    };
    let endian = Endian { little };
    let magic = endian.u16(&bytes[2..4]).unwrap_or(0);
    if magic == 43 {
        return Err(PfError::UnsupportedFormat("BigTIFF 原生标记（请使用侧车）".into()));
    }
    if magic != 42 {
        return Err(invalid("TIFF magic 不是 42"));
    }
    let first_ifd = endian.u32(&bytes[4..8]).unwrap_or(0);
    if first_ifd == 0 {
        return Err(invalid("TIFF 首个 IFD 偏移为零"));
    }
    Ok((endian, first_ifd))
}

fn entry_value_range(
    entry: &[u8],
    endian: Endian,
) -> PfResult<Option<(usize, usize)>> {
    let field_type = endian.u16(&entry[2..4]).unwrap_or(0);
    let count = endian.u32(&entry[4..8]).unwrap_or(0) as usize;
    let unit = match field_type {
        TYPE_BYTE | TYPE_UNDEFINED => 1,
        _ => return Ok(None),
    };
    let size = count
        .checked_mul(unit)
        .ok_or_else(|| invalid("TIFF Tag 700 长度溢出"))?;
    if size > MAX_PAYLOAD_BYTES * 8 {
        return Err(invalid("TIFF Tag 700 超过允许的 XMP 探测上限"));
    }
    if size <= 4 {
        Ok(Some((8, size)))
    } else {
        let offset = endian.u32(&entry[8..12]).unwrap_or(0) as usize;
        Ok(Some((offset, size)))
    }
}

/// 从经典 TIFF 第一个 IFD 提取 XMP Packet（不带 Adobe XMP 头）。
fn xmp_bytes(bytes: &[u8]) -> PfResult<Option<Vec<u8>>> {
    let (endian, ifd_offset) = header(bytes)?;
    let count_range = checked_range(ifd_offset as usize, 2, bytes.len(), "IFD 数量")?;
    let count = endian.u16(&bytes[count_range.clone()]).unwrap_or(0) as usize;
    if count > 4096 {
        return Err(invalid("TIFF IFD 项数量异常"));
    }
    let entries_start = count_range.end;
    let entries_len = count
        .checked_mul(ENTRY_LEN)
        .ok_or_else(|| invalid("TIFF IFD 长度溢出"))?;
    let entries_end = entries_start
        .checked_add(entries_len)
        .ok_or_else(|| invalid("TIFF IFD 结束位置溢出"))?;
    let next_end = entries_end
        .checked_add(4)
        .ok_or_else(|| invalid("TIFF next IFD 溢出"))?;
    checked_range(entries_start, entries_len + 4, bytes.len(), "IFD 目录")?;
    let _ = next_end;

    let mut found = None;
    for index in 0..count {
        let start = entries_start + index * ENTRY_LEN;
        let entry = &bytes[start..start + ENTRY_LEN];
        let tag = endian.u16(&entry[0..2]).unwrap_or(0);
        if tag != TAG_XML_PACKET {
            continue;
        }
        if found.is_some() {
            return Err(invalid("TIFF 含多个 Tag 700"));
        }
        let Some((value_start, size)) = entry_value_range(entry, endian)? else {
            continue;
        };
        let range = checked_range(value_start, size, bytes.len(), "Tag 700 数据")?;
        found = Some(bytes[range].to_vec());
    }
    Ok(found)
}

/// 将 XMP Packet 写入经典 TIFF 首 IFD 的 Tag 700。
///
/// # 参数
/// - `tiff`：完整经典 TIFF 字节。
/// - `xmp`：不含 NUL 终止头的 XMP XML，长度受标记信封上限约束。
///
/// # 返回
/// 首 IFD 被复制到末尾、Tag 700 已写入的新 TIFF。原 IFD 和像素数据保持不变。
pub fn embed_xmp(tiff: &[u8], xmp: &[u8]) -> PfResult<Vec<u8>> {
    if xmp.len() > MAX_PAYLOAD_BYTES * 8 {
        return Err(invalid("TIFF XMP 数据过大"));
    }
    let (endian, ifd_offset) = header(tiff)?;
    let count_offset = ifd_offset as usize;
    let count_bytes = checked_range(count_offset, 2, tiff.len(), "IFD 数量")?;
    let count = endian.u16(&tiff[count_bytes.clone()]).unwrap_or(0) as usize;
    if count > 4096 {
        return Err(invalid("TIFF IFD 项数量异常"));
    }
    let entries_start = count_bytes.end;
    let entries_len = count * ENTRY_LEN;
    let next_offset = entries_start + entries_len;
    checked_range(entries_start, entries_len + 4, tiff.len(), "IFD 目录")?;

    let mut has_tag = false;
    for index in 0..count {
        let start = entries_start + index * ENTRY_LEN;
        if endian.u16(&tiff[start..start + 2]) == Some(TAG_XML_PACKET) {
            has_tag = true;
        }
    }
    let new_count = count + usize::from(!has_tag);
    if new_count > u16::MAX as usize {
        return Err(invalid("TIFF IFD 项过多"));
    }

    // XMP 数据与新 IFD 均追加到文件末尾，按偶数字节对齐。
    if tiff.len() > u32::MAX as usize {
        return Err(invalid("经典 TIFF 超过 4 GiB"));
    }
    let mut output = tiff.to_vec();
    while output.len() & 1 == 1 {
        output.push(0);
    }
    let xmp_offset = u32::try_from(output.len())
        .map_err(|_| invalid("TIFF XMP 偏移超过 u32"))?;
    output.extend_from_slice(xmp);

    while output.len() & 1 == 1 {
        output.push(0);
    }
    let new_ifd_offset = u32::try_from(output.len())
        .map_err(|_| invalid("TIFF IFD 偏移超过 u32"))?;
    let mut count_bytes = [0u8; 2];
    endian.put_u16(&mut count_bytes, new_count as u16);
    output.extend_from_slice(&count_bytes);

    let mut wrote_tag = false;
    for index in 0..count {
        let start = entries_start + index * ENTRY_LEN;
        let entry = &tiff[start..start + ENTRY_LEN];
        if endian.u16(&entry[0..2]) == Some(TAG_XML_PACKET) {
            output.extend_from_slice(&make_xmp_entry(endian, xmp_offset, xmp.len()));
            wrote_tag = true;
        } else {
            output.extend_from_slice(entry);
        }
    }
    if !wrote_tag {
        output.extend_from_slice(&make_xmp_entry(endian, xmp_offset, xmp.len()));
    }
    // 保留原 next IFD 指针，避免破坏多页 TIFF 链。
    output.extend_from_slice(&tiff[next_offset..next_offset + 4]);

    // 修改 TIFF 头中的首 IFD 偏移。
    endian.put_u32(&mut output[4..8], new_ifd_offset);
    Ok(output)
}

fn make_xmp_entry(endian: Endian, offset: u32, len: usize) -> [u8; ENTRY_LEN] {
    let mut entry = [0u8; ENTRY_LEN];
    endian.put_u16(&mut entry[0..2], TAG_XML_PACKET);
    endian.put_u16(&mut entry[2..4], TYPE_UNDEFINED);
    endian.put_u32(&mut entry[4..8], len as u32);
    if len <= 4 {
        // 调用方 XMP 远大于 4；保留通用内联能力。
        endian.put_u32(&mut entry[8..12], 0);
    } else {
        endian.put_u32(&mut entry[8..12], offset);
    }
    entry
}

/// 提取并解析 TIFF Tag 700 中的 PixelForge XMP。
pub fn extract_protection(bytes: &[u8]) -> PfResult<Option<ProtectedPayload>> {
    let Some(xmp) = xmp_bytes(bytes)? else {
        return Ok(None);
    };
    // 复用 metadata 的 XMP 解析：补上标准 XMP 头不影响属性定位。
    crate::metadata::parse_xmp_for_protection(&xmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pf_core::{ImageFormat, NormalizedRect, PixelImage};

    fn payload() -> ProtectedPayload {
        ProtectedPayload::from_tags(
            vec![pf_core::ProtectionTag {
                rect: NormalizedRect { x: 0.1, y: 0.1, width: 0.2, height: 0.2 },
                format_version: 1,
                app_version: "1.0.0".into(),
                pixel_bounds: None,
            }],
            "1.0.0",
        )
    }

    fn tiff(little: bool) -> Vec<u8> {
        if little {
            let image = PixelImage::from_rgba(4, 4, vec![70; 64]).unwrap();
            let mut cursor = std::io::Cursor::new(Vec::new());
            let rgba = image::RgbaImage::from_raw(4, 4, image.as_rgba().to_vec()).unwrap();
            image::DynamicImage::ImageRgba8(rgba)
                .write_to(&mut cursor, image::ImageFormat::Tiff)
                .unwrap();
            cursor.into_inner()
        } else {
            big_endian_rgba_tiff(4, 4, &[70; 64])
        }
    }

    /// 构造未压缩、单 strip、RGBA8 的经典大端 TIFF，便于覆盖 MM 路径。
    fn big_endian_rgba_tiff(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
        // 8 字节头 + 2 字节 count + 11 个 12 字节 entry + 4 字节 next IFD。
        let ifd_offset = 8u32;
        let count = 11u16;
        let pixels_offset = ifd_offset + 2 + count as u32 * 12 + 4;
        let mut out = Vec::new();
        out.extend_from_slice(b"MM");
        out.extend_from_slice(&42u16.to_be_bytes());
        out.extend_from_slice(&ifd_offset.to_be_bytes());
        out.extend_from_slice(&count.to_be_bytes());
        let entries: [(u16, u16, u32, u32); 11] = [
            (256, 3, 1, width),
            (257, 3, 1, height),
            (258, 3, 4, 0), // BitsPerSample 偏移稍后填。
            (259, 3, 1, 1),
            (262, 3, 1, 2), // RGB
            (273, 4, 1, pixels_offset),
            (277, 3, 1, 4),
            (278, 4, 1, height),
            (279, 4, 1, rgba.len() as u32),
            (282, 5, 1, 0),
            (283, 5, 1, 0),
        ];
        let bits_offset = pixels_offset + rgba.len() as u32;
        let resolution_offset = bits_offset + 8;
        for (tag, typ, count, mut value) in entries {
            out.extend_from_slice(&tag.to_be_bytes());
            out.extend_from_slice(&typ.to_be_bytes());
            out.extend_from_slice(&count.to_be_bytes());
            if tag == 258 {
                value = bits_offset;
            } else if tag == 282 {
                value = resolution_offset;
            } else if tag == 283 {
                value = resolution_offset + 8;
            }
            if typ == 3 && count == 1 {
                out.extend_from_slice(&(value as u16).to_be_bytes());
                out.extend_from_slice(&[0, 0]);
            } else {
                out.extend_from_slice(&value.to_be_bytes());
            }
        }
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(rgba);
        out.extend_from_slice(&8u16.to_be_bytes());
        out.extend_from_slice(&8u16.to_be_bytes());
        out.extend_from_slice(&8u16.to_be_bytes());
        out.extend_from_slice(&8u16.to_be_bytes());
        out.extend_from_slice(&72u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&72u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out
    }

    #[test]
    fn both_endian_tiff_xmp_roundtrip_and_decode() {
        for little in [true, false] {
            let original = tiff(little);
            let xmp = crate::metadata::xmp_xml(&payload()).unwrap();
            let marked = embed_xmp(&original, &xmp).unwrap();
            assert_eq!(extract_protection(&marked).unwrap(), Some(payload()));
            let (_, decoded) = crate::decode_bytes(&marked, ImageFormat::Tiff).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (4, 4));
            assert!(xmp_bytes(&original).unwrap().is_none());
        }
    }

    #[test]
    fn next_ifd_pointer_is_preserved_when_present() {
        let mut original = tiff(true);
        let (_, ifd_offset) = header(&original).unwrap();
        let count_offset = ifd_offset as usize;
        let count = u16::from_le_bytes(original[count_offset..count_offset + 2].try_into().unwrap()) as usize;
        let next_offset = count_offset + 2 + count * ENTRY_LEN;
        let next_ifd = 0x11223344u32;
        original[next_offset..next_offset + 4].copy_from_slice(&next_ifd.to_le_bytes());
        let xmp = crate::metadata::xmp_xml(&payload()).unwrap();
        let marked = embed_xmp(&original, &xmp).unwrap();
        let new_ifd = header(&marked).unwrap().1 as usize;
        let new_count = u16::from_le_bytes(marked[new_ifd..new_ifd + 2].try_into().unwrap()) as usize;
        let new_next = new_ifd + 2 + new_count * ENTRY_LEN;
        assert_eq!(&marked[new_next..new_next + 4], &next_ifd.to_le_bytes());
    }

    #[test]
    fn bigtiff_is_explicitly_unsupported() {
        let mut bytes = tiff(true);
        bytes[2..4].copy_from_slice(&43u16.to_le_bytes());
        assert!(matches!(header(&bytes), Err(PfError::UnsupportedFormat(_))));
    }

    #[test]
    fn truncated_tiff_is_rejected_without_panic() {
        let original = tiff(true);
        assert!(header(&original[..4]).is_err());
        assert!(xmp_bytes(&original[..12]).is_err());
        let mut bad = original.clone();
        bad[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(xmp_bytes(&bad).is_err());
    }
}
