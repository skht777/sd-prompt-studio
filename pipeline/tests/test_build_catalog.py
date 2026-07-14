"""build_catalog のテスト。DB はすべて tmp_path 上に作る。"""
import json
import math
import sqlite3
from pathlib import Path

import pytest
import yaml

import build_catalog


FIXTURES = Path(__file__).resolve().parent.parent / "fixtures"


@pytest.fixture
def conn(tmp_path):
    c = sqlite3.connect(tmp_path / "catalog.sqlite")
    yield c
    c.close()


@pytest.fixture
def db_with_tags(conn):
    build_catalog.init_db(conn)
    build_catalog.import_tags(conn, FIXTURES / "danbooru.csv")
    return conn


def test_スキーマ初期化で全テーブルとビューが作られる(conn):
    build_catalog.init_db(conn)

    names = {
        r[0]
        for r in conn.execute(
            "SELECT name FROM sqlite_master WHERE type IN ('table', 'view')"
        )
    }
    assert {
        "tags", "aliases", "translations", "cooccurrence", "meta", "artists",
        "tag_groups", "tag_group_members",
    } <= names
    # FTS5 仮想テーブル
    assert "search_index" in names


def test_スキーマ初期化でschema_versionが記録される(conn):
    build_catalog.init_db(conn)

    version = conn.execute("SELECT value FROM meta WHERE key = 'schema_version'").fetchone()
    assert version == ("2",)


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


def test_タグ取り込みで正準名とカテゴリとpost数が入る(db_with_tags):
    row = db_with_tags.execute(
        "SELECT category, post_count, axis FROM tags WHERE name = 'long hair'"
    ).fetchone()
    assert row == (0, 2898315, None)


def test_タグ取り込みは顔文字タグを保持する(db_with_tags):
    names = {r[0] for r in db_with_tags.execute("SELECT name FROM tags")}
    assert "^_^" in names and "+_+" in names
    assert db_with_tags.execute("SELECT COUNT(*) FROM tags").fetchone()[0] == 55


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


def test_取り込み件数をタプルで返す(conn):
    build_catalog.init_db(conn)

    result = build_catalog.import_tags(conn, FIXTURES / "danbooru.csv")

    assert result == (55, 19)


def test_同名衝突は先勝ちで自己参照エイリアスは登録しない(conn, tmp_path):
    build_catalog.init_db(conn)
    dup_csv = tmp_path / "dup.csv"
    dup_csv.write_text(
        'long_hair,0,100,"longhair,long_hair"\nlong_hair,0,999,\n', encoding="utf-8"
    )

    result = build_catalog.import_tags(conn, dup_csv)

    # 2行目の同名タグは無視(先勝ち)、正規化後に自身と一致するエイリアスは除外
    assert result == (1, 1)
    assert conn.execute(
        "SELECT post_count FROM tags WHERE name = 'long hair'"
    ).fetchone() == (100,)
    assert conn.execute("SELECT antecedent FROM aliases").fetchall() == [("longhair",)]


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


def test_未知タグの翻訳は実際に除去される(db_with_tags, tmp_path):
    # fixtures と独立に、tags に存在しないタグを含む翻訳 CSV で DELETE の実効性を検証
    manual_csv = tmp_path / "manual.csv"
    manual_csv.write_text("", encoding="utf-8")
    machine_csv = tmp_path / "machine.csv"
    machine_csv.write_text("smile,笑顔\nnonexistent_tag,存在しない訳\n", encoding="utf-8")

    n = build_catalog.import_translations(db_with_tags, manual_csv, machine_csv)

    assert n == 1  # smile のみ残る
    assert db_with_tags.execute(
        "SELECT COUNT(*) FROM translations WHERE tag = 'nonexistent_tag'"
    ).fetchone()[0] == 0


def test_axisはCSVから付与できる(db_with_tags):
    n = build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=FIXTURES / "axis_map.csv")

    assert n == 44
    assert db_with_tags.execute(
        "SELECT axis FROM tags WHERE name = 'school uniform'"
    ).fetchone() == ("attire",)
    assert db_with_tags.execute(
        "SELECT axis FROM tags WHERE name = '1girl'"
    ).fetchone() == (None,)


def test_axisはstats_dbのaxis_mapからread_onlyで付与できる(db_with_tags, tmp_path):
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


def test_axis_mapの無いstats_dbは明確なエラー(db_with_tags, tmp_path):
    # axis_map テーブルを持たない DB → SELECT は失敗する
    broken = tmp_path / "broken.db"
    sqlite3.connect(broken).close()

    with pytest.raises(sqlite3.OperationalError):
        build_catalog.import_axis(db_with_tags, stats_db=broken, axis_csv=None)


def test_存在しないstats_dbは明確なエラーで空ファイルを作らない(db_with_tags, tmp_path):
    missing = tmp_path / "no_such" / "stats.db"

    with pytest.raises(FileNotFoundError, match="stats-db"):
        build_catalog.import_axis(db_with_tags, stats_db=missing, axis_csv=None)

    assert not missing.exists()


@pytest.fixture
def db_full(db_with_tags):
    build_catalog.import_translations(
        db_with_tags, FIXTURES / "danbooru-jp.csv", FIXTURES / "danbooru-machine-jp.csv"
    )
    build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=FIXTURES / "axis_map.csv")
    build_catalog.import_groups(db_with_tags, FIXTURES / "groups", FIXTURES / "wiki_groups")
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


def test_seeds検証はdefaultsの未知タグを検出する(db_with_tags, tmp_path):
    _write_seed(
        tmp_path / "defaults",
        "framing.yaml",
        "axis: framing\ngroups:\n  - label: アングル\n    tags: [from above, no_such_framing_tag]\n",
    )

    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)

    assert len(errors) == 1
    assert "no_such_framing_tag" in errors[0]
    assert "defaults/framing.yaml" in errors[0]


def test_seeds検証はdefaultsの既知タグを許容する(db_with_tags, tmp_path):
    _write_seed(
        tmp_path / "defaults",
        "framing.yaml",
        "axis: framing\ngroups:\n  - label: アングル\n    tags: [from above, from side]\n",
    )

    assert build_catalog.validate_seeds(db_with_tags, tmp_path) == []


def test_seeds検証はdefaultsのエイリアス表記をエラーにする(db_with_tags, tmp_path):
    # fixtures の 1girl 行は aliases に 1girls を持つ(danbooru.csv 4列目)
    _write_seed(
        tmp_path / "defaults",
        "framing.yaml",
        "axis: framing\ngroups:\n  - label: 主体\n    tags: [1girls]\n",
    )

    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)

    assert len(errors) == 1
    assert "1girls" in errors[0] and "正準" in errors[0]


def test_validate_seedsはslots_subjectの未知タグを検出する(db_with_tags, tmp_path):
    _write_seed(tmp_path / "slots", "subject.yaml", "tags: [1girl, no_such_subject_tag]\n")
    # rating はカタログ外語彙のため突合されない(存在しない語でもエラーにならない)
    _write_seed(tmp_path / "slots", "rating.yaml", "tags: [general]\n")
    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)
    assert any("no_such_subject_tag" in e for e in errors)
    assert not any("rating" in e for e in errors)


def test_seeds検証はrulesの置換先タグを突合する(db_with_tags, tmp_path):
    # negative-form の置換先はユーザーに提示するタグのため実在を要求する
    _write_seed(
        tmp_path / "rules",
        "negative-form.yaml",
        "rule: negative-form\nseverity: warning\n"
        "params:\n  replacements:\n    no wings: no_such_replacement\n",
    )
    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)
    assert any("no_such_replacement" in e for e in errors)


