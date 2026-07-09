-- catalog.sqlite スキーマ v2(v1: M1a、v2: M3.5 tag_groups 追加。変更は spec 更新を伴う)
CREATE TABLE IF NOT EXISTS tags(
  name TEXT PRIMARY KEY,          -- Danbooru 正準名(スペース区切り。顔文字のみ underscore 保持)
  category INTEGER NOT NULL,      -- tagcomplete 準拠: 0=general 1=artist 3=copyright 4=character 5=meta
  axis TEXT,                      -- 9軸(expression/attire/…)。未分類は NULL
  post_count INTEGER NOT NULL,
  deprecated INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_tags_axis ON tags(axis);
CREATE INDEX IF NOT EXISTS idx_tags_category ON tags(category);

CREATE TABLE IF NOT EXISTS aliases(
  antecedent TEXT PRIMARY KEY,    -- 表記ゆれ(正規化済み)
  consequent TEXT NOT NULL        -- 正準タグ名
);

CREATE TABLE IF NOT EXISTS translations(
  tag TEXT PRIMARY KEY,
  ja TEXT NOT NULL,
  ja_norm TEXT NOT NULL,          -- NFKC + カタカナ→ひらがな + 小文字(検索用)
  source TEXT NOT NULL CHECK(source IN ('seed', 'manual', 'machine'))
);

CREATE TABLE IF NOT EXISTS cooccurrence(  -- M1a では空。M4 で充填
  tag_a TEXT NOT NULL,
  tag_b TEXT NOT NULL,
  count INTEGER NOT NULL,
  pmi REAL NOT NULL,
  axis_b TEXT,
  PRIMARY KEY(tag_a, tag_b)
);

CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);

-- タググループ(spec-tag-discovery §3.1)。Danbooru wiki「tag group:」階層 + seeds 差分
CREATE TABLE IF NOT EXISTS tag_groups(
  slug TEXT PRIMARY KEY,          -- 例 "hair" / "hair--hair-color"(ページslug--見出しslug。再ビルドで安定)
  parent_slug TEXT,               -- 階層。トップグループは NULL
  axis TEXT NOT NULL,             -- 9軸(tags.axis と同語彙)
  label_en TEXT NOT NULL,         -- wiki 由来の見出し
  label_ja TEXT,                  -- seeds 由来。NULL なら label_en を表示
  ord INTEGER NOT NULL,           -- 兄弟内の表示順
  source TEXT NOT NULL            -- 'danbooru_wiki' | 'seed'
);
CREATE INDEX IF NOT EXISTS idx_tag_groups_axis ON tag_groups(axis);

CREATE TABLE IF NOT EXISTS tag_group_members(
  group_slug TEXT NOT NULL,
  tag TEXT NOT NULL,              -- tags.name と突合済みのタグのみ
  ord INTEGER NOT NULL,           -- wiki 掲載順(将来の並び替え用に保持)
  source TEXT NOT NULL,           -- 'danbooru_wiki' | 'seed'(将来 'embedding')
  confidence REAL NOT NULL DEFAULT 1.0,
  PRIMARY KEY(group_slug, tag)
);
CREATE INDEX IF NOT EXISTS idx_tag_group_members_tag ON tag_group_members(tag);

-- 注意: 生成後のカタログに VACUUM をかけないこと。tags は暗黙 rowid のため
-- VACUUM で rowid が振り直され、search_index(rowid 対応)との整合が壊れる。
CREATE VIRTUAL TABLE IF NOT EXISTS search_index USING fts5(
  name, ja_norm, aliases,
  content='',
  tokenize='trigram'
);

CREATE VIEW IF NOT EXISTS artists AS
  SELECT name, post_count FROM tags WHERE category = 1;

INSERT OR REPLACE INTO meta(key, value) VALUES('schema_version', '2');
