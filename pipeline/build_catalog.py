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

import argparse
import csv
import heapq
import json
import math
import re
import sqlite3
import sys
import unicodedata
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import quote

import yaml

import fetch_sources
import wiki_groups

SCRIPT_DIR = Path(__file__).resolve().parent
SCHEMA_PATH = SCRIPT_DIR / "catalog_schema.sql"
FIXTURES_DIR = SCRIPT_DIR / "fixtures"
SEEDS_DIR = SCRIPT_DIR.parent / "seeds"


def _ro_uri(path: Path) -> str:
    """SQLite の read-only URI。?, #, % を含むパスも安全に percent-encode する。"""
    return f"file:{quote(str(path.resolve()), safe='/')}?mode=ro"


def init_db(conn: sqlite3.Connection) -> None:
    """スキーマ(catalog_schema.sql)を適用する。冪等。"""
    conn.executescript(SCHEMA_PATH.read_text(encoding="utf-8"))
    conn.commit()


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


def import_axis(
    conn: sqlite3.Connection, stats_db: Path | None, axis_csv: Path | None
) -> int:
    """9軸分類を tags.axis に付与する。

    - axis_csv(mini 用): tag_canon,axis の2列 CSV
    - stats_db: axis_map(tag_canon, axis, …)を read-only 接続で読んで UPDATE
    - どちらも無い場合は警告のみ(公開ソースだけの縮退ビルド)
    """
    if axis_csv is not None:
        with axis_csv.open(encoding="utf-8", newline="") as f:
            pairs = [(row[1].strip(), row[0].strip()) for row in csv.reader(f) if len(row) >= 2]
        conn.executemany("UPDATE tags SET axis = ? WHERE name = ?", pairs)
    elif stats_db is not None:
        if not stats_db.exists():
            raise FileNotFoundError(f"stats-db がありません: {stats_db}")
        # 上流 DB は read-only で開く(ATTACH だと接続全体に書き込み権限が残るため別接続方式)
        src = sqlite3.connect(_ro_uri(stats_db), uri=True)
        try:
            pairs = [
                (axis, tag) for tag, axis in src.execute("SELECT tag_canon, axis FROM axis_map")
            ]
        finally:
            src.close()
        conn.executemany("UPDATE tags SET axis = ? WHERE name = ?", pairs)
    else:
        print("警告: --stats-db 未指定のため axis なしの縮退ビルドです", file=sys.stderr)
        return 0
    conn.commit()
    return conn.execute("SELECT COUNT(*) FROM tags WHERE axis IS NOT NULL").fetchone()[0]


def import_cooccurrence_fixtures(conn: sqlite3.Connection, csv_path: Path) -> int:
    """fixtures の共起 CSV(tag_a,tag_b,count,pmi の片方向・正準形)を両方向で投入する(mini 用)。

    - axis_b は catalog の tags.axis から付与(各方向の tag_b 側の軸)
    - catalog に存在しないタグはエラーにする(手整備 fixture のため黙って捨てない)
    """
    axis_of = {r[0]: r[1] for r in conn.execute("SELECT name, axis FROM tags")}
    rows: list[tuple[str, str, int, float, str | None]] = []
    with csv_path.open(encoding="utf-8", newline="") as f:
        for row in csv.reader(f):
            if len(row) != 4:
                raise ValueError(f"cooccurrence fixture の列数が不正です: {row}")
            a, b = row[0].strip(), row[1].strip()
            count, pmi = int(row[2]), float(row[3])
            for tag in (a, b):
                if tag not in axis_of:
                    raise ValueError(f"cooccurrence fixture に catalog 非実在タグ: {tag}")
            rows.append((a, b, count, pmi, axis_of[b]))
            rows.append((b, a, count, pmi, axis_of[a]))
    conn.executemany(
        "INSERT OR REPLACE INTO cooccurrence(tag_a, tag_b, count, pmi, axis_b)"
        " VALUES(?, ?, ?, ?, ?)",
        rows,
    )
    conn.commit()
    return len(rows)


# 共起事前計算の閾値(m4-design §1。meta に記録して再現性を担保)
COOC_MIN_TAG_WORKS = 50    # タグの最小作品数
COOC_MIN_PAIR_COUNT = 10   # ペアの最小共起数
COOC_TOP_K = 20            # tag_a ごとの axis_b 別上位件数(count 降順・同数は pmi 降順)
COOC_ARCHES = ("illustrious", "noobai")  # spec-product §3.5 の対象系統


