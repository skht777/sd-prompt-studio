//! catalog.sqlite への読み取り専用アクセス(検索・タグ詳細)

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use thiserror::Error;

use crate::services::query_norm;

/// SELECT 句で共通の列リスト(FTS パス・フォールバックパス両方で使用)
const HIT_COLUMNS: &str =
    "t.name, tr.ja, tr.source, t.axis, t.category, t.post_count, COALESCE(tr.ja_norm, '')";

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("カタログを開けません: {0}")]
    Open(#[source] rusqlite::Error),
    #[error("クエリ実行に失敗しました: {0}")]
    Query(#[from] rusqlite::Error),
    #[error("不明な軸フィルタ: {0}")]
    UnknownAxis(String),
}

#[derive(Debug, Serialize, PartialEq)]
pub struct TagHit {
    pub name: String,
    pub ja: Option<String>,
    pub ja_source: Option<String>,
    pub axis: Option<String>,
    pub category: i64,
    pub post_count: i64,
    pub matched_via: String,
}

/// decompose の軸振り分けに使うタグ情報
#[derive(Debug, Clone)]
pub struct TagRouteInfo {
    pub axis: Option<String>,
    pub category: i64,
}

#[derive(Debug, Serialize)]
pub struct TagDetail {
    pub name: String,
    pub ja: Option<String>,
    pub ja_source: Option<String>,
    pub axis: Option<String>,
    pub category: i64,
    pub post_count: i64,
    pub aliases: Vec<String>,
    pub groups: Vec<TagGroupRef>,
}

/// 種カード表示用の翻訳エントリ(DB 列 source は API では `ja_source`)
#[derive(Debug, Clone)]
pub struct TranslationEntry {
    pub ja: Option<String>,
    pub ja_source: Option<String>,
}

/// タグが属するグループへの参照(TagDetail.groups / 横歩きの入口)
#[derive(Debug, Serialize)]
pub struct TagGroupRef {
    pub slug: String,
    pub label: String,
    pub axis: String,
}

/// タググループのツリーノード(GET /api/groups のレスポンス要素)
#[derive(Debug, Serialize)]
pub struct TagGroupNode {
    pub slug: String,
    pub parent_slug: Option<String>,
    pub axis: String,
    /// `label_ja` 優先、無ければ `label_en`
    pub label: String,
    /// 直下メンバー数(子グループ分は含まない)
    pub tag_count: i64,
    pub children: Vec<TagGroupNode>,
}

/// catalog.sqlite への読み取り専用アクセサ。
/// 接続はリクエストごとに開く(読み取り専用のため軽量。遅ければプール化を検討)
#[derive(Clone)]
pub struct Catalog {
    path: PathBuf,
}

/// 起動時にロードする catalog の全タグ語彙(M2 設計 §6 unknown-tag 判定用)
/// - `names`: 存在判定用。空 = catalog 縮退(unknown-tag ルールは発火させない)
/// - `by_popularity`: `post_count` 降順。前方一致の近傍候補を先頭から拾うと人気順になる
#[derive(Debug, Default)]
pub struct TagVocabulary {
    pub names: HashSet<String>,
    pub by_popularity: Vec<String>,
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

    /// タグを検索する(spec-m1 §2)。
    /// - 正規化後3文字以上: FTS5 trigram(name / `ja_norm` / aliases 列)
    /// - 3文字未満: フォールバック(name 前方一致 + `ja_norm` 部分一致)
    /// - 結果は `post_count` 降順。`matched_via` でヒット理由を返す
    pub fn search(
        &self,
        raw_query: &str,
        axis: Option<&str>,
        limit: u32,
    ) -> Result<Vec<TagHit>, CatalogError> {
        let q = query_norm::normalize_query(raw_query);
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let axis_sql = axis_clause(axis)?;
        let conn = self.open()?;
        // trigram トークナイザは3文字未満のクエリにマッチしないためフォールバックする
        if q.chars().count() >= 3 {
            let sql = format!(
                "SELECT {HIT_COLUMNS}
                 FROM search_index s
                 JOIN tags t ON t.rowid = s.rowid
                 LEFT JOIN translations tr ON tr.tag = t.name
                 WHERE search_index MATCH ?1{axis_sql}
                 ORDER BY t.post_count DESC
                 LIMIT ?2"
            );
            collect_hits(
                &conn,
                &sql,
                rusqlite::params![query_norm::fts_phrase(&q), limit],
                &q,
            )
        } else {
            let sql = format!(
                "SELECT {HIT_COLUMNS}
                 FROM tags t
                 LEFT JOIN translations tr ON tr.tag = t.name
                 WHERE (t.name LIKE ?1 || '%' OR tr.ja_norm LIKE '%' || ?1 || '%'){axis_sql}
                 ORDER BY t.post_count DESC
                 LIMIT ?2"
            );
            collect_hits(&conn, &sql, rusqlite::params![q, limit], &q)
        }
    }

    /// タグ詳細を返す。エイリアス名・underscore 表記は正準タグへ名寄せする
    pub fn tag_detail(&self, name: &str) -> Result<Option<TagDetail>, CatalogError> {
        let normalized = query_norm::normalize_query(name);
        let conn = self.open()?;
        let canonical = match conn.query_row(
            "SELECT consequent FROM aliases WHERE antecedent = ?1",
            [&normalized],
            |r| r.get::<_, String>(0),
        ) {
            Ok(c) => c,
            Err(rusqlite::Error::QueryReturnedNoRows) => normalized,
            Err(e) => return Err(e.into()),
        };
        let base = conn.query_row(
            "SELECT t.name, tr.ja, tr.source, t.axis, t.category, t.post_count
             FROM tags t LEFT JOIN translations tr ON tr.tag = t.name
             WHERE t.name = ?1",
            [&canonical],
            |row| {
                Ok(TagDetail {
                    name: row.get(0)?,
                    ja: row.get(1)?,
                    ja_source: row.get(2)?,
                    axis: row.get(3)?,
                    category: row.get(4)?,
                    post_count: row.get(5)?,
                    aliases: Vec::new(),
                    groups: Vec::new(),
                })
            },
        );
        let mut detail = match base {
            Ok(d) => d,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut stmt = conn
            .prepare("SELECT antecedent FROM aliases WHERE consequent = ?1 ORDER BY antecedent")?;
        detail.aliases = stmt
            .query_map([&canonical], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;

        // 所属グループ(横歩きの入口)。旧 catalog では空で縮退する
        if has_tag_groups(&conn)? {
            let mut stmt = conn.prepare(
                "SELECT g.slug, COALESCE(g.label_ja, g.label_en), g.axis
                 FROM tag_group_members m
                 JOIN tag_groups g ON g.slug = m.group_slug
                 WHERE m.tag = ?1
                 ORDER BY g.ord, g.slug",
            )?;
            detail.groups = stmt
                .query_map([&canonical], |r| {
                    Ok(TagGroupRef {
                        slug: r.get(0)?,
                        label: r.get(1)?,
                        axis: r.get(2)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
        }
        Ok(Some(detail))
    }

    /// aliases 全対(antecedent → consequent)をロードする。
    /// 起動時に1回呼び、compose のエイリアス正準化に使う(M2 設計: 起動時ロード方式)
    pub fn load_aliases(&self) -> Result<HashMap<String, String>, CatalogError> {
        let conn = self.open()?;
        let mut stmt = conn.prepare("SELECT antecedent, consequent FROM aliases")?;
        let map = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(map)
    }

    /// 複数タグ名の axis/category を1クエリで引く(decompose の軸振り分け用)
    pub fn lookup_axes(
        &self,
        names: &[String],
    ) -> Result<HashMap<String, TagRouteInfo>, CatalogError> {
        if names.is_empty() {
            return Ok(HashMap::new());
        }
        let conn = self.open()?;
        // IN 句のプレースホルダを件数分生成(値はすべてバインド — SQL 構造は固定形)
        let placeholders = vec!["?"; names.len()].join(", ");
        let sql = format!("SELECT name, axis, category FROM tags WHERE name IN ({placeholders})");
        let mut stmt = conn.prepare(&sql)?;
        let map = stmt
            .query_map(rusqlite::params_from_iter(names.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    TagRouteInfo {
                        axis: r.get(1)?,
                        category: r.get(2)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(map)
    }

    /// 複数タグ名の日本語訳と出典を1クエリで引く(starters のカード表示用)
    /// - 訳が存在しないタグは結果に含まれない
    pub fn lookup_translations(
        &self,
        names: &[String],
    ) -> Result<HashMap<String, TranslationEntry>, CatalogError> {
        if names.is_empty() {
            return Ok(HashMap::new());
        }
        let conn = self.open()?;
        let placeholders = vec!["?"; names.len()].join(", ");
        let sql = format!("SELECT tag, ja, source FROM translations WHERE tag IN ({placeholders})");
        let mut stmt = conn.prepare(&sql)?;
        let map = stmt
            .query_map(rusqlite::params_from_iter(names.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    TranslationEntry {
                        ja: r.get(1)?,
                        ja_source: r.get(2)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(map)
    }

    /// 複数タグ名の `post_count` を1クエリで引く(defaults のブラウズ用チップ表示)
    /// - 該当なしタグは結果に含まれない
    pub fn lookup_post_counts(
        &self,
        names: &[String],
    ) -> Result<HashMap<String, i64>, CatalogError> {
        if names.is_empty() {
            return Ok(HashMap::new());
        }
        let conn = self.open()?;
        let placeholders = vec!["?"; names.len()].join(", ");
        let sql = format!("SELECT name, post_count FROM tags WHERE name IN ({placeholders})");
        let mut stmt = conn.prepare(&sql)?;
        let map = stmt
            .query_map(rusqlite::params_from_iter(names.iter()), |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?
            .collect::<Result<_, _>>()?;
        Ok(map)
    }

    /// tags 全名を `post_count` 降順でロードする(起動時に1回)
    pub fn load_tag_vocabulary(&self) -> Result<TagVocabulary, CatalogError> {
        let conn = self.open()?;
        let mut stmt = conn.prepare("SELECT name FROM tags ORDER BY post_count DESC, name")?;
        let by_popularity: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let names = by_popularity.iter().cloned().collect();
        Ok(TagVocabulary {
            names,
            by_popularity,
        })
    }

    /// グループツリーを返す(spec-tag-discovery §6)。
    /// - axis はカタログ UI の語彙(`other` は `other_content` へ変換)。未知は `UnknownAxis`
    /// - `label_ja` 優先で label を解決し、ord 順に兄弟を並べる
    /// - `tag_groups` テーブルを持たない旧 catalog では空配列で縮退する
    pub fn list_groups(&self, axis: Option<&str>) -> Result<Vec<TagGroupNode>, CatalogError> {
        let axis_value = axis.map(group_axis_value).transpose()?;
        let conn = self.open()?;
        if !has_tag_groups(&conn)? {
            return Ok(Vec::new());
        }
        let mut stmt = conn.prepare(
            "SELECT g.slug, g.parent_slug, g.axis, COALESCE(g.label_ja, g.label_en),
                    (SELECT COUNT(*) FROM tag_group_members m WHERE m.group_slug = g.slug)
             FROM tag_groups g
             WHERE ?1 IS NULL OR g.axis = ?1
             ORDER BY g.ord, g.slug",
        )?;
        let flat = stmt
            .query_map(rusqlite::params![axis_value], |r| {
                Ok(TagGroupNode {
                    slug: r.get(0)?,
                    parent_slug: r.get(1)?,
                    axis: r.get(2)?,
                    label: r.get(3)?,
                    tag_count: r.get(4)?,
                    children: Vec::new(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(build_group_tree(flat))
    }

    /// グループの直下メンバーを `post_count` 降順で返す(spec-tag-discovery §6)。
    /// - グループ不在(旧 catalog の縮退含む)は None(ルーターで 404)
    /// - wiki 掲載順は DB の ord に保持されるが、既定の並びは実用優先で post 数順
    pub fn group_members(&self, slug: &str) -> Result<Option<Vec<TagHit>>, CatalogError> {
        let conn = self.open()?;
        if !has_tag_groups(&conn)? {
            return Ok(None);
        }
        let exists = conn
            .query_row("SELECT 1 FROM tag_groups WHERE slug = ?1", [slug], |_| {
                Ok(())
            })
            .optional()?;
        if exists.is_none() {
            return Ok(None);
        }
        // HIT_COLUMNS は検索用の ja_norm 列(7列目)を含むが、ここでは未使用(列定数の共有を優先)
        let sql = format!(
            "SELECT {HIT_COLUMNS}
             FROM tag_group_members m
             JOIN tags t ON t.name = m.tag
             LEFT JOIN translations tr ON tr.tag = t.name
             WHERE m.group_slug = ?1
             ORDER BY t.post_count DESC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let hits = stmt
            .query_map([slug], |row| {
                Ok(TagHit {
                    name: row.get(0)?,
                    ja: row.get(1)?,
                    ja_source: row.get(2)?,
                    axis: row.get(3)?,
                    category: row.get(4)?,
                    post_count: row.get(5)?,
                    matched_via: "group".to_string(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(hits))
    }
}

/// スロット軸 → カタログ問い合わせ条件(spec-m1 §2 のマッピング表)。
/// 値は固定語彙のみ受理する(SQL は静的文字列 — 外部入力を式に混ぜない)
fn axis_clause(axis: Option<&str>) -> Result<&'static str, CatalogError> {
    let Some(slot_axis) = axis else {
        return Ok("");
    };
    Ok(match slot_axis {
        "appearance" => " AND t.axis = 'appearance'",
        "expression" => " AND t.axis = 'expression'",
        "attire" => " AND t.axis = 'attire'",
        "activity" => " AND t.axis = 'activity'",
        "nsfw_act" => " AND t.axis = 'nsfw_act'",
        "framing" => " AND t.axis = 'framing'",
        "location" => " AND t.axis = 'location'",
        "time_weather" => " AND t.axis = 'time_weather'",
        "other" => " AND t.axis = 'other_content'",
        "character" => " AND t.category IN (4, 3)",
        "artist" => " AND t.category = 1",
        unknown => return Err(CatalogError::UnknownAxis(unknown.to_string())),
    })
}

/// タググループ用の軸語彙(検索の `axis_clause` と同じ受理集合。値は `tag_groups.axis` の語彙)
fn group_axis_value(axis: &str) -> Result<&'static str, CatalogError> {
    Ok(match axis {
        "appearance" => "appearance",
        "expression" => "expression",
        "attire" => "attire",
        "activity" => "activity",
        "nsfw_act" => "nsfw_act",
        "framing" => "framing",
        "location" => "location",
        "time_weather" => "time_weather",
        "other" => "other_content",
        // character/artist にグループは存在しない(常に空結果になる)が、UI の軸語彙として受理する
        "character" => "character",
        "artist" => "artist",
        unknown => return Err(CatalogError::UnknownAxis(unknown.to_string())),
    })
}

/// `tag_groups` テーブルの有無(スキーマ v1 の旧 catalog への縮退判定)
fn has_tag_groups(conn: &Connection) -> Result<bool, rusqlite::Error> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'tag_groups'",
        [],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// フラット行(ord 順)から `parent_slug` で木を組む。
/// 親が結果集合に無い行(軸フィルタで親が落ちた場合等)はトップ扱いにする
fn build_group_tree(flat: Vec<TagGroupNode>) -> Vec<TagGroupNode> {
    let slugs: HashSet<String> = flat.iter().map(|g| g.slug.clone()).collect();
    let mut by_parent: HashMap<Option<String>, Vec<TagGroupNode>> = HashMap::new();
    for node in flat {
        let key = match &node.parent_slug {
            Some(p) if slugs.contains(p) => Some(p.clone()),
            _ => None,
        };
        by_parent.entry(key).or_default().push(node);
    }
    attach_children(None, &mut by_parent)
}

fn attach_children(
    parent: Option<&str>,
    by_parent: &mut HashMap<Option<String>, Vec<TagGroupNode>>,
) -> Vec<TagGroupNode> {
    let mut nodes = by_parent
        .remove(&parent.map(String::from))
        .unwrap_or_default();
    for node in &mut nodes {
        let slug = node.slug.clone();
        node.children = attach_children(Some(&slug), by_parent);
    }
    nodes
}

fn collect_hits(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
    normalized_query: &str,
) -> Result<Vec<TagHit>, CatalogError> {
    let mut stmt = conn.prepare(sql)?;
    let hits = stmt
        .query_map(params, |row| {
            let name: String = row.get(0)?;
            let ja_norm: String = row.get(6)?;
            let matched_via = if name.contains(normalized_query) {
                "name"
            } else if !ja_norm.is_empty() && ja_norm.contains(normalized_query) {
                "ja"
            } else {
                "alias"
            };
            Ok(TagHit {
                name,
                ja: row.get(1)?,
                ja_source: row.get(2)?,
                axis: row.get(3)?,
                category: row.get(4)?,
                post_count: row.get(5)?,
                matched_via: matched_via.to_string(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(hits)
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use crate::test_support::{build_test_catalog, build_test_catalog_v1};

    #[test]
    fn カタログを読み取り専用で開ける() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let conn = catalog.open().unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM tags", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 44);
        // 読み取り専用: 書き込みは失敗する
        assert!(conn.execute("DELETE FROM tags", []).is_err());
    }

    #[test]
    fn 存在しないパスはOpenエラー() {
        let catalog = Catalog::new("/no/such/catalog.sqlite");
        assert!(matches!(catalog.open(), Err(CatalogError::Open(_))));
    }

    fn names(hits: &[TagHit]) -> Vec<&str> {
        hits.iter().map(|h| h.name.as_str()).collect()
    }

    #[test]
    fn FTSでタグ名の部分一致検索ができpost数降順に並ぶ() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let hits = catalog.search("unifo", None, 50).unwrap();

        assert_eq!(names(&hits), ["school uniform"]);
        assert_eq!(hits[0].matched_via, "name");
        assert_eq!(hits[0].ja.as_deref(), Some("学校制服"));
    }

    #[test]
    fn かな読みでエイリアス経由のヒットができる() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let hits = catalog.search("せいふく", None, 50).unwrap();

        assert_eq!(names(&hits), ["school uniform"]);
        assert_eq!(hits[0].matched_via, "alias");
    }

    #[test]
    fn カタカナクエリは正規化されてja_normにヒットする() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let hits = catalog.search("セーラー", None, 50).unwrap();

        assert_eq!(names(&hits), ["serafuku"]);
        assert_eq!(hits[0].matched_via, "ja");
        assert_eq!(hits[0].ja_source.as_deref(), Some("machine"));
    }

    #[test]
    fn 空クエリは空の結果を返す() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        assert!(catalog.search("   ", None, 50).unwrap().is_empty());
    }

    #[test]
    fn limitで件数が制限される() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        // "uniform" は school uniform のみにヒットするため limit 1 で件数制限を観測する
        let hits = catalog.search("uniform", None, 1).unwrap();
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn 短いクエリはname前方一致で検索できる() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let hits = catalog.search("sm", None, 50).unwrap();

        assert_eq!(names(&hits), ["smile"]);
        assert_eq!(hits[0].matched_via, "name");
    }

    #[test]
    fn 漢字2文字はja_norm部分一致で検索できる() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        // 「学校制服」の中間部分一致(前方一致では拾えない)
        let hits = catalog.search("制服", None, 50).unwrap();

        assert_eq!(names(&hits), ["school uniform"]);
        assert_eq!(hits[0].matched_via, "ja");
    }

    #[test]
    fn 顔文字クエリでも構文エラーにならない() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        // "^_^" は顔文字として正規化でも保持され、そのまま FTS に流れるが、リテラル化で安全
        let hits = catalog.search("^_^", None, 50).unwrap();
        // ヒットの有無より「エラーにならない」ことが本質
        let _ = hits;
    }

    #[test]
    fn 軸フィルタでコンテンツ軸を絞り込める() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        // "s" 前方一致(フォールバック)は smile / serafuku / school uniform / seductive smile
        // 等を拾うが、expression 絞りで smile と seductive smile(starters 語彙)のみ
        // (post_count 降順: smile が先)
        let hits = catalog.search("s", Some("expression"), 50).unwrap();

        assert_eq!(names(&hits), ["smile", "seductive smile"]);
    }

    #[test]
    fn characterフィルタはキャラと作品カテゴリを対象にする() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let hits = catalog.search("miku", Some("character"), 50).unwrap();

        assert_eq!(names(&hits), ["hatsune miku"]);
    }

    #[test]
    fn artistフィルタはカテゴリ1のみ対象にする() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let hits = catalog.search("wlo", Some("artist"), 50).unwrap();
        assert_eq!(names(&hits), ["wlop"]);

        // artist で通常タグは出ない
        let none = catalog.search("smile", Some("artist"), 50).unwrap();
        assert!(none.is_empty());
    }

    #[test]
    fn 不明な軸フィルタはエラーになる() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        assert!(matches!(
            catalog.search("smile", Some("quality"), 50),
            Err(CatalogError::UnknownAxis(a)) if a == "quality"
        ));
    }

    #[test]
    fn タグ詳細をエイリアス一覧付きで取得できる() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let d = catalog.tag_detail("school uniform").unwrap().unwrap();

        assert_eq!(d.ja.as_deref(), Some("学校制服"));
        assert_eq!(d.aliases, ["seifuku"]);
        assert_eq!(d.axis.as_deref(), Some("attire"));
    }

    #[test]
    fn エイリアス名は正準タグへ名寄せされる() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let d = catalog.tag_detail("seifuku").unwrap().unwrap();
        assert_eq!(d.name, "school uniform");

        // underscore 表記も正規化で吸収する
        let d2 = catalog.tag_detail("school_uniform").unwrap().unwrap();
        assert_eq!(d2.name, "school uniform");
    }

    #[test]
    fn 存在しないタグはNoneを返す() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        assert!(catalog.tag_detail("no such tag").unwrap().is_none());
    }

    #[test]
    fn タグ詳細に所属グループが含まれる() {
        let cat = build_test_catalog();
        let d = Catalog::new(&cat.path)
            .tag_detail("school uniform")
            .unwrap()
            .unwrap();

        assert_eq!(d.groups.len(), 1);
        assert_eq!(d.groups[0].slug, "attire-top--uniforms");
        assert_eq!(d.groups[0].label, "制服");
        assert_eq!(d.groups[0].axis, "attire");
    }

    #[test]
    fn エイリアス名でもグループは正準タグのものが返る() {
        let cat = build_test_catalog();
        let d = Catalog::new(&cat.path)
            .tag_detail("seifuku")
            .unwrap()
            .unwrap();
        assert_eq!(d.groups[0].slug, "attire-top--uniforms");
    }

    #[test]
    fn エイリアス全対をロードできる() {
        let cat = build_test_catalog();
        let map = Catalog::new(&cat.path).load_aliases().unwrap();
        assert_eq!(
            map.get("seifuku").map(String::as_str),
            Some("school uniform")
        );
    }

    #[test]
    fn タグ語彙をpost数降順でロードできる() {
        let cat = build_test_catalog();
        let vocab = Catalog::new(&cat.path).load_tag_vocabulary().unwrap();
        assert!(vocab.names.contains("school uniform"));
        assert_eq!(vocab.names.len(), vocab.by_popularity.len());
        // post_count 降順: 1girl(4114588) が先頭
        assert_eq!(vocab.by_popularity[0], "1girl");
    }

    #[test]
    fn 複数タグのaxisとcategoryを一括で引ける() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);
        let names = vec![
            "smile".to_string(),
            "wlop".to_string(),
            "no such tag".to_string(),
        ];
        let map = catalog.lookup_axes(&names).unwrap();
        assert_eq!(map.len(), 2);
        assert_eq!(map["smile"].axis.as_deref(), Some("expression"));
        assert_eq!(map["wlop"].category, 1);
        assert!(!map.contains_key("no such tag"));
    }

    #[test]
    fn 空のタグ名リストは空マップを返す() {
        let cat = build_test_catalog();
        assert!(Catalog::new(&cat.path).lookup_axes(&[]).unwrap().is_empty());
    }

    #[test]
    fn 複数タグの翻訳と出典を一括で引ける() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);
        let names = vec![
            "school uniform".to_string(),
            "serafuku".to_string(),
            "1girl".to_string(), // 訳なし
        ];
        let map = catalog.lookup_translations(&names).unwrap();
        assert_eq!(map["school uniform"].ja.as_deref(), Some("学校制服"));
        assert_eq!(map["serafuku"].ja_source.as_deref(), Some("machine"));
        assert!(!map.contains_key("1girl")); // 訳がないタグは含まれない
    }

    #[test]
    fn 複数タグのpost数を一括で引ける() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);
        let names = vec![
            "classroom".to_string(),
            "school uniform".to_string(),
            "no such tag".to_string(),
        ];
        let map = catalog.lookup_post_counts(&names).unwrap();
        assert_eq!(map["classroom"], 120_000);
        assert_eq!(map["school uniform"], 832_265);
        assert!(!map.contains_key("no such tag")); // 該当なしタグは含まれない
    }

    #[test]
    fn post数照会で空のタグ名リストは空マップを返す() {
        let cat = build_test_catalog();
        assert!(
            Catalog::new(&cat.path)
                .lookup_post_counts(&[])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn グループツリーを軸フィルタ付きで取得できる() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let tree = catalog.list_groups(Some("attire")).unwrap();

        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].slug, "attire-top");
        assert_eq!(tree[0].label, "服装"); // label_ja 優先
        assert_eq!(tree[0].children.len(), 1);
        let child = &tree[0].children[0];
        assert_eq!(child.slug, "attire-top--uniforms");
        assert_eq!(child.tag_count, 2);
    }

    #[test]
    fn 軸未指定なら全軸のグループを返しjaが無ければenを表示する() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let tree = catalog.list_groups(None).unwrap();

        let slugs: Vec<&str> = tree.iter().map(|g| g.slug.as_str()).collect();
        assert_eq!(slugs, ["attire-top", "hair"]);
        assert_eq!(tree[1].children[0].label, "Hair length"); // label_ja NULL → en
    }

    #[test]
    fn グループの不明な軸フィルタはエラーになる() {
        let cat = build_test_catalog();
        assert!(matches!(
            Catalog::new(&cat.path).list_groups(Some("quality")),
            Err(CatalogError::UnknownAxis(a)) if a == "quality"
        ));
    }

    #[test]
    fn グループメンバーをpost数降順のTagHitで取得できる() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);

        let hits = catalog
            .group_members("attire-top--uniforms")
            .unwrap()
            .unwrap();

        assert_eq!(names(&hits), ["school uniform", "serafuku"]);
        assert_eq!(hits[0].matched_via, "group");
        assert_eq!(hits[0].ja.as_deref(), Some("学校制服"));
    }

    #[test]
    fn 存在しないグループはNoneを返す() {
        let cat = build_test_catalog();
        assert!(
            Catalog::new(&cat.path)
                .group_members("no-such-group")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn 旧カタログではグループ関連が空で縮退する() {
        let cat = build_test_catalog_v1();
        let catalog = Catalog::new(&cat.path);

        assert!(catalog.list_groups(None).unwrap().is_empty());
        assert!(
            catalog
                .group_members("attire-top--uniforms")
                .unwrap()
                .is_none()
        );
        let d = catalog.tag_detail("school uniform").unwrap().unwrap();
        assert!(d.groups.is_empty());
    }
}
