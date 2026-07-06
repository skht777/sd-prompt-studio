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


@pytest.mark.parametrize(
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


@pytest.mark.parametrize(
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


@pytest.mark.parametrize(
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