def import_cooccurrence(conn: sqlite3.Connection, stats_db: Path) -> tuple[int, int, int]:
    """正規化済みコーパス DB から共起(count / PMI)を事前計算して充填する(m4-design §1)。

    - 対象作品: arch IN COOC_ARCHES / quality_flag = 'ok' /
      dedup 代表のみ(dedup_cluster が NULL の単独作品は代表として残す)
    - タグ側: is_negative = 0 / from_preset = 0 / tag_exclusions 除外 /
      catalog の tags に存在する語のみ(突合) / 同一作品内は DISTINCT
    - ペア: 共起 COOC_MIN_PAIR_COUNT 以上 → tag_a ごとに axis_b 別 top-K
    - 両方向格納。pmi = log2(count * N / (count_a * count_b))
    - meta に規模・閾値・入力識別子(サイズ + mtime。パスは記録しない)を残す
    戻り値: (対象作品数, 足切り後タグ数, 格納ペア行数)
    """
    if not stats_db.exists():
        raise FileNotFoundError(f"stats-db がありません: {stats_db}")
    # 上流 DB は読み取り専用で開く(mode=ro — 絶対に変更しない)
    src = sqlite3.connect(_ro_uri(stats_db), uri=True)
    try:
        arch_q = ",".join("?" for _ in COOC_ARCHES)
        # PMI の母数 N = 対象作品集合(タグ保持状況と独立 — 保持タグゼロの作品も母数に入る)
        n_works = src.execute(
            f"SELECT COUNT(*) FROM works_norm w WHERE w.arch IN ({arch_q})"  # noqa: S608 - プレースホルダ数のみ動的
            " AND w.quality_flag = 'ok'"
            " AND COALESCE(w.dedup_cluster, w.work_id) = w.work_id",
            COOC_ARCHES,
        ).fetchone()[0]
        known = {r[0] for r in conn.execute("SELECT name FROM tags")}
        axis_of = {r[0]: r[1] for r in conn.execute("SELECT name, axis FROM tags")}
        # フィルタ済み (work_id, tag) を一時テーブルへ(大容量 DB の自己結合を安定させる戦略)。
        # PRIMARY KEY が同一作品内の重複行を DISTINCT 化する
        conn.execute("DROP TABLE IF EXISTS temp.wt")
        conn.execute(
            "CREATE TEMP TABLE wt(work_id INTEGER NOT NULL, tag TEXT NOT NULL,"
            " PRIMARY KEY(work_id, tag)) WITHOUT ROWID"
        )
        work_sql = (
            "SELECT t.work_id, t.tag_canon FROM works_norm w"
            " JOIN tags_norm t ON t.work_id = w.work_id"
            f" WHERE w.arch IN ({arch_q}) AND w.quality_flag = 'ok'"  # noqa: S608 - プレースホルダ数のみ動的
            " AND COALESCE(w.dedup_cluster, w.work_id) = w.work_id"
            " AND t.is_negative = 0 AND t.from_preset = 0"
            " AND t.tag_canon NOT IN (SELECT tag_canon FROM tag_exclusions)"
        )
        excluded = 0
        batch: list[tuple[int, str]] = []
        for work_id, tag in src.execute(work_sql, COOC_ARCHES):
            if tag not in known:  # catalog 突合(存在しないタグをサジェストに出さない規約)
                excluded += 1
                continue
            batch.append((work_id, tag))
            if len(batch) >= 50_000:
                conn.executemany("INSERT OR IGNORE INTO wt VALUES(?, ?)", batch)
                batch.clear()
        conn.executemany("INSERT OR IGNORE INTO wt VALUES(?, ?)", batch)

        conn.execute("DROP TABLE IF EXISTS temp.tag_freq")
        conn.execute(
            "CREATE TEMP TABLE tag_freq AS"
            " SELECT tag, COUNT(*) AS n FROM wt GROUP BY tag HAVING COUNT(*) >= ?",
            (COOC_MIN_TAG_WORKS,),
        )
        conn.execute("CREATE INDEX IF NOT EXISTS temp.idx_wt_tag ON wt(tag)")
        freq = dict(conn.execute("SELECT tag, n FROM tag_freq"))

        # 片方向(a < b)で数え、両方向へ展開しつつ (tag_a, axis_b) 別 top-K を min-heap で保つ
        pair_sql = (
            "SELECT a.tag, b.tag, COUNT(*) FROM wt a"
            " JOIN wt b ON b.work_id = a.work_id AND b.tag > a.tag"
            " JOIN tag_freq fa ON fa.tag = a.tag"
            " JOIN tag_freq fb ON fb.tag = b.tag"
            " GROUP BY a.tag, b.tag HAVING COUNT(*) >= ?"
        )
        buckets: dict[tuple[str, str | None], list[tuple[int, float, str]]] = {}
        for a, b, c in conn.execute(pair_sql, (COOC_MIN_PAIR_COUNT,)):
            pmi = math.log2(c * n_works / (freq[a] * freq[b]))
            for tag_a, tag_b in ((a, b), (b, a)):
                heap = buckets.setdefault((tag_a, axis_of.get(tag_b)), [])
                if len(heap) < COOC_TOP_K:
                    heapq.heappush(heap, (c, pmi, tag_b))
                else:
                    heapq.heappushpop(heap, (c, pmi, tag_b))
        rows = [
            (tag_a, tag_b, c, pmi, axis_b)
            for (tag_a, axis_b), heap in buckets.items()
            for (c, pmi, tag_b) in heap
        ]
        conn.execute("DELETE FROM cooccurrence")  # 再実行の冪等性
        conn.executemany(
            "INSERT INTO cooccurrence(tag_a, tag_b, count, pmi, axis_b)"
            " VALUES(?, ?, ?, ?, ?)",
            rows,
        )
        st = stats_db.stat()
        conn.executemany(
            "INSERT OR REPLACE INTO meta(key, value) VALUES(?, ?)",
            [
                ("cooc_works", str(n_works)),
                ("cooc_tags", str(len(freq))),
                ("cooc_pairs", str(len(rows))),
                ("cooc_excluded_unknown", str(excluded)),
                ("cooc_min_tag_works", str(COOC_MIN_TAG_WORKS)),
                ("cooc_min_pair_count", str(COOC_MIN_PAIR_COUNT)),
                ("cooc_top_k", str(COOC_TOP_K)),
                ("cooc_input_size", str(st.st_size)),
                ("cooc_input_mtime", str(int(st.st_mtime))),
            ],
        )
        conn.execute("DROP TABLE IF EXISTS temp.wt")
        conn.execute("DROP TABLE IF EXISTS temp.tag_freq")
        conn.commit()
        # 突合除外の報告(§1「計測・報告」— meta に加えて実行ログにも 1 行出す)
        print(
            f"共起: 作品 {n_works} / タグ {len(freq)} / ペア行 {len(rows)}"
            f"(catalog 突合で除外 {excluded} 行)",
            file=sys.stderr,
        )
        return n_works, len(freq), len(rows)
    finally:
        src.close()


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
    # alias_map は defaults / starters / templates で共用する(重複取得を避ける)
    tag_names = {r[0] for r in conn.execute("SELECT name FROM tags")}
    alias_map = {r[0]: r[1] for r in conn.execute("SELECT antecedent, consequent FROM aliases")}
    # defaults/*.yaml は正準形を強制する(M5 設計 §2: エイリアスを seeds に書かない)。
    # - aliases.antecedent に一致 → 正準形への修正を促すエラー
    # - tags に存在しない → 存在しないタグのエラー
    defaults_dir = seeds_dir / "defaults"
    if defaults_dir.is_dir():
        for yf in sorted(defaults_dir.glob("*.yaml")):
            data = yaml.safe_load(yf.read_text(encoding="utf-8"))
            for tag in _iter_declared_tags(data):
                name = normalize_tag_name(tag)
                if name in alias_map:
                    errors.append(
                        f"defaults/{yf.name}: エイリアス表記: {tag}(正準形は {alias_map[name]})"
                    )
                elif name not in tag_names:
                    errors.append(f"defaults/{yf.name}: 存在しないタグ: {tag}")
    for sub in ("expressions", "styles"):
        for yf in sorted((seeds_dir / sub).glob("*.yaml")):
            # styles/year.yaml は学習メタタグ(カタログ非実在)のため突合しない(M3 設計 §6)
            if sub == "styles" and yf.name == "year.yaml":
                continue
            data = yaml.safe_load(yf.read_text(encoding="utf-8"))
            for tag in _iter_declared_tags(data):
                if normalize_tag_name(tag) not in known:
                    errors.append(f"{sub}/{yf.name}: 存在しないタグ: {tag}")
    # expressions/links.yaml の trigger は tags キーでないため明示的に突合する(M3 設計 §1)
    links_yaml = seeds_dir / "expressions" / "links.yaml"
    if links_yaml.exists():
        data = yaml.safe_load(links_yaml.read_text(encoding="utf-8"))
        for link in data.get("links") or []:
            trigger = link.get("trigger", "")
            if trigger and normalize_tag_name(trigger) not in known:
                errors.append(f"expressions/links.yaml: 存在しないタグ: {trigger}")
    # slots/subject.yaml は Danbooru 語彙のため突合する。
    # rating はレーティング語(タグでなくメタデータ由来)でカタログ外のため対象外(M2 設計 §1)
    subject_yaml = seeds_dir / "slots" / "subject.yaml"
    if subject_yaml.exists():
        data = yaml.safe_load(subject_yaml.read_text(encoding="utf-8"))
        for tag in data.get("tags", []):
            if normalize_tag_name(tag) not in known:
                errors.append(f"slots/subject.yaml: 存在しないタグ: {tag}")
    # rules/negative-form.yaml の置換先はユーザーに提示するタグのため突合する(M2b 設計 §6)。
    # 検出キー(否定形)はカタログ非実在が前提のため対象外
    negative_form = seeds_dir / "rules" / "negative-form.yaml"
    if negative_form.exists():
        data = yaml.safe_load(negative_form.read_text(encoding="utf-8"))
        replacements = (data.get("params") or {}).get("replacements") or {}
        for replacement in replacements.values():
            if normalize_tag_name(replacement) not in known:
                errors.append(f"rules/negative-form.yaml: 存在しないタグ: {replacement}")
    # starters/presets.yaml は軸名キー配下のため明示的に突合する(starters spec §8)。
    # - 構造検証(軸数・タグ数・cluster 窓)は _validate_starter_seeds
    # - subject は静的シード slots/subject.yaml の許可リストで検証(1girl 等は catalog 上 appearance 分類のため)
    # - 他 5 軸は catalog の axis と突合。axis 未分類(NULL)は存在チェックのみ
    # - エイリアス表記はエラーにする(正準形の強制。従来の暗黙解決は廃止)
    starters_yaml = seeds_dir / "starters" / "presets.yaml"
    if starters_yaml.exists():
        data = yaml.safe_load(starters_yaml.read_text(encoding="utf-8"))
        errors += _validate_starter_seeds(data)
        axis_of = {r[0]: r[1] for r in conn.execute("SELECT name, axis FROM tags")}
        subject_seed = seeds_dir / "slots" / "subject.yaml"
        subject_allow = set()
        if subject_seed.exists():
            subject_data = yaml.safe_load(subject_seed.read_text(encoding="utf-8"))
            subject_allow = {normalize_tag_name(t) for t in subject_data.get("tags", [])}
        for starter in (data or {}).get("starters") or []:
            sid = starter.get("id", "?")
            for axis, tags in (starter.get("slots") or {}).items():
                for tag in tags if isinstance(tags, list) else []:
                    name = normalize_tag_name(tag)
                    if name in alias_map:
                        errors.append(
                            f"starters/presets.yaml: エイリアス表記: {tag}(正準形は {alias_map[name]})"
                        )
                        continue
                    if name not in known:
                        errors.append(f"starters/presets.yaml: 存在しないタグ: {tag}")
                        continue
                    if axis == "subject":
                        if name not in subject_allow:
                            errors.append(
                                f"starters/presets.yaml: {sid} の subject に許可外タグ: {tag}"
                            )
                    else:
                        actual = axis_of.get(name)
                        if actual is not None and actual != axis:
                            errors.append(
                                f"starters/presets.yaml: {sid} の {tag} は軸違い({axis} 指定 / catalog は {actual})"
                            )
    # templates/*.yaml は軸名キー配下のため明示的に突合する(M5 設計 §4)。
    # - 構造検証は _validate_template_seeds、target_preset は seeds/models の id と突合
    # - エイリアス表記はエラー(正準保証)。ファイル横断の id 重複もここで検出する
    templates_dir = seeds_dir / "templates"
    if templates_dir.is_dir():
        preset_ids = set()
        for mf in sorted((seeds_dir / "models").glob("*.yaml")):
            mdata = yaml.safe_load(mf.read_text(encoding="utf-8")) or {}
            if isinstance(mdata, dict) and mdata.get("id"):
                preset_ids.add(mdata["id"])
        seen_template_ids: set[str] = set()
        for tf in sorted(templates_dir.glob("*.yaml")):
            data = yaml.safe_load(tf.read_text(encoding="utf-8"))
            errors += _validate_template_seeds(data, tf.name)
            if not isinstance(data, dict):
                continue
            tid = data.get("id")
            if tid and isinstance(tid, str):
                if tid in seen_template_ids:
                    errors.append(f"templates/{tf.name}: id が重複: {tid}")
                seen_template_ids.add(tid)
            target = data.get("target_preset")
            if target and isinstance(target, str) and target not in preset_ids:
                errors.append(f"templates/{tf.name}: 存在しないプリセット: {target}")
            slots = data.get("slots")
            for axis, tags in (slots.items() if isinstance(slots, dict) else []):
                if axis == "rating":
                    continue  # rating 語はカタログ外(M2 設計 §1 と同じ扱い)
                for tag in tags if isinstance(tags, list) else []:
                    if not isinstance(tag, str):
                        continue  # 型不正は構造検証が報告済み
                    name = normalize_tag_name(tag)
                    if name in alias_map:
                        errors.append(
                            f"templates/{tf.name}: エイリアス表記: {tag}(正準形は {alias_map[name]})"
                        )
                    elif name not in tag_names:
                        errors.append(f"templates/{tf.name}: 存在しないタグ: {tag}")
    return errors


