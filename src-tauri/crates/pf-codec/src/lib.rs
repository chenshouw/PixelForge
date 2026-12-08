//! 能力层：解码器注册、格式能力矩阵与轻量元信息探测。
//! 无状态：不持有跨请求会话，不访问 SQLite，不依赖其它能力层 crate。

pub mod fast;
pub mod metadata;
pub mod protection;
pub mod registry;
pub mod tiff_metadata;

pub use fast::{
    decode_bytes, decode_bytes_auto, decode_path, encode_memory, paths_equivalent,
    supports_decode, supports_encode, write_atomic, EncodeOptions,
};
pub use protection::{
    read_sidecar, sidecar_path, write_sidecar, DetectedProtection, ProtectedPayload,
    ProtectionSource, MAX_PAYLOAD_BYTES, PNG_KEYWORD, SIDECAR_SUFFIX, XMP_TAG_NAME,
};
pub use registry::{probe_dimensions, CodecRegistry, Decoder, FormatCapability};
