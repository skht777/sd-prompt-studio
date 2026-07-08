//! レシピ CRUD(user.sqlite。M2 設計 §8)
//!
//! - slots は {axis: [{name, weight?}]} の JSON 文字列で保存する(SlotTagIn で型検証してから
//!   直列化。不正な構造の JSON を DB に入れない)
//! - model はプリセット存在を検証しない(YAML 削除後もレシピは開ける — フロントで対処)
//! - 時刻は `SQLite` の `strftime` による UTC ISO8601(依存クレート追加を避ける)
//! - 検索・エクスポートは M4(本モジュールは保存・一覧・取得・上書き・複製・削除の最小形)

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::services::compose::{LoraIn, SlotTagIn};
use crate::services::presets::REQUIRED_SLOT_AXES;
use crate::services::user_db::UserDbError;

#[derive(Debug, thiserror::Error)]
pub enum RecipeError {
    #[error("レシピが見つかりません: {0}")]
    NotFound(i64),
    #[error("レシピ名が空です")]
    EmptyName,
    #[error("不明なスロット軸: {0}")]
    UnknownSlot(String),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
    #[error(transparent)]
    UserDb(#[from] UserDbError),
    #[error("slots の直列化に失敗: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Deserialize)]
pub struct RecipeInput {
    pub name: String,
    pub model: String,
    #[serde(default)]
    pub memo: String,
    pub slots: HashMap<String, Vec<SlotTagIn>>,
    #[serde(default)]
    pub loras: Vec<LoraIn>,
}

#[derive(Debug, Serialize)]
pub struct RecipeSummary {
    pub id: i64,
    pub name: String,
    pub model: String,
    pub memo: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct Recipe {
    pub id: i64,
    pub name: String,
    pub model: String,
    pub memo: String,
    pub slots: serde_json::Value,
    pub loras: serde_json::Value,
    pub created_at: String,
    pub updated_at: String,
}

pub fn create(conn: &Connection, input: &RecipeInput) -> Result<Recipe, RecipeError> {
    validate_input(input)?;
    let slots_json = serde_json::to_string(&input.slots)?;
    let loras_json = serde_json::to_string(&input.loras)?;
    conn.execute(
        "INSERT INTO recipes(name, model, memo, slots_json, loras_json, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5,
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
        params![input.name, input.model, input.memo, slots_json, loras_json],
    )?;
    get(conn, conn.last_insert_rowid())
}

pub fn list(conn: &Connection) -> Result<Vec<RecipeSummary>, RecipeError> {
    let mut stmt = conn.prepare(
        "SELECT id, name, model, memo, created_at, updated_at
         FROM recipes ORDER BY updated_at DESC, id DESC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(RecipeSummary {
                id: r.get(0)?,
                name: r.get(1)?,
                model: r.get(2)?,
                memo: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn get(conn: &Connection, id: i64) -> Result<Recipe, RecipeError> {
    let row = conn
        .query_row(
            "SELECT id, name, model, memo, slots_json, loras_json, created_at, updated_at
             FROM recipes WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                ))
            },
        )
        .optional()?;
    let Some((rid, name, model, memo, slots_json, loras_json, created_at, updated_at)) = row else {
        return Err(RecipeError::NotFound(id));
    };
    Ok(Recipe {
        id: rid,
        name,
        model,
        memo,
        slots: serde_json::from_str(&slots_json)?,
        loras: serde_json::from_str(&loras_json)?,
        created_at,
        updated_at,
    })
}

pub fn update(conn: &Connection, id: i64, input: &RecipeInput) -> Result<Recipe, RecipeError> {
    validate_input(input)?;
    let slots_json = serde_json::to_string(&input.slots)?;
    let loras_json = serde_json::to_string(&input.loras)?;
    let n = conn.execute(
        "UPDATE recipes
         SET name = ?1, model = ?2, memo = ?3, slots_json = ?4, loras_json = ?5,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?6",
        params![
            input.name,
            input.model,
            input.memo,
            slots_json,
            loras_json,
            id
        ],
    )?;
    if n == 0 {
        return Err(RecipeError::NotFound(id));
    }
    get(conn, id)
}

pub fn duplicate(conn: &Connection, id: i64) -> Result<Recipe, RecipeError> {
    // 元レシピの存在確認を兼ねて取得する(不存在は NotFound)
    let src = get(conn, id)?;
    conn.execute(
        "INSERT INTO recipes(name, model, memo, slots_json, loras_json, created_at, updated_at)
         SELECT name || ' (コピー)', model, memo, slots_json, loras_json,
                strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         FROM recipes WHERE id = ?1",
        [src.id],
    )?;
    get(conn, conn.last_insert_rowid())
}

pub fn delete(conn: &Connection, id: i64) -> Result<(), RecipeError> {
    let n = conn.execute("DELETE FROM recipes WHERE id = ?1", [id])?;
    if n == 0 {
        return Err(RecipeError::NotFound(id));
    }
    Ok(())
}

fn validate_input(input: &RecipeInput) -> Result<(), RecipeError> {
    if input.name.trim().is_empty() {
        return Err(RecipeError::EmptyName);
    }
    // 既知の軸のみ永続化する(開いたとき compose が unknown-slot にならないよう入口で弾く。
    // quality はプリセット専任のため compose と同じく拒否)
    for axis in input.slots.keys() {
        let known =
            axis == "other" || axis == "negative" || REQUIRED_SLOT_AXES.contains(&axis.as_str());
        if !known {
            return Err(RecipeError::UnknownSlot(axis.clone()));
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::collections::HashMap;

    use crate::services::compose::SlotTagIn;
    use crate::services::user_db::UserDb;

    use super::*;

    fn test_db() -> (tempfile::TempDir, UserDb) {
        let dir = tempfile::tempdir().unwrap();
        let db = UserDb::init(dir.path().join("user.sqlite")).unwrap();
        (dir, db)
    }

    fn input(name: &str) -> RecipeInput {
        RecipeInput {
            name: name.to_string(),
            model: "noobai-xl-vpred".to_string(),
            memo: "メモ".to_string(),
            slots: HashMap::from([(
                "expression".to_string(),
                vec![
                    SlotTagIn {
                        name: "smile".to_string(),
                        weight: Some(0.8),
                    },
                    SlotTagIn {
                        name: "blush".to_string(),
                        weight: None,
                    },
                ],
            )]),
            loras: vec![],
        }
    }

    #[test]
    fn 保存して取得できる() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("学園もの")).unwrap();
        let got = get(&conn, saved.id).unwrap();
        assert_eq!(got.name, "学園もの");
        assert_eq!(got.model, "noobai-xl-vpred");
        assert_eq!(got.slots["expression"][0]["name"], "smile");
        assert_eq!(got.slots["expression"][0]["weight"], 0.8);
        // weight なしのタグは weight キー自体を持たない(1.0 の混入を防ぐ)
        assert!(got.slots["expression"][1].get("weight").is_none());
        // ミリ秒精度の UTC ISO8601(同一秒更新でも一覧順が安定する)
        assert!(got.created_at.ends_with('Z') && got.created_at.contains('.'));
    }

    #[test]
    fn lorasを保存して取得すると復元される() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let mut with_loras = input("LoRA付き");
        with_loras.loras = vec![LoraIn {
            name: "my_lora".to_string(),
            model_weight: 0.8,
            clip_weight: 0.7,
        }];
        let saved = create(&conn, &with_loras).unwrap();
        let got = get(&conn, saved.id).unwrap();
        assert_eq!(got.loras[0]["name"], "my_lora");
        assert_eq!(got.loras[0]["model_weight"], 0.8);
        assert_eq!(got.loras[0]["clip_weight"], 0.7);
    }

    #[test]
    fn lorasを省略すると空配列で保存される() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("LoRAなし")).unwrap();
        let got = get(&conn, saved.id).unwrap();
        assert_eq!(got.loras, serde_json::json!([]));
    }

    #[test]
    fn 複製はlorasも引き継ぐ() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let mut with_loras = input("LoRA付き原本");
        with_loras.loras = vec![LoraIn {
            name: "my_lora".to_string(),
            model_weight: 0.8,
            clip_weight: 0.7,
        }];
        let saved = create(&conn, &with_loras).unwrap();
        let copy = duplicate(&conn, saved.id).unwrap();
        assert_eq!(copy.loras, saved.loras);
    }