DEFAULTS_MIN_POST = 500     # 定番辞書・テンプレの post 数下限の目安(M5 設計 §2。警告のみ)
STARTERS_MIN_POST = 5000    # スターターの post 数下限の目安(starters spec §6。警告のみ)


def _low_post_warnings(counts, prefix: str, tags, minimum: int) -> list[str]:
    """タグ列のうち post 数が下限目安を下回るものを警告文字列にする。"""
    warnings = []
    for tag in tags:
        name = normalize_tag_name(tag)
        count = counts.get(name)
        if count is not None and count < minimum:
            warnings.append(f"{prefix}: {tag} の post 数が目安未満({count} < {minimum})")
    return warnings


def collect_seed_warnings(conn: sqlite3.Connection, seeds_dir: Path) -> list[str]:
    """seeds の非致命的な品質警告を集める(defaults/templates は 500、starters は 5,000)。"""
    warnings: list[str] = []
    counts = {r[0]: r[1] for r in conn.execute("SELECT name, post_count FROM tags")}
    for sub, minimum in (("defaults", DEFAULTS_MIN_POST), ("templates", DEFAULTS_MIN_POST)):
        sub_dir = seeds_dir / sub
        if not sub_dir.is_dir():
            continue
        for yf in sorted(sub_dir.glob("*.yaml")):
            data = yaml.safe_load(yf.read_text(encoding="utf-8"))
            if sub == "defaults":
                tags = _iter_declared_tags(data)
            else:
                slots = data.get("slots") if isinstance(data, dict) else None
                tags = [
                    t
                    for v in (slots.values() if isinstance(slots, dict) else [])
                    if isinstance(v, list)
                    for t in v
                    if isinstance(t, str)
                ]
            warnings += _low_post_warnings(counts, f"{sub}/{yf.name}", tags, minimum)
    starters_yaml = seeds_dir / "starters" / "presets.yaml"
    if starters_yaml.exists():
        data = yaml.safe_load(starters_yaml.read_text(encoding="utf-8"))
        for starter in (data or {}).get("starters") or []:
            for tags in (starter.get("slots") or {}).values():
                if isinstance(tags, list):
                    warnings += _low_post_warnings(
                        counts, "starters/presets.yaml", tags, STARTERS_MIN_POST
                    )
    return warnings


