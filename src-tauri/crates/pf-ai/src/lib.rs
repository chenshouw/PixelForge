//! 能力层：模型描述与推理入口占位。
//! P0 仅建立无状态契约；ONNX Session 缓存与执行提供者在 P4 实现。

use pf_core::{PfError, PfResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelDescriptor {
    pub id: String,
    pub name: String,
    pub version: String,
    pub path: PathBuf,
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InferenceTask {
    Ocr,
    Inpaint,
    SuperResolve,
    Matting,
}

pub fn resolve_model<'a>(models: &'a [ModelDescriptor], model_id: &str) -> PfResult<&'a ModelDescriptor> {
    models
        .iter()
        .find(|model| model.id == model_id)
        .ok_or_else(|| PfError::ModelUnavailable(format!("模型 {model_id} 未注册")))
}

pub fn assert_ready(model: &ModelDescriptor) -> PfResult<()> {
    if !Path::new(&model.path).is_file() {
        return Err(PfError::ModelUnavailable(format!("模型文件缺失：{}", model.name)));
    }
    Ok(())
}

/// 统一推理入口。P0 阶段只做前置校验，不执行计算。
pub fn infer(
    models: &[ModelDescriptor],
    task: InferenceTask,
    model_id: &str,
) -> PfResult<()> {
    let model = resolve_model(models, model_id)?;
    assert_ready(model)?;
    Err(PfError::InferenceFailed(format!(
        "{task:?} 推理将在 P4 阶段接入，当前为 P0 契约骨架"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_model_reports_unavailable() {
        let err = resolve_model(&[], "lama").unwrap_err();
        assert_eq!(err.code(), "ModelUnavailable");
    }
}
