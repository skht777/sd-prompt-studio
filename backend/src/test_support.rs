//! テスト用のミニカタログ組み立てヘルパ(規約 `04_testing`: tempfile + 最小スキーマ共有)
//!
//! スキーマは `pipeline/catalog_schema.sql`(凍結版)をそのまま適用し、
//! pipeline の fixtures と同等の内容(かな展開込み)を投入する。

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
          ('sunset', 0, 'time_weather', 250000);

        INSERT INTO aliases(antecedent, consequent) VALUES
          ('seifuku', 'school uniform'),
          ('miku hatsune', 'hatsune miku');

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
    .expect("fixture rows");
    TestCatalog { _dir: dir, path }
}

/// スキーマ v1 相当(`tag_groups` 2表なし)のカタログ。縮退テスト用
pub(crate) fn build_test_catalog_v1() -> TestCatalog {
    let cat = build_test_catalog();
    let conn = Connection::open(&cat.path).expect("open");
    conn.execute_batch("DROP TABLE tag_group_members; DROP TABLE tag_groups;")
        .expect("drop groups tables");
    cat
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
