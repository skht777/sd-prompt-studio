//! 逆分解(decompose)— 既存プロンプト文字列をスロット構造へ取り込む(M2 設計 §7)
//!
//! 本ファイルは2層で構成する:
//! - 純粋パーサ部(`parse_prompt`): トップレベルカンマ分割(括弧深度・エスケープ考慮、
//!   BREAK は区切り)→ 重み記法パース((`tag:1.2`) は数値、単層 (`tag`)/`[tag]` は 1.1/0.9 換算、
//!   ネストは乗算)→ `<lora:…>` はスキップして notes へ
//! - 統合部(decompose、Task 11): エスケープ復元 → 正準化 → 品質タグ除去 →
//!   catalog 照会による軸振り分け(フロント utils/slotRouting.ts と同一規則)

/// パース済みタグ1個。raw はエスケープを保持したままの残余文字列
/// (リテラル括弧か強調構文かの解決は catalog 照会を伴うため統合部が行う)
#[allow(dead_code)]
pub(crate) struct ParsedTag {
    pub raw: String,
    pub weight: Option<f64>,
}

/// プロンプト文字列を個別タグへ分解する(構文処理のみ。名前解決はしない)
#[allow(dead_code)]
pub(crate) fn parse_prompt(text: &str) -> (Vec<ParsedTag>, Vec<String>) {
    let mut tags = Vec::new();
    let mut notes = Vec::new();
    for segment in split_top_level(text) {
        parse_segment(&segment, 1.0, &mut tags, &mut notes);
    }
    (tags, notes)
}

/// 括弧深度 0 のカンマと単語 BREAK で分割する(\( \, はエスケープとして深度に数えない)
#[allow(dead_code)]
fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut escaped = false;
    for c in text.chars() {
        if escaped {
            current.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' => {
                current.push(c);
                escaped = true;
            }
            '(' | '[' => {
                depth += 1;
                current.push(c);
            }
            ')' | ']' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth <= 0 => parts.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    parts.push(current);
    parts
        .iter()
        .flat_map(|p| split_on_break(p))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// 単語として独立した BREAK(A1111 のチャンク区切り。大文字固定)を**深度 0 でのみ**
/// 区切りとして扱う(括弧内の BREAK は重みグループを壊さないよう保持し、
/// グループ剥がし後の再分割で処理される)
#[allow(dead_code)]
fn split_on_break(part: &str) -> Vec<String> {
    let mut groups: Vec<Vec<&str>> = vec![Vec::new()];
    let mut depth = 0i32;
    for word in part.split(' ') {
        if word == "BREAK" && depth == 0 {
            groups.push(Vec::new());
            continue;
        }
        let mut escaped = false;
        for c in word.chars() {
            if escaped {
                escaped = false;
            } else {
                match c {
                    '\\' => escaped = true,
                    '(' | '[' => depth += 1,
                    ')' | ']' => depth -= 1,
                    _ => {}
                }
            }
        }
        if let Some(last) = groups.last_mut() {
            last.push(word);
        }
    }
    groups.iter().map(|g| g.join(" ")).collect()
}

/// 1 セグメントをパースする。mul は外側から継承した重み係数
#[allow(dead_code)]
fn parse_segment(segment: &str, mul: f64, tags: &mut Vec<ParsedTag>, notes: &mut Vec<String>) {
    let seg = segment.trim();
    if seg.is_empty() {
        return;
    }
    if seg.starts_with('<') && seg.ends_with('>') {
        notes.push(format!("LoRA / 拡張構文はスキップしました: {seg}"));
        return;
    }
    // 全体を包む (…)/[…] を剥がす。(body:1.2) は数値重み(係数に乗算)、
    // 数値なしの (…) は ×1.1、[…] は ×0.9(M2 設計 §7)
    if let Some(inner) = fully_wrapped(seg, '(', ')') {
        if let Some((body, w)) = split_trailing_weight(inner) {
            parse_wrapped_body(body, mul * w, tags, notes);
        } else {
            parse_wrapped_body(inner, mul * 1.1, tags, notes);
        }
        return;
    }
    if let Some(inner) = fully_wrapped(seg, '[', ']') {
        parse_wrapped_body(inner, mul * 0.9, tags, notes);
        return;
    }
    tags.push(ParsedTag {
        raw: seg.to_string(),
        weight: normalize_parsed_weight(mul),
    });
}

/// 括弧の中身を再分割する(括弧内カンマは A1111 準拠で全タグに重みが配られる)
#[allow(dead_code)]
fn parse_wrapped_body(body: &str, mul: f64, tags: &mut Vec<ParsedTag>, notes: &mut Vec<String>) {
    for part in split_top_level(body) {
        parse_segment(&part, mul, tags, notes);
    }
}

/// seg 全体が open…close で包まれ、途中で深度 0 に戻らないときだけ中身を返す
/// ("(a) and (b)" のような部分括弧は None)
#[allow(dead_code)]
fn fully_wrapped(seg: &str, open: char, close: char) -> Option<&str> {
    if !seg.starts_with(open) || !seg.ends_with(close) {
        return None;
    }
    let mut depth = 0i32;
    let mut escaped = false;
    for (i, c) in seg.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
        } else if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 && i != seg.len() - close.len_utf8() {
                return None;
            }
        }
    }
    (depth == 0).then(|| &seg[open.len_utf8()..seg.len() - close.len_utf8()])
}