def test_seeds検証はexpressionsのlinksのtriggerも突合する(db_with_tags, tmp_path):
    # links.yaml の tags は _iter_declared_tags が拾うが trigger は別キーのため明示突合する
    _write_seed(
        tmp_path / "expressions",
        "links.yaml",
        "links:\n  - trigger: no_such_trigger_tag\n    tags: [smile]\n    reason: x\n",
    )
    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)
    assert any("no_such_trigger_tag" in e for e in errors)


def test_seeds検証はrulesの検出キーを突合しない(db_with_tags, tmp_path):
    # 検出キー(否定形)はカタログ非実在が前提のため突合対象外。置換先が実在すればエラーなし
    _write_seed(
        tmp_path / "rules",
        "negative-form.yaml",
        "rule: negative-form\nseverity: warning\n"
        "params:\n  replacements:\n    without any hair: long hair\n",
    )
    assert build_catalog.validate_seeds(db_with_tags, tmp_path) == []


def test_seeds検証はstylesのyearを突合対象外にする(db_with_tags, tmp_path):
    # 年代タグは学習メタタグでカタログ非実在(rating と同じ扱い。M3 設計 §6)
    _write_seed(tmp_path / "styles", "year.yaml", "tags: [newest, very awa]\n")
    _write_seed(tmp_path / "styles", "media.yaml", "tags: [no_such_media_tag]\n")
    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)
    assert any("no_such_media_tag" in e for e in errors)
    assert not any("newest" in e or "very awa" in e for e in errors)


def test_規模検証はミニカタログでは件数存在のみ確認する(db_full):
    assert build_catalog.check_scale(db_full, mini=True) == []


def test_規模検証は本番閾値を割るとエラーを返す(db_full):
    errors = build_catalog.check_scale(db_full, mini=False)

    # fixtures は20タグしかないため本番閾値(tags>=90000 等)に届かない
    assert any("tags" in e for e in errors)


def test_規模検証はaxis期待時に不足を報告する(db_with_tags):
    # db_with_tags は axis 未付与(0件)
    errors = build_catalog.check_scale(db_with_tags, mini=False, axis_expected=True)

    assert any(e.startswith("axis付きタグ:") for e in errors)
    # axis を期待しない場合は報告しない
    errors_no_axis = build_catalog.check_scale(db_with_tags, mini=False, axis_expected=False)
    assert not any(e.startswith("axis付きタグ:") for e in errors_no_axis)


def test_metaに件数と生成時刻が記録される(db_full):
    build_catalog.write_build_meta(db_full, mini=True)

    keys = {r[0] for r in db_full.execute("SELECT key FROM meta")}
    assert {"generated_at", "mini", "count_tags", "count_aliases", "count_translations"} <= keys


def test_規模検証は全テーブルの閾値違反を報告する(db_full):
    errors = build_catalog.check_scale(db_full, mini=False)

    assert any(e.startswith("tags:") for e in errors)
    assert any(e.startswith("aliases:") for e in errors)
    assert any(e.startswith("translations:") for e in errors)


def test_metaの値が実件数と一致する(db_full):
    build_catalog.write_build_meta(db_full, mini=True)

    meta = dict(db_full.execute("SELECT key, value FROM meta"))
    assert meta["mini"] == "1"
    assert meta["count_tags"] == "55"
    assert meta["count_aliases"] == "19"
    assert meta["count_translations"] == "8"
    assert "T" in meta["generated_at"]  # ISO 8601 形式


def test_miniビルドはfixturesから完全なカタログを生成する(tmp_path):
    out = tmp_path / "catalog-mini.sqlite"

    rc = build_catalog.main(["--mini", "--out", str(out)])

    assert rc == 0
    c = sqlite3.connect(out)
    assert c.execute("SELECT COUNT(*) FROM tags").fetchone()[0] == 55
    assert c.execute("SELECT COUNT(*) FROM search_index").fetchone()[0] == 55
    assert c.execute("SELECT value FROM meta WHERE key='mini'").fetchone() == ("1",)
    assert c.execute(
        "SELECT axis FROM tags WHERE name = 'classroom'"
    ).fetchone() == ("location",)
    c.close()


def test_miniビルドにタググループが含まれる(tmp_path):
    out = tmp_path / "catalog-mini.sqlite"
    errors = build_catalog.build(
        out, mini=True, stats_db=None, cache_dir=tmp_path / "cache", offline=True
    )

    assert errors == []
    conn = sqlite3.connect(out)
    try:
        slugs = {r[0] for r in conn.execute("SELECT slug FROM tag_groups")}
        assert "attire--uniforms" in slugs
        assert "face--smile" in slugs
        n = conn.execute("SELECT COUNT(*) FROM tag_group_members").fetchone()[0]
        assert n >= 4  # school uniform / serafuku / smile / gentle smile / blush
        meta = dict(conn.execute("SELECT key, value FROM meta"))
        assert int(meta["count_tag_groups"]) >= 3
    finally:
        conn.close()


def test_miniビルドは決定論的で再実行しても同内容(tmp_path):
    out1, out2 = tmp_path / "a.sqlite", tmp_path / "b.sqlite"
    build_catalog.main(["--mini", "--out", str(out1)])
    build_catalog.main(["--mini", "--out", str(out2)])

    q = "SELECT name, category, axis, post_count FROM tags ORDER BY name"
    c1, c2 = sqlite3.connect(out1), sqlite3.connect(out2)
    assert c1.execute(q).fetchall() == c2.execute(q).fetchall()
    c1.close()
    c2.close()


def test_miniビルドはseeds検証をスキップする(tmp_path, monkeypatch):
    monkeypatch.setattr(
        build_catalog, "validate_seeds", lambda conn, seeds_dir: ["ダミーエラー"]
    )
    out = tmp_path / "catalog-mini.sqlite"

    rc = build_catalog.main(["--mini", "--out", str(out)])

    assert rc == 0  # seeds 検証がスキップされているため成功する
    assert out.exists()


@pytest.fixture
def prod_like_seeds_root(tmp_path):
    """SEEDS_DIR を模した一時ルート(groups は fixtures をそのまま複製)。

    check_scale の回帰だけを検出したいテストで使う: groups seeds エラー(wiki キャッシュ
    欠落等)を 0 にし、rc=1 の原因を規模検証だけに絞り込む。expressions/styles/slots/rules
    は作らない(validate_seeds は glob/.exists() で欠落ディレクトリを許容するため無害)。
    """
    seeds_root = tmp_path / "prod_like_seeds"
    groups_dir = seeds_root / "groups"
    groups_dir.mkdir(parents=True)
    for yf in sorted((FIXTURES / "groups").glob("*.yaml")):
        (groups_dir / yf.name).write_text(yf.read_text(encoding="utf-8"), encoding="utf-8")
    return seeds_root


def test_defaultsの低頻度タグは警告になりビルドは失敗しない(db_with_tags, tmp_path):
    db_with_tags.execute(
        "INSERT INTO tags(name, category, axis, post_count) VALUES('rare tag', 0, 'framing', 120)"
    )
    db_with_tags.commit()
    _write_seed(
        tmp_path / "defaults",
        "framing.yaml",
        "axis: framing\ngroups:\n  - label: アングル\n    tags: [from above, rare_tag]\n",
    )

    warnings = build_catalog.collect_seed_warnings(db_with_tags, tmp_path)

    assert len(warnings) == 1
    assert "rare_tag" in warnings[0] and "120" in warnings[0]
    assert build_catalog.validate_seeds(db_with_tags, tmp_path) == []


