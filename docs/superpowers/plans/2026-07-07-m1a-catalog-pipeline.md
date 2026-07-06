# M1a: catalog.sqlite 生成パイプライン 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 公開ソース(booru-japanese-tag CSV)+ローカル資産(axis_map)から、検索可能な catalog.sqlite をオフライン生成する Python パイプラインを作る。

**Architecture:** フラットな4ファイル構成(`build_catalog.py` がエントリ、`fetch_sources.py` が取得+キャッシュ、`catalog_schema.sql` がスキーマ単一ソース、pytest)。取り込みは 純粋関数の連鎖(init → tags/aliases → translations → axis → search_index → seeds検証 → meta/規模検証)で、`--mini` はコミット済み fixtures CSV から決定論的にミニカタログを生成する。

**Tech Stack:** Python 3.10+(stdlib + PyYAML + pytest のみ。pandas 等は使わない)、SQLite(FTS5 trigram)

**Spec:** `docs/superpowers/specs/2026-07-07-m1-design.md` §1(スキーマ凍結・pipeline 構成)

## Global Constraints

- 依存は stdlib + `PyYAML` + `pytest` のみ(`pipeline/requirements.txt` で管理)
- テスト関数名は日本語で振る舞いを記述する(規約 `.claude/rules/04_testing.md`)
- コミットは Conventional Commits。scope は `catalog` / `pipeline`(規約 `03_git_rules.md`)
- **外部資産の実パスをコミット対象ファイルに書かない**(規約 `07_data_rules.md`)。実行例は `$STATS_DB` 環境変数で表記し、実パスは `CLAUDE.local.md` を参照
- `pipeline/cache/` と `data/` は gitignored を維持(catalog.sqlite は再配布不可)
- 1ファイル500行(空行・コメント除外)目安
- タグ名の正準形は**スペース区切り**(例外: 顔文字タグは underscore 保持)
- 作業ブランチ: `feat/m1a-catalog`(Task 1 で作成、全タスク完了後に main へマージ)

---

### Task 1: ブランチ作成・pytest 導入・スキーマ初期化

**Files:**
- Create: `pipeline/catalog_schema.sql`
- Create: `pipeline/tests/test_build_catalog.py`
- Create: `pipeline/tests/__init__.py`(空ファイル)
- Modify: `pipeline/requirements.txt`
- Modify: `pipeline/build_catalog.py`(スケルトンを実装に置き換え開始)

**Interfaces:**
- Produces: `init_db(conn: sqlite3.Connection) -> None` — スキーマを適用する。`SCHEMA_PATH: Path` 定数

- [ ] **Step 1: ブランチ作成と pytest 導入**

```bash
git switch -c feat/m1a-catalog
printf 'PyYAML>=6.0\npytest>=8.0\n' > pipeline/requirements.txt
pip install -r pipeline/requirements.txt
```

- [ ] **Step 2: 失敗するテストを書く**

`pipeline/tests/test_build_catalog.py`:

```python
"""build_catalog のテスト。DB はすべて tmp_path 上に作る。"""
import sqlite3
from pathlib import Path

import pytest

import build_catalog


@pytest.fixture
def conn(tmp_path):
    c = sqlite3.connect(tmp_path / "catalog.sqlite")
    yield c
    c.close()


def test_スキーマ初期化で全テーブルとビューが作られる(conn):
    build_catalog.init_db(conn)

    names = {
        r[0]
        for r in conn.execute(
            "SELECT name FROM sqlite_master WHERE type IN ('table', 'view')"
        )
    }
    assert {"tags", "aliases", "translations", "cooccurrence", "meta", "artists"} <= names
    # FTS5 仮想テーブル
    assert "search_index" in names


def test_スキーマ初期化でschema_versionが記録される(conn):
    build_catalog.init_db(conn)

    version = conn.execute("SELECT value FROM meta WHERE key = 'schema_version'").fetchone()
    assert version == ("1",)
```

`pipeline/tests/__init__.py` は空で作成。pytest のルートは pipeline/ 直下とする(`cd pipeline && python3 -m pytest`)。
`build_calalog` を import できるよう `pipeline/tests/conftest.py` ではなく、pipeline 直下から実行する運用にする(pytest は rootdir の `build_catalog.py` を import 可能)。

- [ ] **Step 3: テストが失敗することを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: FAIL(`AttributeError: module 'build_catalog' has no attribute 'init_db'` または収集エラー)

- [ ] **Step 4: スキーマと init_db を実装**

`pipeline/catalog_schema.sql`(spec §1 の凍結スキーマそのまま):

```sql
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

CREATE VIRTUAL TABLE IF NOT EXISTS search_index USING fts5(
  name, ja_norm, aliases,
  content='',
  tokenize='trigram'
);

CREATE VIEW IF NOT EXISTS artists AS
  SELECT name, post_count FROM tags WHERE category = 1;

INSERT OR REPLACE INTO meta(key, value) VALUES('schema_version', '1');
```

`pipeline/build_catalog.py` を以下で置き換え:

```python
#!/usr/bin/env python3
"""catalog.sqlite 生成パイプライン(M1a)。

入力(公開ソース): booru-japanese-tag の danbooru.csv / danbooru-jp.csv / danbooru-machine-jp.csv
入力(ローカル資産、任意): --stats-db の axis_map(実パスは CLAUDE.local.md 参照)
出力: tags / aliases / translations / search_index / cooccurrence(空) / meta

使い方:
  python3 build_catalog.py --out ../data/catalog.sqlite --stats-db "$STATS_DB"
  python3 build_catalog.py --mini --out ../e2e/fixtures/catalog-mini.sqlite
"""
from __future__ import annotations

import sqlite3
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
SCHEMA_PATH = SCRIPT_DIR / "catalog_schema.sql"


def init_db(conn: sqlite3.Connection) -> None:
    """スキーマ(catalog_schema.sql)を適用する。冪等。"""
    conn.executescript(SCHEMA_PATH.read_text(encoding="utf-8"))
    conn.commit()
```

(既存の `main()` スタブは一旦残す。Task 11 で置き換える)

- [ ] **Step 5: テストが通ることを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: PASS(2 passed)

- [ ] **Step 6: コミット**

```bash
git add pipeline/
git commit -m "feat(catalog): カタログスキーマ v1 と init_db を実装 [M1a]"
```

---

### Task 2: タグ名・日本語の正規化関数

**Files:**
- Modify: `pipeline/build_catalog.py`
- Modify: `pipeline/tests/test_build_catalog.py`

**Interfaces:**
- Produces: `normalize_tag_name(raw: str) -> str`(underscore→space、顔文字は保持)
- Produces: `normalize_ja(text: str) -> str`(NFKC + カタカナ→ひらがな + 小文字)
- Produces: `romaji_to_hiragana(text: str) -> str | None`(ローマ字→ひらがな。完全変換できなければ None。
  かな検索の実現手段: `seifuku` エイリアスから「せいふく」を索引するために使う — codex レビューで
  「かな読みデータが無いと MATCH 'せいふく' が空になる」ことが実証されたための対策)

