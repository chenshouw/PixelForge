use serde::Serialize;
use thiserror::Error;

/// 全应用统一错误枚举。前端按 code() 映射用户可读提示。
#[derive(Debug, Error)]
pub enum PfError {
    #[error("参数非法：{0}")]
    InvalidInput(String),
    #[error("不支持的格式：{0}")]
    UnsupportedFormat(String),
    #[error("解码器缺失：{0}")]
    DecoderMissing(String),
    #[error("模型未就绪：{0}")]
    ModelUnavailable(String),
    #[error("推理失败：{0}")]
    InferenceFailed(String),
    #[error("文件读写失败：{0}")]
    IoError(String),
    #[error("用户已取消")]
    Cancelled,
    #[error("权限不足：{0}")]
    PermissionDenied(String),
    #[error("受保护区域不可处理：{0}")]
    ProtectionViolation(String),
    #[error("需要用户确认：{0}")]
    ConfirmationRequired(String),
    #[error("持久化失败：{0}")]
    Storage(String),
    #[error("配置错误：{0}")]
    Config(String),
}

impl PfError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidInput(_) => "InvalidInput",
            Self::UnsupportedFormat(_) => "UnsupportedFormat",
            Self::DecoderMissing(_) => "DecoderMissing",
            Self::ModelUnavailable(_) => "ModelUnavailable",
            Self::InferenceFailed(_) => "InferenceFailed",
            Self::IoError(_) => "IoError",
            Self::Cancelled => "Cancelled",
            Self::PermissionDenied(_) => "PermissionDenied",
            Self::ProtectionViolation(_) => "ProtectionViolation",
            Self::ConfirmationRequired(_) => "ConfirmationRequired",
            Self::Storage(_) => "Storage",
            Self::Config(_) => "Config",
        }
    }

    pub fn payload(&self) -> ErrorPayload {
        ErrorPayload {
            code: self.code().to_string(),
            message: self.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorPayload {
    pub code: String,
    pub message: String,
}

impl ErrorPayload {
    pub fn into_result<T>(self) -> Result<T, Self> {
        Err(self)
    }
}

impl From<PfError> for ErrorPayload {
    fn from(value: PfError) -> Self {
        value.payload()
    }
}

impl From<std::io::Error> for PfError {
    fn from(value: std::io::Error) -> Self {
        Self::IoError(value.to_string())
    }
}

impl From<serde_json::Error> for PfError {
    fn from(value: serde_json::Error) -> Self {
        Self::InvalidInput(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_are_stable() {
        assert_eq!(PfError::Cancelled.code(), "Cancelled");
        assert_eq!(
            PfError::ProtectionViolation("mask".into()).code(),
            "ProtectionViolation"
        );
    }
}