def test_templatesの低頻度タグは警告になる(db_with_tags, tmp_path):
    db_with_tags.execute(
        "INSERT INTO tags(name, category, axis, post_count) VALUES('rare tag', 0, 'framing', 120)"
    )
    db_with_tags.commit()
    _write_seed(
        tmp_path / "templates",
        "sample.yaml",
        "id: sample\nlabel: t\ndescription: d\ntarget_preset: p\nslots:\n  framing: [rare_tag]\n",
    )

    warnings = build_catalog.collect_seed_warnings(db_with_tags, tmp_path)

    assert any("rare_tag" in w for w in warnings)


def test_startersは5000未満のタグが警告になる(db_with_tags, tmp_path):
    # street は fixtures で post 5337(警告なし)、walking は 22523(警告なし)、
    # wide_shot は 7050(警告なし)。5000 未満の例として seductive_smile=5968 は超えるため
    # 一時タグを使う
    db_with_tags.execute(
        "INSERT INTO tags(name, category, axis, post_count) VALUES('rare loc', 0, 'location', 1454)"
    )
    db_with_tags.commit()
    _write_seed(
        tmp_path / "starters",
        "presets.yaml",
        "starters:\n  - id: x\n    label: t\n    icon: i\n    cluster: c\n"
        "    slots:\n      subject: [1girl, solo]\n      location: [rare_loc]\n"
        "      activity: [walking]\n",
    )

    warnings = build_catalog.collect_seed_warnings(db_with_tags, tmp_path)

    assert any("rare_loc" in w and "5000" in w for w in warnings)


def _populate_wiki_cache(cache_dir: Path) -> None:
    """fixtures/wiki_groups/*.json を cache_dir/wiki_groups へ複製する。"""
    wiki_dir = cache_dir / "wiki_groups"
    wiki_dir.mkdir(parents=True, exist_ok=True)
    for jf in sorted((FIXTURES / "wiki_groups").glob("*.json")):
        (wiki_dir / jf.name).write_text(jf.read_text(encoding="utf-8"), encoding="utf-8")


def test_本番ビルドは規模検証に失敗すると非ゼロ終了(
    tmp_path, monkeypatch, capsys, prod_like_seeds_root
):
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
    # 本番グループ取り込みはこのテストの関心事ではないため wiki 取得をネットワークに触れさせない
    monkeypatch.setattr(
        build_catalog.wiki_groups, "resolve_wiki_pages", lambda pages, cache_dir, offline: {}
    )
    # groups seeds エラー(実 SEEDS_DIR + 空キャッシュだと wiki キャッシュ欠落×14で常に rc=1
    # になり check_scale の回帰を検出できない)を 0 にし、規模検証エラーだけを再現する
    monkeypatch.setattr(build_catalog, "SEEDS_DIR", prod_like_seeds_root)
    cache_dir = tmp_path / "cache"
    _populate_wiki_cache(cache_dir)

    rc = build_catalog.main(
        ["--out", str(tmp_path / "c.sqlite"), "--cache-dir", str(cache_dir)]
    )

    assert rc == 1
    err_lines = [line for line in capsys.readouterr().err.splitlines() if line.strip()]
    assert any("下限" in line for line in err_lines)  # check_scale の閾値未達エラー
    assert not any("キャッシュ" in line for line in err_lines)  # groups 側のエラーは無い


def test_不正なslugは本番ビルドでwiki取得前に弾かれる(tmp_path, monkeypatch):
    # 本番(非 mini)分岐で slug 検証が resolve_wiki_pages(cache_dir/{slug}.json 連結・
    # URL 構築)より前に走ることを検証する。呼ばれたら AssertionError で確実に失敗させる
    fixtures = build_catalog.FIXTURES_DIR
    monkeypatch.setattr(
        build_catalog.fetch_sources,
        "resolve_sources",
        lambda cache_dir, offline: {
            "danbooru": fixtures / "danbooru.csv",
            "manual_jp": fixtures / "danbooru-jp.csv",
            "machine_jp": fixtures / "danbooru-machine-jp.csv",
        },
    )

    def boom(pages, cache_dir, offline):
        raise AssertionError("resolve_wiki_pages が検証前に呼ばれた")

    monkeypatch.setattr(build_catalog.wiki_groups, "resolve_wiki_pages", boom)

    bad_seeds_root = tmp_path / "seeds"
    (bad_seeds_root / "groups").mkdir(parents=True)
    (bad_seeds_root / "groups" / "bad.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:x\"\n"
        "    slug: \"../escape\"\n",
        encoding="utf-8",
    )
    monkeypatch.setattr(build_catalog, "SEEDS_DIR", bad_seeds_root)

    errors = build_catalog.build(
        tmp_path / "out.sqlite",
        mini=False,
        stats_db=None,
        cache_dir=tmp_path / "cache",
        offline=True,
    )

    assert any("slug" in e for e in errors)


def test_出力ディレクトリが無くてもminiビルドが成功する(tmp_path):
    out = tmp_path / "not_yet" / "created" / "catalog-mini.sqlite"

    rc = build_catalog.main(["--mini", "--out", str(out)])

    assert rc == 0
    assert out.exists()


def test_ビルド途中の例外でもtmpファイルが残らない(tmp_path, monkeypatch):
    def boom(conn, path):
        raise RuntimeError("取り込み失敗")

    monkeypatch.setattr(build_catalog, "import_tags", boom)
    out = tmp_path / "catalog.sqlite"

    with pytest.raises(RuntimeError):
        build_catalog.build(
            out, mini=True, stats_db=None, cache_dir=tmp_path, offline=True
        )

    assert not out.with_suffix(".tmp").exists()
    assert not out.exists()


def test_規模検証失敗時もtmpファイルが残らない(
    tmp_path, monkeypatch, capsys, prod_like_seeds_root
):
    fixtures = build_catalog.FIXTURES_DIR
    monkeypatch.setattr(
        build_catalog.fetch_sources,
        "resolve_sources",
        lambda cache_dir, offline: {
            "danbooru": fixtures / "danbooru.csv",
            "manual_jp": fixtures / "danbooru-jp.csv",
            "machine_jp": fixtures / "danbooru-machine-jp.csv",
        },
    )
    # 本番グループ取り込みはこのテストの関心事ではないため wiki 取得をネットワークに触れさせない
    monkeypatch.setattr(
        build_catalog.wiki_groups, "resolve_wiki_pages", lambda pages, cache_dir, offline: {}
    )
    # groups seeds エラーを 0 にし、rc=1 の原因を規模検証だけに絞り込む(Fix7 と同じ理由)
    monkeypatch.setattr(build_catalog, "SEEDS_DIR", prod_like_seeds_root)
    cache_dir = tmp_path / "cache"
    _populate_wiki_cache(cache_dir)
    out = tmp_path / "catalog.sqlite"

    rc = build_catalog.main(["--out", str(out), "--cache-dir", str(cache_dir)])

    assert rc == 1
    assert not out.with_suffix(".tmp").exists()
    assert not out.exists()
    err_lines = [line for line in capsys.readouterr().err.splitlines() if line.strip()]
    assert any("下限" in line for line in err_lines)
    assert not any("キャッシュ" in line for line in err_lines)


