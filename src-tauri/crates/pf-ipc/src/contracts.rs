//! IPC 契约常量。CI 与运行时共用，防止命令/事件清单漂移。

pub const EVENT_JOB_PROGRESS: &str = "job:progress";
pub const EVENT_JOB_STATUS: &str = "job:status";
pub const EVENT_JOB_FINISHED: &str = "job:finished";
pub const EVENT_DETECT_COMPLETE: &str = "detect:complete";
pub const EVENT_MODEL_DOWNLOAD_PROGRESS: &str = "model:download-progress";

/// SDD 3.5.1：24 条命令。顺序与文档表格一致。
pub const COMMANDS: [&str; 24] = [
    "open_image",
    "decode_bytes",
    "detect_sensitive",
    "apply_mask",
    "add_annotation",
    "update_annotation",
    "delete_annotation",
    "crop_image",
    "resize_image",
    "apply_preset",
    "render_preview",
    "convert",
    "clear_metadata",
    "infer_superres",
    "inpaint",
    "matting",
    "build_animation",
    "run_batch",
    "cancel_job",
    "save_recipe",
    "list_recipes",
    "rename_output",
    "download_model",
    "export_metrics",
];

pub const EVENTS: [&str; 5] = [
    EVENT_JOB_PROGRESS,
    EVENT_JOB_STATUS,
    EVENT_JOB_FINISHED,
    EVENT_DETECT_COMPLETE,
    EVENT_MODEL_DOWNLOAD_PROGRESS,
];

pub fn verify_contracts() {
    assert_eq!(COMMANDS.len(), 24, "IPC 命令清单必须与 SDD 3.5.1 一致");
    assert_eq!(EVENTS.len(), 5, "IPC 事件清单必须与 SDD 3.5.2 一致");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn contract_lists_are_unique_and_complete() {
        assert_eq!(COMMANDS.len(), 24);
        assert_eq!(EVENTS.len(), 5);
        assert_eq!(COMMANDS.iter().collect::<HashSet<_>>().len(), 24);
        assert_eq!(EVENTS.iter().collect::<HashSet<_>>().len(), 5);
    }
}
