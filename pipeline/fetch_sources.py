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
            member = next(
                (n for n in z.namelist() if n.endswith("/" + filename)), None
            )
            if member is None:
                raise FileNotFoundError(
                    f"アーカイブに {filename} が見つかりません(上流のレイアウト変更の可能性): {zip_path.name}"
                )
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
