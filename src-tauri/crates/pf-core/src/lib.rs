//! 基础层：领域类型、统一错误与配置读写。
//! 本 crate 不依赖任何其它 pf-* crate，也不访问网络。

pub mod config;
pub mod error;
pub mod model;
pub mod pixel;

pub use error::{ErrorPayload, PfError};
pub use model::*;
pub use pixel::{PixelImage, PixelRect};
pub type PfResult<T> = Result<T, PfError>;
