//! テスト用のミニカタログ組み立てヘルパ(規約 `04_testing`: tempfile + 最小スキーマ共有)
//!
//! スキーマは `pipeline/catalog_schema.sql`(凍結版)をそのまま適用し、
//! pipeline の fixtures と同等の内容(かな展開込み)を投入する。
//! **初期 9 種のスターター**の全 35 タグを含む(M5 拡充分はルーターテストが参照しないため
//! 対象外。全量の実在検証は pipeline `validate_seeds` が正)— `post_count` は
//! `pipeline/fixtures/danbooru.csv` と同期し、ユニットテスト側の語彙整合を保つ
//! (`backend/tests/starter_quality.rs` の品質ゲートとは独立: そちらは空 vocabulary)。

use std::path::PathBuf;

use rusqlite::Connection;
use tempfile::TempDir;

pub(crate) struct TestCatalog {
    /// Drop でディレクトリごと削除される
    _dir: TempDir,
    pub(crate) path: PathBuf,
}

pub(crate) fn build_test_catalog() -> TestCatalog {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("catalog.sqlite");
    let conn = Connection::open(&path).expect("open");
    conn.execute_batch(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../pipeline/catalog_schema.sql"
    )))
    .expect("schema");
    seed_tags_and_aliases(&conn);
    seed_translations_and_groups(&conn);
    seed_cooccurrence(&conn);
    TestCatalog { _dir: dir, path }
}

/// タグ本体 + エイリアスのフィクスチャ行を投入する(`too_many_lines` 分割: `build_test_catalog` から抽出)
fn seed_tags_and_aliases(conn: &Connection) {
    conn.execute_batch(
        r"
        INSERT INTO tags(name, category, axis, post_count) VALUES
          ('1girl', 0, NULL, 4114588),
          ('school uniform', 0, 'attire', 832265),
          ('smile', 0, 'expression', 1893401),
          ('serafuku', 0, 'attire', 300000),
          ('classroom', 0, 'location', 120000),
          ('wlop', 1, NULL, 7806),
          ('hatsune miku', 4, NULL, 110000),
          ('watercolor (medium)', 0, NULL, 60000),
          ('^_^', 0, 'expression', 71068),
          ('long hair', 0, 'appearance', 3000000),
          ('sunset', 0, 'time_weather', 180000),
          -- 種の品質ゲート(starter_quality.rs)向けの語彙整合: 初期 9 種の
          -- 35 タグから既存(1girl/classroom/sunset)を除いた 32 タグ。
          -- post_count は pipeline/fixtures/danbooru.csv と同期
          ('solo', 0, 'subject', 3426446),
          ('embarrassed', 0, 'expression', 63012),
          ('light smile', 0, 'expression', 139000),
          ('looking away', 0, 'expression', 59190),
          ('seductive smile', 0, 'expression', 5968),
          ('fighting stance', 0, 'activity', 15978),
          ('looking at viewer', 0, 'activity', 2017032),
          ('lying', 0, 'activity', 303118),
          ('sitting', 0, 'activity', 612015),
          ('standing', 0, 'activity', 500000),
          ('walking', 0, 'activity', 22523),
          ('from above', 0, 'framing', 62263),
          ('from side', 0, 'framing', 118032),
          ('full body', 0, 'framing', 300000),
          ('looking back', 0, 'framing', 203075),
          ('portrait', 0, 'framing', 100000),
          ('upper body', 0, 'framing', 900000),
          ('wide shot', 0, 'framing', 7050),
          ('bathroom', 0, 'location', 7442),
          ('beach', 0, 'location', 50000),
          ('bedroom', 0, 'location', 8071),
          ('lamp', 0, 'location', 10942),
          ('lantern', 0, 'location', 17491),
          ('on bed', 0, 'location', 62508),
          ('outdoors', 0, 'location', 150000),
          ('ruins', 0, 'location', 7761),
          ('street', 0, 'location', 5337),
          ('blue sky', 0, 'time_weather', 80000),
          ('day', 0, 'time_weather', 400000),
          ('night', 0, 'time_weather', 71711),
          ('rain', 0, 'time_weather', 22602),
          ('steam', 0, 'time_weather', 34069),
          ('pleated skirt', 0, 'attire', 650000);

        INSERT INTO aliases(antecedent, consequent) VALUES
          ('seifuku', 'school uniform'),
          ('miku hatsune', 'hatsune miku');
        ",
    )
    .expect("fixture tags/aliases");
}