# シーンの種が触ってよい 6 軸(starters spec §1 の不変条件)
STARTER_AXES = ("subject", "expression", "activity", "framing", "location", "time_weather")

# テンプレが使ってよい内容軸(M5 設計 §4: 15 軸から quality/negative を除く)
TEMPLATE_AXES = (
    "subject", "character", "rating", "appearance", "expression", "attire",
    "activity", "nsfw_act", "framing", "location", "time_weather", "style", "other",
)


def _validate_starter_seeds(data) -> list[str]:
    """starters seeds の構造検証(DB 非依存の純関数)。
    - starters が空でないリストであること・id 重複なし
    - slots のキーは STARTER_AXES のみ / 軸数 3〜5 / 合計タグ数 4〜7 / expression は 1〜2 タグ
    - 定義順 3 件ずつの窓に同一 cluster が現れない(表示 3 枚組の多様性保証)
    """
    prefix = "starters/presets.yaml"
    starters = (data or {}).get("starters")
    if not isinstance(starters, list) or not starters:
        return [f"{prefix}: starters が空です"]
    errors: list[str] = []
    seen_ids: set[str] = set()
    for s in starters:
        sid = s.get("id") or "(id なし)"
        if sid in seen_ids:
            errors.append(f"{prefix}: id が重複: {sid}")
        seen_ids.add(sid)
        for key in ("id", "label", "icon", "cluster"):
            if not s.get(key):
                errors.append(f"{prefix}: {sid} に {key} がありません")
        slots = s.get("slots") or {}
        bad_axes = [a for a in slots if a not in STARTER_AXES]
        if bad_axes:
            errors.append(f"{prefix}: {sid} に許可外の軸: {', '.join(bad_axes)}")
        n_axes = len(slots)
        if not 3 <= n_axes <= 5:
            errors.append(f"{prefix}: {sid} の軸数が範囲外(3〜5): {n_axes}")
        n_tags = sum(len(v) for v in slots.values() if isinstance(v, list))
        if not 4 <= n_tags <= 7:
            errors.append(f"{prefix}: {sid} のタグ数が範囲外(4〜7): {n_tags}")
        if any(not isinstance(v, list) for v in slots.values()):
            errors.append(f"{prefix}: {sid} の slots 値はタグのリストであること")
        if "expression" in slots:
            expr = slots["expression"] if isinstance(slots["expression"], list) else []
            if not 1 <= len(expr) <= 2:
                errors.append(f"{prefix}: {sid} の expression が範囲外(1〜2): {len(expr)}")
    # 表示 3 枚組(定義順 3 件ずつの窓)がクラスタ横断になること
    for w in range(0, len(starters), 3):
        clusters = [s.get("cluster") for s in starters[w : w + 3]]
        if len(set(clusters)) != len(clusters):
            errors.append(f"{prefix}: 窓 {w // 3 + 1} に同一 cluster が重複: {clusters}")
    return errors