/// 末尾の「:数値」のみ重みとして解釈する("re:zero" のような非数値コロンは対象外。
/// \: はリテラルのため対象外)
#[allow(dead_code)]
fn split_trailing_weight(body: &str) -> Option<(&str, f64)> {
    let idx = body.rfind(':')?;
    if idx > 0 && body.as_bytes()[idx - 1] == b'\\' {
        return None;
    }
    let w: f64 = body[idx + 1..].trim().parse().ok()?;
    Some((&body[..idx], w))
}

/// 係数 1.0 は「重みなし」。連鎖乗算の浮動小数誤差を吸収するため小数2桁へ丸める
#[allow(dead_code)]
fn normalize_parsed_weight(mul: f64) -> Option<f64> {
    let rounded = (mul * 100.0).round() / 100.0;
    ((rounded - 1.0).abs() > 1e-9).then_some(rounded)
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn raws(text: &str) -> Vec<(String, Option<f64>)> {
        let (tags, _) = parse_prompt(text);
        tags.into_iter().map(|t| (t.raw, t.weight)).collect()
    }

    #[test]
    fn カンマとBREAKと空セグメントを区切りとして扱う() {
        assert_eq!(
            raws("1girl, BREAK, smile BREAK blue sky,, solo"),
            [
                ("1girl".to_string(), None),
                ("smile".to_string(), None),
                ("blue sky".to_string(), None),
                ("solo".to_string(), None),
            ]
        );
    }

    #[rstest]
    #[case::数値重み("(smile:0.8)", "smile", Some(0.8))]
    #[case::単層括弧は1_1("(smile)", "smile", Some(1.1))]
    #[case::単層角括弧は0_9("[smile]", "smile", Some(0.9))]
    #[case::ネストは乗算("((smile))", "smile", Some(1.21))]
    #[case::重みなし("smile", "smile", None)]
    #[case::重み1_0は素通し("(smile:1.0)", "smile", None)]
    #[case::数値でないコロンは強調扱い("(re:zero)", "re:zero", Some(1.1))]
    fn 重み記法をパースする(
        #[case] text: &str,
        #[case] raw: &str,
        #[case] weight: Option<f64>,
    ) {
        assert_eq!(raws(text), [(raw.to_string(), weight)]);
    }

    #[test]
    fn 括弧内のカンマは全タグに重みを配る() {
        // A1111 準拠: (a, b:1.2) は a と b の両方に 1.2
        assert_eq!(
            raws("(worst quality, bad quality:1.2)"),
            [
                ("worst quality".to_string(), Some(1.2)),
                ("bad quality".to_string(), Some(1.2)),
            ]
        );
    }

    #[test]
    fn 括弧内のBREAKは重みグループを壊さない() {
        // 深度0の BREAK のみ区切り。括弧内はグループ剥がし後の再分割で両タグに重みが配られる
        assert_eq!(
            raws("(smile BREAK happy:1.2)"),
            [
                ("smile".to_string(), Some(1.2)),
                ("happy".to_string(), Some(1.2)),
            ]
        );
    }

    #[test]
    fn 部分括弧のセグメントは分割せずrawのまま保持する() {
        // 全体を包まない括弧(リテラル or 強調が曖昧)は名前解決フェーズ(Task 11)が扱う
        assert_eq!(
            raws("hatsune miku (vocaloid)"),
            [("hatsune miku (vocaloid)".to_string(), None)]
        );
        // エスケープ済み括弧もパーサ段階では raw のまま
        assert_eq!(
            raws("watercolor \\(medium\\)"),
            [("watercolor \\(medium\\)".to_string(), None)]
        );
    }

    #[test]
    fn loraタグはスキップしてnotesへ載せる() {
        let (tags, notes) = parse_prompt("1girl, <lora:style:0.7:0.4>, smile");
        assert_eq!(tags.len(), 2);
        assert!(notes[0].contains("<lora:style:0.7:0.4>"));
    }

    #[test]
    fn エスケープされたカンマ括弧は区切りや深度に数えない() {
        assert_eq!(
            raws("a \\(b, c"),
            [("a \\(b".to_string(), None), ("c".to_string(), None)]
        );
    }
}