/// 翻訳 + 検索インデックス + タググループのフィクスチャ行を投入する(`too_many_lines` 分割)
fn seed_translations_and_groups(conn: &Connection) {
    conn.execute_batch(
        r"
        -- classroom/sunset は starters(quiet-afterschool)の翻訳付与を陽性検証するための訳
        -- (manual/machine の両出典を用意し、種タグの先取りは sunset 1 件に留める)
        INSERT INTO translations(tag, ja, ja_norm, source) VALUES
          ('school uniform', '学校制服', '学校制服', 'manual'),
          ('smile', '笑顔', '笑顔', 'manual'),
          ('serafuku', 'セーラー服', 'せーらー服', 'machine'),
          ('classroom', '教室', '教室', 'manual'),
          ('sunset', '夕焼け', '夕焼け', 'machine');

        -- rowid = tags.rowid 契約(M1a 凍結)。aliases 列はエイリアス + かな展開
        INSERT INTO search_index(rowid, name, ja_norm, aliases)
        SELECT t.rowid, t.name,
               COALESCE((SELECT ja_norm FROM translations tr WHERE tr.tag = t.name), ''),
               CASE t.name
                 WHEN 'school uniform' THEN 'seifuku せいふく'
                 WHEN 'hatsune miku' THEN 'miku hatsune みくはつね'
                 WHEN 'serafuku' THEN 'せらふく'
                 ELSE ''
               END
        FROM tags t;

        -- タググループ(M3.5)。attire はトップ+子、appearance は横歩きテスト用
        INSERT INTO tag_groups(slug, parent_slug, axis, label_en, label_ja, ord, source) VALUES
          ('attire-top', NULL, 'attire', 'Attire', '服装', 1, 'danbooru_wiki'),
          ('attire-top--uniforms', 'attire-top', 'attire', 'Uniforms', '制服', 1, 'danbooru_wiki'),
          ('hair', NULL, 'appearance', 'Hair', '髪', 1, 'danbooru_wiki'),
          ('hair--length', 'hair', 'appearance', 'Hair length', NULL, 1, 'danbooru_wiki');

        INSERT INTO tag_group_members(group_slug, tag, ord, source, confidence) VALUES
          ('attire-top--uniforms', 'school uniform', 1, 'danbooru_wiki', 1.0),
          ('attire-top--uniforms', 'serafuku', 2, 'danbooru_wiki', 1.0),
          ('hair--length', 'long hair', 1, 'danbooru_wiki', 1.0);
        ",
    )
    .expect("fixture translations/groups");
}

/// スキーマ v1 相当(`tag_groups` 2表なし)のカタログ。縮退テスト用
pub(crate) fn build_test_catalog_v1() -> TestCatalog {
    let cat = build_test_catalog();
    let conn = Connection::open(&cat.path).expect("open");
    conn.execute_batch("DROP TABLE tag_group_members; DROP TABLE tag_groups;")
        .expect("drop groups tables");
    cat
}

/// 共起フィクスチャ(M4a suggest 用。count / pmi は合成値)。ランキング 3 基準を検証できる形:
/// - school uniform は 1girl と classroom の両方と共起(matched 2 の検証)
/// - pleated skirt / serafuku は pmi 同値・count 差(2次 pmi・3次 count の検証)
/// - school uniform → classroom の逆方向行(`axis_b` は `tag_b` 側の軸)
/// - watercolor (medium) は axis `NULL`(`axis_map` 未分類)— other 軸候補の検証用。
///   subject 語(1girl)は本番 `axis_map` で分類済みのため other の正例に使わない(codex レビュー)
fn seed_cooccurrence(conn: &Connection) {
    conn.execute_batch(
        r"
        INSERT INTO cooccurrence(tag_a, tag_b, count, pmi, axis_b) VALUES
          ('1girl', 'school uniform', 500, 2.5, 'attire'),
          ('classroom', 'school uniform', 300, 4.2, 'attire'),
          ('classroom', 'serafuku', 400, 4.8, 'attire'),
          ('1girl', 'serafuku', 400, 4.8, 'attire'),
          ('1girl', 'pleated skirt', 700, 4.8, 'attire'),
          ('1girl', 'smile', 800, 1.8, 'expression'),
          ('classroom', 'sunset', 120, 3.1, 'time_weather'),
          ('school uniform', 'classroom', 300, 4.2, 'location'),
          ('school uniform', 'watercolor (medium)', 90, 2.2, NULL);
        ",
    )
    .expect("fixture cooccurrence");
}

/// ルーター HTTP テスト用の AppState(プリセット・シードは実 seeds、aliases はテストカタログ由来)
pub(crate) fn test_state(cat: &TestCatalog) -> crate::state::AppState {
    use std::sync::Arc;

    use crate::services::catalog::Catalog;
    use crate::services::presets::{PresetRegistry, SlotSeeds};

    let seeds = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds");
    let catalog = Catalog::new(&cat.path);
    let aliases = catalog.load_aliases().unwrap_or_default();
    let vocabulary = catalog.load_tag_vocabulary().unwrap_or_default();
    crate::state::AppState {
        catalog,
        presets: Arc::new(PresetRegistry::load(&seeds.join("models")).expect("test presets")),
        slot_seeds: Arc::new(SlotSeeds::load(&seeds.join("slots")).expect("test slot seeds")),
        expressions: Arc::new(
            crate::services::expressions::ExpressionSeeds::load(&seeds.join("expressions"))
                .expect("test expressions"),
        ),
        styles: Arc::new(
            crate::services::styles::StyleSeeds::load(&seeds.join("styles"))
                .expect("test style seeds"),
        ),
        starters: Arc::new(
            crate::services::starters::StarterSeeds::load(&seeds.join("starters"))
                .expect("test starter seeds"),
        ),
        defaults: Arc::new(
            crate::services::defaults::DefaultSeeds::load(&seeds.join("defaults"))
                .expect("test defaults"),
        ),
        templates: Arc::new(
            crate::services::templates::TemplateSeeds::load(&seeds.join("templates"))
                .expect("test templates"),
        ),
        aliases: Arc::new(aliases),
        vocabulary: Arc::new(vocabulary),
        rules: Arc::new(
            crate::services::rules::RuleSet::load(&seeds.join("rules")).expect("test rules"),
        ),
        user_db: crate::services::user_db::UserDb::init(
            cat.path
                .parent()
                .expect("tempdir parent")
                .join("user.sqlite"),
        )
        .expect("test user db"),
    }
}