def _validate_template_seeds(data, file_name: str) -> list[str]:
    """templates seeds の構造検証(DB 非依存の純関数)。
    - トップレベルが dict でない等の型不正は例外にせずエラー文字列で返す
    - id / label / description / target_preset が非空の文字列であること
    - slots が非空 dict で、キーは TEMPLATE_AXES のみ・値は非空文字列タグの非空リスト
    """
    errors: list[str] = []
    prefix = f"templates/{file_name}"
    if not isinstance(data, dict):
        return [f"{prefix}: トップレベルは辞書であること"]
    for key in ("id", "label", "description", "target_preset"):
        value = data.get(key)
        if not value:
            errors.append(f"{prefix}: {key} がありません")
        elif not isinstance(value, str):
            errors.append(f"{prefix}: {key} は文字列であること")
    slots = data.get("slots")
    if not isinstance(slots, dict) or not slots:
        errors.append(f"{prefix}: slots が空か辞書ではありません")
        return errors
    for axis, tags in slots.items():
        if axis not in TEMPLATE_AXES:
            errors.append(f"{prefix}: 内容軸外のキー: {axis}")
        if not isinstance(tags, list) or not tags or any(
            not isinstance(t, str) or not t for t in tags
        ):
            errors.append(f"{prefix}: {axis} の値は空でない文字列タグのリストであること")
    return errors


# タググループが取りうる軸語彙(tags.axis と同一。seeds 手整備ミスの検出用)
_GROUP_AXES = {
    "appearance", "expression", "attire", "activity", "nsfw_act",
    "framing", "location", "time_weather", "other_content",
}
_GROUP_SLUG_RE = re.compile(r"^[a-z0-9][a-z0-9-]*$")


def _validate_group_seeds(pages: list[dict]) -> list[str]:
    """seeds/groups の手整備ミスを検出する(slug 形式・重複・parent 参照循環・axis 語彙)。

    - slug はキャッシュファイル名(cache_dir / f"{slug}.json")に使うため形式を必ず検証する
      (re.fullmatch: "$" は文字列末尾の改行の直前にもマッチするため match() では
      末尾改行入り slug を弾けない)
    - 宣言 slug に "--" を含むと見出し由来 slug("{page}--{heading}")と衝突しうるため禁止する
    - parent チェーンの循環(自己参照 a→a、a→b→a 等)も検出する。循環を残すと
      import_groups の page_is_hidden で while 走査がハングするため、事前に排除する
    - parent が指すページと axis が異なる場合もエラーにする(手整備ミスの早期検出)
    """
    errors: list[str] = []
    slugs = [str(p["slug"]) for p in pages]
    for slug in slugs:
        if not _GROUP_SLUG_RE.fullmatch(slug):
            errors.append(f"groups: 不正な slug 形式: {slug}")
        elif "--" in slug:
            errors.append(f"groups: 宣言 slug に '--' は使えません(見出し slug と衝突): {slug}")
    for slug in sorted({s for s in slugs if slugs.count(s) > 1}):
        errors.append(f"groups: slug が重複しています: {slug}")
    known = set(slugs)
    parent_of: dict[str, str | None] = {p["slug"]: p.get("parent") for p in pages}
    axis_of: dict[str, str | None] = {p["slug"]: p.get("axis") for p in pages}
    for p in pages:
        if p.get("axis") not in _GROUP_AXES:
            errors.append(f"groups: 未知の axis: {p.get('axis')}({p['slug']})")
        parent = p.get("parent")
        if parent is not None and parent not in known:
            errors.append(f"groups: parent が見つかりません: {parent}({p['slug']})")
        elif parent is not None and axis_of.get(parent) != p.get("axis"):
            errors.append(
                f"groups: parent と axis が一致しません: {p['slug']}"
                f"({p.get('axis')}) の parent {parent}({axis_of.get(parent)})"
            )
    reported: set[str] = set()
    for start in parent_of:
        cur: str | None = start
        chain: set[str] = set()
        while cur is not None:
            if cur in chain:
                if start not in reported:
                    errors.append(f"groups: parent が循環しています: {start}")
                    reported.add(start)
                break
            chain.add(cur)
            cur = parent_of.get(cur)
    return errors


