//! 共起サジェスト(m4-design §2)。cooccurrence を照会する Catalog 拡張
//!
//! - 受理する提案先軸は `SUGGEST_AXES`(コンテンツ 9 軸)のみ。フロント
//!   `types/suggest.ts` と同一集合を保つこと
//! - ランキング: 一致した入力タグ数 DESC → PMI(一致分の最大値)DESC → count 合計 DESC
//! - ja / `ja_source` は translations から(starters API と同形)

use serde::Serialize;

use crate::services::catalog::{Catalog, CatalogError};

#[derive(Debug, Serialize)]
pub struct SuggestHit {
    pub name: String,
    pub ja: Option<String>,
    pub ja_source: Option<String>,
    pub post_count: i64,
    pub pmi: f64,
    pub count: i64,
    pub matched: i64,
}

/// suggest が受理する提案先軸(`SUGGEST_AXES`)→ `cooccurrence.axis_b` の条件。
/// 検索の `axis_clause` と異なり character / artist は受理しない
/// (§1 の除外により共起側に存在しないため)
fn suggest_axis_clause(axis: &str) -> Result<&'static str, CatalogError> {
    Ok(match axis {
        "appearance" => " AND c.axis_b = 'appearance'",
        "expression" => " AND c.axis_b = 'expression'",
        "attire" => " AND c.axis_b = 'attire'",
        "activity" => " AND c.axis_b = 'activity'",
        "nsfw_act" => " AND c.axis_b = 'nsfw_act'",
        "framing" => " AND c.axis_b = 'framing'",
        "location" => " AND c.axis_b = 'location'",
        "time_weather" => " AND c.axis_b = 'time_weather'",
        "other" => " AND (c.axis_b IS NULL OR c.axis_b = 'other_content')",
        unknown => return Err(CatalogError::UnknownAxis(unknown.to_string())),
    })
}

impl Catalog {
    /// 入力タグ集合と共起する提案先軸のタグを返す(m4-design §2)。
    /// - `tags` は正準化済み前提(ルーターが `canonical_name` を適用する)
    /// - ランキング: 一致数 DESC → PMI 最大値 DESC → count 合計 DESC
    /// - ボード上の既存タグの除外はフロント側の責務(API は素通し)
    pub fn suggest(
        &self,
        tags: &[String],
        axis: &str,
        limit: u32,
    ) -> Result<Vec<SuggestHit>, CatalogError> {
        let axis_sql = suggest_axis_clause(axis)?;
        if tags.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.open()?;
        // IN 句のプレースホルダを件数分生成(値はすべてバインド — SQL 構造は固定形)。
        // tr.ja / tr.source は GROUP BY c.tag_b に対して一意(translations は tag PK)
        let placeholders = vec!["?"; tags.len()].join(", ");
        let sql = format!(
            "SELECT c.tag_b, tr.ja, tr.source, t.post_count,
                    MAX(c.pmi), SUM(c.count), COUNT(*)
             FROM cooccurrence c
             JOIN tags t ON t.name = c.tag_b
             LEFT JOIN translations tr ON tr.tag = c.tag_b
             WHERE c.tag_a IN ({placeholders}){axis_sql}
             GROUP BY c.tag_b
             ORDER BY COUNT(*) DESC, MAX(c.pmi) DESC, SUM(c.count) DESC
             LIMIT ?"
        );
        let mut params: Vec<&dyn rusqlite::ToSql> =
            tags.iter().map(|t| t as &dyn rusqlite::ToSql).collect();
        params.push(&limit);
        let mut stmt = conn.prepare(&sql)?;
        let hits = stmt
            .query_map(&params[..], |row| {
                Ok(SuggestHit {
                    name: row.get(0)?,
                    ja: row.get(1)?,
                    ja_source: row.get(2)?,
                    post_count: row.get(3)?,
                    pmi: row.get(4)?,
                    count: row.get(5)?,
                    matched: row.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(hits)
    }

    /// cooccurrence の行数(起動時の縮退検知用 — 空なら共起サジェストは常に空)
    pub fn count_cooccurrence(&self) -> Result<i64, CatalogError> {
        let conn = self.open()?;
        Ok(conn.query_row("SELECT COUNT(*) FROM cooccurrence", [], |r| r.get(0))?)
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use crate::services::catalog::{Catalog, CatalogError};
    use crate::test_support::build_test_catalog;

    fn names(hits: &[super::SuggestHit]) -> Vec<&str> {
        hits.iter().map(|h| h.name.as_str()).collect()
    }

    #[test]
    fn 一致した入力タグ数が多い候補が先に来る() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let tags = vec!["1girl".to_string(), "classroom".to_string()];
        let hits = catalog.suggest(&tags, "attire", 10).unwrap();

        // school uniform は matched 2(serafuku / pleated skirt は matched 1〜2 だが
        // serafuku も 1girl+classroom 両方と共起で matched 2 — pmi 4.8 > 4.2 で先)
        assert_eq!(hits[0].name, "serafuku");
        assert_eq!(hits[0].matched, 2);
        assert_eq!(hits[1].name, "school uniform");
        assert_eq!(hits[1].matched, 2);
    }

    #[test]
    fn 同一致数はPMI降順さらにcount合計降順で並ぶ() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let tags = vec!["1girl".to_string()];
        let hits = catalog.suggest(&tags, "attire", 10).unwrap();

        // 全候補 matched 1。pmi: pleated skirt/serafuku=4.8 > school uniform=2.5。
        // pmi 同値の 2 件は count(700 > 400)で pleated skirt が先
        assert_eq!(
            names(&hits),
            ["pleated skirt", "serafuku", "school uniform"]
        );
    }

    #[test]
    fn 提案先軸でフィルタされjaとja_sourceとpost_countが付く() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let tags = vec!["1girl".to_string(), "classroom".to_string()];
        let hits = catalog.suggest(&tags, "expression", 10).unwrap();

        assert_eq!(names(&hits), ["smile"]);
        assert_eq!(hits[0].ja.as_deref(), Some("笑顔"));
        assert_eq!(hits[0].ja_source.as_deref(), Some("manual"));
        assert_eq!(hits[0].post_count, 1_893_401);
    }

    #[test]
    fn otherはaxis_bがNULLの候補を対象にする() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let tags = vec!["school uniform".to_string()];
        let hits = catalog.suggest(&tags, "other", 10).unwrap();

        // watercolor (medium) は axis_map 未分類(axis_b NULL)→ other 扱い
        assert_eq!(names(&hits), ["watercolor (medium)"]);
    }

    #[test]
    fn 共起テーブルの行数を数えられる() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);
        assert_eq!(catalog.count_cooccurrence().unwrap(), 9);
    }

    #[test]
    fn 受理外の軸はUnknownAxisになる() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        for bad in [
            "subject",
            "rating",
            "style",
            "character",
            "artist",
            "quality",
        ] {
            let got = catalog.suggest(&["1girl".to_string()], bad, 10);
            assert!(
                matches!(got, Err(CatalogError::UnknownAxis(ref a)) if a == bad),
                "{bad} は受理してはいけない"
            );
        }
    }

    #[test]
    fn 入力タグが空なら空配列を返す() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);
        assert!(catalog.suggest(&[], "attire", 10).unwrap().is_empty());
    }

    #[test]
    fn limitで件数が制限される() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let tags = vec!["1girl".to_string()];
        let hits = catalog.suggest(&tags, "attire", 2).unwrap();
        assert_eq!(hits.len(), 2);
    }
}
