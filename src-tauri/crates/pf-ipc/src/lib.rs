//! 接口层：Tauri 命令、事件与 DTO。唯一允许同时依赖全部下层的 crate。

pub mod commands;
pub mod contracts;
pub mod dto;
pub mod events;

use events::JobEventObserver;
use pf_core::config::ConfigStore;
use pf_core::{ImageDoc, PfError, PfResult, PixelImage};
use pf_scheduler::JobManager;
use pf_storage::Database;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::AppHandle;
use uuid::Uuid;

pub struct AppState {
    pub docs: Mutex<HashMap<Uuid, ImageDoc>>,
    /// 当前会话的工作像素副本；不通过 IPC 传输，也不写入 ImageDoc。
    pub images: Mutex<HashMap<Uuid, PixelImage>>,
    pub db: Arc<Database>,
    pub registry: pf_codec::CodecRegistry,
    pub scheduler: Arc<JobManager>,
    pub config: Mutex<ConfigStore>,
    /// 串行化单图“读取文档/像素→计算→写回”事务，避免并发命令丢失更新。
    /// 粒度为整个应用的编辑操作；单用户桌面场景下比长时间持有文档 HashMap 锁更简单安全。
    pub edit_lock: Mutex<()>,
}

impl AppState {
    pub fn new(config_path: impl AsRef<Path>) -> PfResult<Self> {
        contracts::verify_contracts();
        let config = ConfigStore::load_or_create(config_path)?;
        let data_dir = config.get().data_dir.clone();
        for sub in [
            "models/builtin",
            "models/downloaded",
            "cache/thumbnails",
            "cache/temp",
            "exports",
        ] {
            std::fs::create_dir_all(data_dir.join(sub))?;
        }
        let db = Arc::new(Database::open(data_dir.join("data.db"))?);
        Ok(Self {
            docs: Mutex::new(HashMap::new()),
            images: Mutex::new(HashMap::new()),
            db,
            registry: pf_codec::CodecRegistry::new(),
            scheduler: Arc::new(JobManager::new()),
            config: Mutex::new(config),
            edit_lock: Mutex::new(()),
        })
    }

    pub fn attach_observer(&self, app: AppHandle) {
        self.scheduler.add_observer(Arc::new(JobEventObserver::new(app, self.db.clone())));
    }

    pub fn get_doc(&self, id: Uuid) -> PfResult<ImageDoc> {
        self.docs
            .lock()
            .map_err(|_| PfError::Storage("文档表锁已损坏".into()))?
            .get(&id)
            .cloned()
            .ok_or_else(|| PfError::InvalidInput(format!("文档 {id} 不存在")))
    }

    pub fn put_doc(&self, doc: ImageDoc) -> PfResult<()> {
        self.docs
            .lock()
            .map_err(|_| PfError::Storage("文档表锁已损坏".into()))?
            .insert(doc.id, doc);
        Ok(())
    }

    /// 保存或替换文档的工作像素副本。
    ///
    /// # 参数
    /// - `id`：文档 ID。
    /// - `image`：已解码或已处理的 RGBA 图像。
    ///
    /// # 异常
    /// 图像表锁损坏时返回 [`PfError::Storage`]。
    pub fn put_image(&self, id: Uuid, image: PixelImage) -> PfResult<()> {
        self.images
            .lock()
            .map_err(|_| PfError::Storage("图像工作表锁已损坏".into()))?
            .insert(id, image);
        Ok(())
    }

    /// 克隆文档当前工作图像，避免在像素计算期间持有全局锁。
    ///
    /// # 参数
    /// - `id`：文档 ID。
    ///
    /// # 异常
    /// 文档未打开或工作副本缺失时返回 [`PfError::InvalidInput`]。
    pub fn get_image(&self, id: Uuid) -> PfResult<PixelImage> {
        self.images
            .lock()
            .map_err(|_| PfError::Storage("图像工作表锁已损坏".into()))?
            .get(&id)
            .cloned()
            .ok_or_else(|| PfError::InvalidInput(format!("文档 {id} 的图像工作副本不存在")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contracts_are_verified() {
        contracts::verify_contracts();
    }
}
