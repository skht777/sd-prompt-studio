-- catalog.sqlite スキーマ v1(M1a で凍結。変更は spec 更新を伴う)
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

-- 注意: 生成後のカタログに VACUUM をかけないこと。tags は暗黙 rowid のため
-- VACUUM で rowid が振り直され、search_index(rowid 対応)との整合が壊れる。
CREATE VIRTUAL TABLE IF NOT EXISTS search_index USING fts5(
  name, ja_norm, aliases,
  content='',
  tokenize='trigram'
);

CREATE VIEW IF NOT EXISTS artists AS
  SELECT name, post_count FROM tags WHERE category = 1;

INSERT OR REPLACE INTO meta(key, value) VALUES('schema_version', '1');