@pytest.fixture
def groups_env(tmp_path):
    """import_groups 用の seeds / wiki キャッシュ一式を tmp に組み立てる。"""
    seed_dir = tmp_path / "groups"
    cache_dir = tmp_path / "wiki_groups"
    seed_dir.mkdir()
    cache_dir.mkdir()
    (seed_dir / "attire.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:attire\"\n"
        "    slug: attire\n"
        "    ja: 服装\n"
        "    ord: 1\n"
        "groups:\n"
        "  - slug: attire--uniforms\n"
        "    ja: 制服\n",
        encoding="utf-8",
    )
    (cache_dir / "attire.json").write_text(
        json.dumps({
            "title": "tag_group:attire",
            "body": (
                "h4. Uniforms\n"
                "* [[school uniform]]\n"
                "* [[Seifuku]]\n"          # エイリアス → school uniform へ名寄せ(重複除去)
                "* [[serafuku]]\n"
                "* [[no such attire tag]]\n"  # 未知タグ → 除外
                "h4. Empty section\n"
                "* [[tag group:legwear]]\n"   # タグでないリンクのみ → 空グループとして除外
            ),
        }),
        encoding="utf-8",
    )
    return seed_dir, cache_dir


def test_wikiセクションがグループになりメンバーはタグと突合される(db_with_tags, groups_env):
    seed_dir, cache_dir = groups_env

    n, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert errors == []
    rows = dict(db_with_tags.execute(
        "SELECT slug, parent_slug FROM tag_groups"
    ).fetchall())
    # トップ = ページ、子 = 見出し。空グループ(Empty section)は出力しない
    assert rows == {"attire": None, "attire--uniforms": "attire"}
    assert n == 2
    members = [r[0] for r in db_with_tags.execute(
        "SELECT tag FROM tag_group_members WHERE group_slug = 'attire--uniforms' ORDER BY ord"
    )]
    # エイリアス名寄せ + 重複除去 + 未知タグ除外、wiki 掲載順を保持
    assert members == ["school uniform", "serafuku"]


def test_seedsのja上書きとaddとremoveが適用される(db_with_tags, groups_env):
    seed_dir, cache_dir = groups_env
    (seed_dir / "attire.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:attire\"\n"
        "    slug: attire\n"
        "    ja: 服装\n"
        "    ord: 1\n"
        "groups:\n"
        "  - slug: attire--uniforms\n"
        "    ja: 制服\n"
        "    add: [smile]\n"            # 手動追加(source=seed)
        "    remove: [serafuku]\n",
        encoding="utf-8",
    )

    _, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert errors == []
    ja = db_with_tags.execute(
        "SELECT label_ja FROM tag_groups WHERE slug = 'attire--uniforms'"
    ).fetchone()
    assert ja == ("制服",)
    members = {
        r[0]: r[1]
        for r in db_with_tags.execute(
            "SELECT tag, source FROM tag_group_members WHERE group_slug = 'attire--uniforms'"
        )
    }
    assert members == {"school uniform": "danbooru_wiki", "smile": "seed"}


def test_seedsのaddに存在しないタグがあればエラーを返す(db_with_tags, groups_env):
    seed_dir, cache_dir = groups_env
    (seed_dir / "attire.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:attire\"\n"
        "    slug: attire\n"
        "    ord: 1\n"
        "groups:\n"
        "  - slug: attire--uniforms\n"
        "    add: [zzz not a tag]\n",
        encoding="utf-8",
    )

    _, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert any("存在しないタグ" in e for e in errors)


def test_hideされたグループは配下ごと取り込まれない(db_with_tags, groups_env):
    seed_dir, cache_dir = groups_env
    (seed_dir / "attire.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:attire\"\n"
        "    slug: attire\n"
        "    ord: 1\n"
        "groups:\n"
        "  - slug: attire--uniforms\n"
        "    hide: true\n",
        encoding="utf-8",
    )

    _, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert errors == []
    slugs = [r[0] for r in db_with_tags.execute("SELECT slug FROM tag_groups")]
    # uniforms が消えると attire 自身もメンバー 0 で除外される
    assert slugs == []


def test_hideされたページは子ページごと除外される(db_with_tags, tmp_path):
    # 2ページ構成: attire(トップ、hide 指定)→ uniforms(parent: attire、メンバーあり)
    seed_dir = tmp_path / "g4"
    cache_dir = tmp_path / "w4"
    seed_dir.mkdir()
    cache_dir.mkdir()
    (seed_dir / "attire.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:attire\"\n"
        "    slug: attire\n"
        "    ord: 1\n"
        "  - page: \"tag group:uniforms\"\n"
        "    slug: uniforms\n"
        "    ord: 2\n"
        "    parent: attire\n"
        "groups:\n"
        "  - slug: attire\n"
        "    hide: true\n",
        encoding="utf-8",
    )
    (cache_dir / "attire.json").write_text(
        json.dumps({"title": "tag_group:attire", "body": "* [[tag group:uniforms]]\n"}),
        encoding="utf-8",
    )
    (cache_dir / "uniforms.json").write_text(
        json.dumps({"title": "tag_group:uniforms", "body": "h4. School\n* [[school uniform]]\n"}),
        encoding="utf-8",
    )

    _, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert errors == []
    slugs = [r[0] for r in db_with_tags.execute("SELECT slug FROM tag_groups")]
    # attire を hide すると子ページ uniforms(と孫 uniforms--school)も配下ごと除外される
    assert slugs == []


def test_wikiキャッシュ欠落はエラーとして報告する(db_with_tags, groups_env):
    seed_dir, cache_dir = groups_env
    (cache_dir / "attire.json").unlink()

    _, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert any("キャッシュ" in e for e in errors)


def test_孫のみメンバーを持つ場合も祖先が根まで残る(db_with_tags, tmp_path):
    # ハブページ構成: attire(直下メンバーなし)→ uniforms(parent 指定)→ セクション(メンバーあり)
    seed_dir = tmp_path / "g3"
    cache_dir = tmp_path / "w3"
    seed_dir.mkdir()
    cache_dir.mkdir()
    (seed_dir / "attire.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:attire\"\n"
        "    slug: attire\n"
        "    ord: 1\n"
        "  - page: \"tag group:uniforms\"\n"
        "    slug: uniforms\n"
        "    ord: 2\n"
        "    parent: attire\n",
        encoding="utf-8",
    )
    (cache_dir / "attire.json").write_text(
        json.dumps({"title": "tag_group:attire", "body": "* [[tag group:uniforms]]\n"}),
        encoding="utf-8",
    )
    (cache_dir / "uniforms.json").write_text(
        json.dumps({"title": "tag_group:uniforms", "body": "h4. School\n* [[school uniform]]\n"}),
        encoding="utf-8",
    )

    _, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert errors == []
    rows = dict(db_with_tags.execute("SELECT slug, parent_slug FROM tag_groups").fetchall())
    # attire 自身はメンバー 0 だが、孫 uniforms--school 経由で根まで残る
    assert rows == {"attire": None, "uniforms": "attire", "uniforms--school": "uniforms"}


def test_deprecatedとpost数0のタグはメンバーに入らない(db_with_tags, groups_env):
    seed_dir, cache_dir = groups_env
    db_with_tags.execute(
        "INSERT INTO tags(name, category, post_count, deprecated) VALUES('dead tag', 0, 100, 1)"
    )
    db_with_tags.execute(
        "INSERT INTO tags(name, category, post_count, deprecated) VALUES('zero tag', 0, 0, 0)"
    )
    (cache_dir / "attire.json").write_text(
        json.dumps({
            "title": "tag_group:attire",
            "body": "h4. Uniforms\n* [[school uniform]]\n* [[dead tag]]\n* [[zero tag]]\n",
        }),
        encoding="utf-8",
    )

    _, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert errors == []
    members = [r[0] for r in db_with_tags.execute(
        "SELECT tag FROM tag_group_members WHERE group_slug = 'attire--uniforms'"
    )]
    assert members == ["school uniform"]