- [ ] **Step 1: 失敗するテストを書く**(test_build_catalog.py に追記)

```python
import pytest as _pytest  # 既に import pytest 済みならこの行は不要


@_pytest.mark.parametrize(
    ("raw", "expected"),
    [
        ("long_hair", "long hair"),          # 通常タグは underscore→space
        ("looking_at_viewer", "looking at viewer"),
        ("1girl", "1girl"),                   # underscore なしはそのまま
        ("^_^", "^_^"),                       # 顔文字は保持
        ("o_o", "o_o"),
        ("+_+", "+_+"),
        ("@_@", "@_@"),
        ("d.va_(overwatch)", "d.va (overwatch)"),  # パーツに2文字以上があれば変換
    ],
)
def test_タグ名の正規化は顔文字を壊さない(raw, expected):
    assert build_catalog.normalize_tag_name(raw) == expected


@_pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("ロングヘア", "ろんぐへあ"),          # カタカナ→ひらがな
        ("制服", "制服"),                      # 漢字はそのまま
        ("セーラー服", "せーらー服"),
        ("ＡＢＣ", "abc"),                     # NFKC(全角→半角)+ 小文字
    ],
)
def test_日本語正規化はかな折り畳みとNFKCを行う(text, expected):
    assert build_catalog.normalize_ja(text) == expected


@_pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("seifuku", "せいふく"),
        ("zettai", "ぜったい"),      # 促音
        ("nyan", "にゃん"),          # 拗音 + 撥音
        ("wlop", None),              # 変換不能なローマ字列は None
        ("short-hair", None),        # 'rt' が変換不能
    ],
)
def test_ローマ字はひらがなへ完全変換できるときだけ変換する(text, expected):
    assert build_catalog.romaji_to_hiragana(text) == expected
```

- [ ] **Step 2: テストが失敗することを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v -k 正規化
```

Expected: FAIL(`AttributeError: ... has no attribute 'normalize_tag_name'`)

- [ ] **Step 3: 実装**(build_catalog.py に追記)

```python
import unicodedata


def normalize_tag_name(raw: str) -> str:
    """タグ名を正準形(スペース区切り)へ。

    顔文字タグ(^_^ / o_o / +_+ など)の "_" は区切りではないため保持する。
    判定: "_" で分割した全パーツが1文字以下なら顔文字とみなす。
    """
    raw = raw.strip()
    if "_" not in raw:
        return raw
    parts = raw.split("_")
    if all(len(p) <= 1 for p in parts):
        return raw
    return raw.replace("_", " ")


def normalize_ja(text: str) -> str:
    """日本語検索用の正規化: NFKC → 小文字 → カタカナをひらがなへ折り畳み。"""
    t = unicodedata.normalize("NFKC", text).lower()
    return "".join(chr(ord(c) - 0x60) if "ァ" <= c <= "ヶ" else c for c in t)


# ローマ字→ひらがな(ヘボン式/訓令式の基本形。最長一致)
_ROMAJI_YOON = {
    "kya": "きゃ", "kyu": "きゅ", "kyo": "きょ", "sha": "しゃ", "shu": "しゅ", "sho": "しょ",
    "sya": "しゃ", "syu": "しゅ", "syo": "しょ", "cha": "ちゃ", "chu": "ちゅ", "cho": "ちょ",
    "tya": "ちゃ", "tyu": "ちゅ", "tyo": "ちょ", "nya": "にゃ", "nyu": "にゅ", "nyo": "にょ",
    "hya": "ひゃ", "hyu": "ひゅ", "hyo": "ひょ", "mya": "みゃ", "myu": "みゅ", "myo": "みょ",
    "rya": "りゃ", "ryu": "りゅ", "ryo": "りょ", "gya": "ぎゃ", "gyu": "ぎゅ", "gyo": "ぎょ",
    "jya": "じゃ", "jyu": "じゅ", "jyo": "じょ", "zya": "じゃ", "zyu": "じゅ", "zyo": "じょ",
    "bya": "びゃ", "byu": "びゅ", "byo": "びょ", "pya": "ぴゃ", "pyu": "ぴゅ", "pyo": "ぴょ",
    "shi": "し", "chi": "ち", "tsu": "つ",
}
_ROMAJI_BASIC = {
    "a": "あ", "i": "い", "u": "う", "e": "え", "o": "お",
    "ka": "か", "ki": "き", "ku": "く", "ke": "け", "ko": "こ",
    "sa": "さ", "si": "し", "su": "す", "se": "せ", "so": "そ",
    "ta": "た", "ti": "ち", "tu": "つ", "te": "て", "to": "と",
    "na": "な", "ni": "に", "nu": "ぬ", "ne": "ね", "no": "の",
    "ha": "は", "hi": "ひ", "hu": "ふ", "fu": "ふ", "he": "へ", "ho": "ほ",
    "ma": "ま", "mi": "み", "mu": "む", "me": "め", "mo": "も",
    "ya": "や", "yu": "ゆ", "yo": "よ",
    "ra": "ら", "ri": "り", "ru": "る", "re": "れ", "ro": "ろ",
    "wa": "わ", "wo": "を",
    "ga": "が", "gi": "ぎ", "gu": "ぐ", "ge": "げ", "go": "ご",
    "za": "ざ", "zi": "じ", "zu": "ず", "ze": "ぜ", "zo": "ぞ",
    "da": "だ", "di": "ぢ", "du": "づ", "de": "で", "do": "ど",
    "ba": "ば", "bi": "び", "bu": "ぶ", "be": "べ", "bo": "ぼ",
    "pa": "ぱ", "pi": "ぴ", "pu": "ぷ", "pe": "ぺ", "po": "ぽ",
    "ji": "じ", "vu": "ゔ",
}


def romaji_to_hiragana(text: str) -> str | None:
    """ローマ字をひらがなへ変換する。1文字でも変換できなければ None(誤変換より欠落を選ぶ)。"""
    s = text.lower()
    out: list[str] = []
    i = 0
    while i < len(s):
        # 促音: 子音の重なり(nn は撥音として下で扱う)
        if i + 1 < len(s) and s[i] == s[i + 1] and s[i] in "kstpgzdbcfhjr":
            out.append("っ")
            i += 1
            continue
        matched = False
        for length in (3, 2, 1):
            chunk = s[i : i + length]
            for table in (_ROMAJI_YOON, _ROMAJI_BASIC):
                if chunk in table:
                    out.append(table[chunk])
                    i += length
                    matched = True
                    break
            if matched:
                break
        if matched:
            continue
        if s[i] == "n":
            out.append("ん")
            i += 1
            continue
        if s[i] == "-":
            out.append("ー")
            i += 1
            continue
        return None
    return "".join(out)
