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


def test_アーカイブに目的のCSVが無ければ明確なエラー(tmp_path):
    cache = tmp_path / "cache"
    cache.mkdir()
    with zipfile.ZipFile(cache / fetch_sources.ZIP_NAME, "w") as z:
        z.writestr("booru-japanese-tag-main/danbooru.csv", "1girl,0,100,\n")
        # danbooru-jp.csv / danbooru-machine-jp.csv を意図的に欠く

    with pytest.raises(FileNotFoundError, match="見つかりません"):
        fetch_sources.resolve_sources(cache, offline=True)