def test_seedsの不正なslugや未知のaxisはエラーになり取り込まれない(db_with_tags, groups_env):
    seed_dir, cache_dir = groups_env
    (seed_dir / "bad.yaml").write_text(
        "axis: nope\n"
        "pages:\n"
        "  - page: \"tag group:x\"\n"
        "    slug: \"../escape\"\n",
        encoding="utf-8",
    )

    n, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert n == 0
    assert any("slug" in e for e in errors)
    assert any("axis" in e for e in errors)


def test_removeがどのメンバーにも一致しなければエラーになる(db_with_tags, groups_env):
    seed_dir, cache_dir = groups_env
    (seed_dir / "attire.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:attire\"\n"
        "    slug: attire\n"
        "    ord: 1\n"
        "groups:\n"
        "  - slug: attire--uniforms\n"
        "    remove: [classroom]\n",   # 実在タグだがこのグループのメンバーではない
        encoding="utf-8",
    )

    _, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert any("remove" in e for e in errors)


def test_parentの循環はエラーになる(db_with_tags, tmp_path):
    # 自己参照(slug: a の parent が a 自身)。page_is_hidden 相当の while 走査が
    # ハングせずエラーを返すこと自体がこのテストの主眼
    seed_dir = tmp_path / "groups"
    seed_dir.mkdir()
    (seed_dir / "cyclic.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:a\"\n"
        "    slug: a\n"
        "    ord: 1\n"
        "    parent: a\n",
        encoding="utf-8",
    )

    n, errors = build_catalog.import_groups(db_with_tags, seed_dir, tmp_path / "wiki_groups")

    assert n == 0
    assert any("循環" in e for e in errors)


# --- _validate_group_seeds / _load_group_seeds 単体テスト(code review 指摘の修正) ---


def test_slugに改行が含まれる場合はエラーになる():
    # "$" は文字列末尾の改行の直前にもマッチするため、re.match のままだと
    # "attire\n" のような末尾改行入り slug を素通りさせてしまう
    pages = [{"slug": "attire\n", "axis": "attire", "parent": None}]

    errors = build_catalog._validate_group_seeds(pages)

    assert any("slug" in e for e in errors)


def test_宣言slugにダブルハイフンを含むとエラーになる():
    # "--" は見出し由来slug( "{page}--{heading}" )の区切りのため、
    # ページ宣言 slug 自体に含まれると衝突しうる
    pages = [{"slug": "attire--uniforms", "axis": "attire", "parent": None}]

    errors = build_catalog._validate_group_seeds(pages)

    assert any("--" in e for e in errors)


def test_本番seedsとfixturesの宣言slugにダブルハイフンを含まない(tmp_path):
    for root in (build_catalog.SEEDS_DIR / "groups", FIXTURES / "groups"):
        for yf in sorted(root.glob("*.yaml")):
            data = yaml.safe_load(yf.read_text(encoding="utf-8")) or {}
            for p in data.get("pages") or []:
                assert "--" not in p["slug"], f"{yf.name}: {p['slug']}"


def test_parentとaxisが異なる場合はエラーになる():
    pages = [
        {"slug": "attire", "axis": "attire", "parent": None},
        {"slug": "expr", "axis": "expression", "parent": "attire"},
    ]

    errors = build_catalog._validate_group_seeds(pages)

    assert any("axis" in e and "parent" in e for e in errors)


def test_parentとaxisが一致する場合はエラーにならない():
    pages = [
        {"slug": "attire", "axis": "attire", "parent": None},
        {"slug": "attire-child", "axis": "attire", "parent": "attire"},
    ]

    errors = build_catalog._validate_group_seeds(pages)

    assert errors == []


def test_load_group_seedsはpageのslug欠落をファイル名付きエラーとして報告する(tmp_path):
    seed_dir = tmp_path / "groups"
    seed_dir.mkdir()
    (seed_dir / "bad.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:x\"\n",  # slug 欠落
        encoding="utf-8",
    )

    pages, overrides, errors = build_catalog._load_group_seeds(seed_dir)

    assert pages == []
    assert overrides == {}
    assert any("slug" in e and "bad.yaml" in e for e in errors)


def test_load_group_seedsはpageのpage欠落をファイル名付きエラーとして報告する(tmp_path):
    seed_dir = tmp_path / "groups"
    seed_dir.mkdir()
    (seed_dir / "bad.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - slug: x\n",  # page 欠落
        encoding="utf-8",
    )

    pages, overrides, errors = build_catalog._load_group_seeds(seed_dir)

    assert pages == []
    assert any("page" in e and "bad.yaml" in e for e in errors)


def test_load_group_seedsはgroupsのslug欠落をファイル名付きエラーとして報告する(tmp_path):
    seed_dir = tmp_path / "groups"
    seed_dir.mkdir()
    (seed_dir / "bad.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:x\"\n"
        "    slug: x\n"
        "groups:\n"
        "  - ja: 名無し\n",  # slug 欠落
        encoding="utf-8",
    )

    pages, overrides, errors = build_catalog._load_group_seeds(seed_dir)

    assert overrides == {}
    assert any("slug" in e and "bad.yaml" in e for e in errors)


def test_seedsのキー欠落はimport_groupsでクラッシュせずエラーになる(db_with_tags, tmp_path):
    seed_dir = tmp_path / "groups"
    cache_dir = tmp_path / "wiki_groups"
    seed_dir.mkdir()
    cache_dir.mkdir()
    (seed_dir / "bad.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:x\"\n",  # slug 欠落
        encoding="utf-8",
    )

    n, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert n == 0
    assert any("slug" in e for e in errors)


def test_存在しないslugへのhideはタイポとしてエラーになる(db_with_tags, groups_env):
    # groups_env の attire.json は見出し "Uniforms" / "Empty section" のみを持つため
    # "attire--typo" は正当な hide 対象(見出しslug・hideされたページ配下)になりえない
    seed_dir, cache_dir = groups_env
    (seed_dir / "attire.yaml").write_text(
        "axis: attire\n"
        "pages:\n"
        "  - page: \"tag group:attire\"\n"
        "    slug: attire\n"
        "    ord: 1\n"
        "groups:\n"
        "  - slug: attire--typo\n"
        "    hide: true\n",
        encoding="utf-8",
    )

    _, errors = build_catalog.import_groups(db_with_tags, seed_dir, cache_dir)

    assert any("上書き対象のグループがありません" in e for e in errors)


# --- _validate_starter_seeds / starters/presets.yaml 検証 ---


def _starter(id="s1", cluster="c1", slots=None):
    return {
        "id": id, "label": "テスト", "icon": "🌱", "cluster": cluster,
        "slots": slots or {
            "subject": ["1girl", "solo"], "location": ["classroom"],
            "time_weather": ["sunset"], "expression": ["looking away"],
        },
    }


def test_starter構造検証は正しい種を通す():
    errors = build_catalog._validate_starter_seeds({"starters": [_starter()]})
    assert errors == []


def test_starter構造検証は6軸外キーをエラーにする():
    bad = _starter(slots={"subject": ["1girl"], "attire": ["towel"], "location": ["bathroom"]})
    errors = build_catalog._validate_starter_seeds({"starters": [bad]})
    assert any("attire" in e for e in errors)


def test_starter構造検証は軸数とタグ数の範囲を強制する():
    # 軸数 2(下限 3 未満)
    few_axes = _starter(slots={"subject": ["1girl"], "location": ["beach"]})
    # タグ数 8(上限 7 超): 4 軸で 2 タグずつ
    many_tags = _starter(slots={
        "subject": ["1girl", "solo"], "location": ["beach", "outdoors"],
        "time_weather": ["day", "blue sky"], "activity": ["standing", "walking"],
    })
    assert build_catalog._validate_starter_seeds({"starters": [few_axes]})
    assert build_catalog._validate_starter_seeds({"starters": [many_tags]})


