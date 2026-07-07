//! user.sqlite への接続とスキーマ管理(M2 設計 §8)
//!
//! - 書き込みは user.sqlite のみ(catalog.sqlite は読み取り専用の規約を維持)
//! - 起動時に `init()` でファイル・スキーマを作成する(WAL)。接続はリクエストごとに開く
//! - `rusqlite` は同期のため、ルーターからは必ず `spawn_blocking` 経由で使うこと

use std::path::PathBuf;

use rusqlite::Connection;

#[derive(Debug, thiserror::Error)]
pub enum UserDbError {
    #[error("user.sqlite の親ディレクトリを作成できません: {0}")]
    CreateDir(#[source] std::io::Error),
    #[error("user.sqlite を開けません: {0}")]
    Open(#[source] rusqlite::Error),
    #[error("user.sqlite のスキーマ初期化に失敗: {0}")]
    Schema(#[source] rusqlite::Error),
}

/// スキーマ v1(M2 設計 §8 で凍結。`user_translations` 等は将来追加)
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS recipes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  model TEXT NOT NULL,
  memo TEXT NOT NULL DEFAULT '',
  slots_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
INSERT INTO meta(key, value) VALUES ('schema_version', '1')
  ON CONFLICT(key) DO NOTHING;
";

/// user.sqlite への接続ファクトリ(Clone して `spawn_blocking` へ渡す)
#[derive(Clone)]
pub struct UserDb {
    path: PathBuf,
}

impl UserDb {
    /// ファイル・スキーマを作成して接続可能な状態にする(起動時に1回)
    pub fn init(path: impl Into<PathBuf>) -> Result<Self, UserDbError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(UserDbError::CreateDir)?;
        }
        let db = Self { path };
        let conn = db.open()?;
        conn.execute_batch(SCHEMA).map_err(UserDbError::Schema)?;
        Ok(db)
    }

    pub fn open(&self) -> Result<Connection, UserDbError> {
        let conn = Connection::open(&self.path).map_err(UserDbError::Open)?;
        // WAL: 読み取りの並行性を確保する(backend-rust.md)。
        // 書き込みどうしは直列化されるため、busy_timeout なしでは連打で即 SQLITE_BUSY になる
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(UserDbError::Open)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(UserDbError::Open)?;
        Ok(conn)
    }
}
