//! 逆分解(decompose)— 既存プロンプト文字列をスロット構造へ取り込む(M2 設計 §7)
//!
//! 本ファイルは2層で構成する:
//! - 純粋パーサ部(`parse_prompt`): トップレベルカンマ分割(括弧深度・エスケープ考慮、
//!   BREAK は区切り)→ 重み記法パース((`tag:1.2`) は数値、単層 (`tag`)/`[tag]` は 1.1/0.9 換算、
//!   ネストは乗算)→ `<lora:…>` はスキップして notes へ
//! - 統合部(decompose、Task 11): エスケープ復元 → 正準化 → 品質タグ除去 →
//!   catalog 照会による軸振り分け(フロント utils/slotRouting.ts と同一規則)

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use crate::services::catalog::{Catalog, CatalogError, TagRouteInfo};
use crate::services::presets::{ModelPreset, SlotSeeds};
use crate::services::rules::RuleSet;
use crate::services::tag_text::{canonical_name, split_tags, strip_weight_syntax};
use crate::services::validate::{Warning, WarningTarget};

/// 取り込み結果のタグ(name は正準名)
#[derive(Debug, Serialize)]
pub struct SlotTagOut {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
}

/// decompose の結果。BTreeMap で軸の出力順を決定論化する
/// - notes: 情報通知(lora スキップ・品質除去)
/// - warnings: escape ルール(spec §6 の検出面 — 自動修正しつつ構造化 Warning で通知、fix なし)
#[derive(Debug, Serialize)]
pub struct DecomposeOutcome {
    pub slots: BTreeMap<String, Vec<SlotTagOut>>,
    pub notes: Vec<String>,
    pub warnings: Vec<Warning>,
}

pub struct DecomposeContext<'a> {
    pub preset: &'a ModelPreset,
    pub aliases: &'a HashMap<String, String>,
    pub seeds: &'a SlotSeeds,
    pub rules: &'a RuleSet,
}

/// パース済みタグ1個。raw はエスケープを保持したままの残余文字列
/// (リテラル括弧か強調構文かの解決は catalog 照会を伴うため統合部が行う)
pub(crate) struct ParsedTag {
    pub raw: String,
    pub weight: Option<f64>,
}

/// プロンプト文字列を個別タグへ分解する(構文処理のみ。名前解決はしない)
pub(crate) fn parse_prompt(text: &str) -> (Vec<ParsedTag>, Vec<String>) {
    let mut tags = Vec::new();
    let mut notes = Vec::new();
    for segment in split_top_level(text) {
        parse_segment(&segment, 1.0, &mut tags, &mut notes);
    }
    (tags, notes)
}

/// 括弧深度 0 のカンマと単語 BREAK で分割する(\( \, はエスケープとして深度に数えない)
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
fn parse_wrapped_body(body: &str, mul: f64, tags: &mut Vec<ParsedTag>, notes: &mut Vec<String>) {
    for part in split_top_level(body) {
        parse_segment(&part, mul, tags, notes);
    }
}

/// seg 全体が open…close で包まれ、途中で深度 0 に戻らないときだけ中身を返す
/// ("(a) and (b)" のような部分括弧は None)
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
fn split_trailing_weight(body: &str) -> Option<(&str, f64)> {
    let idx = body.rfind(':')?;
    if idx > 0 && body.as_bytes()[idx - 1] == b'\\' {
        return None;
    }
    let w: f64 = body[idx + 1..].trim().parse().ok()?;
    Some((&body[..idx], w))
}

/// 係数 1.0 は「重みなし」。連鎖乗算の浮動小数誤差を吸収するため小数2桁へ丸める
fn normalize_parsed_weight(mul: f64) -> Option<f64> {
    let rounded = (mul * 100.0).round() / 100.0;
    ((rounded - 1.0).abs() > 1e-9).then_some(rounded)
}

