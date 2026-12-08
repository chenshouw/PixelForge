use pf_core::{PfError, PfResult};
use rusqlite::Connection;

pub const SCHEMA_VERSION: u32 = 1;

const MIGRATION_V1: &str = r#"
CREATE TABLE IF NOT EXISTS recipes (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    tags TEXT NOT NULL,
    version INTEGER NOT NULL,
    json TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    type TEXT NOT NULL,
    status TEXT NOT NULL,
    progress INTEGER NOT NULL DEFAULT 0,
    stage TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS job_items (
    id TEXT PRIMARY KEY,
    job_id TEXT NOT NULL,
    input_path TEXT NOT NULL,
    output_path TEXT,
    status TEXT NOT NULL,
    error TEXT,
    retries INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (job_id) REFERENCES jobs(id)
);
CREATE INDEX IF NOT EXISTS idx_job_items_job_id ON job_items(job_id);
CREATE TABLE IF NOT EXISTS annotation_sets (
    id TEXT PRIMARY KEY,
    doc_hash TEXT NOT NULL,
    layers_json TEXT NOT NULL,
    protection_json TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS model_registry (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    path TEXT NOT NULL,
    sha256 TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS local_metrics (
    date TEXT PRIMARY KEY,
    counters_json TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

pub fn configure(conn: &Connection) -> PfResult<()> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;",
    )
    .map_err(|e| PfError::Storage(e.to_string()))?;
    Ok(())
}

pub fn migrate(conn: &Connection) -> PfResult<()> {
    let current: u32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|e| PfError::Storage(e.to_string()))?;
    if current > SCHEMA_VERSION {
        return Err(PfError::Storage(format!(
            "数据库版本 {current} 高于当前程序支持的 {SCHEMA_VERSION}"
        )));
    }
    if current == 0 {
        conn.execute_batch(MIGRATION_V1)
            .map_err(|e| PfError::Storage(e.to_string()))?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)
            .map_err(|e| PfError::Storage(e.to_string()))?;
    }
    Ok(())
}

pub fn integrity_check(conn: &Connection) -> PfResult<()> {
    let result: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|e| PfError::Storage(e.to_string()))?;
    if result == "ok" {
        Ok(())
    } else {
        Err(PfError::Storage(format!("数据库损坏：{result}")))
    }
}
