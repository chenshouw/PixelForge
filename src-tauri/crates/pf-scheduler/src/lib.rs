//! 业务层：任务状态机、取消标志与进度节流。
//! 不直接依赖 tauri；事件推送由接口层通过 JobObserver 注入。

use pf_core::{JobInfo, JobStatus, PfError, PfResult};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const PROGRESS_THROTTLE: Duration = Duration::from_millis(100);

/// 操作执行器的分派描述：单图与批量共用，语义与 SDD 3.5.5 一致。
pub fn describe_operation(operation: &pf_core::Operation) -> PfResult<String> {
    use pf_core::OperationType;
    Ok(match operation.op_type {
        OperationType::SuperResolve => format!("ai:{:?}", pf_ai::InferenceTask::SuperResolve),
        OperationType::Inpaint => format!("ai:{:?}", pf_ai::InferenceTask::Inpaint),
        OperationType::Matting => format!("ai:{:?}", pf_ai::InferenceTask::Matting),
        OperationType::Animation => format!("animation:{:?}", pf_animation::DynamicFormat::Gif),
        OperationType::Preset => {
            let variables = std::collections::BTreeMap::new();
            pf_rules::substitute("preset", &variables)
        }
        other => format!("{other:?}"),
    })
}

pub trait JobObserver: Send + Sync {
    fn job_updated(&self, job: &JobInfo);
    fn progress(&self, job_id: Uuid, percent: u8, stage: &str);
}

/// SDD 6.2.1：只有列出的转换合法，其余一律拒绝。
pub fn can_transition(from: JobStatus, to: JobStatus) -> bool {
    use JobStatus::*;
    matches!(
        (from, to),
        (Waiting, Running)
            | (Waiting, Skipped)
            | (Running, Succeeded)
            | (Running, Failed)
            | (Failed, Waiting)
    )
}

#[derive(Default)]
struct Inner {
    jobs: HashMap<Uuid, JobInfo>,
    cancels: HashMap<Uuid, Arc<AtomicBool>>,
    last_progress: HashMap<Uuid, Instant>,
    observers: Vec<Arc<dyn JobObserver>>,
}

pub struct JobManager {
    inner: Mutex<Inner>,
}

impl Default for JobManager {
    fn default() -> Self {
        Self::new()
    }
}

impl JobManager {
    pub fn new() -> Self {
        Self { inner: Mutex::new(Inner::default()) }
    }