/// プロンプト文字列をスロット構造へ逆分解する(catalog 照会を伴う — ルーターは
/// `spawn_blocking` で呼ぶこと)
pub fn decompose(
    text: &str,
    catalog: &Catalog,
    ctx: &DecomposeContext<'_>,
) -> Result<DecomposeOutcome, CatalogError> {
    // 名前候補: リテラル解釈(エスケープだけ剥がす)と強調剥がし解釈の両方を正準化して照会
    struct Candidate {
        literal: String,
        stripped: String,
        ambiguous: bool,
        weight: Option<f64>,
    }

    let (parsed, mut notes) = parse_prompt(text);
    let candidates: Vec<Candidate> = parsed
        .into_iter()
        .map(|p| Candidate {
            literal: canonical_name(&unescape(&p.raw), ctx.aliases),
            stripped: canonical_name(&strip_weight_syntax(&p.raw), ctx.aliases),
            ambiguous: has_unescaped_paren(&p.raw),
            weight: p.weight,
        })
        .collect();

    let mut query_names: Vec<String> = Vec::new();
    for c in &candidates {
        query_names.push(c.literal.clone());
        if c.ambiguous {
            query_names.push(c.stripped.clone());
        }
    }
    query_names.sort();
    query_names.dedup();
    let lookup = catalog.lookup_axes(&query_names)?;

    let quality: HashSet<String> = split_tags(&ctx.preset.quality_tags)
        .iter()
        .map(|n| canonical_name(n, ctx.aliases))
        .collect();

    let mut seen: HashSet<String> = HashSet::new();
    let mut slots: BTreeMap<String, Vec<SlotTagOut>> = BTreeMap::new();
    let mut warnings: Vec<Warning> = Vec::new();
    for c in candidates {
        // 未エスケープ括弧: リテラルとしてカタログに実在する場合のみ括弧込みのタグと解釈
        // (escape ルールの検出面。それ以外は A1111 同様に強調構文として剥がす)
        let (name, escape_restored) = if !c.ambiguous {
            (c.literal, false)
        } else if lookup.contains_key(&c.literal) {
            (c.literal, true)
        } else {
            (c.stripped, false)
        };
        if name.is_empty() || !seen.insert(name.clone()) {
            continue;
        }
        if quality.contains(&name) {
            notes.push(format!(
                "品質タグを除去しました(プリセットが自動付与): {name}"
            ));
            continue;
        }
        let axis = route_slot(ctx.seeds, &name, lookup.get(&name));
        if escape_restored {
            // escape ルール(spec-product §3.4): 取り込み時に自動修正しつつ警告で通知。
            // 修正は適用済みのため fix は持たない
            warnings.push(Warning {
                rule: "escape".to_string(),
                severity: ctx.rules.escape.severity,
                message: format!(
                    "未エスケープの括弧をタグ名として解釈しました: {name}(\\( エスケープを推奨)"
                ),
                targets: vec![WarningTarget {
                    axis: axis.to_string(),
                    tag: name.clone(),
                }],
                fix: None,
            });
        }
        slots.entry(axis.to_string()).or_default().push(SlotTagOut {
            name,
            weight: c.weight,
        });
    }
    Ok(DecomposeOutcome {
        slots,
        notes,
        warnings,
    })
}

/// カタログの axis/category からスロット軸を決める。
/// frontend/src/utils/slotRouting.ts の `routeTag` と同一規則を保つこと
/// (変更時は両方と、対応する突合ケース表テストも更新する)
fn route_slot(seeds: &SlotSeeds, name: &str, info: Option<&TagRouteInfo>) -> &'static str {
    if seeds.subject.iter().any(|s| s == name) {
        return "subject";
    }
    if seeds.rating.iter().any(|s| s == name) {
        return "rating";
    }
    let Some(info) = info else {
        return "other";
    };
    if info.category == 4 || info.category == 3 {
        return "character";
    }
    if info.category == 1 {
        return "style";
    }
    match info.axis.as_deref() {
        Some("appearance") => "appearance",
        Some("expression") => "expression",
        Some("attire") => "attire",
        Some("activity") => "activity",
        Some("nsfw_act") => "nsfw_act",
        Some("framing") => "framing",
        Some("location") => "location",
        Some("time_weather") => "time_weather",
        // other_content(カタログ側の名称)・軸未分類は other へ
        _ => "other",
    }
}