    #[test]
    fn 未知のスロット軸を含むslotsはUnknownSlotエラー() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let mut bad = input("x");
        bad.slots = HashMap::from([("bogus".to_string(), vec![])]);
        assert!(matches!(
            create(&conn, &bad),
            Err(RecipeError::UnknownSlot(axis)) if axis == "bogus"
        ));
        // quality はプリセット専任のため compose 同様に拒否する
        let mut quality = input("y");
        quality.slots = HashMap::from([("quality".to_string(), vec![])]);
        assert!(matches!(
            create(&conn, &quality),
            Err(RecipeError::UnknownSlot(_))
        ));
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
    fn 上書きで内容が更新される() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("v1")).unwrap();
        let updated = update(&conn, saved.id, &input("v2")).unwrap();
        assert_eq!(updated.id, saved.id);
        assert_eq!(updated.name, "v2");
        assert_eq!(updated.created_at, saved.created_at);
    }

    #[test]
    fn 複製はコピーサフィックス付きの新規レコードになる() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("原本")).unwrap();
        let copy = duplicate(&conn, saved.id).unwrap();
        assert_ne!(copy.id, saved.id);
        assert_eq!(copy.name, "原本 (コピー)");
        assert_eq!(copy.slots, saved.slots);
    }

    #[test]
    fn 削除後の取得はNotFoundになる() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("消す")).unwrap();
        delete(&conn, saved.id).unwrap();
        assert!(matches!(
            get(&conn, saved.id),
            Err(RecipeError::NotFound(_))
        ));
        assert!(matches!(
            delete(&conn, saved.id),
            Err(RecipeError::NotFound(_))
        ));
    }

    #[test]
    fn 空白のみの名前はEmptyNameエラー() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let mut bad = input("  ");
        bad.name = "  ".to_string();
        assert!(matches!(create(&conn, &bad), Err(RecipeError::EmptyName)));
    }

    #[test]
    fn initは再実行してもデータを保持する() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        let db = UserDb::init(&path).unwrap();
        let conn = db.open().unwrap();
        create(&conn, &input("残る")).unwrap();
        drop(conn);
        // 再起動相当: CREATE TABLE IF NOT EXISTS のため既存データは残る
        let db2 = UserDb::init(&path).unwrap();
        let conn2 = db2.open().unwrap();
        assert_eq!(list(&conn2).unwrap().len(), 1);
    }
}
