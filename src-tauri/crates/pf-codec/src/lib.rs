//! 能力层：解码器注册、格式能力矩阵与轻量元信息探测。
//! 无状态：不持有跨请求会话，不访问 SQLite，不依赖其它能力层 crate。

pub mod fast;
pub mod registry;

pub use fast::{
    decode_bytes, decode_path, encode_memory, supports_decode, supports_encode, write_atomic,
    EncodeOptions,
};
pub use registry::{probe_dimensions, CodecRegistry, Decoder, FormatCapability};
