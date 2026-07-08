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
import sqlite3
import sys
import unicodedata
from datetime import datetime, timezone
from pathlib import Path

import yaml

import fetch_sources

SCRIPT_DIR = Path(__file__).resolve().parent
SCHEMA_PATH = SCRIPT_DIR / "catalog_schema.sql"
FIXTURES_DIR = SCRIPT_DIR / "fixtures"
SEEDS_DIR = SCRIPT_DIR.parent / "seeds"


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
    - stats_db: axis_map(tag_canon, axis, …)を ATTACH して UPDATE
    - どちらも無い場合は警告のみ(公開ソースだけの縮退ビルド)
    """
    if axis_csv is not None:
        with axis_csv.open(encoding="utf-8", newline="") as f:
            pairs = [(row[1].strip(), row[0].strip()) for row in csv.reader(f) if len(row) >= 2]
        conn.executemany("UPDATE tags SET axis = ? WHERE name = ?", pairs)
    elif stats_db is not None:
        if not stats_db.exists():
            raise FileNotFoundError(f"stats-db がありません: {stats_db}")
        conn.execute("ATTACH DATABASE ? AS stats", (str(stats_db),))
        try:
            conn.execute(
                "UPDATE tags SET axis = ("
                "  SELECT axis FROM stats.axis_map WHERE tag_canon = tags.name"
                ") WHERE name IN (SELECT tag_canon FROM stats.axis_map)"
            )
            conn.commit()
        finally:
            conn.execute("DETACH DATABASE stats")
    else:
        print("警告: --stats-db 未指定のため axis なしの縮退ビルドです", file=sys.stderr)
        return 0
    conn.commit()
    return conn.execute("SELECT COUNT(*) FROM tags WHERE axis IS NOT NULL").fetchone()[0]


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
    return errors


# 本番ビルドの規模下限(spec: ロードマップ M1a DoD)。上流データの成長に耐えるよう下限のみ
SCALE_FLOORS = {
    "tags": 90_000,
    # 上位10万タグ CSV のエイリアス列からは実測 19,648 対(2026-07 本番ビルド)。
    # 計画時の 20,000 は別ソース(エイリアス専用 DB)の件数で過大だったため実態に補正
    "aliases": 15_000,
    "translations": 90_000,
}
AXIS_FLOOR = 3_000  # axis 付きタグ数(--stats-db 指定時のみ検査)


def _count(conn: sqlite3.Connection, table: str) -> int:
    return conn.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]  # noqa: S608 - table 名は内部定数のみ


def check_scale(conn: sqlite3.Connection, mini: bool, *, axis_expected: bool = False) -> list[str]:
    """規模検証。mini は「空でない」ことのみ、本番は下限閾値を確認する。

    axis_expected=True(--stats-db 指定時)のみ axis 付きタグ数の下限も検査する。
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


def build(
    out: Path,
    *,
    mini: bool,
    stats_db: Path | None,
    cache_dir: Path,
    offline: bool,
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
        build_search_index(conn)
        # seeds 検証は本番カタログの語彙に対してのみ意味を持つ(mini は20タグの抜粋のため除外)
        seed_errors = [] if mini else validate_seeds(conn, SEEDS_DIR)
        errors = seed_errors + check_scale(conn, mini, axis_expected=stats_db is not None)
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