def _load_group_seeds(seed_dir: Path) -> tuple[list[dict], dict[str, dict], list[str]]:
    """seeds/groups/*.yaml を読み (pages, overrides, errors) を返す。

    - pages: [{page, slug, axis, ja, ord, parent}](ファイル横断でフラット)
    - overrides: slug → {ja, ord, add, remove, hide}
    - errors: pages の page/slug、groups の slug が欠落している場合の報告(ファイル名付き)。
      生の KeyError で落とさず、手整備ミスとして丁寧に報告する
    """
    pages: list[dict] = []
    overrides: dict[str, dict] = {}
    errors: list[str] = []
    for yf in sorted(seed_dir.glob("*.yaml")):
        data = yaml.safe_load(yf.read_text(encoding="utf-8")) or {}
        axis = data.get("axis")
        for i, p in enumerate(data.get("pages") or []):
            if "page" not in p or "slug" not in p:
                errors.append(f"groups: {yf.name}: pages に page/slug が必須です: {p}")
                continue
            pages.append({
                "page": p["page"],
                "slug": p["slug"],
                "axis": axis,
                "ja": p.get("ja"),
                "ord": p.get("ord", i + 1),
                "parent": p.get("parent"),
            })
        for g in data.get("groups") or []:
            if "slug" not in g:
                errors.append(f"groups: {yf.name}: groups に slug が必須です: {g}")
                continue
            overrides[g["slug"]] = g
    return pages, overrides, errors


def import_groups(
    conn: sqlite3.Connection, seed_dir: Path, cache_dir: Path
) -> tuple[int, list[str]]:
    """seeds/groups + wiki キャッシュから tag_groups / tag_group_members を構築する。

    仕様(spec-tag-discovery §3-4):
    - ページ = トップグループ(parent は seeds 指定)、dtext 見出し = 子グループ
      (slug は "{page_slug}--{見出しslug}"。同名見出しの衝突は連番サフィックスで回避)
    - wiki 由来メンバーは tags と突合し、未知・deprecated・post_count 0 を黙って除外
      (wiki ノイズ耐性)。エイリアスは正準タグへ名寄せし、グループ内の重複は先勝ち
    - seeds overrides: ja/ord 上書き、add(存在しないタグはエラー — 手整備のため)、
      remove(正準化して照合。1件もマッチしなければエラー)、hide(グループごと除外。
      ページを hide した場合は pages: の parent 宣言で連なる子ページも配下ごと除外する)
    - メンバー 0 のグループは出力しない(メンバーを持つ子孫が残る祖先は根まで残す。
      ただし groups に存在しない slug は祖先として残さない)
    戻り値: (出力グループ数, エラー一覧)
    """
    if not seed_dir.is_dir():
        print("警告: groups seeds が無いためタググループなしのビルドです", file=sys.stderr)
        return 0, []
    pages, overrides, load_errors = _load_group_seeds(seed_dir)
    seed_errors = load_errors + _validate_group_seeds(pages)
    if seed_errors:
        return 0, seed_errors  # 不正 slug をパス連結へ流さない
    known: dict[str, tuple[int, int]] = {
        name: (post, dep)
        for name, post, dep in conn.execute(
            "SELECT name, post_count, deprecated FROM tags"
        )
    }
    alias_map: dict[str, str] = dict(
        conn.execute("SELECT antecedent, consequent FROM aliases")
    )
    errors: list[str] = []

    def resolve(raw: str) -> str | None:
        name = normalize_tag_name(raw)
        name = alias_map.get(name, name)
        info = known.get(name)
        return name if info is not None and info[0] > 0 and info[1] == 0 else None

    groups: dict[str, dict] = {}          # slug → 行(挿入順 = 表示順の素)
    members: dict[str, list[tuple[str, str]]] = {}   # slug → [(tag, source)]
    # add_group が hide でスキップした slug(見出し由来)。hide の overrides ループで
    # 「正当な hide か(= 実在した見出し/ページを意図的に隠したか)タイポか」を判別するために使う
    hidden_group_slugs: set[str] = set()

    def add_group(slug: str, parent: str | None, axis: str, label_en: str,
                  ja: str | None, ord_: int) -> bool:
        ov = overrides.get(slug) or {}
        if ov.get("hide"):
            hidden_group_slugs.add(slug)
            return False
        groups[slug] = {
            "slug": slug, "parent": parent, "axis": axis, "label_en": label_en,
            "label_ja": ov.get("ja", ja), "ord": ov.get("ord", ord_),
        }
        return True

    # hide はページ単位の指定でも配下ページへカスケードする(仕様: hide は配下ごと除外)。
    # pages: の parent 宣言を根まで辿り、自身または祖先のいずれかが hide されていれば
    # そのページを丸ごとスキップする(wiki 取り込み・キャッシュ欠落判定より前に判定する)。
    # parent の実在と非循環は _validate_group_seeds で検証済みのため、
    # ここでのチェーン走査は必ず終端する
    page_parent: dict[str, str | None] = {p["slug"]: p.get("parent") for p in pages}

    def page_is_hidden(slug: str) -> bool:
        cur: str | None = slug
        while cur is not None:
            if (overrides.get(cur) or {}).get("hide"):
                return True
            cur = page_parent.get(cur)
        return False

    # hide で丸ごと除外されたページ slug。この配下( "{slug}--*" )の見出し slug は
    # wiki を読まずに丸ごとスキップするため hidden_group_slugs に載らない。
    # overrides のタイポ検出で誤検知しないよう、別途プレフィックス一致で正当性を判定する
    hidden_page_slugs: set[str] = set()

    for page in pages:
        if page_is_hidden(page["slug"]):
            hidden_page_slugs.add(page["slug"])
            continue
        cache = cache_dir / f"{page['slug']}.json"
        if not cache.exists():
            errors.append(f"groups: wiki キャッシュがありません: {cache.name}")
            continue
        wiki = json.loads(cache.read_text(encoding="utf-8"))
        sections = wiki_groups.parse_sections(wiki.get("body") or "")
        title = str(wiki.get("title") or page["page"])
        label_en = (
            title.removeprefix("tag_group:").removeprefix("tag group:").replace("_", " ").strip()
            or page["slug"]
        )
        if not add_group(page["slug"], page.get("parent"), page["axis"],
                         label_en, page.get("ja"), page["ord"]):
            continue
        seen_slugs: set[str] = set()
        for si, sec in enumerate(sections):
            if sec["heading"] is None:
                slug = page["slug"]
            else:
                base = f"{page['slug']}--{wiki_groups.slugify(sec['heading'])}"
                slug = base if base not in seen_slugs else f"{base}-{si}"
                seen_slugs.add(slug)
                if not add_group(slug, page["slug"], page["axis"],
                                 sec["heading"], None, si):
                    continue
            mem = members.setdefault(slug, [])
            for raw in sec["tags"]:
                name = resolve(raw)
                if name is not None:
                    mem.append((name, "danbooru_wiki"))

    # seeds の add / remove を適用する
    # (見出し単位の hide は add_group、ページ単位の hide とその配下カスケードは
    # page_is_hidden で処理済み)
    for slug, ov in overrides.items():
        if slug not in groups:
            # 正当な hide(= add_group が実在の見出し slug をスキップした、または
            # hide されたページ自身/その配下の見出し slug)以外はタイポとして報告する
            is_legit_hide = ov.get("hide") and (
                slug in hidden_group_slugs
                or slug in hidden_page_slugs
                or any(slug.startswith(f"{hp}--") for hp in hidden_page_slugs)
            )
            if not is_legit_hide:
                errors.append(f"groups: 上書き対象のグループがありません: {slug}")
            continue
        mem = members.get(slug, [])
        # remove はメンバーと同じ正準形で照合する。マッチしない指定は書き誤りとして報告
        removed: set[str] = set()
        current = {m[0] for m in mem}
        for raw in ov.get("remove") or []:
            name = resolve(raw)
            if name is None or name not in current:
                errors.append(f"groups: remove がどのメンバーにも一致しません: {raw}({slug})")
            else:
                removed.add(name)
        mem = [m for m in mem if m[0] not in removed]
        for raw in ov.get("add") or []:
            name = resolve(raw)
            if name is None:
                errors.append(f"groups: 存在しないタグ: {raw}({slug})")
            else:
                mem.append((name, "seed"))
        members[slug] = mem

    # グループ内の重複除去(先勝ち・順序保持)
    deduped: dict[str, list[tuple[str, str]]] = {}
    for slug, mem in members.items():
        seen: set[str] = set()
        rows: list[tuple[str, str]] = []
        for name, source in mem:
            if name not in seen:
                seen.add(name)
                rows.append((name, source))
        deduped[slug] = rows

    # メンバー 0 のグループを除外する。メンバーを持つノードの祖先は根まで遡って残す
    # (ハブページ: 直下メンバーなし・子グループのみ、が中間に挟まっても消えないように)。
    # groups に存在しない slug(hide 等で除外済み)は kept に混入させない
    # (dangling parent_slug の INSERT・戻り値件数の水増しを防ぐ)
    kept = {slug for slug, mem in deduped.items() if mem}
    parent_of = {row["slug"]: row["parent"] for row in groups.values()}
    for slug in list(kept):
        cur = parent_of.get(slug)
        while cur is not None and cur not in kept:
            if cur in groups:
                kept.add(cur)
            cur = parent_of.get(cur)

    conn.execute("DELETE FROM tag_group_members")
    conn.execute("DELETE FROM tag_groups")
    conn.executemany(
        "INSERT INTO tag_groups(slug, parent_slug, axis, label_en, label_ja, ord, source)"
        " VALUES(?, ?, ?, ?, ?, ?, 'danbooru_wiki')",
        [
            (r["slug"], r["parent"], r["axis"], r["label_en"], r["label_ja"], r["ord"])
            for r in groups.values()
            if r["slug"] in kept
        ],
    )
    conn.executemany(
        "INSERT INTO tag_group_members(group_slug, tag, ord, source, confidence)"
        " VALUES(?, ?, ?, ?, 1.0)",
        [
            (slug, name, i + 1, source)
            for slug, mem in deduped.items()
            if slug in kept
            for i, (name, source) in enumerate(mem)
        ],
    )
    conn.commit()
    return len(kept), errors


