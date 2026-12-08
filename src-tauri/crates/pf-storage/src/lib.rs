//! 基础层：SQLite 持久化、Repository 封装与 schema 迁移。
//! 业务层只依赖本 crate 的接口，不依赖具体 SQL 实现。

pub mod repo;
pub mod schema;

pub use repo::Database;