```

- [ ] **Step 4: テストが通ることを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: PASS(全件)

- [ ] **Step 5: コミット**

```bash
git add pipeline/
git commit -m "feat(catalog): タグ名・日本語の正規化関数(顔文字例外付き) [M1a]"
```

---

### Task 3: ミニカタログ用 fixtures CSV(コミット対象)

**Files:**
- Create: `pipeline/fixtures/danbooru.csv`
- Create: `pipeline/fixtures/danbooru-jp.csv`
- Create: `pipeline/fixtures/danbooru-machine-jp.csv`
- Create: `pipeline/fixtures/axis_map.csv`

**Interfaces:**
- Produces: 後続タスクのテストと `--mini` ビルドが読む固定入力。**行数と内容はテストの期待値に直結するため、この内容から変えない**(変える場合はテストも更新)

- [ ] **Step 1: fixtures を作成**(公開ソース形式の抜粋。ヘッダ行なし)

`pipeline/fixtures/danbooru.csv`(tagcomplete 形式: name,category,post_count,"aliases"。20行):

```csv
1girl,0,4114588,"1girls,sole_female"
solo,0,3426446,"female_solo,solo_female"
long_hair,0,2898315,longhair
looking_at_viewer,0,2017032,pov_eye_contact
smile,0,1893401,
short_hair,0,1530601,"short-hair,shorthair"
open_mouth,0,1521316,mouth_open
school_uniform,0,832265,"school_uniforms,seifuku"
classroom,0,120000,school_room
gentle_smile,0,48000,
blush,0,1800000,"blushing,flush"
^_^,0,71068,^^
+_+,0,19447,"cross-shaped_pupils,star_eyes"
serafuku,0,300000,sailor_uniform
pleated_skirt,0,650000,
upper_body,0,900000,
sunset,0,180000,
masterpiece,5,120000,
wlop,1,7806,
hatsune_miku,4,110000,miku_hatsune
```

`pipeline/fixtures/danbooru-jp.csv`(手動翻訳。5行):

```csv
1girl,一人の女の子
long_hair,ロングヘア
school_uniform,学校制服
smile,笑顔
blush,頬染め
```

`pipeline/fixtures/danbooru-machine-jp.csv`(手動+機械マージ版の想定。8行。先頭5行は manual と同一):

```csv
1girl,一人の女の子
long_hair,ロングヘア
school_uniform,学校制服
smile,笑顔
blush,頬染め
classroom,教室
gentle_smile,優しい笑顔
serafuku,セーラー服
```

`pipeline/fixtures/axis_map.csv`(tag_canon,axis。スペース区切り名。6行):

```csv
smile,expression
gentle smile,expression
blush,expression
school uniform,attire
serafuku,attire
classroom,location
```

- [ ] **Step 2: 形式の妥当性を目視確認**

```bash
wc -l pipeline/fixtures/*.csv
```

Expected: danbooru.csv=20 / danbooru-jp.csv=5 / danbooru-machine-jp.csv=8 / axis_map.csv=6

- [ ] **Step 3: コミット**

```bash
git add pipeline/fixtures/
git commit -m "test(pipeline): ミニカタログ用 fixtures CSV(公開ソース形式の抜粋) [M1a]"
```

---

### Task 4: tags + aliases の取り込み

**Files:**
- Modify: `pipeline/build_catalog.py`
- Modify: `pipeline/tests/test_build_catalog.py`

**Interfaces:**
- Consumes: `init_db`, `normalize_tag_name`, fixtures(Task 3)
- Produces: `import_tags(conn, danbooru_csv: Path) -> tuple[int, int]`(取り込んだ tags 件数, aliases 件数)

- [ ] **Step 1: 失敗するテストを書く**(追記)

```python
FIXTURES = Path(__file__).resolve().parent.parent / "fixtures"


@pytest.fixture
def db_with_tags(conn):
    build_catalog.init_db(conn)
    build_catalog.import_tags(conn, FIXTURES / "danbooru.csv")
    return conn


def test_タグ取り込みで正準名とカテゴリとpost数が入る(db_with_tags):
    row = db_with_tags.execute(
        "SELECT category, post_count, axis FROM tags WHERE name = 'long hair'"
    ).fetchone()
    assert row == (0, 2898315, None)


def test_タグ取り込みは顔文字タグを保持する(db_with_tags):
    names = {r[0] for r in db_with_tags.execute("SELECT name FROM tags")}
    assert "^_^" in names and "+_+" in names
    assert db_with_tags.execute("SELECT COUNT(*) FROM tags").fetchone()[0] == 20


def test_エイリアスは正規化して正準名に対応付く(db_with_tags):
    assert db_with_tags.execute(
        "SELECT consequent FROM aliases WHERE antecedent = 'sole female'"
    ).fetchone() == ("1girl",)
    # クォート付き複数エイリアス("short-hair,shorthair")も展開される
    assert db_with_tags.execute(
        "SELECT consequent FROM aliases WHERE antecedent = 'shorthair'"
    ).fetchone() == ("short hair",)


def test_アーティストビューはcategory1のみ返す(db_with_tags):
    assert [r for r in db_with_tags.execute("SELECT name, post_count FROM artists")] == [
        ("wlop", 7806)
    ]
```

- [ ] **Step 2: テストが失敗することを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v -k タグ取り込み
```

Expected: FAIL(`no attribute 'import_tags'`)

- [ ] **Step 3: 実装**(build_catalog.py に追記)

```python
import csv


def import_tags(conn: sqlite3.Connection, danbooru_csv: Path) -> tuple[int, int]:
    """tagcomplete 形式 CSV(name,category,post_count,"aliases")から tags/aliases を取り込む。

    - タグ名・エイリアス名は normalize_tag_name で正準化
    - 同名衝突は先勝ち(INSERT OR IGNORE)
    """
    tag_rows: list[tuple[str, int, int]] = []
    alias_rows: list[tuple[str, str]] = []
    with danbooru_csv.open(encoding="utf-8", newline="") as f:
        for row in csv.reader(f):
            if len(row) < 3 or not row[0]:
                continue
            name = normalize_tag_name(row[0])
            tag_rows.append((name, int(row[1]), int(row[2])))
            if len(row) >= 4 and row[3]:
                for raw_alias in row[3].split(","):
                    alias = normalize_tag_name(raw_alias)
                    if alias and alias != name:
                        alias_rows.append((alias, name))
    conn.executemany(
        "INSERT OR IGNORE INTO tags(name, category, post_count) VALUES(?, ?, ?)", tag_rows
    )
    conn.executemany(
        "INSERT OR IGNORE INTO aliases(antecedent, consequent) VALUES(?, ?)", alias_rows
    )
    conn.commit()
    n_tags = conn.execute("SELECT COUNT(*) FROM tags").fetchone()[0]
    n_aliases = conn.execute("SELECT COUNT(*) FROM aliases").fetchone()[0]
    return n_tags, n_aliases
```

- [ ] **Step 4: テストが通ることを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: PASS(全件)

- [ ] **Step 5: コミット**

```bash
git add pipeline/
git commit -m "feat(catalog): tags/aliases の取り込み(正準化・先勝ち) [M1a]"
```

---

### Task 5: translations の取り込み(品質階層)

**Files:**
- Modify: `pipeline/build_catalog.py`
- Modify: `pipeline/tests/test_build_catalog.py`

**Interfaces:**
- Consumes: `db_with_tags` フィクスチャ、`normalize_ja`
- Produces: `import_translations(conn, manual_csv: Path, machine_csv: Path) -> int`(取り込み件数)

- [ ] **Step 1: 失敗するテストを書く**(追記)

```python
def test_翻訳は手動分がmachineより優先される(db_with_tags):
    build_catalog.import_translations(
        db_with_tags, FIXTURES / "danbooru-jp.csv", FIXTURES / "danbooru-machine-jp.csv"
    )

    assert db_with_tags.execute(
        "SELECT ja, source FROM translations WHERE tag = 'smile'"
    ).fetchone() == ("笑顔", "manual")
    assert db_with_tags.execute(
        "SELECT ja, ja_norm, source FROM translations WHERE tag = 'serafuku'"
    ).fetchone() == ("セーラー服", "せーらー服", "machine")


def test_tagsに存在しない翻訳行は捨てられる(db_with_tags):
    build_catalog.import_translations(
        db_with_tags, FIXTURES / "danbooru-jp.csv", FIXTURES / "danbooru-machine-jp.csv"
    )

    orphans = db_with_tags.execute(
        "SELECT COUNT(*) FROM translations t WHERE NOT EXISTS"
        " (SELECT 1 FROM tags WHERE name = t.tag)"
    ).fetchone()[0]
    assert orphans == 0
    assert db_with_tags.execute("SELECT COUNT(*) FROM translations").fetchone()[0] == 8
```

- [ ] **Step 2: テストが失敗することを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v -k 翻訳
```

Expected: FAIL(`no attribute 'import_translations'`)

- [ ] **Step 3: 実装**(build_catalog.py に追記)

```python
def _read_translation_csv(path: Path) -> dict[str, str]:
    out: dict[str, str] = {}
    with path.open(encoding="utf-8", newline="") as f:
        for row in csv.reader(f):
            if len(row) >= 2 and row[0] and row[1]:
                out.setdefault(normalize_tag_name(row[0]), row[1].strip())
    return out


def import_translations(
    conn: sqlite3.Connection, manual_csv: Path, machine_csv: Path
) -> int:
    """日本語訳を品質階層付きで取り込む(manual > machine。seed は将来 seeds から)。

    - machine ファイルは手動分を含むマージ版のため、manual に無い行だけを machine とする
    - tags に存在しないタグの訳は捨てる(整合性維持)
    """
    manual = _read_translation_csv(manual_csv)
    machine = _read_translation_csv(machine_csv)
    rows = [(tag, ja, normalize_ja(ja), "manual") for tag, ja in manual.items()]
    rows += [
        (tag, ja, normalize_ja(ja), "machine")
        for tag, ja in machine.items()
        if tag not in manual
    ]
    conn.executemany(
        "INSERT OR REPLACE INTO translations(tag, ja, ja_norm, source) VALUES(?, ?, ?, ?)",
        rows,
    )
    conn.execute(
        "DELETE FROM translations WHERE tag NOT IN (SELECT name FROM tags)"
    )
    conn.commit()
    return conn.execute("SELECT COUNT(*) FROM translations").fetchone()[0]
```

- [ ] **Step 4: テストが通ることを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: PASS(全件)

- [ ] **Step 5: コミット**

```bash
git add pipeline/
git commit -m "feat(catalog): 日本語訳の取り込み(manual>machine の品質階層) [M1a]"
```

---

### Task 6: axis の取り込み(--stats-db ATTACH / mini 用 CSV / 省略時警告)

**Files:**
- Modify: `pipeline/build_catalog.py`
- Modify: `pipeline/tests/test_build_catalog.py`

**Interfaces:**
- Consumes: `db_with_tags`
- Produces: `import_axis(conn, stats_db: Path | None, axis_csv: Path | None) -> int`(軸を付与した件数。両方 None なら警告して 0)

- [ ] **Step 1: 失敗するテストを書く**(追記)

```python
def test_axisはCSVから付与できる(db_with_tags):
    n = build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=FIXTURES / "axis_map.csv")

    assert n == 6
    assert db_with_tags.execute(
        "SELECT axis FROM tags WHERE name = 'school uniform'"
    ).fetchone() == ("attire",)
    assert db_with_tags.execute(
        "SELECT axis FROM tags WHERE name = '1girl'"
    ).fetchone() == (None,)


def test_axisはstats_dbのaxis_mapからATTACHで付与できる(db_with_tags, tmp_path):
    stats = tmp_path / "stats.db"
    s = sqlite3.connect(stats)
    s.execute("CREATE TABLE axis_map(tag_canon TEXT PRIMARY KEY, axis TEXT)")
    s.executemany(
        "INSERT INTO axis_map VALUES(?, ?)",
        [("smile", "expression"), ("classroom", "location"), ("unknown tag", "location")],
    )
    s.commit()
    s.close()

    n = build_catalog.import_axis(db_with_tags, stats_db=stats, axis_csv=None)

    assert n == 2  # unknown tag は tags に無いので付与されない
    assert db_with_tags.execute(
        "SELECT axis FROM tags WHERE name = 'classroom'"
    ).fetchone() == ("location",)


def test_axis入力なしは警告して0件(db_with_tags, capsys):
    n = build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=None)

    assert n == 0
    assert "縮退ビルド" in capsys.readouterr().err
```

- [ ] **Step 2: テストが失敗することを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v -k axis
```

Expected: FAIL(`no attribute 'import_axis'`)

- [ ] **Step 3: 実装**(build_catalog.py に追記)

```python
import sys


def import_axis(
    conn: sqlite3.Connection, stats_db: Path | None, axis_csv: Path | None
) -> int:
    """9軸分類を tags.axis に付与する。

    - axis_csv(mini 用): tag_canon,axis の2列 CSV
    - stats_db: axis_map(tag_canon, axis, …)を ATTACH して UPDATE
    - どちらも無い場合は警告のみ(公開ソースだけの縮退ビルド)
    """
    if axis_csv is not None:
        with axis_csv.open(encoding="utf-8", newline="") as f:
            pairs = [(row[1].strip(), row[0].strip()) for row in csv.reader(f) if len(row) >= 2]
        conn.executemany("UPDATE tags SET axis = ? WHERE name = ?", pairs)
    elif stats_db is not None:
        conn.execute("ATTACH DATABASE ? AS stats", (str(stats_db),))
        conn.execute(
            "UPDATE tags SET axis = ("
            "  SELECT axis FROM stats.axis_map WHERE tag_canon = tags.name"
            ") WHERE name IN (SELECT tag_canon FROM stats.axis_map)"
        )
        conn.commit()
        conn.execute("DETACH DATABASE stats")
    else:
        print("警告: --stats-db 未指定のため axis なしの縮退ビルドです", file=sys.stderr)
        return 0
    conn.commit()
    return conn.execute("SELECT COUNT(*) FROM tags WHERE axis IS NOT NULL").fetchone()[0]
```

- [ ] **Step 4: テストが通ることを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: PASS(全件)

- [ ] **Step 5: コミット**

```bash
git add pipeline/
git commit -m "feat(catalog): 軸分類の取り込み(ATTACH/CSV/縮退の3系統) [M1a]"
```

---

### Task 7: search_index(FTS5)の構築

**Files:**
- Modify: `pipeline/build_catalog.py`
- Modify: `pipeline/tests/test_build_catalog.py`

**Interfaces:**
- Consumes: tags / aliases / translations が投入済みの conn
- Produces: `build_search_index(conn) -> int`(索引行数)。rowid は tags.rowid と一致(M1b の Rust 検索が JOIN で使う)

- [ ] **Step 1: 失敗するテストを書く**(追記)

```python
@pytest.fixture
def db_full(db_with_tags):
    build_catalog.import_translations(
        db_with_tags, FIXTURES / "danbooru-jp.csv", FIXTURES / "danbooru-machine-jp.csv"
    )
    build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=FIXTURES / "axis_map.csv")
    build_catalog.build_search_index(db_with_tags)
    return db_with_tags


def _search(conn, query):
    return [
        r[0]
        for r in conn.execute(
            "SELECT t.name FROM search_index s JOIN tags t ON t.rowid = s.rowid"
            " WHERE search_index MATCH ? ORDER BY t.post_count DESC",
            (query,),
        )
    ]


def test_FTSでタグ名の部分一致検索ができる(db_full):
    assert "school uniform" in _search(db_full, "unifo")


def test_FTSで日本語正規化形の検索ができる(db_full):
    # クエリ側も正規化してから MATCH する前提(M1b の Rust 側と同じ規約)
    assert "serafuku" in _search(db_full, build_catalog.normalize_ja("セーラー"))


def test_FTSでエイリアス経由の検索ができる(db_full):
    assert "school uniform" in _search(db_full, "seifuku")


def test_FTSでローマ字エイリアスのかな読みでも検索できる(db_full):
    # seifuku エイリアスのかな展開「せいふく」が索引されている(codex レビュー指摘の対策)
    assert "school uniform" in _search(db_full, "せいふく")


def test_search_indexの再構築は重複しない(db_full):
    build_catalog.build_search_index(db_full)

    n_tags = db_full.execute("SELECT COUNT(*) FROM tags").fetchone()[0]
    n_index = db_full.execute("SELECT COUNT(*) FROM search_index").fetchone()[0]
    assert n_index == n_tags
```

- [ ] **Step 2: テストが失敗することを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v -k FTS
```

Expected: FAIL(`no attribute 'build_search_index'`)

- [ ] **Step 3: 実装**(build_catalog.py に追記)

```python
def build_search_index(conn: sqlite3.Connection) -> int:
    """contentless FTS5(trigram)を tags/translations/aliases から構築する。

    - rowid = tags.rowid(M1b の検索はこの JOIN 規約に依存)
    - aliases 列にはエイリアス名に加え、タグ名/エイリアスの「かな読み」
      (romaji_to_hiragana による決定的変換)も併記する — かな検索対応
    - 再実行時は全削除してから入れ直す(冪等)
    """
    conn.execute("INSERT INTO search_index(search_index) VALUES('delete-all')")
    alias_map: dict[str, list[str]] = {}
    for antecedent, consequent in conn.execute("SELECT antecedent, consequent FROM aliases"):
        alias_map.setdefault(consequent, []).append(antecedent)
    rows: list[tuple[int, str, str, str]] = []
    for rowid, name, ja_norm in conn.execute(
        "SELECT t.rowid, t.name, COALESCE(tr.ja_norm, '')"
        " FROM tags t LEFT JOIN translations tr ON tr.tag = t.name"
    ):
        aliases = alias_map.get(name, [])
        kana = [
            k
            for k in (romaji_to_hiragana(x.replace(" ", "")) for x in [name, *aliases])
            if k
        ]
        rows.append((rowid, name, ja_norm, " ".join(aliases + kana)))
    conn.executemany(
        "INSERT INTO search_index(rowid, name, ja_norm, aliases) VALUES(?, ?, ?, ?)", rows
    )
    conn.commit()
    return len(rows)
```

- [ ] **Step 4: テストが通ることを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: PASS(全件)

- [ ] **Step 5: コミット**

```bash
git add pipeline/
git commit -m "feat(catalog): FTS5 trigram の search_index 構築(rowid=tags.rowid 規約) [M1a]"
```

---

### Task 8: seeds 突合検証

**Files:**
- Modify: `pipeline/build_catalog.py`
- Modify: `pipeline/tests/test_build_catalog.py`

**Interfaces:**
- Consumes: tags / aliases が投入済みの conn
- Produces: `validate_seeds(conn, seeds_dir: Path) -> list[str]`(エラーメッセージのリスト。空なら合格)
- 契約: `seeds/expressions/*.yaml` と `seeds/styles/*.yaml` 内の **`tags` という名前のキーが持つリストの文字列要素**を Danbooru タグとみなし、tags か aliases に存在しなければエラー。`seeds/models/` は対象外(品質タグ等のモデル独自語を含むため)

- [ ] **Step 1: 失敗するテストを書く**(追記)

```python
def _write_seed(dirpath, name, text):
    dirpath.mkdir(parents=True, exist_ok=True)
    (dirpath / name).write_text(text, encoding="utf-8")


def test_seeds検証は存在しないタグをエラーにする(db_with_tags, tmp_path):
    _write_seed(
        tmp_path / "expressions",
        "joy.yaml",
        "id: joy\ntags: [smile, gentle smile, eyebrows visible through hair]\n",
    )

    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)

    assert len(errors) == 1
    assert "eyebrows visible through hair" in errors[0]


def test_seeds検証はエイリアス表記も許容する(db_with_tags, tmp_path):
    _write_seed(tmp_path / "styles", "media.yaml", "tags:\n  - seifuku\n  - blush\n")

    assert build_catalog.validate_seeds(db_with_tags, tmp_path) == []


def test_seeds検証はmodelsを対象にしない(db_with_tags, tmp_path):
    _write_seed(tmp_path / "models", "x.yaml", "quality_tags: 'amazing quality'\n")

    assert build_catalog.validate_seeds(db_with_tags, tmp_path) == []
```

- [ ] **Step 2: テストが失敗することを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v -k seeds
```

Expected: FAIL(`no attribute 'validate_seeds'`)

- [ ] **Step 3: 実装**(build_catalog.py に追記)

```python
import yaml


def _iter_declared_tags(node) -> list[str]:
    """YAML 構造から『キー名 tags のリスト配下の文字列』を再帰的に集める。"""
    found: list[str] = []
    if isinstance(node, dict):
        for key, value in node.items():
            if key == "tags" and isinstance(value, list):
                found += [v for v in value if isinstance(v, str)]
            else:
                found += _iter_declared_tags(value)
    elif isinstance(node, list):
        for item in node:
            found += _iter_declared_tags(item)
    return found


def validate_seeds(conn: sqlite3.Connection, seeds_dir: Path) -> list[str]:
    """seeds の Danbooru 語彙フィールドを catalog と突合する(07_data_rules 準拠)。"""
    known = {r[0] for r in conn.execute("SELECT name FROM tags")}
    known |= {r[0] for r in conn.execute("SELECT antecedent FROM aliases")}
    errors: list[str] = []
    for sub in ("expressions", "styles"):
        for yf in sorted((seeds_dir / sub).glob("*.yaml")):
            data = yaml.safe_load(yf.read_text(encoding="utf-8"))
            for tag in _iter_declared_tags(data):
                if normalize_tag_name(tag) not in known:
                    errors.append(f"{sub}/{yf.name}: 存在しないタグ: {tag}")
    return errors
```

- [ ] **Step 4: テストが通ることを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: PASS(全件)

- [ ] **Step 5: コミット**

```bash
git add pipeline/
git commit -m "feat(catalog): seeds のタグ実在検証(expressions/styles の tags キー) [M1a]"
```

---

### Task 9: meta 記録と規模検証

**Files:**
- Modify: `pipeline/build_catalog.py`
- Modify: `pipeline/tests/test_build_catalog.py`

**Interfaces:**
- Consumes: 全テーブル投入済みの conn
- Produces: `write_build_meta(conn, mini: bool) -> None` / `check_scale(conn, mini: bool) -> list[str]`(閾値違反メッセージのリスト。mini=True は件数>0 のみ確認)

- [ ] **Step 1: 失敗するテストを書く**(追記)

```python
def test_規模検証はミニカタログでは件数存在のみ確認する(db_full):
    assert build_catalog.check_scale(db_full, mini=True) == []


def test_規模検証は本番閾値を割るとエラーを返す(db_full):
    errors = build_catalog.check_scale(db_full, mini=False)

    # fixtures は20タグしかないため本番閾値(tags>=90000 等)に届かない
    assert any("tags" in e for e in errors)


def test_metaに件数と生成時刻が記録される(db_full):
    build_catalog.write_build_meta(db_full, mini=True)

    keys = {r[0] for r in db_full.execute("SELECT key FROM meta")}
    assert {"generated_at", "mini", "count_tags", "count_aliases", "count_translations"} <= keys
```

- [ ] **Step 2: テストが失敗することを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v -k "規模 or meta"
```

Expected: FAIL(`no attribute 'check_scale'`)

- [ ] **Step 3: 実装**(build_catalog.py に追記)

```python
from datetime import datetime, timezone

# 本番ビルドの規模下限(spec: ロードマップ M1a DoD)。上流データの成長に耐えるよう下限のみ
SCALE_FLOORS = {
    "tags": 90_000,
    "aliases": 20_000,
    "translations": 90_000,
}
AXIS_FLOOR = 3_000  # axis 付きタグ数(--stats-db 指定時のみ検査)


def _count(conn: sqlite3.Connection, table: str) -> int:
    return conn.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]  # noqa: S608 - table 名は内部定数のみ


def check_scale(conn: sqlite3.Connection, mini: bool) -> list[str]:
    """規模検証。mini は「空でない」ことのみ、本番は下限閾値を確認する。"""
    errors: list[str] = []
    for table, floor in SCALE_FLOORS.items():
        n = _count(conn, table)
        minimum = 1 if mini else floor
        if n < minimum:
            errors.append(f"{table}: {n} 件(下限 {minimum})")
    return errors


def write_build_meta(conn: sqlite3.Connection, mini: bool) -> None:
    rows = [
        ("generated_at", datetime.now(timezone.utc).isoformat(timespec="seconds")),
        ("mini", "1" if mini else "0"),
        ("count_tags", str(_count(conn, "tags"))),
        ("count_aliases", str(_count(conn, "aliases"))),
        ("count_translations", str(_count(conn, "translations"))),
    ]
    conn.executemany("INSERT OR REPLACE INTO meta(key, value) VALUES(?, ?)", rows)
    conn.commit()
```

- [ ] **Step 4: テストが通ることを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: PASS(全件)

- [ ] **Step 5: コミット**

```bash
git add pipeline/
git commit -m "feat(catalog): meta 記録と規模検証(本番は下限閾値) [M1a]"
```

---

### Task 10: fetch_sources.py(取得とキャッシュ)

**Files:**
- Create: `pipeline/fetch_sources.py`
- Create: `pipeline/tests/test_fetch_sources.py`
- Modify: `.gitignore`

**Interfaces:**
- Produces: `resolve_sources(cache_dir: Path, offline: bool) -> dict[str, Path]` — キー `danbooru` / `manual_jp` / `machine_jp` で CSV パスを返す。キャッシュ済みなら再ダウンロードしない。`sha256(path) -> str`
- ネットワーク仕様: booru-japanese-tag(MIT)の GitHub アーカイブ zip を取得し、必要な CSV 3本だけ cache_dir に展開する

- [ ] **Step 1: 失敗するテストを書く**

`pipeline/tests/test_fetch_sources.py`(ネットワークに触れない範囲をテスト):

```python
import zipfile
from pathlib import Path

import pytest

import fetch_sources


def _make_fake_zip(path: Path):
    with zipfile.ZipFile(path, "w") as z:
        z.writestr("booru-japanese-tag-main/danbooru.csv", "1girl,0,100,\n")
        z.writestr("booru-japanese-tag-main/danbooru-jp.csv", "1girl,一人の女の子\n")
        z.writestr("booru-japanese-tag-main/danbooru-machine-jp.csv", "1girl,一人の女の子\n")
        z.writestr("booru-japanese-tag-main/README.md", "x")


def test_キャッシュ済みzipから必要なCSVだけ展開する(tmp_path):
    cache = tmp_path / "cache"
    cache.mkdir()
    _make_fake_zip(cache / fetch_sources.ZIP_NAME)

    paths = fetch_sources.resolve_sources(cache, offline=True)

    assert set(paths) == {"danbooru", "manual_jp", "machine_jp"}
    assert paths["danbooru"].read_text(encoding="utf-8").startswith("1girl")
    assert not (cache / "README.md").exists()


def test_オフラインでキャッシュが無ければ明確なエラー(tmp_path):
    with pytest.raises(FileNotFoundError, match="キャッシュ"):
        fetch_sources.resolve_sources(tmp_path, offline=True)


def test_壊れたzipキャッシュはオフラインなら削除して明確なエラー(tmp_path):
    (tmp_path / fetch_sources.ZIP_NAME).write_bytes(b"broken zip content")

    with pytest.raises(FileNotFoundError, match="壊れて"):
        fetch_sources.resolve_sources(tmp_path, offline=True)
    assert not (tmp_path / fetch_sources.ZIP_NAME).exists()
```

- [ ] **Step 2: テストが失敗することを確認**

```bash
cd pipeline && python3 -m pytest tests/test_fetch_sources.py -v
```

Expected: FAIL(`ModuleNotFoundError: No module named 'fetch_sources'`)

- [ ] **Step 3: 実装**

`pipeline/fetch_sources.py`:

```python
#!/usr/bin/env python3
"""公開ソース(booru-japanese-tag, MIT)の取得とキャッシュ。

- GitHub アーカイブ zip を cache_dir にダウンロードし、必要な CSV 3本のみ展開する
- キャッシュ済みなら再ダウンロードしない(--offline はネットワーク禁止)
"""
from __future__ import annotations

import hashlib
import shutil
import urllib.request
import zipfile
from pathlib import Path

REPO_ZIP_URL = "https://github.com/boorutan/booru-japanese-tag/archive/refs/heads/main.zip"
ZIP_NAME = "booru-japanese-tag.zip"
WANTED = {
    "danbooru": "danbooru.csv",
    "manual_jp": "danbooru-jp.csv",
    "machine_jp": "danbooru-machine-jp.csv",
}


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def _download(url: str, dest: Path) -> None:
    """一時ファイルへダウンロードしてから rename(部分ダウンロードの残骸を防ぐ)。"""
    tmp = dest.with_suffix(".part")
    with urllib.request.urlopen(url, timeout=60) as resp, tmp.open("wb") as f:  # noqa: S310 - 固定 https URL
        shutil.copyfileobj(resp, f)
    tmp.replace(dest)


def _extract_wanted(zip_path: Path, cache_dir: Path) -> dict[str, Path]:
    out: dict[str, Path] = {}
    with zipfile.ZipFile(zip_path) as z:
        for key, filename in WANTED.items():
            member = next(n for n in z.namelist() if n.endswith("/" + filename))
            target = cache_dir / filename
            if not target.exists():
                target.write_bytes(z.read(member))
            out[key] = target
    return out


def resolve_sources(cache_dir: Path, offline: bool) -> dict[str, Path]:
    cache_dir.mkdir(parents=True, exist_ok=True)
    zip_path = cache_dir / ZIP_NAME
    if not zip_path.exists():
        if offline:
            raise FileNotFoundError(f"キャッシュがありません: {zip_path}(--offline を外してください)")
        _download(REPO_ZIP_URL, zip_path)
    try:
        return _extract_wanted(zip_path, cache_dir)
    except zipfile.BadZipFile:
        zip_path.unlink()
        if offline:
            raise FileNotFoundError(
                f"キャッシュが壊れていたため削除しました: {zip_path}(--offline を外して再実行)"
            ) from None
        _download(REPO_ZIP_URL, zip_path)
        return _extract_wanted(zip_path, cache_dir)
```

`.gitignore` に追記:

```
# pipeline の入力キャッシュ(再配布しない)
pipeline/cache/
```

- [ ] **Step 4: テストが通ることを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: PASS(全件)

- [ ] **Step 5: コミット**

```bash
git add pipeline/ .gitignore
git commit -m "feat(pipeline): 公開ソースの取得とキャッシュ(fetch_sources) [M1a]"
```

---

### Task 11: CLI 統合(main / --mini / エンドツーエンド)

**Files:**
- Modify: `pipeline/build_catalog.py`(スタブ main を置き換え)
- Modify: `pipeline/tests/test_build_catalog.py`

**Interfaces:**
- Consumes: Task 1〜10 の全関数
- Produces: `build(out: Path, *, mini: bool, stats_db: Path | None, cache_dir: Path, offline: bool) -> None` と `main(argv: list[str] | None = None) -> int`
- CLI: `python3 build_catalog.py --out PATH [--mini] [--stats-db PATH] [--cache-dir cache] [--offline]`

- [ ] **Step 1: 失敗するテストを書く**(追記)

```python
def test_miniビルドはfixturesから完全なカタログを生成する(tmp_path):
    out = tmp_path / "catalog-mini.sqlite"

    rc = build_catalog.main(["--mini", "--out", str(out)])

    assert rc == 0
    c = sqlite3.connect(out)
    assert c.execute("SELECT COUNT(*) FROM tags").fetchone()[0] == 20
    assert c.execute("SELECT COUNT(*) FROM search_index").fetchone()[0] == 20
    assert c.execute("SELECT value FROM meta WHERE key='mini'").fetchone() == ("1",)
    assert c.execute(
        "SELECT axis FROM tags WHERE name = 'classroom'"
    ).fetchone() == ("location",)
    c.close()


def test_miniビルドは決定論的で再実行しても同内容(tmp_path):
    out1, out2 = tmp_path / "a.sqlite", tmp_path / "b.sqlite"
    build_catalog.main(["--mini", "--out", str(out1)])
    build_catalog.main(["--mini", "--out", str(out2)])

    q = "SELECT name, category, axis, post_count FROM tags ORDER BY name"
    c1, c2 = sqlite3.connect(out1), sqlite3.connect(out2)
    assert c1.execute(q).fetchall() == c2.execute(q).fetchall()
    c1.close()
    c2.close()


def test_本番ビルドは規模検証に失敗すると非ゼロ終了(tmp_path, monkeypatch):
    # fetch を fixtures に差し替えて『本番モードで少量データ』の状況を作る
    fixtures = Path(build_catalog.__file__).parent / "fixtures"
    monkeypatch.setattr(
        build_catalog.fetch_sources,
        "resolve_sources",
        lambda cache_dir, offline: {
            "danbooru": fixtures / "danbooru.csv",
            "manual_jp": fixtures / "danbooru-jp.csv",
            "machine_jp": fixtures / "danbooru-machine-jp.csv",
        },
    )

    rc = build_catalog.main(["--out", str(tmp_path / "c.sqlite")])

    assert rc == 1
```

- [ ] **Step 2: テストが失敗することを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v -k mini
```

Expected: FAIL(main が未実装スタブのため)

- [ ] **Step 3: 実装**(build_catalog.py のスタブ main を置き換え)

```python
import argparse

import fetch_sources

FIXTURES_DIR = SCRIPT_DIR / "fixtures"
SEEDS_DIR = SCRIPT_DIR.parent / "seeds"


def build(
    out: Path,
    *,
    mini: bool,
    stats_db: Path | None,
    cache_dir: Path,
    offline: bool,
) -> list[str]:
    """カタログを一時ファイルに構築し、成功時のみ out へ置き換える。エラー一覧を返す。"""
    if mini:
        sources = {
            "danbooru": FIXTURES_DIR / "danbooru.csv",
            "manual_jp": FIXTURES_DIR / "danbooru-jp.csv",
            "machine_jp": FIXTURES_DIR / "danbooru-machine-jp.csv",
        }
        axis_csv: Path | None = FIXTURES_DIR / "axis_map.csv"
        stats_db = None
    else:
        sources = fetch_sources.resolve_sources(cache_dir, offline)
        axis_csv = None

    tmp = out.with_suffix(".tmp")
    tmp.unlink(missing_ok=True)
    conn = sqlite3.connect(tmp)
    try:
        init_db(conn)
        import_tags(conn, sources["danbooru"])
        import_translations(conn, sources["manual_jp"], sources["machine_jp"])
        import_axis(conn, stats_db=stats_db, axis_csv=axis_csv)
        build_search_index(conn)
        errors = validate_seeds(conn, SEEDS_DIR) + check_scale(conn, mini)
        if not errors:
            write_build_meta(conn, mini)
            # 再現性の証跡: 入力ファイルのハッシュを meta に記録
            conn.executemany(
                "INSERT OR REPLACE INTO meta(key, value) VALUES(?, ?)",
                [(f"sha256_{key}", fetch_sources.sha256(path)) for key, path in sources.items()],
            )
            conn.commit()
    finally:
        conn.close()
    if errors:
        tmp.unlink(missing_ok=True)
        return errors
    out.parent.mkdir(parents=True, exist_ok=True)
    tmp.replace(out)
    return []


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="catalog.sqlite を生成する")
    parser.add_argument("--out", required=True, type=Path, help="出力先 SQLite パス")
    parser.add_argument("--mini", action="store_true", help="fixtures からミニカタログを生成")
    parser.add_argument("--stats-db", type=Path, default=None, help="axis_map を持つローカル DB")
    parser.add_argument("--cache-dir", type=Path, default=SCRIPT_DIR / "cache")
    parser.add_argument("--offline", action="store_true", help="ダウンロードせずキャッシュのみ使う")
    args = parser.parse_args(argv)

    errors = build(
        args.out,
        mini=args.mini,
        stats_db=args.stats_db,
        cache_dir=args.cache_dir,
        offline=args.offline,
    )
    for e in errors:
        print(f"エラー: {e}", file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
```

- [ ] **Step 4: テストが通ることを確認**

```bash
cd pipeline && python3 -m pytest tests/ -v
```

Expected: PASS(全件)

- [ ] **Step 5: コミット**

```bash
git add pipeline/
git commit -m "feat(catalog): CLI 統合(--mini/--stats-db/--offline、原子的置き換え) [M1a]"
```

---

### Task 12: CI ジョブと README 更新

**Files:**
- Modify: `.github/workflows/ci.yml`
- Modify: `pipeline/README.md`
- Modify: `CLAUDE.md`(Commands に pipeline を1行追記)

**Interfaces:**
- Consumes: Task 11 の CLI
- Produces: CI で pipeline の pytest + mini ビルドが回る

- [ ] **Step 1: CI に pipeline ジョブを追加**(ci.yml の jobs 末尾、docker ジョブの前に挿入)

```yaml
  pipeline:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v6
      - uses: actions/setup-python@v6
        with:
          python-version: "3.10"
      - run: pip install -r pipeline/requirements.txt
      - run: cd pipeline && python3 -m pytest tests/ -v
      # ミニカタログが生成できることをスモーク確認
      - run: cd pipeline && python3 build_catalog.py --mini --out /tmp/catalog-mini.sqlite
```

- [ ] **Step 2: pipeline/README.md の「実行」節を現実に合わせて更新**

````markdown
## 実行

```bash
pip install -r requirements.txt

# 本番ビルド(初回はネットワークから公開ソースを取得し cache/ に保存)
python3 build_catalog.py --out ../data/catalog.sqlite --stats-db "$STATS_DB"

# ミニカタログ(fixtures から決定論生成。e2e/CI 用)
python3 build_catalog.py --mini --out ../e2e/fixtures/catalog-mini.sqlite

# テスト
python3 -m pytest tests/ -v
```

`$STATS_DB` は axis_map を持つローカル DB のパス(CLAUDE.local.md 参照)。
省略時は axis なしの縮退ビルドになる。
````

- [ ] **Step 3: CLAUDE.md の Commands ブロックに追記**(「# E2E」行の前に挿入)

```bash
# データパイプライン (catalog.sqlite 生成)
cd pipeline && python3 -m pytest tests/ -v
cd pipeline && python3 build_catalog.py --mini --out /tmp/catalog-mini.sqlite
```

- [ ] **Step 4: ローカルで一式を最終確認**

```bash
cd pipeline && python3 -m pytest tests/ -v && python3 build_catalog.py --mini --out /tmp/catalog-mini.sqlite && echo OK
```

Expected: 全テスト PASS + `OK`

- [ ] **Step 5: コミット**

```bash
git add .github/workflows/ci.yml pipeline/README.md CLAUDE.md
git commit -m "chore(pipeline): CI ジョブ追加と実行手順の整備 [M1a]"
```

---

### Task 13: 本番ビルドの実施と DoD 検証

**Files:**
- なし(実行のみ。生成物 `data/catalog.sqlite` は gitignored)

**Interfaces:**
- Consumes: Task 11 の CLI、ローカル資産(`$STATS_DB`。実パスは CLAUDE.local.md)

- [ ] **Step 1: 本番ビルド実行**(ネットワーク + ローカル資産が必要)

```bash
cd pipeline && python3 build_catalog.py --out ../data/catalog.sqlite --stats-db "$STATS_DB"
echo "exit=$?"
```

Expected: `exit=0`(規模検証・seeds 検証を通過)

- [ ] **Step 2: DoD の件数確認**

```bash
sqlite3 data/catalog.sqlite \
  "SELECT 'tags', COUNT(*) FROM tags
   UNION ALL SELECT 'aliases', COUNT(*) FROM aliases
   UNION ALL SELECT 'translations', COUNT(*) FROM translations
   UNION ALL SELECT 'axis付き', COUNT(*) FROM tags WHERE axis IS NOT NULL
   UNION ALL SELECT 'artists', COUNT(*) FROM artists;"
```

Expected: tags ≥ 90,000 / aliases ≥ 20,000 / translations ≥ 90,000 / axis付き ≥ 3,000 / artists ≥ 30,000

- [ ] **Step 3: 検索の実地確認(かな検索)**

```bash
sqlite3 data/catalog.sqlite \
  "SELECT t.name FROM search_index s JOIN tags t ON t.rowid = s.rowid
   WHERE search_index MATCH 'せいふく' ORDER BY t.post_count DESC LIMIT 5;"
```

Expected: `school uniform` を含む結果(翻訳・エイリアス経由)

- [ ] **Step 4: 再現性確認(オフライン再ビルド)**

```bash
cd pipeline && python3 build_catalog.py --out /tmp/catalog2.sqlite --stats-db "$STATS_DB" --offline
echo "exit=$?"
```

Expected: `exit=0`(キャッシュのみで完走)

- [ ] **Step 5: main へマージ**

```bash
git switch main && git merge --no-ff feat/m1a-catalog -m "M1a: catalog.sqlite 生成パイプライン完了"
```

---

## Self-Review 済み事項

- スペック §1 の全要件にタスクが対応: スキーマ凍結(T1)、正規化(T2)、公開ソース取り込み(T4/T5/T10)、axis 3系統(T6)、FTS(T7)、seeds 突合(T8)、規模検証+meta(T9)、--mini 決定論(T11)、キャッシュ再現性(T10/T13)
- 型・シグネチャの一貫性: `import_axis(conn, stats_db, axis_csv)` を T6 定義と T11 呼び出しで一致確認済み
- fixtures の件数(20/5/8/6)とテスト期待値(tags=20, translations=8, axis=6)を突合済み
