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


def main() -> int:
    import argparse
    import sys

    parser = argparse.ArgumentParser(description="catalog.sqlite を生成する")
    parser.add_argument("--out", default="../data/catalog.sqlite", help="出力先 SQLite パス")
    parser.parse_args()
    print("未実装: M1 後半で tags/aliases/translations の取り込みから実装する", file=sys.stderr)
    return 1


if __name__ == "__main__":
    import sys
    sys.exit(main())
