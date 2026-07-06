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
