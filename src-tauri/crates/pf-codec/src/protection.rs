//! PixelForge 私有打码保护标记的信封、校验与侧车存储。
//!
//! 该模块不包含任何文件路径、源文件名、时间戳或图片摘要。标记不是加密或
//! 防篡改签名，只是产品内防止误还原已打码区域的合规辅助信息。

use pf_core::{PfError, PfResult, ProtectionTag};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 当前标记信封版本。区域自身的 `format_version` 保留用于未来单项迁移。
pub const PROTECTION_FORMAT_VERSION: u32 = 1;
/// PNG tEXt 键名。
pub const PNG_KEYWORD: &str = "PixelForgeProtected";
/// XMP 中用于定位私有节点的标记名。
pub const XMP_TAG_NAME: &str = "pixelforge:protected";
/// 侧车后缀；追加在完整图片文件名之后。
pub const SIDECAR_SUFFIX: &str = ".pfprotect";
/// 整个 JSON 信封的大小上限（64 KiB）。
pub const MAX_PAYLOAD_BYTES: usize = 64 * 1024;
/// 单张图片允许的最大保护区域数量。
pub const MAX_REGIONS: usize = 10_000;

/// 写入文件的版本化信封。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProtectedPayload {
    /// 信封格式版本，当前为 1。
    pub format_version: u32,
    /// 写入标记的应用版本，不含用户或设备信息。
    pub app_version: String,
    /// 归一化保护区域。
    pub regions: Vec<ProtectionTag>,
}

impl ProtectedPayload {
    /// 从当前区域列表创建信封，并统一写入当前格式版本。
    ///
    /// # 参数
    /// - `regions`：文档中的保护区域。
    /// - `app_version`：当前应用语义化版本。
    pub fn from_tags(regions: Vec<ProtectionTag>, app_version: impl Into<String>) -> Self {
        Self { format_version: PROTECTION_FORMAT_VERSION, app_version: app_version.into(), regions }
    }

    /// 校验版本、区域数量及每个矩形。
    ///
    /// # 返回
    /// 校验通过时返回 `&self`，便于链式调用。
    ///
    /// # 异常
    /// 未来版本、空应用版本、区域过多或矩形非法时返回
    /// [`PfError::InvalidInput`]。
    pub fn validate(&self) -> PfResult<&Self> {
        if self.format_version != PROTECTION_FORMAT_VERSION {
            return Err(PfError::InvalidInput(format!(
                "不支持的 PixelForge 保护标记版本：{}",
                self.format_version
            )));
        }
        if self.app_version.trim().is_empty() || self.app_version.len() > 64 {
            return Err(PfError::InvalidInput("保护标记应用版本无效".into()));
        }
        if self.regions.len() > MAX_REGIONS {
            return Err(PfError::InvalidInput(format!(
                "保护区域超过 {MAX_REGIONS} 个上限"
            )));
        }
        for (index, tag) in self.regions.iter().enumerate() {
            if !tag.rect.is_valid() {
                return Err(PfError::InvalidInput(format!(
                    "保护标记第 {index} 项矩形无效"
                )));
            }
            if let Some(bounds) = tag.pixel_bounds {
                // 尺寸未知的独立信封校验只能检查内部一致性；与实际解码
                // 图像是否匹配由打开流程在 protection_pixels 中复核。
                if bounds.canvas_width == 0
                    || bounds.canvas_height == 0
                    || bounds.width == 0
                    || bounds.height == 0
                    || bounds.x >= bounds.canvas_width
                    || bounds.y >= bounds.canvas_height
                    || bounds.x.saturating_add(bounds.width) > bounds.canvas_width
                    || bounds.y.saturating_add(bounds.height) > bounds.canvas_height
                {
                    return Err(PfError::InvalidInput(format!(
                        "保护标记第 {index} 项整数像素边界无效"
                    )));
                }
            }
            if tag.format_version != PROTECTION_FORMAT_VERSION {
                return Err(PfError::InvalidInput(format!(
                    "保护区域第 {index} 项版本无效"
                )));
            }
            if tag.app_version.trim().is_empty() || tag.app_version.len() > 64 {
                return Err(PfError::InvalidInput(format!(
                    "保护区域第 {index} 项应用版本无效"
                )));
            }
        }
        Ok(self)
    }

    /// 序列化为紧凑 JSON，并在序列化后再次检查 64 KiB 上限。
    ///
    /// # 异常
    /// 数据非法或超出体积限制时返回 [`PfError::InvalidInput`]。
    pub fn to_json(&self) -> PfResult<Vec<u8>> {
        self.validate()?;
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() > MAX_PAYLOAD_BYTES {
            return Err(PfError::InvalidInput(format!(
                "保护标记 JSON 超过 {MAX_PAYLOAD_BYTES} 字节"
            )));
        }
        Ok(bytes)
    }

    /// 解析并校验 JSON 信封。
    ///
    /// # 参数
    /// - `bytes`：UTF-8 JSON 字节；调用方应先限制输入长度。
    ///
    /// # 异常
    /// 超大、截断、未知版本或非法区域返回 [`PfError::InvalidInput`]。
    pub fn from_json(bytes: &[u8]) -> PfResult<Self> {
        if bytes.len() > MAX_PAYLOAD_BYTES {
            return Err(PfError::InvalidInput("保护标记载荷超过 64 KiB".into()));
        }
        let payload: Self = serde_json::from_slice(bytes)
            .map_err(|error| PfError::InvalidInput(format!("保护标记 JSON 无效：{error}")))?;
        payload.validate()?;
        Ok(payload)
    }
}

