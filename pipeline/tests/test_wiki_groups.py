"""wiki_groups の dtext パーステスト。"""
import pytest

import wiki_groups


def test_見出しごとにセクションへ分解しリンクをタグとして集める():
    body = (
        "h4. Hair color\n"
        "\n"
        "* [[black hair]]\n"
        "* [[Blonde hair]]\n"
        "\n"
        "h4. Hair length\n"
        "* [[long hair]]\n"
    )
    sections = wiki_groups.parse_sections(body)

    assert sections[0] == {"heading": None, "tags": []}
    assert sections[1]["heading"] == "Hair color"
    # 小文字化のみ行う(スペース/underscore の正準化は取り込み側)
    assert sections[1]["tags"] == ["black hair", "blonde hair"]
    assert sections[2] == {"heading": "Hair length", "tags": ["long hair"]}


def test_最初の見出しより前のリンクはページ直下に入る():
    sections = wiki_groups.parse_sections("[[ahoge]]\n\nh4. Etc\n* [[bald]]\n")
    assert sections[0] == {"heading": None, "tags": ["ahoge"]}


def test_パイプ付きリンクはターゲット側を採用する():
    sections = wiki_groups.parse_sections("h4. A\n* [[twin braids|twin-braid style]]\n")
    assert sections[1]["tags"] == ["twin braids"]


def test_タグでないリンクは除外される():
    body = (
        "h4. See also\n"
        "* [[tag group:hair color]]\n"
        "* [[Tag Group:eyes tags]]\n"
        "* [[howto:tag]]\n"
        "* [[list of hair styles]]\n"
        "* [[http://example.com]]\n"
        "* [[wavy hair]]\n"
    )
    sections = wiki_groups.parse_sections(body)
    assert sections[1]["tags"] == ["wavy hair"]


def test_アンカー付き見出しとリンク入り見出しを扱える():
    body = "h4#color. [[Hair color|Color]]\n* [[black hair]]\n"
    sections = wiki_groups.parse_sections(body)
    assert sections[1]["heading"] == "Color"


def test_1行に複数リンクがあってもすべて拾う():
    sections = wiki_groups.parse_sections("h5. Pair\n[[cat ears]], [[dog ears]]\n")
    assert sections[1]["tags"] == ["cat ears", "dog ears"]


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("Hair color", "hair-color"),
        ("Eyes / Pupils", "eyes-pupils"),
        ("  Mixed CASE  ", "mixed-case"),
        ("日本語のみ", "section"),  # 空になったらフォールバック
    ],
)
def test_slugifyは決定的で安定した英数字slugを返す(text, expected):
    assert wiki_groups.slugify(text) == expected
