use crate::schema;
use chrono::Utc;
use pf_core::{JobInfo, JobItem, JobStatus, LocalMetrics, PfError, PfResult, Recipe};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value as JsonValue;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

trait StorageResultExt<T> {
    fn pf(self) -> PfResult<T>;
}

impl<T> StorageResultExt<T> for rusqlite::Result<T> {
    fn pf(self) -> PfResult<T> {
        self.map_err(|e| PfError::Storage(e.to_string()))
    }
}

fn status_str(status: JobStatus) -> PfResult<&'static str> {
    Ok(match status {
        JobStatus::Waiting => "waiting",
        JobStatus::Running => "running",
        JobStatus::Succeeded => "succeeded",
        JobStatus::Failed => "failed",
        JobStatus::Skipped => "skipped",
    })
}

fn parse_status(value: &str) -> PfResult<JobStatus> {
    match value {
        "waiting" => Ok(JobStatus::Waiting),
        "running" => Ok(JobStatus::Running),
        "succeeded" => Ok(JobStatus::Succeeded),
        "failed" => Ok(JobStatus::Failed),
        "skipped" => Ok(JobStatus::Skipped),
        other => Err(PfError::Storage(format!("未知任务状态：{other}"))),
    }
}

/// Repository 模式的统一入口；业务层只使用此结构体，不接触 SQL。
pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: impl AsRef<Path>) -> PfResult<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path).pf()?;
        schema::configure(&conn)?;
        schema::migrate(&conn)?;
        schema::integrity_check(&conn)?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    #[cfg(test)]
    pub fn open_in_memory() -> PfResult<Self> {
        let conn = Connection::open_in_memory().pf()?;
        schema::configure(&conn)?;
        schema::migrate(&conn)?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    // ---- 配方 ----

    pub fn save_recipe(&self, recipe: &Recipe) -> PfResult<()> {
        let json = serde_json::to_string(recipe)?;
        let tags = serde_json::to_string(&recipe.tags)?;
        let mut conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        let tx = conn.transaction().pf()?;
        tx.execute(
            "INSERT INTO recipes (id, name, tags, version, json, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, tags=excluded.tags,
             version=excluded.version, json=excluded.json, created_at=excluded.created_at",
            params![
                recipe.id.to_string(),
                recipe.name,
                tags,
                recipe.version,
                json,
                recipe.created_at.to_rfc3339()
            ],
        )
        .pf()?;
        tx.commit().pf()?;
        Ok(())
    }

    pub fn list_recipes(&self) -> PfResult<Vec<Recipe>> {
        let conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        let mut stmt = conn.prepare("SELECT json FROM recipes ORDER BY created_at DESC").pf()?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0)).pf()?;
        rows.map(|row| serde_json::from_str::<Recipe>(&row.pf()?).map_err(Into::into))
            .collect()
    }

    // ---- 任务 ----

    pub fn create_job(&self, job: &JobInfo) -> PfResult<()> {
        let conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        conn.execute(
            "INSERT INTO jobs (id, type, status, progress, stage, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                job.id.to_string(),
                job.kind,
                status_str(job.status)?,
                job.progress,
                job.stage,
                job.created_at.to_rfc3339()
            ],
        )
        .pf()?;
        Ok(())
    }

    pub fn update_job(&self, job: &JobInfo) -> PfResult<()> {
        let conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        conn.execute(
            "UPDATE jobs SET status=?2, progress=?3, stage=?4 WHERE id=?1",
            params![job.id.to_string(), status_str(job.status)?, job.progress, job.stage],
        )
        .pf()?;
        Ok(())
    }

    pub fn list_jobs(&self) -> PfResult<Vec<JobInfo>> {
        let conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        let mut stmt = conn
            .prepare("SELECT id, type, status, progress, stage, created_at FROM jobs ORDER BY created_at DESC")
            .pf()?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                ))
            })
            .pf()?;
        rows.map(|row| {
            let (id, kind, status, progress, stage, created) = row.pf()?;
            Ok(JobInfo {
                id: uuid::Uuid::parse_str(&id).map_err(|e| PfError::Storage(e.to_string()))?,
                kind,
                status: parse_status(&status)?,
                progress: progress as u8,
                stage,
                created_at: chrono::DateTime::parse_from_rfc3339(&created)
                    .map_err(|e| PfError::Storage(e.to_string()))?
                    .with_timezone(&Utc),
            })
        })
        .collect()
    }

    pub fn add_job_item(&self, item: &JobItem) -> PfResult<()> {
        let conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        conn.execute(
            "INSERT INTO job_items (id, job_id, input_path, output_path, status, error, retries)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                item.id.to_string(),
                item.job_id.to_string(),
                item.input_path.to_string_lossy().to_string(),
                item.output_path.as_ref().map(|p| p.to_string_lossy().to_string()),
                status_str(item.status)?,
                item.error,
                item.retries
            ],
        )
        .pf()?;
        Ok(())
    }

    pub fn list_job_items(&self, job_id: uuid::Uuid) -> PfResult<Vec<JobItem>> {
        let conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        let mut stmt = conn
            .prepare("SELECT id, job_id, input_path, output_path, status, error, retries FROM job_items WHERE job_id=?1")
            .pf()?;
        let rows = stmt
            .query_map(params![job_id.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            })
            .pf()?;
        rows.map(|row| {
            let (id, jid, input, output, status, error, retries) = row.pf()?;
            Ok(JobItem {
                id: uuid::Uuid::parse_str(&id).map_err(|e| PfError::Storage(e.to_string()))?,
                job_id: uuid::Uuid::parse_str(&jid).map_err(|e| PfError::Storage(e.to_string()))?,
                input_path: input.into(),
                output_path: output.map(Into::into),
                status: parse_status(&status)?,
                error,
                retries: retries as u32,
            })
        })
        .collect()
    }

    // ---- 本地匿名统计：仅聚合计数，不含路径或文件名 ----

    pub fn record_metric(&self, key: &str, delta: u64) -> PfResult<()> {
        let mut conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        let tx = conn.transaction().pf()?;
        let date = Utc::now().format("%Y-%m-%d").to_string();
        let raw: Option<String> = tx
            .query_row(
                "SELECT counters_json FROM local_metrics WHERE date=?1",
                params![date],
                |row| row.get(0),
            )
            .optional()
            .pf()?;
        let mut counters: BTreeMap<String, u64> = match raw {
            Some(value) => serde_json::from_str(&value)?,
            None => BTreeMap::new(),
        };
        *counters.entry(key.to_string()).or_insert(0) += delta;
        let json = serde_json::to_string(&counters)?;
        tx.execute(
            "INSERT INTO local_metrics (date, counters_json) VALUES (?1, ?2)
             ON CONFLICT(date) DO UPDATE SET counters_json=excluded.counters_json",
            params![date, json],
        )
        .pf()?;
        tx.commit().pf()?;
        Ok(())
    }

    pub fn export_metrics(&self) -> PfResult<LocalMetrics> {
        let conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        let date = Utc::now().format("%Y-%m-%d").to_string();
        let raw: Option<String> = conn
            .query_row(
                "SELECT counters_json FROM local_metrics WHERE date=?1",
                params![date],
                |row| row.get(0),
            )
            .optional()
            .pf()?;
        let counters: BTreeMap<String, u64> = match raw {
            Some(value) => serde_json::from_str(&value)?,
            None => BTreeMap::new(),
        };
        Ok(LocalMetrics { date, counters })
    }

    // ---- 配置项 ----

    pub fn get_setting(&self, key: &str) -> PfResult<Option<JsonValue>> {
        let conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        let raw: Option<String> = conn
            .query_row("SELECT value FROM app_settings WHERE key=?1", params![key], |row| row.get(0))
            .optional()
            .pf()?;
        raw.as_deref().map(serde_json::from_str).transpose().map_err(Into::into)
    }

    pub fn set_setting(&self, key: &str, value: &JsonValue) -> PfResult<()> {
        let conn = self.conn.lock().map_err(|_| PfError::Storage("锁已损坏".into()))?;
        let text = serde_json::to_string(value)?;
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, text],
        )
        .pf()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pf_core::ConditionGroup;
    use std::collections::BTreeMap;

    fn sample_recipe() -> Recipe {
        serde_json::from_value(serde_json::json!({
            "id": "11111111-1111-4111-8111-111111111111",
            "name": "博客配图",
            "tags": ["blog"],
            "version": 1,
            "conditions": { "logic": "and", "conditions": [], "groups": [] },
            "operations": [{ "op_type": "mask", "params": {} }],
            "variables": {},
            "created_at": "2026-12-08T00:00:00Z"
        }))
        .unwrap()
    }

    #[test]
    fn recipe_roundtrip() {
        let db = Database::open_in_memory().unwrap();
        let recipe = sample_recipe();
        db.save_recipe(&recipe).unwrap();
        let found = db.list_recipes().unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "博客配图");
        assert_eq!(found[0].conditions, ConditionGroup { logic: pf_core::Logic::And, conditions: vec![], groups: vec![] });
    }

    #[test]
    fn metrics_are_aggregated_without_paths() {
        let db = Database::open_in_memory().unwrap();
        db.record_metric("convert", 2).unwrap();
        db.record_metric("convert", 3).unwrap();
        let metrics = db.export_metrics().unwrap();
        assert_eq!(metrics.counters.get("convert"), Some(&5));
        let _: BTreeMap<String, u64> = metrics.counters;
    }
}
