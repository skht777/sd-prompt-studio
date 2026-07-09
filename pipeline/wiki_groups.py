#!/usr/bin/env python3
"""Danbooru wiki「tag group:」ページの取得と dtext パース(spec-tag-discovery §4)。

- parse_sections: dtext 本文を「見出し = グループ、[[リンク]] = メンバー」に分解する
- resolve_wiki_pages: ページ定義に従い JSON を取得し cache_dir/{slug}.json にキャッシュする
"""
from __future__ import annotations

import re

# h4#anchor. 形式のアンカーも許容する(dtext 見出し)
_HEADING_RE = re.compile(r"^h([1-6])(?:#[^.]*)?\.\s*(.*\S)\s*$")
_LINK_RE = re.compile(r"\[\[([^\]|]+)(?:\|([^\]]*))?\]\]")
# タグでないリンク(wiki 内部リンク・子グループ参照等)の接頭辞。小文字比較
_SKIP_PREFIXES = (
    "tag group:", "tag_group:", "list of", "howto:", "about:", "help:", "pool #", "http",
)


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