/// \x → x のアンエスケープ(未エスケープの括弧はそのまま残す)
fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut escaped = false;
    for c in raw.chars() {
        if escaped {
            out.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else {
            out.push(c);
        }
    }
    out
}

/// 未エスケープの括弧を含むか(リテラル/強調の曖昧性判定)
fn has_unescaped_paren(raw: &str) -> bool {
    let mut escaped = false;
    for c in raw.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if matches!(c, '(' | ')' | '[' | ']') {
            return true;
        }
    }
    false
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

    #[test]
    fn 途中で深度0に戻る括弧は全包みでない() {
        assert_eq!(raws("(a)(b)"), [("(a)(b)".to_string(), None)]);
    }

    // ---- 統合部(catalog 照会を伴う)----

    use std::path::Path;

    use crate::services::catalog::{Catalog, TagRouteInfo};
    use crate::services::presets::{GenParams, ModelPreset, QualityPosition, SlotSeeds};
    use crate::test_support::build_test_catalog;

    fn test_preset() -> ModelPreset {
        ModelPreset {
            id: "test".into(),
            arch: "illustrious".into(),
            name: "Test".into(),
            slot_order: [
                "subject",
                "character",
                "rating",
                "appearance",
                "expression",
                "attire",
                "activity",
                "nsfw_act",
                "framing",
                "location",
                "time_weather",
                "style",
                "quality",
            ]
            .iter()
            .map(ToString::to_string)
            .collect(),
            quality_tags: "masterpiece, best quality".into(),
            quality_position: QualityPosition::Tail,
            negative_preset: "lowres".into(),
            year_tags: vec![],
            gen_params: GenParams {
                cfg: "4".into(),
                steps: "28".into(),
                sampler: "euler".into(),
                notes: String::new(),
            },
            emphasis_policy: "conservative".into(),
            tag_format: "danbooru".into(),
        }
    }

    fn real_slot_seeds() -> SlotSeeds {
        SlotSeeds::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/slots")).unwrap()
    }

    fn run(text: &str) -> DecomposeOutcome {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);
        let aliases = catalog.load_aliases().unwrap();
        let preset = test_preset();
        let seeds = real_slot_seeds();
        let rules = crate::services::rules::RuleSet::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/rules"),
        )
        .unwrap();
        decompose(
            text,
            &catalog,
            &DecomposeContext {
                preset: &preset,
                aliases: &aliases,
                seeds: &seeds,
                rules: &rules,
            },
        )
        .unwrap()
    }

    fn slot_names(out: &DecomposeOutcome, axis: &str) -> Vec<String> {
        out.slots
            .get(axis)
            .map(|v| v.iter().map(|t| t.name.clone()).collect())
            .unwrap_or_default()
    }

    #[test]
    fn 正準化と軸振り分けでスロット構造にする() {
        let out = run("1girl, seifuku, (smile:0.8), classroom, wlop, hatsune miku");
        assert_eq!(slot_names(&out, "subject"), ["1girl"]);
        assert_eq!(slot_names(&out, "attire"), ["school uniform"]); // エイリアス正準化
        assert_eq!(slot_names(&out, "expression"), ["smile"]);
        assert_eq!(out.slots["expression"][0].weight, Some(0.8));
        assert_eq!(slot_names(&out, "location"), ["classroom"]);
        assert_eq!(slot_names(&out, "style"), ["wlop"]); // category 1 → style
        assert_eq!(slot_names(&out, "character"), ["hatsune miku"]); // category 4 → character
    }

    #[test]
    fn プリセット品質タグは除去してnotesで通知する() {
        let out = run("masterpiece, 1girl");
        assert!(slot_names(&out, "other").is_empty());
        assert!(
            !out.slots
                .values()
                .flatten()
                .any(|t| t.name == "masterpiece")
        );
        assert!(out.notes.iter().any(|n| n.contains("品質タグを除去")));
    }

    #[test]
    fn ratingシード語はratingスロットへ入る() {
        let out = run("general, 1girl");
        assert_eq!(slot_names(&out, "rating"), ["general"]);
    }

    #[test]
    fn カタログ未知のタグはotherへ入る() {
        let out = run("totally unknown tag");
        assert_eq!(slot_names(&out, "other"), ["totally unknown tag"]);
    }

    #[test]
    fn 重複タグは先勝ちで除去される() {
        let out = run("smile, (smile:1.2), seifuku, school uniform");
        assert_eq!(slot_names(&out, "expression"), ["smile"]);
        assert_eq!(out.slots["expression"][0].weight, None);
        assert_eq!(slot_names(&out, "attire"), ["school uniform"]);
    }

    #[test]
    fn 未エスケープ括弧はカタログ実在時のみリテラル復元しescape警告で通知する() {
        // "watercolor (medium)" はカタログに実在 → リテラル解釈 + escape 警告(spec §6 正例)
        let out = run("watercolor (medium)");
        assert_eq!(slot_names(&out, "other"), ["watercolor (medium)"]);
        let w = out.warnings.iter().find(|w| w.rule == "escape").unwrap();
        assert_eq!(w.targets[0].axis, "other");
        assert_eq!(w.targets[0].tag, "watercolor (medium)");
        // 取り込み時に自動修正済みのため fix は持たない
        assert!(w.fix.is_none());
    }

    #[test]
    fn 未エスケープ括弧がカタログに無ければ強調構文として剥がす() {
        // A1111 の実機挙動に忠実: (bar) は強調としてタグ名から消える(spec §6 負例)
        let out = run("foo (bar)");
        assert_eq!(slot_names(&out, "other"), ["foo bar"]);
        assert!(out.warnings.is_empty());
    }

    #[test]
    fn エスケープ済み括弧はそのままリテラルとして扱い警告を出さない() {
        let out = run("watercolor \\(medium\\)");
        assert_eq!(slot_names(&out, "other"), ["watercolor (medium)"]);
        assert!(out.warnings.is_empty());
    }

    #[test]
    fn 部分エスケープ混在はエスケープ分をリテラル維持し未エスケープ分を判定する() {
        // \( はリテラル、後半の ) は未エスケープ → ambiguous 扱いで強調剥がし側の分岐に入る
        let out = run("foo \\(bar)");
        assert_eq!(slot_names(&out, "other"), ["foo (bar"]);
    }

    /// frontend/tests/utils/slotRouting.test.ts の突合ケースと同一の表。
    /// 片方を変えたらもう片方も変えること(Rust/TS 二重管理の同期担保。M2 設計 §7)
    #[rstest]
    #[case("1girl", None, 0, "subject")]
    #[case("general", None, 0, "rating")]
    #[case("hatsune miku", None, 4, "character")]
    #[case("some copyright", None, 3, "character")]
    #[case("wlop", None, 1, "style")]
    #[case("smile", Some("expression"), 0, "expression")]
    #[case("holding book", Some("other_content"), 0, "other")]
    #[case("mystery tag", None, 0, "other")]
    fn route_slotはフロントのrouteTagと同一規則(
        #[case] name: &str,
        #[case] axis: Option<&str>,
        #[case] category: i64,
        #[case] expected: &str,
    ) {
        let seeds = real_slot_seeds();
        let info = TagRouteInfo {
            axis: axis.map(ToString::to_string),
            category,
        };
        assert_eq!(route_slot(&seeds, name, Some(&info)), expected);
    }
}
