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
    #[error("未対応の schema_version: {0}(新しいアプリで作成された DB の可能性)")]
    UnsupportedVersion(String),
}

/// スキーマ v1(M2b で凍結)。冪等(IF NOT EXISTS / ON CONFLICT DO NOTHING)
const SCHEMA_V1: &str = "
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

/// v1 → v2(M3b: `LoRA` 登録 + レシピへの `loras_json` 追加)。
/// `ALTER TABLE` は非冪等のため `schema_version` のガード下でのみ実行し、
/// **`BEGIN IMMEDIATE`〜`COMMIT` で原子適用**する(途中失敗で「loras はあるが version=1」の
/// 中間状態が残ると次回 init の `CREATE TABLE` が失敗して起動不能になるため)
const MIGRATE_V2: &str = "
BEGIN IMMEDIATE;
CREATE TABLE loras (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  trigger_words TEXT NOT NULL DEFAULT '',
  model_weight REAL NOT NULL,
  clip_weight REAL NOT NULL,
  memo TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
ALTER TABLE recipes ADD COLUMN loras_json TEXT NOT NULL DEFAULT '[]';
UPDATE meta SET value = '2' WHERE key = 'schema_version';
COMMIT;
";

/// user.sqlite への接続ファクトリ(Clone して `spawn_blocking` へ渡す)
#[derive(Debug, Clone)]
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
        conn.execute_batch(SCHEMA_V1).map_err(UserDbError::Schema)?;
        // schema_version を読んで段階的に適用する(将来の v3 も同じ形で足す)
        let version: String = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .map_err(UserDbError::Schema)?;
        if version == "1" {
            conn.execute_batch(MIGRATE_V2)
                .map_err(UserDbError::Schema)?;
        } else if version != "2" {
            // 未知の schema_version(将来版・破損値)を成功扱いすると後続 CRUD が壊れる
            return Err(UserDbError::UnsupportedVersion(version));
        }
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

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn version(conn: &Connection) -> String {
        conn.query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn 新規DBはv2で作成されlorasとloras_json列を持つ() {
        let dir = tempfile::tempdir().unwrap();
        let db = UserDb::init(dir.path().join("user.sqlite")).unwrap();
        let conn = db.open().unwrap();
        assert_eq!(version(&conn), "2");
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM loras", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
        // recipes.loras_json 列が存在し既定 '[]'
        conn.execute(
            "INSERT INTO recipes(name, model, slots_json, created_at, updated_at)
             VALUES ('x', 'm', '{}', 't', 't')",
            [],
        )
        .unwrap();
        let loras_json: String = conn
            .query_row("SELECT loras_json FROM recipes WHERE name = 'x'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(loras_json, "[]");
    }

    #[test]
    fn v1のDBはデータを保持したままv2へ移行される() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        // v1 相当の DB を手組みする(M2b 時点のスキーマ)
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE recipes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL,
                   model TEXT NOT NULL, memo TEXT NOT NULL DEFAULT '', slots_json TEXT NOT NULL,
                   created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
                 CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta(key, value) VALUES ('schema_version', '1');
                 INSERT INTO recipes(name, model, slots_json, created_at, updated_at)
                   VALUES ('既存レシピ', 'm', '{}', 't', 't');",
            )
            .unwrap();
        }
        let db = UserDb::init(&path).unwrap();
        let conn = db.open().unwrap();
        assert_eq!(version(&conn), "2");
        let name: String = conn
            .query_row("SELECT name FROM recipes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "既存レシピ");
        let loras_json: String = conn
            .query_row("SELECT loras_json FROM recipes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(loras_json, "[]");
    }

    #[test]
    fn 移行が途中失敗しても中間状態を残さない() {
        // v1 のふりをした DB に「別スキーマの loras」を仕込むと MIGRATE_V2 の
        // CREATE TABLE が失敗する — トランザクションにより version は '1' のまま・
        // recipes 無傷・ALTER 未適用であること(原子性の検証)
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE recipes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL,
                   model TEXT NOT NULL, memo TEXT NOT NULL DEFAULT '', slots_json TEXT NOT NULL,
                   created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
                 CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta(key, value) VALUES ('schema_version', '1');
                 INSERT INTO recipes(name, model, slots_json, created_at, updated_at)
                   VALUES ('無傷であること', 'm', '{}', 't', 't');
                 CREATE TABLE loras (dummy TEXT);",
            )
            .unwrap();
        }
        assert!(UserDb::init(&path).is_err());
        let conn = Connection::open(&path).unwrap();
        assert_eq!(version(&conn), "1");
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM recipes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        // ALTER 未適用(loras_json 列が無い)
        assert!(
            conn.query_row("SELECT loras_json FROM recipes", [], |r| r
                .get::<_, String>(0))
                .is_err()
        );
    }

    #[test]
    fn 未知のschema_versionはエラーになる() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta(key, value) VALUES ('schema_version', '9');",
            )
            .unwrap();
        }
        assert!(matches!(
            UserDb::init(&path).unwrap_err(),
            UserDbError::UnsupportedVersion(v) if v == "9"
        ));
    }

    #[test]
    fn initは再実行しても冪等でデータを保持する() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        UserDb::init(&path).unwrap();
        let db = UserDb::init(&path).unwrap(); // 2回目(v2→v2)
        let conn = db.open().unwrap();
        assert_eq!(version(&conn), "2");
    }

    #[test]
    fn 移行が後段で失敗しても先行文がロールバックされる() {
        // v1 DB に loras_json 列だけを先に仕込むと MIGRATE_V2 の ALTER TABLE が
        // duplicate column で失敗する — トランザクションにより先行の
        // CREATE TABLE loras も取り消され、孤児テーブルが残らないこと
        // (BEGIN IMMEDIATE〜COMMIT を外すとこのテストは FAIL する)
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE recipes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL,
                   model TEXT NOT NULL, memo TEXT NOT NULL DEFAULT '', slots_json TEXT NOT NULL,
                   created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
                   loras_json TEXT NOT NULL DEFAULT '[]');
                 CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta(key, value) VALUES ('schema_version', '1');",
            )
            .unwrap();
        }
        assert!(UserDb::init(&path).is_err());
        let conn = Connection::open(&path).unwrap();
        // 先行の CREATE TABLE loras がロールバックされている(孤児が残らない)
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='loras'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0);
        let version: String = conn
            .query_row(
                "SELECT value FROM meta WHERE key='schema_version'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(version, "1");
    }
}