/// 标记来源，用于向用户说明恢复途径。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtectionSource {
    /// 尚未检测到任何可信标记。
    None,
    /// 从图片私有块/XMP 恢复。
    Embedded,
    /// 从同名 `.pfprotect` 侧车恢复。
    Sidecar,
    /// 内嵌损坏后由侧车恢复，或两者均存在但采用侧车补充。
    EmbeddedWithSidecar,
}

/// 探测结果：标签、来源及非致命警告。
#[derive(Debug, Clone, PartialEq)]
pub struct DetectedProtection {
    pub tags: Vec<ProtectionTag>,
    pub source: ProtectionSource,
    pub warnings: Vec<String>,
}

impl Default for DetectedProtection {
    fn default() -> Self {
        Self { tags: Vec::new(), source: ProtectionSource::None, warnings: Vec::new() }
    }
}

/// 返回图片对应的侧车路径：`a.png` → `a.png.pfprotect`。
///
/// 该函数只做路径拼接，不访问文件系统，也不会把路径写入标记 JSON。
pub fn sidecar_path(image_path: &Path) -> PathBuf {
    let mut text = image_path.as_os_str().to_os_string();
    text.push(SIDECAR_SUFFIX);
    PathBuf::from(text)
}

/// 从侧车读取并解析保护信封。
///
/// # 返回
/// - 文件不存在：`Ok(None)`。
/// - 文件存在且有效：`Ok(Some(payload))`。
/// - 读取失败或内容损坏：返回错误，由调用方转为可见警告。
pub fn read_sidecar(image_path: &Path) -> PfResult<Option<ProtectedPayload>> {
    let path = sidecar_path(image_path);
    let file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(PfError::IoError(format!(
                "读取保护侧车失败（{}）：{error}",
                path.display()
            )))
        }
    };
    use std::io::Read;
    // 先限制读取量再解析，避免恶意超大侧车完整进入内存。
    let mut limited = file.take((MAX_PAYLOAD_BYTES + 1) as u64);
    let mut bytes = Vec::with_capacity(MAX_PAYLOAD_BYTES + 1);
    limited.read_to_end(&mut bytes).map_err(|error| {
        PfError::IoError(format!("读取保护侧车失败（{}）：{error}", path.display()))
    })?;
    Ok(Some(ProtectedPayload::from_json(&bytes)?))
}

/// 原子写入图片对应侧车。
///
/// # 参数
/// - `image_path`：目标图片路径，侧车为其完整文件名加 `.pfprotect`。
/// - `payload`：待写入的合法信封。
///
/// # 返回
/// 实际写入的侧车路径。
///
/// # 异常
/// 标记非法、图片目录不存在或写入/替换失败时返回 [`PfError`]。
pub fn write_sidecar(image_path: &Path, payload: &ProtectedPayload) -> PfResult<PathBuf> {
    let bytes = payload.to_json()?;
    let path = sidecar_path(image_path);
    crate::write_atomic(&path, &bytes, None)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(x: f32) -> ProtectionTag {
        ProtectionTag {
            rect: pf_core::NormalizedRect { x, y: 0.1, width: 0.2, height: 0.2 },
            format_version: 1,
            app_version: "1.0.0".into(),
            pixel_bounds: None,
        }
    }

    #[test]
    fn json_roundtrip_contains_no_paths_or_time() {
        let payload = ProtectedPayload::from_tags(vec![tag(0.1)], "1.0.0");
        let bytes = payload.to_json().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(!text.to_lowercase().contains("source_path"));
        assert!(!text.to_lowercase().contains("file_name"));
        assert!(!text.to_lowercase().contains("created_at"));
        assert!(!text.to_lowercase().contains("hash"));
        assert_eq!(ProtectedPayload::from_json(&bytes).unwrap(), payload);
    }

    #[test]
    fn invalid_versions_rects_and_size_are_rejected() {
        let mut future = ProtectedPayload::from_tags(vec![tag(0.1)], "1.0.0");
        future.format_version = 99;
        assert!(future.to_json().is_err());
        let mut bad_rect = tag(0.9);
        bad_rect.rect.width = 0.5;
        assert!(ProtectedPayload::from_tags(vec![bad_rect], "1.0.0").to_json().is_err());
        assert!(ProtectedPayload::from_json(b"not-json").is_err());
        assert!(ProtectedPayload::from_json(&vec![b'x'; MAX_PAYLOAD_BYTES + 1]).is_err());
    }

    #[test]
    fn sidecar_name_and_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let image = temp.path().join("a.png");
        let payload = ProtectedPayload::from_tags(vec![tag(0.1)], "1.0.0");
        let path = write_sidecar(&image, &payload).unwrap();
        assert_eq!(path.file_name().unwrap(), "a.png.pfprotect");
        assert_eq!(read_sidecar(&image).unwrap(), Some(payload));
    }
}
