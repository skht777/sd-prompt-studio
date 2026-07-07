//! catalog.sqlite への読み取り専用アクセス(検索・タグ詳細)

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("カタログを開けません: {0}")]
    Open(#[source] rusqlite::Error),
    #[error("クエリ実行に失敗しました: {0}")]
    Query(#[from] rusqlite::Error),
    #[error("不明な軸フィルタ: {0}")]
    UnknownAxis(String),
}

/// catalog.sqlite への読み取り専用アクセサ。
/// 接続はリクエストごとに開く(読み取り専用のため軽量。遅ければプール化を検討)
#[derive(Clone)]
pub struct Catalog {
    path: PathBuf,
}

impl Catalog {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn open(&self) -> Result<Connection, CatalogError> {
        Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(CatalogError::Open)
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use crate::test_support::build_test_catalog;

    #[test]
    fn カタログを読み取り専用で開ける() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let conn = catalog.open().unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM tags", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 8);
        // 読み取り専用: 書き込みは失敗する
        assert!(conn.execute("DELETE FROM tags", []).is_err());
    }

    #[test]
    fn 存在しないパスはOpenエラー() {
        let catalog = Catalog::new("/no/such/catalog.sqlite");
        assert!(matches!(catalog.open(), Err(CatalogError::Open(_))));
    }
}
