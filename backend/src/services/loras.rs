//! `LoRA` 登録の CRUD(user.sqlite v2。M3 設計 §7)
//!
//! - `LoRA` はタグと別レーン(直列化は compose の `lora_suffix`、トークン計数外)
//! - `trigger_words` はカンマ区切りタグ列(デザイナーが「タグとして投入」する際に分解)

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::services::user_db::UserDbError;

#[derive(Debug, thiserror::Error)]
pub enum LoraError {
    #[error("LoRA が見つかりません: {0}")]
    NotFound(i64),
    #[error("LoRA 名が空です")]
    EmptyName,
    #[error("LoRA 名に使用できない文字があります(: < >): {0}")]
    InvalidName(String),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
    #[error(transparent)]
    UserDb(#[from] UserDbError),
}

#[derive(Debug, Deserialize)]
pub struct LoraInput {
    pub name: String,
    #[serde(default)]
    pub trigger_words: String,
    pub model_weight: f64,
    pub clip_weight: f64,
    #[serde(default)]
    pub memo: String,
}

#[derive(Debug, Serialize)]
pub struct Lora {
    pub id: i64,
    pub name: String,
    pub trigger_words: String,
    pub model_weight: f64,
    pub clip_weight: f64,
    pub memo: String,
    pub created_at: String,
    pub updated_at: String,
}

pub fn create(conn: &Connection, input: &LoraInput) -> Result<Lora, LoraError> {
    validate_input(input)?;
    conn.execute(
        "INSERT INTO loras(name, trigger_words, model_weight, clip_weight, memo, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5,
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
        params![input.name, input.trigger_words, input.model_weight, input.clip_weight, input.memo],
    )?;
    get(conn, conn.last_insert_rowid())
}

pub fn list(conn: &Connection) -> Result<Vec<Lora>, LoraError> {
    let mut stmt = conn.prepare(
        "SELECT id, name, trigger_words, model_weight, clip_weight, memo, created_at, updated_at
         FROM loras ORDER BY updated_at DESC, id DESC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Lora {
                id: r.get(0)?,
                name: r.get(1)?,
                trigger_words: r.get(2)?,
                model_weight: r.get(3)?,
                clip_weight: r.get(4)?,
                memo: r.get(5)?,
                created_at: r.get(6)?,
                updated_at: r.get(7)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn get(conn: &Connection, id: i64) -> Result<Lora, LoraError> {
    let row = conn
        .query_row(
            "SELECT id, name, trigger_words, model_weight, clip_weight, memo, created_at, updated_at
             FROM loras WHERE id = ?1",
            [id],
            |r| {
                Ok(Lora {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    trigger_words: r.get(2)?,
                    model_weight: r.get(3)?,
                    clip_weight: r.get(4)?,
                    memo: r.get(5)?,
                    created_at: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            },
        )
        .optional()?;
    row.ok_or(LoraError::NotFound(id))
}

pub fn update(conn: &Connection, id: i64, input: &LoraInput) -> Result<Lora, LoraError> {
    validate_input(input)?;
    let n = conn.execute(
        "UPDATE loras SET name = ?1, trigger_words = ?2, model_weight = ?3, clip_weight = ?4,
             memo = ?5, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?6",
        params![
            input.name,
            input.trigger_words,
            input.model_weight,
            input.clip_weight,
            input.memo,
            id
        ],
    )?;
    if n == 0 {
        return Err(LoraError::NotFound(id));
    }
    get(conn, id)
}

pub fn delete(conn: &Connection, id: i64) -> Result<(), LoraError> {
    let n = conn.execute("DELETE FROM loras WHERE id = ?1", [id])?;
    if n == 0 {
        return Err(LoraError::NotFound(id));
    }
    Ok(())
}

fn validate_input(input: &LoraInput) -> Result<(), LoraError> {
    if input.name.trim().is_empty() {
        return Err(LoraError::EmptyName);
    }
    // <lora:name:mw:cw> 構文を壊す文字を登録段階で弾く(compose 側は登録経由が正規経路)
    if input.name.contains([':', '<', '>']) {
        return Err(LoraError::InvalidName(input.name.clone()));
    }
    Ok(())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use crate::services::user_db::UserDb;

    fn test_db() -> (tempfile::TempDir, UserDb) {
        let dir = tempfile::tempdir().unwrap();
        let db = UserDb::init(dir.path().join("user.sqlite")).unwrap();
        (dir, db)
    }

    fn input(name: &str) -> LoraInput {
        LoraInput {
            name: name.to_string(),
            trigger_words: "trigger1, trigger2".to_string(),
            model_weight: 0.8,
            clip_weight: 0.7,
            memo: "メモ".to_string(),
        }
    }

    #[test]
    fn 登録して取得できる() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("my_lora")).unwrap();
        let got = get(&conn, saved.id).unwrap();
        assert_eq!(got.name, "my_lora");
        assert_eq!(got.trigger_words, "trigger1, trigger2");
        assert!((got.model_weight - 0.8).abs() < 1e-9);
        assert!((got.clip_weight - 0.7).abs() < 1e-9);
        assert_eq!(got.memo, "メモ");
        assert!(got.created_at.ends_with('Z') && got.created_at.contains('.'));
    }

    #[test]
    fn 一覧はupdated_at降順で返る() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let first = create(&conn, &input("最初")).unwrap();
        let second = create(&conn, &input("あと")).unwrap();
        let names: Vec<(i64, String)> = list(&conn)
            .unwrap()
            .into_iter()
            .map(|r| (r.id, r.name))
            .collect();
        // 同時刻の場合は id 降順がタイブレーク
        assert_eq!(
            names,
            [(second.id, "あと".into()), (first.id, "最初".into())]
        );
    }

    #[test]
    fn 更新で内容が変わる() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("v1")).unwrap();
        let updated = update(&conn, saved.id, &input("v2")).unwrap();
        assert_eq!(updated.id, saved.id);
        assert_eq!(updated.name, "v2");
        assert_eq!(updated.created_at, saved.created_at);
    }

    #[test]
    fn 削除後の取得はNotFoundになる() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("消す")).unwrap();
        delete(&conn, saved.id).unwrap();
        assert!(matches!(get(&conn, saved.id), Err(LoraError::NotFound(_))));
        assert!(matches!(
            delete(&conn, saved.id),
            Err(LoraError::NotFound(_))
        ));
    }

    #[test]
    fn 空白のみの名前はEmptyNameエラー() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let mut bad = input("  ");
        bad.name = "  ".to_string();
        assert!(matches!(create(&conn, &bad), Err(LoraError::EmptyName)));
    }

    #[test]
    fn 禁止文字を含む名前はInvalidNameエラー() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        for bad_name in ["a:b", "<lora>", "a>b"] {
            let mut bad = input("x");
            bad.name = bad_name.to_string();
            assert!(matches!(
                create(&conn, &bad),
                Err(LoraError::InvalidName(n)) if n == bad_name
            ));
        }
    }
}