# 本番ビルドの規模下限(spec: ロードマップ M1a DoD)。上流データの成長に耐えるよう下限のみ
SCALE_FLOORS = {
    "tags": 90_000,
    # 上位10万タグ CSV のエイリアス列からは実測 19,648 対(2026-07 本番ビルド)。
    # 計画時の 20,000 は別ソース(エイリアス専用 DB)の件数で過大だったため実態に補正
    "aliases": 15_000,
    "translations": 90_000,
    # M3.5: 初期キュレーション(seeds/groups 12ページ)の実測に対する保守的な下限
    "tag_groups": 30,
    "tag_group_members": 500,
}
AXIS_FLOOR = 3_000  # axis 付きタグ数(--stats-db 指定時のみ検査)
COOC_FLOOR = 100_000  # 本番の共起ペア下限(設計時実測は数十万オーダーの保守的下限。m4-design §1)


def _count(conn: sqlite3.Connection, table: str) -> int:
    return conn.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]  # noqa: S608 - table 名は内部定数のみ


def check_scale(
    conn: sqlite3.Connection,
    mini: bool,
    *,
    axis_expected: bool = False,
    cooc_expected: bool = False,
) -> list[str]:
    """規模検証。mini は「空でない」ことのみ、本番は下限閾値を確認する。

    axis_expected=True(--stats-db 指定時)のみ axis 付きタグ数の下限も検査する。
    cooc_expected=True(mini の fixtures 投入時・--stats-db での共起計算時)のみ
    cooccurrence の下限も検査する(無条件に検査すると縮退ビルドが壊れる — m4-design §1)。
    """
    errors: list[str] = []
    for table, floor in SCALE_FLOORS.items():
        n = _count(conn, table)
        minimum = 1 if mini else floor
        if n < minimum:
            errors.append(f"{table}: {n} 件(下限 {minimum})")
    if axis_expected:
        n_axis = conn.execute("SELECT COUNT(*) FROM tags WHERE axis IS NOT NULL").fetchone()[0]
        if n_axis < AXIS_FLOOR:
            errors.append(f"axis付きタグ: {n_axis} 件(下限 {AXIS_FLOOR})")
    if cooc_expected:
        n_cooc = _count(conn, "cooccurrence")
        minimum = 1 if mini else COOC_FLOOR
        if n_cooc < minimum:
            errors.append(f"cooccurrence: {n_cooc} 件(下限 {minimum})")
    return errors


