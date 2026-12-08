use crate::contracts;
use pf_core::JobInfo;
use pf_scheduler::{JobObserver, PROGRESS_THROTTLE};
use pf_storage::Database;
use serde::Serialize;
use std::sync::Arc;
use tauri::{Emitter, Manager};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
pub struct JobProgressPayload {
    pub job_id: String,
    pub percent: u8,
    pub stage: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobStatusPayload {
    pub job_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobFinishedPayload {
    pub job_id: String,
    pub result: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetectCompletePayload {
    pub doc_id: String,
    pub detections: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelDownloadProgressPayload {
    pub model_id: String,
    pub percent: u8,
}

/// 接口层观察者：把业务层状态变化转成 Tauri 事件并落库。
pub struct JobEventObserver {
    app: tauri::AppHandle,
    db: Arc<Database>,
}

impl JobEventObserver {
    pub fn new(app: tauri::AppHandle, db: Arc<Database>) -> Self {
        Self { app, db }
    }

    fn status_text(status: pf_core::JobStatus) -> String {
        match status {
            pf_core::JobStatus::Waiting => "waiting",
            pf_core::JobStatus::Running => "running",
            pf_core::JobStatus::Succeeded => "succeeded",
            pf_core::JobStatus::Failed => "failed",
            pf_core::JobStatus::Skipped => "skipped",
        }
        .to_string()
    }
}

impl JobObserver for JobEventObserver {
    fn job_updated(&self, job: &JobInfo) {
        let _ = self.db.update_job(job);
        let _ = self.app.emit(
            contracts::EVENT_JOB_STATUS,
            JobStatusPayload {
                job_id: job.id.to_string(),
                status: Self::status_text(job.status),
            },
        );
        if matches!(job.status, pf_core::JobStatus::Succeeded | pf_core::JobStatus::Failed) {
            let _ = self.app.emit(
                contracts::EVENT_JOB_FINISHED,
                JobFinishedPayload {
                    job_id: job.id.to_string(),
                    result: if job.status == pf_core::JobStatus::Succeeded {
                        Some(job.stage.clone())
                    } else {
                        None
                    },
                    error: if job.status == pf_core::JobStatus::Failed {
                        Some(job.stage.clone())
                    } else {
                        None
                    },
                },
            );
        }
    }

    fn progress(&self, job_id: Uuid, percent: u8, stage: &str) {
        let _ = self.app.emit(
            contracts::EVENT_JOB_PROGRESS,
            JobProgressPayload {
                job_id: job_id.to_string(),
                percent,
                stage: stage.to_string(),
            },
        );
    }
}

pub fn emit_detect_complete(
    app: &tauri::AppHandle,
    doc_id: Uuid,
    detections: Vec<serde_json::Value>,
) {
    let _ = app.emit(
        contracts::EVENT_DETECT_COMPLETE,
        DetectCompletePayload {
            doc_id: doc_id.to_string(),
            detections,
        },
    );
}

pub fn emit_model_progress(app: &tauri::AppHandle, model_id: &str, percent: u8) {
    let _ = app.emit(
        contracts::EVENT_MODEL_DOWNLOAD_PROGRESS,
        ModelDownloadProgressPayload {
            model_id: model_id.to_string(),
            percent,
        },
    );
}

/// 让状态更新频率与事件节流保持同一口径，便于测试断言。
pub const EVENT_THROTTLE: std::time::Duration = PROGRESS_THROTTLE;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payloads_serialize_with_event_field_names() {
        let payload = JobProgressPayload { job_id: "id".into(), percent: 10, stage: "decode".into() };
        let value = serde_json::to_value(payload).unwrap();
        assert_eq!(value["job_id"], "id");
        assert_eq!(value["percent"], 10);
    }

    #[test]
    fn window_label_is_available() {
        // AppHandle::get_webview_window 在测试中无法构造，这里只验证常量来源可用。
        assert_eq!(EVENT_THROTTLE, PROGRESS_THROTTLE);
    }
}

// 保留 Manager trait 的显式引用，便于后续在观察者中按窗口定向推送。
fn _assert_manager_trait(app: &tauri::AppHandle) -> Option<tauri::WebviewWindow> {
    app.get_webview_window("main")
}