def test_starter構造検証は境界値の種を通す():
    # 軸数 3(下限)+ タグ数 7(上限)+ expression 2(上限)
    max_tags = _starter(slots={
        "subject": ["1girl", "solo"],
        "location": ["classroom", "street", "bathroom"],
        "expression": ["looking away", "embarrassed"],
    })
    # 軸数 5(上限)
    max_axes = _starter(slots={
        "subject": ["1girl"],
        "location": ["classroom"],
        "time_weather": ["sunset"],
        "expression": ["looking away"],
        "framing": ["upper body"],
    })
    # タグ数 4(下限)
    min_tags = _starter(slots={
        "subject": ["1girl"],
        "location": ["classroom"],
        "time_weather": ["sunset"],
        "expression": ["looking away"],
    })
    for s in (max_tags, max_axes, min_tags):
        assert build_catalog._validate_starter_seeds({"starters": [s]}) == []


def test_starter構造検証はexpressionを2タグまでに制限する():
    bad = _starter(slots={
        "subject": ["1girl"], "location": ["classroom"],
        "expression": ["smile", "blush", "embarrassed"],
    })
    errors = build_catalog._validate_starter_seeds({"starters": [bad]})
    assert any("expression" in e for e in errors)


def test_starter構造検証はid重複と空をエラーにする():
    assert build_catalog._validate_starter_seeds({"starters": []})
    dup = {"starters": [_starter(id="a"), _starter(id="a", cluster="c2")]}
    assert any("重複" in e for e in build_catalog._validate_starter_seeds(dup))


def test_starter構造検証はcluster窓の重複をエラーにする():
    # 窓 = 定義順 3 件ずつ。1 窓目に同一 cluster が 2 つ
    starters = [_starter(id=f"s{i}", cluster=c) for i, c in enumerate(["a", "a", "b"])]
    errors = build_catalog._validate_starter_seeds({"starters": starters})
    assert any("cluster" in e for e in errors)


@pytest.fixture
def db_with_axis(db_with_tags):
    build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=FIXTURES / "axis_map.csv")
    return db_with_tags


STARTER_OK_YAML = """starters:
  - id: ok
    label: "テスト"
    icon: "🌱"
    cluster: c1
    slots:
      subject: [1girl, solo]
      location: [classroom]
      time_weather: [sunset]
      expression: [looking away]
"""


def test_seeds検証はstartersの存在しないタグを検出する(db_with_axis, tmp_path):
    _write_seed(
        tmp_path / "starters", "presets.yaml",
        STARTER_OK_YAML.replace("classroom", "no_such_place"),
    )
    errors = build_catalog.validate_seeds(db_with_axis, tmp_path)
    assert any("no_such_place" in e for e in errors)


def test_seeds検証はstartersの軸違いタグを検出する(db_with_axis, tmp_path):
    # classroom は location 軸。expression スロットに置くと軸違い
    _write_seed(
        tmp_path / "starters", "presets.yaml",
        STARTER_OK_YAML.replace("expression: [looking away]", "expression: [classroom]"),
    )
    errors = build_catalog.validate_seeds(db_with_axis, tmp_path)
    assert any("軸" in e and "classroom" in e for e in errors)


def test_seeds検証はstartersのsubjectを静的シードで検証する(db_with_axis, tmp_path):
    # subject は catalog の axis(1girl は appearance 分類)でなく slots/subject.yaml で検証する
    _write_seed(tmp_path / "slots", "subject.yaml", "tags:\n  - 1girl\n  - solo\n")
    _write_seed(
        tmp_path / "starters", "presets.yaml",
        STARTER_OK_YAML.replace("subject: [1girl, solo]", "subject: [1girl, smile]"),
    )
    errors = build_catalog.validate_seeds(db_with_axis, tmp_path)
    assert any("subject" in e and "smile" in e for e in errors)
    # 正しい YAML はエラーなし(axis 未分類タグは存在チェックのみで通る)
    _write_seed(tmp_path / "starters", "presets.yaml", STARTER_OK_YAML)
    assert [e for e in build_catalog.validate_seeds(db_with_axis, tmp_path) if "starters" in e] == []


def test_seeds検証はaxis未分類タグを存在チェックのみで通す(db_with_axis, tmp_path):
    # long hair は catalog に存在するが axis 未分類 → 軸違いエラーを出さない
    _write_seed(tmp_path / "slots", "subject.yaml", "tags:\n  - 1girl\n  - solo\n")
    _write_seed(
        tmp_path / "starters", "presets.yaml",
        STARTER_OK_YAML.replace("location: [classroom]", "location: [long hair]"),
    )
    errors = [e for e in build_catalog.validate_seeds(db_with_axis, tmp_path) if "starters" in e]
    assert errors == []


def test_実starters_seedsが構造検証を通る():
    # 実ファイルの回帰ガード(catalog 突合は本番ビルド時に validate_seeds が行う)
    # SEEDS_DIR の再利用は実 groups seeds テスト(:966 付近)と同じ流儀
    real = build_catalog.SEEDS_DIR / "starters" / "presets.yaml"
    data = yaml.safe_load(real.read_text(encoding="utf-8"))
    assert build_catalog._validate_starter_seeds(data) == []


def test_共起fixtureは両方向とaxis_b付きで投入される(db_with_tags):
    build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=FIXTURES / "axis_map.csv")

    n = build_catalog.import_cooccurrence_fixtures(db_with_tags, FIXTURES / "cooccurrence.csv")

    assert n == 14  # 片方向 7 行 × 両方向
    assert db_with_tags.execute(
        "SELECT count, pmi, axis_b FROM cooccurrence"
        " WHERE tag_a = 'classroom' AND tag_b = 'school uniform'"
    ).fetchone() == (300, 4.2, "attire")
    # 逆方向は tag_b(classroom)の軸
    assert db_with_tags.execute(
        "SELECT axis_b FROM cooccurrence WHERE tag_a = 'school uniform' AND tag_b = 'classroom'"
    ).fetchone() == ("location",)
    # axis 未分類(1girl)が tag_b 側のときは axis_b NULL
    assert db_with_tags.execute(
        "SELECT axis_b FROM cooccurrence WHERE tag_a = 'school uniform' AND tag_b = '1girl'"
    ).fetchone() == (None,)


def test_共起fixtureにcatalog非実在タグがあればエラー(db_with_tags, tmp_path):
    bad = tmp_path / "cooc.csv"
    bad.write_text("smile,zzz no such tag,10,1.0\n", encoding="utf-8")

    with pytest.raises(ValueError, match="非実在タグ"):
        build_catalog.import_cooccurrence_fixtures(db_with_tags, bad)


def test_共起fixtureの列数過多もエラーにする(db_with_tags, tmp_path):
    bad = tmp_path / "cooc.csv"
    bad.write_text("smile,blush,10,1.0,extra\n", encoding="utf-8")

    with pytest.raises(ValueError, match="列数が不正"):
        build_catalog.import_cooccurrence_fixtures(db_with_tags, bad)


def test_check_scaleは共起をcooc_expected時のみ検査する(db_with_tags):
    # cooccurrence は 0 行のまま
    errs = build_catalog.check_scale(db_with_tags, False, cooc_expected=True)
    assert any("cooccurrence" in e for e in errs)

    errs2 = build_catalog.check_scale(db_with_tags, False)
    assert not any("cooccurrence" in e for e in errs2)