def write_build_meta(conn: sqlite3.Connection, mini: bool) -> None:
    rows = [
        ("generated_at", datetime.now(timezone.utc).isoformat(timespec="seconds")),
        ("mini", "1" if mini else "0"),
        ("count_tags", str(_count(conn, "tags"))),
        ("count_aliases", str(_count(conn, "aliases"))),
        ("count_translations", str(_count(conn, "translations"))),
        ("count_tag_groups", str(_count(conn, "tag_groups"))),
        ("count_tag_group_members", str(_count(conn, "tag_group_members"))),
        ("count_cooccurrence", str(_count(conn, "cooccurrence"))),
    ]
    conn.executemany("INSERT OR REPLACE INTO meta(key, value) VALUES(?, ?)", rows)
    conn.commit()


def build(
    out: Path,
    *,
    mini: bool,
    stats_db: Path | None,
    cache_dir: Path,
    offline: bool,
    no_cooccurrence: bool = False,
) -> list[str]:
    """カタログを一時ファイルに構築し、成功時のみ out へ置き換える。エラー一覧を返す。

    - 出力ディレクトリは構築前に作成する(初回実行対応)
    - 検証エラー時・例外時とも .tmp を残さない(例外はそのまま伝播する)
    """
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

    out.parent.mkdir(parents=True, exist_ok=True)
    tmp = out.with_suffix(".tmp")
    tmp.unlink(missing_ok=True)
    conn = sqlite3.connect(tmp)
    errors: list[str] = []
    ok = False
    try:
        init_db(conn)
        import_tags(conn, sources["danbooru"])
        import_translations(conn, sources["manual_jp"], sources["machine_jp"])
        import_axis(conn, stats_db=stats_db, axis_csv=axis_csv)
        # 第2段: 共起(m4-design §1)。mini は fixtures から充填し、本番は stats DB から事前計算する
        cooc_expected = False
        if mini:
            import_cooccurrence_fixtures(conn, FIXTURES_DIR / "cooccurrence.csv")
            cooc_expected = True
        elif stats_db is not None and not no_cooccurrence:
            import_cooccurrence(conn, stats_db)
            cooc_expected = True
        # タググループ(spec-tag-discovery §4)。mini は fixtures のキャッシュのみ使う。
        # 本番分岐は slug をキャッシュパス・URL に使う前に _validate_group_seeds で検証し、
        # 不正 slug が resolve_wiki_pages(パス連結)・import_groups へ流れないようにする
        if mini:
            groups_seed_dir = FIXTURES_DIR / "groups"
            groups_cache = FIXTURES_DIR / "wiki_groups"
            _, group_errors = import_groups(conn, groups_seed_dir, groups_cache)
        else:
            groups_seed_dir = SEEDS_DIR / "groups"
            groups_cache = cache_dir / "wiki_groups"
            group_pages, _, load_errors = _load_group_seeds(groups_seed_dir)
            group_errors = load_errors + _validate_group_seeds(group_pages)
            if not group_errors:
                wiki_groups.resolve_wiki_pages(
                    [(p["slug"], p["page"]) for p in group_pages], groups_cache, offline
                )
                _, group_errors = import_groups(conn, groups_seed_dir, groups_cache)
        build_search_index(conn)
        # seeds 検証は本番カタログの語彙に対してのみ意味を持つ(mini は20タグの抜粋のため除外)
        seed_errors = [] if mini else validate_seeds(conn, SEEDS_DIR)
        if not mini:
            for w in collect_seed_warnings(conn, SEEDS_DIR):
                print(f"警告: {w}", file=sys.stderr)
        errors = group_errors + seed_errors + check_scale(
            conn, mini, axis_expected=stats_db is not None, cooc_expected=cooc_expected
        )
        if not errors:
            write_build_meta(conn, mini)
            # 再現性の証跡: 入力ファイルのハッシュを meta に記録
            conn.executemany(
                "INSERT OR REPLACE INTO meta(key, value) VALUES(?, ?)",
                [(f"sha256_{key}", fetch_sources.sha256(path)) for key, path in sources.items()],
            )
            conn.commit()
            ok = True
    finally:
        conn.close()
        if not ok:
            tmp.unlink(missing_ok=True)
    if errors:
        return errors
    tmp.replace(out)
    return []


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="catalog.sqlite を生成する")
    parser.add_argument("--out", required=True, type=Path, help="出力先 SQLite パス")
    parser.add_argument("--mini", action="store_true", help="fixtures からミニカタログを生成")
    parser.add_argument("--stats-db", type=Path, default=None, help="axis_map を持つローカル DB")
    parser.add_argument("--cache-dir", type=Path, default=SCRIPT_DIR / "cache")
    parser.add_argument("--offline", action="store_true", help="ダウンロードせずキャッシュのみ使う")
    parser.add_argument(
        "--no-cooccurrence", action="store_true", help="共起の事前計算をスキップする"
    )
    args = parser.parse_args(argv)

    errors = build(
        args.out,
        mini=args.mini,
        stats_db=args.stats_db,
        cache_dir=args.cache_dir,
        offline=args.offline,
        no_cooccurrence=args.no_cooccurrence,
    )
    for e in errors:
        print(f"エラー: {e}", file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