    pub fn add_observer(&self, observer: Arc<dyn JobObserver>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.observers.push(observer);
        }
    }

    /// SDD 6.1：rayon 默认线程数减一，下限 2，上限 15。
    pub fn worker_count() -> usize {
        rayon::current_num_threads().saturating_sub(1).clamp(2, 15)
    }

    pub fn submit(&self, kind: impl Into<String>) -> Uuid {
        let id = Uuid::new_v4();
        let job = JobInfo {
            id,
            kind: kind.into(),
            status: JobStatus::Waiting,
            progress: 0,
            stage: "queued".into(),
            created_at: chrono::Utc::now(),
        };
        if let Ok(mut inner) = self.inner.lock() {
            inner.jobs.insert(id, job.clone());
            inner.cancels.insert(id, Arc::new(AtomicBool::new(false)));
        }
        self.notify_job(&job);
        id
    }

    pub fn get(&self, id: Uuid) -> PfResult<JobInfo> {
        self.inner
            .lock()
            .map_err(|_| PfError::Storage("调度器锁已损坏".into()))?
            .jobs
            .get(&id)
            .cloned()
            .ok_or_else(|| PfError::InvalidInput(format!("任务 {id} 不存在")))
    }

    pub fn list(&self) -> Vec<JobInfo> {
        self.inner
            .lock()
            .map(|inner| inner.jobs.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn start(&self, id: Uuid) -> PfResult<()> {
        self.set_status(id, JobStatus::Running)?;
        self.progress(id, 0, "started")
    }

    pub fn progress(&self, id: Uuid, percent: u8, stage: &str) -> PfResult<()> {
        let (observers, allowed) = {
            let mut inner = self.inner.lock().map_err(|_| PfError::Storage("调度器锁已损坏".into()))?;
            let job = inner
                .jobs
                .get(&id)
                .ok_or_else(|| PfError::InvalidInput(format!("任务 {id} 不存在")))?;
            if job.status != JobStatus::Running {
                return Ok(());
            }
            let now = Instant::now();
            if let Some(last) = inner.last_progress.get(&id) {
                if now.duration_since(*last) < PROGRESS_THROTTLE {
                    return Ok(());
                }
            }
            inner.last_progress.insert(id, now);
            if let Some(job) = inner.jobs.get_mut(&id) {
                job.progress = percent.min(100);
                job.stage = stage.to_string();
            }
            (inner.observers.clone(), true)
        };
        if allowed {
            for observer in observers {
                observer.progress(id, percent.min(100), stage);
            }
        }
        Ok(())
    }

    pub fn finish(&self, id: Uuid, status: JobStatus) -> PfResult<()> {
        if !matches!(status, JobStatus::Succeeded | JobStatus::Failed) {
            return Err(PfError::InvalidInput("终态只能是成功或失败".into()));
        }
        self.set_status(id, status)
    }

    pub fn skip(&self, id: Uuid) -> PfResult<()> {
        self.set_status(id, JobStatus::Skipped)
    }

    pub fn retry(&self, id: Uuid) -> PfResult<()> {
        self.set_status(id, JobStatus::Waiting)
    }

    pub fn cancel(&self, id: Uuid) -> bool {
        let target = {
            let inner = match self.inner.lock() {
                Ok(inner) => inner,
                Err(_) => return false,
            };
            let flag = match inner.cancels.get(&id) {
                Some(flag) => flag.clone(),
                None => return false,
            };
            flag.store(true, Ordering::SeqCst);
            inner.jobs.get(&id).map(|job| job.status)
        };
        match target {
            Some(JobStatus::Waiting) => self.skip(id).is_ok(),
            Some(JobStatus::Running) => self.finish(id, JobStatus::Failed).is_ok(),
            _ => false,
        }
    }

    pub fn is_cancelled(&self, id: Uuid) -> bool {
        self.inner
            .lock()
            .ok()
            .and_then(|inner| inner.cancels.get(&id).map(|flag| flag.load(Ordering::SeqCst)))
            .unwrap_or(false)
    }

    pub fn cancellation_flag(&self, id: Uuid) -> PfResult<Arc<AtomicBool>> {
        self.inner
            .lock()
            .map_err(|_| PfError::Storage("调度器锁已损坏".into()))?
            .cancels
            .get(&id)
            .cloned()
            .ok_or_else(|| PfError::InvalidInput(format!("任务 {id} 不存在")))
    }

    fn set_status(&self, id: Uuid, target: JobStatus) -> PfResult<()> {
        let snapshot = {
            let mut inner = self.inner.lock().map_err(|_| PfError::Storage("调度器锁已损坏".into()))?;
            let job = inner
                .jobs
                .get_mut(&id)
                .ok_or_else(|| PfError::InvalidInput(format!("任务 {id} 不存在")))?;
            if !can_transition(job.status, target) {
                return Err(PfError::InvalidInput(format!(
                    "非法状态转换：{:?} → {:?}",
                    job.status, target
                )));
            }
            job.status = target;
            job.clone()
        };
        self.notify_job(&snapshot);
        Ok(())
    }

    fn notify_job(&self, job: &JobInfo) {
        if let Ok(inner) = self.inner.lock() {
            for observer in &inner.observers {
                observer.job_updated(job);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_rules_match_sdd() {
        assert!(can_transition(JobStatus::Waiting, JobStatus::Running));
        assert!(can_transition(JobStatus::Failed, JobStatus::Waiting));
        assert!(!can_transition(JobStatus::Running, JobStatus::Skipped));
        assert!(!can_transition(JobStatus::Succeeded, JobStatus::Failed));
    }

    #[test]
    fn lifecycle_and_cancel() {
        let manager = JobManager::new();
        let id = manager.submit("convert");
        manager.start(id).unwrap();
        assert_eq!(manager.get(id).unwrap().status, JobStatus::Running);
        assert!(manager.cancel(id));
        assert_eq!(manager.get(id).unwrap().status, JobStatus::Failed);
        assert!(manager.retry(id).is_ok());
        manager.start(id).unwrap();
        manager.finish(id, JobStatus::Succeeded).unwrap();
        assert!(!manager.cancel(id));
        assert_eq!(manager.get(id).unwrap().status, JobStatus::Succeeded);
    }

    #[test]
    fn operations_are_dispatched_from_shared_descriptions() {
        let operation = pf_core::Operation {
            op_type: pf_core::OperationType::SuperResolve,
            params: serde_json::json!({}),
        };
        assert_eq!(describe_operation(&operation).unwrap(), "ai:SuperResolve");
    }

    #[test]
    fn cancel_waiting_job_skips_it() {
        let manager = JobManager::new();
        let id = manager.submit("batch");
        assert!(manager.cancel(id));
        assert_eq!(manager.get(id).unwrap().status, JobStatus::Skipped);
    }
}
