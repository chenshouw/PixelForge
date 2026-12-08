use crate::{PfError, PfResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub data_dir: PathBuf,
    pub worker_override: Option<usize>,
    /// 默认关闭。仅在用户明确授权后才允许匿名统计上报。
    pub metrics_opt_in: bool,
    pub schema_version: u32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            data_dir: default_data_dir(),
            worker_override: None,
            metrics_opt_in: false,
            schema_version: 1,
        }
    }
}

pub fn default_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from);
    match base {
        Some(path) => path.join("PixelForge"),
        None => PathBuf::from("PixelForge"),
    }
}

/// SDD 6.1：核心数减一，下限 2，上限 15。
pub fn effective_worker_count(override_value: Option<usize>) -> usize {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    match override_value {
        Some(value) => value.clamp(2, 15),
        None => cores.saturating_sub(1).clamp(2, 15),
    }
}

pub struct ConfigStore {
    path: PathBuf,
    config: AppConfig,
}

impl ConfigStore {
    pub fn load_or_create(path: impl AsRef<Path>) -> PfResult<Self> {
        let path = path.as_ref().to_path_buf();
        let config = if path.exists() {
            let text = std::fs::read_to_string(&path)?;
            toml::from_str::<AppConfig>(&text).map_err(|e| PfError::Config(e.to_string()))?
        } else {
            let config = AppConfig::default();
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            Self::write_atomic(&path, &config)?;
            config
        };
        Ok(Self { path, config })
    }

    pub fn get(&self) -> &AppConfig {
        &self.config
    }

    pub fn update(&mut self, config: AppConfig) -> PfResult<()> {
        Self::write_atomic(&self.path, &config)?;
        self.config = config;
        Ok(())
    }

    fn write_atomic(path: &Path, config: &AppConfig) -> PfResult<()> {
        let text = toml::to_string_pretty(config).map_err(|e| PfError::Config(e.to_string()))?;
        let temp = path.with_extension("toml.tmp");
        std::fs::write(&temp, text)?;
        std::fs::rename(&temp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_count_bounds() {
        assert_eq!(effective_worker_count(Some(99)), 15);
        assert_eq!(effective_worker_count(Some(0)), 2);
    }
}