def test_miniビルドは共起がfixturesから投入されmetaに記録される(tmp_path):
    out = tmp_path / "mini.sqlite"
    errors = build_catalog.build(
        out, mini=True, stats_db=None, cache_dir=tmp_path, offline=True
    )

    assert errors == []
    conn = sqlite3.connect(out)
    n = conn.execute("SELECT COUNT(*) FROM cooccurrence").fetchone()[0]
    assert n == 14
    assert conn.execute(
        "SELECT value FROM meta WHERE key = 'count_cooccurrence'"
    ).fetchone() == (str(n),)
    conn.close()


@pytest.fixture
def mini_stats(tmp_path):
    """M4a: works_norm / tags_norm / tag_exclusions を持つ最小の stats DB。

    対象(フィルタ通過)は work 1〜4 + 8 の 5 作品(= PMI の母数 N):
    - work 5: arch='nai'(除外) / work 6: quality_flag='bad'(除外)
    - work 7: dedup_cluster=1(非代表・除外)。work 4 は dedup_cluster=4(自己代表・通過)
    - work 1〜3 は dedup_cluster NULL(単独作品 — 代表として通過すること)
    - work 8: 対象条件を満たすが保持タグゼロ(masterpiece のみ)—
      **タグ保持と独立に母数へ入ること**の検証用(codex レビュー致命 1)
    タグ出現(通過分): smile=4(w1-4) / classroom=2(w1,2) / street=3(w1,2,3)
    / school uniform=2(w3,4) / beach=2(w3,4)
    除外検証タグ: masterpiece(tag_exclusions) / lowres(is_negative=1)
    / 1girl(from_preset=1) / zzz(catalog 非実在) / work1 の smile 重複行(DISTINCT)
    """
    path = tmp_path / "stats.db"
    s = sqlite3.connect(path)
    s.execute(
        "CREATE TABLE works_norm(work_id INTEGER PRIMARY KEY, arch TEXT,"
        " quality_flag TEXT, dedup_cluster INTEGER)"
    )
    s.execute(
        "CREATE TABLE tags_norm(work_id INTEGER, tag_canon TEXT,"
        " is_negative INTEGER, from_preset INTEGER)"
    )
    s.execute("CREATE TABLE tag_exclusions(tag_canon TEXT PRIMARY KEY, reason TEXT)")
    s.executemany(
        "INSERT INTO works_norm VALUES(?, ?, ?, ?)",
        [
            (1, "illustrious", "ok", None),
            (2, "noobai", "ok", None),
            (3, "illustrious", "ok", None),
            (4, "illustrious", "ok", 4),
            (5, "nai", "ok", None),
            (6, "illustrious", "bad", None),
            (7, "illustrious", "ok", 1),
            (8, "illustrious", "ok", None),
        ],
    )
    tag_rows = [
        (1, "smile", 0, 0), (1, "smile", 0, 0),  # 重複行(DISTINCT 検証)
        (1, "classroom", 0, 0), (1, "street", 0, 0),
        (1, "masterpiece", 0, 0), (1, "lowres", 1, 0), (1, "1girl", 0, 1),
        (1, "zzz", 0, 0),
        (2, "smile", 0, 0), (2, "classroom", 0, 0), (2, "street", 0, 0),
        (3, "smile", 0, 0), (3, "school uniform", 0, 0), (3, "beach", 0, 0),
        (3, "street", 0, 0),
        (4, "smile", 0, 0), (4, "school uniform", 0, 0), (4, "beach", 0, 0),
        (5, "smile", 0, 0), (5, "classroom", 0, 0),
        (6, "smile", 0, 0), (6, "classroom", 0, 0),
        (7, "smile", 0, 0), (7, "classroom", 0, 0),
        (8, "masterpiece", 0, 0),
    ]
    s.executemany("INSERT INTO tags_norm VALUES(?, ?, ?, ?)", tag_rows)
    s.execute("INSERT INTO tag_exclusions VALUES('masterpiece', 'quality')")
    s.commit()
    s.close()
    return path


def test_共起はフィルタを通った作品とタグだけで計算される(db_with_tags, mini_stats, monkeypatch, capsys):
    monkeypatch.setattr(build_catalog, "COOC_MIN_TAG_WORKS", 2)
    monkeypatch.setattr(build_catalog, "COOC_MIN_PAIR_COUNT", 2)
    build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=FIXTURES / "axis_map.csv")

    n_works, n_tags, n_rows = build_catalog.import_cooccurrence(db_with_tags, mini_stats)

    # arch / quality_flag / dedup(NULL は代表)フィルタ後の対象作品集合。
    # w8 は保持タグゼロだが対象条件を満たすため母数に入る(N はタグ保持と独立 — §1)
    assert n_works == 5
    # 除外タグはペアに現れない
    for banned in ("masterpiece", "lowres", "1girl", "zzz"):
        assert db_with_tags.execute(
            "SELECT COUNT(*) FROM cooccurrence WHERE tag_a = ? OR tag_b = ?",
            (banned, banned),
        ).fetchone() == (0,)
    # 突合除外の報告が出る(zzz の 1 行分)
    assert "突合で除外 1 行" in capsys.readouterr().err


def test_共起のPMIは手計算値と一致し両方向格納される(db_with_tags, mini_stats, monkeypatch):
    monkeypatch.setattr(build_catalog, "COOC_MIN_TAG_WORKS", 2)
    monkeypatch.setattr(build_catalog, "COOC_MIN_PAIR_COUNT", 2)
    build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=FIXTURES / "axis_map.csv")

    build_catalog.import_cooccurrence(db_with_tags, mini_stats)

    # N=5(保持タグゼロの w8 込み)。smile=4作品 × classroom=2作品、共起 2
    # (w1 の重複行は DISTINCT で 1 扱い — 重複が効くと freq/式が崩れるため同時に検証される):
    # pmi = log2(2*5 / (4*2)) = log2(1.25)
    row = db_with_tags.execute(
        "SELECT count, pmi, axis_b FROM cooccurrence"
        " WHERE tag_a = 'smile' AND tag_b = 'classroom'"
    ).fetchone()
    assert row[0] == 2
    assert row[1] == pytest.approx(math.log2(2 * 5 / (4 * 2)))
    assert row[2] == "location"
    # classroom(2)× street(3)の共起 2: pmi = log2(2*5 / (2*3))
    assert db_with_tags.execute(
        "SELECT pmi FROM cooccurrence WHERE tag_a = 'classroom' AND tag_b = 'street'"
    ).fetchone()[0] == pytest.approx(math.log2(2 * 5 / (2 * 3)))
    # 両方向: 逆向きの行が存在し axis_b は tag_b 側の軸(smile=expression)
    assert db_with_tags.execute(
        "SELECT axis_b FROM cooccurrence WHERE tag_a = 'classroom' AND tag_b = 'smile'"
    ).fetchone() == ("expression",)


def test_共起はaxis_b別topKでcount降順に足切りされmetaに記録される(db_with_tags, mini_stats, monkeypatch):
    monkeypatch.setattr(build_catalog, "COOC_MIN_TAG_WORKS", 2)
    monkeypatch.setattr(build_catalog, "COOC_MIN_PAIR_COUNT", 2)
    monkeypatch.setattr(build_catalog, "COOC_TOP_K", 1)
    build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=FIXTURES / "axis_map.csv")

    build_catalog.import_cooccurrence(db_with_tags, mini_stats)

    # smile の location 候補は classroom(count 2)・beach(count 2)・street(count 3)。
    # K=1 では count 降順で street だけが残る(残ったタグ名まで検証 — count 優先の証明)
    rows = db_with_tags.execute(
        "SELECT tag_b FROM cooccurrence WHERE tag_a = 'smile' AND axis_b = 'location'"
    ).fetchall()
    assert rows == [("street",)]
    # meta に規模・閾値・入力識別子が入る(パスは記録しない)
    meta = dict(db_with_tags.execute("SELECT key, value FROM meta WHERE key LIKE 'cooc_%'"))
    assert meta["cooc_works"] == "5"
    assert meta["cooc_top_k"] == "1"
    assert "cooc_input_size" in meta and "cooc_input_mtime" in meta


