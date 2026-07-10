#!/usr/bin/env python3
"""Danbooru wiki「tag group:」ページの取得と dtext パース(spec-tag-discovery §4)。

- parse_sections: dtext 本文を「見出し = グループ、[[リンク]] = メンバー」に分解する
- resolve_wiki_pages: ページ定義に従い JSON を取得し cache_dir/{slug}.json にキャッシュする
"""
from __future__ import annotations

import json
import re
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

# h4#anchor. 形式のアンカーも許容する(dtext 見出し)。
# 受理範囲は仕様どおり h4〜h6 のみ(h1-h3 はページ大見出し用でグループ化対象外)
_HEADING_RE = re.compile(r"^h([4-6])(?:#[^.]*)?\.\s*(.*\S)\s*$")
_LINK_RE = re.compile(r"\[\[([^\]|]+)(?:\|([^\]]*))?\]\]")
# タグでないリンク(wiki 内部リンク・子グループ参照等)の接頭辞。小文字比較
_SKIP_PREFIXES = (
    "tag group:", "tag_group:", "list of", "howto:", "about:", "help:", "pool #", "http",
)

# 記述的な bot 型 UA(Danbooru は偽ブラウザ UA を Cloudflare でブロックする)
UA = "sd-prompt-studio-pipeline/1.0 (tag group sync)"
WIKI_URL = "https://danbooru.donmai.us/wiki_pages/{}.json"
FETCH_INTERVAL_SEC = 1.0


def slugify(text: str) -> str:
    """見出し→slug。英数字以外をハイフンへ畳む(再ビルドで安定な決定的変換)"""
    s = re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")
    return s or "section"


def _strip_links(text: str) -> str:
    """見出し中の [[target|label]] を表示テキスト(label 優先)へ置換する"""
    return _LINK_RE.sub(lambda m: m.group(2) or m.group(1), text)


def parse_sections(body: str) -> list[dict]:
    """dtext 本文を [{'heading': str | None, 'tags': [str]}] へ分解する。

    - 先頭要素は heading None(最初の見出しより前 = ページ直下のメンバー)
    - [[リンク]] のうち _SKIP_PREFIXES に該当するものは除外
    - タグ名は小文字化のみ(スペース/underscore の正準化は取り込み側で行う)
    """
    sections: list[dict] = [{"heading": None, "tags": []}]
    for line in body.splitlines():
        m = _HEADING_RE.match(line.strip())
        if m:
            sections.append({"heading": _strip_links(m.group(2)), "tags": []})
            continue
        for link in _LINK_RE.finditer(line):
            target = link.group(1).strip()
            if target.lower().startswith(_SKIP_PREFIXES):
                continue
            sections[-1]["tags"].append(target.lower())
    return sections


def resolve_wiki_pages(
    pages: list[tuple[str, str]], cache_dir: Path, offline: bool
) -> dict[str, Path]:
    """[(slug, ページタイトル)] を取得し {slug: キャッシュ JSON パス} を返す。

    - キャッシュ済み({slug}.json)は再ダウンロードしない。offline でキャッシュ欠落は明確なエラー
    - HTTP エラー(404 = seeds のタイトル誤り、403 = Cloudflare)はページ名付きで失敗させる
    - 連続取得は FETCH_INTERVAL_SEC 空ける(上流負荷への配慮)
    """
    cache_dir.mkdir(parents=True, exist_ok=True)
    out: dict[str, Path] = {}
    for slug, title in pages:
        dest = cache_dir / f"{slug}.json"
        if not dest.exists():
            if offline:
                raise FileNotFoundError(
                    f"wiki キャッシュがありません: {dest}(--offline を外してください)"
                )
            url = WIKI_URL.format(urllib.parse.quote(title.replace(" ", "_"), safe=""))
            req = urllib.request.Request(url, headers={"User-Agent": UA})
            try:
                with urllib.request.urlopen(req, timeout=30) as resp:  # noqa: S310 - 固定 https ホスト
                    raw = resp.read()
            except urllib.error.URLError as e:
                # HTTPError(404=タイトル誤り/403=Cloudflare)もネットワーク断もページ名付きで報告する
                detail = getattr(e, "code", None) or getattr(e, "reason", e)
                raise FileNotFoundError(
                    f"wiki ページを取得できません({detail}): {title}"
                ) from e
            try:
                json.loads(raw)  # 妥当な JSON であることを確認してから保存する
            except json.JSONDecodeError as e:
                raise FileNotFoundError(
                    f"wiki 応答が JSON ではありません(Cloudflare ブロックの可能性): {title}"
                ) from e
            tmp = dest.with_suffix(".part")
            tmp.write_bytes(raw)
            tmp.replace(dest)
            time.sleep(FETCH_INTERVAL_SEC)
        out[slug] = dest
    return out