def test_共起topKはcount同数ならpmi降順で残す(db_with_tags, tmp_path, monkeypatch):
    """count 同数の候補は pmi が高い方が top-K に生き残る(2 次基準の固定)。"""
    monkeypatch.setattr(build_catalog, "COOC_MIN_TAG_WORKS", 2)
    monkeypatch.setattr(build_catalog, "COOC_MIN_PAIR_COUNT", 2)
    monkeypatch.setattr(build_catalog, "COOC_TOP_K", 1)
    path = tmp_path / "tie_stats.db"
    s = sqlite3.connect(path)
    s.execute(
        "CREATE TABLE works_norm(work_id INTEGER PRIMARY KEY, arch TEXT,"
        " quality_flag TEXT, dedup_cluster INTEGER)"
    )
    s.execute(
        "CREATE TABLE tags_norm(work_id INTEGER, tag_canon TEXT,"
        " is_negative INTEGER, from_preset INTEGER)"
    )
    s.execute("CREATE TABLE tag_exclusions(tag_canon TEXT PRIMARY KEY, reason TEXT)")
    s.executemany(
        "INSERT INTO works_norm VALUES(?, 'illustrious', 'ok', NULL)",
        [(1,), (2,), (3,), (4,)],
    )
    # smile の location 候補 2 つを count 同数(2)・pmi 差ありに:
    # classroom(freq 2 → pmi=log2(2*4/(3*2)))> beach(freq 3 → pmi=log2(2*4/(3*3)))
    s.executemany(
        "INSERT INTO tags_norm VALUES(?, ?, 0, 0)",
        [
            (1, "smile"), (1, "classroom"), (1, "beach"),
            (2, "smile"), (2, "classroom"), (2, "beach"),
            (3, "beach"),
            (4, "smile"),
        ],
    )
    s.commit()
    s.close()
    build_catalog.import_axis(db_with_tags, stats_db=None, axis_csv=FIXTURES / "axis_map.csv")

    build_catalog.import_cooccurrence(db_with_tags, path)

    rows = db_with_tags.execute(
        "SELECT tag_b FROM cooccurrence WHERE tag_a = 'smile' AND axis_b = 'location'"
    ).fetchall()
    assert rows == [("classroom",)]


def test_存在しないstats_dbで共起計算は明確なエラー(db_with_tags, tmp_path):
    with pytest.raises(FileNotFoundError, match="stats-db"):
        build_catalog.import_cooccurrence(db_with_tags, tmp_path / "none.db")


# --- templates 検証テスト(M5: _validate_template_seeds / validate_seeds templates 節) ---


def test_templates検証は未知タグと未知プリセットを検出する(db_with_tags, tmp_path):
    _write_seed(
        tmp_path / "models",
        "test-preset.yaml",
        "id: test-preset\n",
    )
    _write_seed(
        tmp_path / "templates",
        "sample.yaml",
        "id: sample\nlabel: サンプル\ndescription: 説明\ntarget_preset: no-such-preset\n"
        "slots:\n  subject: [1girl]\n  location: [classroom, no_such_place]\n",
    )

    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)

    assert any("no_such_place" in e for e in errors)
    assert any("no-such-preset" in e for e in errors)


def test_templates検証は正常なテンプレを許容する(db_with_tags, tmp_path):
    _write_seed(tmp_path / "models", "test-preset.yaml", "id: test-preset\n")
    _write_seed(
        tmp_path / "templates",
        "sample.yaml",
        "id: sample\nlabel: サンプル\ndescription: 説明\ntarget_preset: test-preset\n"
        "slots:\n  subject: [1girl]\n  location: [classroom]\n",
    )

    assert build_catalog.validate_seeds(db_with_tags, tmp_path) == []


def test_templates検証は内容軸外のキーと必須フィールド欠落を検出する(db_with_tags, tmp_path):
    _write_seed(tmp_path / "models", "test-preset.yaml", "id: test-preset\n")
    _write_seed(
        tmp_path / "templates",
        "bad.yaml",
        "id: bad\ntarget_preset: test-preset\n"
        "slots:\n  quality: [masterpiece]\n  subject: [1girl]\n",
    )

    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)

    assert any("quality" in e for e in errors)      # 内容軸外
    assert any("label" in e for e in errors)        # 必須フィールド欠落


def test_templates検証はエイリアス表記をエラーにする(db_with_tags, tmp_path):
    _write_seed(tmp_path / "models", "test-preset.yaml", "id: test-preset\n")
    _write_seed(
        tmp_path / "templates",
        "sample.yaml",
        "id: sample\nlabel: サンプル\ndescription: 説明\ntarget_preset: test-preset\n"
        "slots:\n  subject: [1girls]\n",  # 1girls は 1girl のエイリアス(fixtures)
    )

    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)

    assert len(errors) == 1
    assert "1girls" in errors[0] and "正準" in errors[0]


def test_templates検証は不正なYAML型を例外にせずエラーで返す(db_with_tags, tmp_path):
    _write_seed(tmp_path / "templates", "list.yaml", "- a\n- b\n")          # トップレベルが配列
    _write_seed(
        tmp_path / "templates",
        "slots-list.yaml",
        "id: x\nlabel: t\ndescription: d\ntarget_preset: p\nslots:\n  - 1girl\n",  # slots が配列
    )

    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)  # 例外が飛ばないこと

    assert any("list.yaml" in e for e in errors)
    assert any("slots-list.yaml" in e for e in errors)


def test_templates検証はファイル横断のid重複を検出する(db_with_tags, tmp_path):
    _write_seed(tmp_path / "models", "test-preset.yaml", "id: test-preset\n")
    body = (
        "id: dup\nlabel: t\ndescription: d\ntarget_preset: test-preset\n"
        "slots:\n  subject: [1girl]\n"
    )
    _write_seed(tmp_path / "templates", "a.yaml", body)
    _write_seed(tmp_path / "templates", "b.yaml", body)

    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)

    assert any("id が重複" in e for e in errors)


def test_templates検証はidやtarget_presetが文字列でない場合をエラーにする(db_with_tags, tmp_path):
    _write_seed(tmp_path / "models", "test-preset.yaml", "id: test-preset\n")
    _write_seed(
        tmp_path / "templates",
        "bad-id-list.yaml",
        "id: [a, b]\nlabel: t\ndescription: d\ntarget_preset: test-preset\n"
        "slots:\n  subject: [1girl]\n",
    )
    _write_seed(
        tmp_path / "templates",
        "bad-preset-list.yaml",
        "id: sample\nlabel: t\ndescription: d\ntarget_preset: [a, b]\n"
        "slots:\n  subject: [1girl]\n",
    )

    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)  # 例外が飛ばないこと

    assert any("id" in e and "文字列" in e for e in errors)
    assert any("target_preset" in e and "文字列" in e for e in errors)


def test_starters検証はエイリアス表記をエラーにする(db_with_tags, tmp_path):
    _write_seed(tmp_path / "slots", "subject.yaml", "tags: [1girl, solo]\n")
    _write_seed(
        tmp_path / "starters",
        "presets.yaml",
        "starters:\n  - id: x\n    label: t\n    icon: i\n    cluster: c\n"
        "    slots:\n      subject: [1girl, solo]\n      location: [classroom]\n"
        "      activity: [1girls]\n",  # エイリアス表記
    )

    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)

    assert any("1girls" in e and "正準" in e for e in errors)
