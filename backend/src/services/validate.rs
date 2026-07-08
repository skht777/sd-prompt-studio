//! 検証エンジン(validate)— compose レスポンスの warnings[] を生成する純粋関数(M2 設計 §6)
//!
//! - 入力: 正準化済みボード(CanonicalBoard)+ 直列化結果(ComposeOutput)+ ルール辞書
//! - 存在・一致の判定は正準名で行い、Warning の targets はリクエスト時の表記(source)で返す
//!   (フロントの slotStore はユーザー入力の表記のまま保持しており、fix はその表記で適用する)
//! - fix は機械適用可能な 3 アクションのみ: `remove_tags` / `replace_tag` / `choose_remove`
//! - token-overflow / quality-cut は出力先プロファイルが切り捨て系のとき error に昇格する
//! - 警告は severity(error → warning → info)の安定ソートで返す(同 severity 内はルール実行順)

use std::collections::HashSet;

use serde::Serialize;

use crate::services::catalog::TagVocabulary;
use crate::services::compose::{CanonicalBoard, CanonicalTag, ComposeOutput, ordered_entries};
use crate::services::presets::{ModelPreset, QualityPosition, SlotSeeds};
use crate::services::rules::{RuleSet, Severity};
use crate::services::tag_text::{CHUNK_SIZE, split_tags};

/// 出力先プロファイル(spec-product §2.4)。a1111 / comfyui はチャンク連結系、truncate は切り捨て系
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    A1111,
    Comfyui,
    Truncate,
}

impl Profile {
    /// リクエスト文字列のパース。不明値は None(ルーターが 400 unknown-profile を返す)
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "a1111" => Some(Self::A1111),
            "comfyui" => Some(Self::Comfyui),
            "truncate" => Some(Self::Truncate),
            _ => None,
        }
    }

    fn is_truncating(self) -> bool {
        matches!(self, Self::Truncate)
    }
}

#[derive(Debug, Serialize)]
pub struct WarningTarget {
    pub axis: String,
    pub tag: String,
}

#[derive(Debug, Serialize)]
pub struct ReplacementTag {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
}

/// ワンクリック修正アクション(フロントが slotStore に適用して再 compose する)
#[derive(Debug, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Fix {
    RemoveTags {
        targets: Vec<WarningTarget>,
    },
    ReplaceTag {
        target: WarningTarget,
        to: ReplacementTag,
    },
    ChooseRemove {
        options: Vec<WarningTarget>,
    },
}

#[derive(Debug, Serialize)]
pub struct Warning {
    pub rule: String,
    pub severity: Severity,
    pub message: String,
    pub targets: Vec<WarningTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
}

pub struct ValidateContext<'a> {
    pub preset: &'a ModelPreset,
    pub rules: &'a RuleSet,
    pub vocabulary: &'a TagVocabulary,
    pub seeds: &'a SlotSeeds,
    pub profile: Profile,
}

/// 全ルールを評価して警告リストを返す
#[must_use]
pub fn validate(
    board: &CanonicalBoard,
    output: &ComposeOutput,
    ctx: &ValidateContext<'_>,
) -> Vec<Warning> {
    let mut warnings = Vec::new();
    check_dialect_mix(board, ctx, &mut warnings);
    check_unknown_tag(board, ctx, &mut warnings);
    check_conflict(board, ctx, &mut warnings);
    check_negative_form(board, ctx, &mut warnings);
    check_quality_position(board, ctx, &mut warnings);
    check_expression_overload(board, ctx, &mut warnings);
    check_expression_incoherent(board, ctx, &mut warnings);
    check_overweight(board, ctx, &mut warnings);
    check_neg_overload(board, ctx, &mut warnings);
    check_token_overflow(output, ctx, &mut warnings);
    check_quality_cut(board, output, ctx, &mut warnings);
    check_chunk_straddle(board, output, ctx, &mut warnings);
    warnings.sort_by_key(|w| severity_rank(w.severity));
    warnings
}

/// Warning の targets はリクエスト時の表記(source)で返す(Global Constraints #4)
fn target(tag: &CanonicalTag) -> WarningTarget {
    WarningTarget {
        axis: tag.axis.clone(),
        tag: tag.source.clone(),
    }
}

fn severity_rank(s: Severity) -> u8 {
    match s {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
    }
}

/// 切り捨て系プロファイルでは超過が実害(後半無視)になるため error へ昇格する
fn escalate_for_profile(base: Severity, profile: Profile) -> Severity {
    if profile.is_truncating() {
        Severity::Error
    } else {
        base
    }
}

// token-overflow: 直列化結果が 75 トークンを超えた(spec-product §2.4, §3.4)
fn check_token_overflow(output: &ComposeOutput, ctx: &ValidateContext<'_>, out: &mut Vec<Warning>) {
    if output.tokens.total <= CHUNK_SIZE {
        return;
    }
    out.push(Warning {
        rule: "token-overflow".to_string(),
        severity: escalate_for_profile(ctx.rules.token_overflow.severity, ctx.profile),
        message: format!(
            "プロンプトが75トークンを超えています({} トークン)。75切り捨て系の環境では後半が無視されます",
            output.tokens.total
        ),
        targets: vec![],
        fix: None,
    });
}

// quality-cut: tail 配置の品質タグ先頭が第2チャンク以降に落ちた(head 配置は先頭のため対象外。
// 境界を跨いだだけの場合は chunk-straddle が扱う)
fn check_quality_cut(
    board: &CanonicalBoard,
    output: &ComposeOutput,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
    if board.quality.is_empty()
        || !matches!(
            ctx.preset.quality_position,
            QualityPosition::Tail | QualityPosition::Both
        )
    {
        return;
    }
    let per_tag = &output.tokens.per_tag;
    let tail_len = board.quality.len();
    if per_tag.len() < tail_len {
        return;
    }
    // per_tag 末尾 tail_len 個 = tail 品質ブロック(ordered_entries と同順の契約)。
    // その先頭トークン位置が 75 以上なら品質ブロック全体が第2チャンク以降にある
    let start: usize = per_tag[..per_tag.len() - tail_len]
        .iter()
        .map(|p| p.count)
        .sum();
    if start < CHUNK_SIZE {
        return;
    }
    out.push(Warning {
        rule: "quality-cut".to_string(),
        severity: escalate_for_profile(ctx.rules.quality_cut.severity, ctx.profile),
        message: format!(
            "品質タグが第{}チャンクに落ちています(切り捨て系環境では品質タグが機能しません)。コンテンツタグの削減を検討してください",
            start / CHUNK_SIZE + 1
        ),
        targets: vec![],
        fix: None,
    });
}

// chunk-straddle: per_tag の prefix 差分コストから各タグのトークン区間を計算し、75境界跨ぎを検出
fn check_chunk_straddle(
    board: &CanonicalBoard,
    output: &ComposeOutput,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
    let ordered = ordered_entries(board, ctx.preset);
    let mut cursor = 0usize;
    let mut targets = Vec::new();
    let mut names = Vec::new();
    for (entry, per) in ordered.iter().zip(&output.tokens.per_tag) {
        let start = cursor;
        cursor += per.count;
        if per.count == 0 {
            continue;
        }
        if start / CHUNK_SIZE != (cursor - 1) / CHUNK_SIZE {
            targets.push(WarningTarget {
                axis: entry.axis.to_string(),
                tag: entry.source.to_string(),
            });
            names.push(entry.name.to_string());
        }
    }
    if targets.is_empty() {
        return;
    }
    out.push(Warning {
        rule: "chunk-straddle".to_string(),
        severity: ctx.rules.chunk_straddle.severity,
        message: format!(
            "75トークン境界を跨いで分断されるタグがあります: {}",
            names.join(", ")
        ),
        targets,
        fix: None,
    });
}

// dialect-mix: Pony 系方言マーカー × 対象アーキテクチャ(ポジ・ネガ両方を対象)
fn check_dialect_mix(board: &CanonicalBoard, ctx: &ValidateContext<'_>, out: &mut Vec<Warning>) {
    let rule = &ctx.rules.dialect_mix;
    if !rule.applies_to_arch.contains(&ctx.preset.arch) {
        return;
    }
    let markers: HashSet<&str> = rule.markers.iter().map(String::as_str).collect();
    let matched: Vec<&CanonicalTag> = board
        .content
        .iter()
        .chain(&board.negative)
        .filter(|t| markers.contains(t.name.as_str()))
        .collect();
    if matched.is_empty() {
        return;
    }
    let names: Vec<&str> = matched.iter().map(|t| t.name.as_str()).collect();
    out.push(Warning {
        rule: "dialect-mix".to_string(),
        severity: rule.severity,
        message: format!(
            "Pony 系の方言タグは {} 系モデルでは機能しません: {}",
            ctx.preset.arch,
            names.join(", ")
        ),
        targets: matched.iter().map(|t| target(t)).collect(),
        fix: Some(Fix::RemoveTags {
            targets: matched.iter().map(|t| target(t)).collect(),
        }),
    });
}

// unknown-tag: catalog 語彙に存在しない正準名。静的シード(subject/rating)・品質語彙は判定対象外
// (Rust側)。プリセットの year_tags は「カタログ外だが学習済みの語」のため除外する(M2 設計 §6。
// year 系・品質系タグは pipeline の除外分類で catalog に入らないことを実カタログで確認済み)。
// catalog 縮退時(語彙が空)は全タグ未知の誤爆になるため発火しない
fn check_unknown_tag(board: &CanonicalBoard, ctx: &ValidateContext<'_>, out: &mut Vec<Warning>) {
    if ctx.vocabulary.names.is_empty() {
        return;
    }
    let exempt: HashSet<&str> = ctx
        .seeds
        .subject
        .iter()
        .chain(&ctx.seeds.rating)
        .chain(&board.quality)
        .chain(&ctx.rules.quality_position.vocab)
        .chain(&ctx.preset.year_tags)
        .map(String::as_str)
        .collect();
    let mut reported: HashSet<&str> = HashSet::new();
    for t in board.content.iter().chain(&board.negative) {
        if exempt.contains(t.name.as_str())
            || ctx.vocabulary.names.contains(&t.name)
            || !reported.insert(t.name.as_str())
        {
            continue;
        }
        // 近傍候補: エイリアス解決は正準化で済んでいるため、前方一致の人気順上位3件を出す
        let candidates: Vec<&str> = ctx
            .vocabulary
            .by_popularity
            .iter()
            .filter(|n| n.starts_with(&t.name))
            .take(3)
            .map(String::as_str)
            .collect();
        let message = if candidates.is_empty() {
            format!("「{}」はカタログに存在しないタグです", t.source)
        } else {
            format!(
                "「{}」はカタログに存在しないタグです(候補: {})",
                t.source,
                candidates.join(", ")
            )
        };
        out.push(Warning {
            rule: "unknown-tag".to_string(),
            severity: ctx.rules.unknown_tag.severity,
            message,
            targets: vec![target(t)],
            fix: None,
        });
    }
}

// conflict: 矛盾ペア(辞書)= warning。同一軸内の語包含(smile ⊂ light smile)は info
// (知見の両面性「重ねは安定化の一手」⇔「過積載は逆効果」を尊重。M2 設計 §6)
fn check_conflict(board: &CanonicalBoard, ctx: &ValidateContext<'_>, out: &mut Vec<Warning>) {
    for (a, b) in &ctx.rules.conflict.pairs {
        let ta = board.content.iter().find(|t| t.name == *a);
        let tb = board.content.iter().find(|t| t.name == *b);
        let (Some(ta), Some(tb)) = (ta, tb) else {
            continue;
        };
        out.push(Warning {
            rule: "conflict".to_string(),
            severity: ctx.rules.conflict.severity,
            message: format!("「{a}」と「{b}」は矛盾する可能性があります"),
            targets: vec![target(ta), target(tb)],
            fix: Some(Fix::ChooseRemove {
                options: vec![target(ta), target(tb)],
            }),
        });
    }
    for (i, t1) in board.content.iter().enumerate() {
        for t2 in &board.content[i + 1..] {
            if t1.axis != t2.axis || t1.name == t2.name {
                continue;
            }
            let (short, long) = if t1.name.len() <= t2.name.len() {
                (t1, t2)
            } else {
                (t2, t1)
            };
            if !word_contains(&long.name, &short.name) {
                continue;
            }
            out.push(Warning {
                rule: "conflict".to_string(),
                severity: Severity::Info,
                message: format!(
                    "「{}」は「{}」に含まれる表現です(重ねは安定化にもなりますが過積載に注意)",
                    short.name, long.name
                ),
                targets: vec![target(short), target(long)],
                fix: Some(Fix::ChooseRemove {
                    options: vec![target(short), target(long)],
                }),
            });
        }
    }
}

/// 語境界での包含判定("smile" ⊂ "light smile"、"cat" ⊄ "catgirl")
fn word_contains(haystack: &str, needle: &str) -> bool {
    format!(" {haystack} ").contains(&format!(" {needle} "))
}

// negative-form: 否定形表現の検出と肯定形タグへの置換提案(コンテンツスロットのみ対象)
fn check_negative_form(board: &CanonicalBoard, ctx: &ValidateContext<'_>, out: &mut Vec<Warning>) {
    for t in &board.content {
        let Some(to) = ctx.rules.negative_form.replacements.get(&t.name) else {
            continue;
        };
        out.push(Warning {
            rule: "negative-form".to_string(),
            severity: ctx.rules.negative_form.severity,
            message: format!(
                "「{}」は否定形の表現です。「{to}」への置換を推奨します",
                t.source
            ),
            targets: vec![target(t)],
            fix: Some(Fix::ReplaceTag {
                target: target(t),
                to: ReplacementTag {
                    name: to.clone(),
                    weight: t.weight,
                },
            }),
        });
    }
}

// quality-position: 品質語彙のスロット手動投入(品質タグはプリセットが自動配置するため削除を提案)
fn check_quality_position(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
    let vocab: HashSet<&str> = ctx
        .rules
        .quality_position
        .vocab
        .iter()
        .map(String::as_str)
        .collect();
    let matched: Vec<&CanonicalTag> = board
        .content
        .iter()
        .filter(|t| vocab.contains(t.name.as_str()))
        .collect();
    if matched.is_empty() {
        return;
    }
    let names: Vec<&str> = matched.iter().map(|t| t.source.as_str()).collect();
    out.push(Warning {
        rule: "quality-position".to_string(),
        severity: ctx.rules.quality_position.severity,
        message: format!(
            "品質タグはプリセットが自動配置します(手動追加分は削除を推奨): {}",
            names.join(", ")
        ),
        targets: matched.iter().map(|t| target(t)).collect(),
        fix: Some(Fix::RemoveTags {
            targets: matched.iter().map(|t| target(t)).collect(),
        }),
    });
}

// expression-overload: expression 軸のタグ過積載(平均化して逆効果 — M3 設計 §2)
fn check_expression_overload(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
    let count = board
        .content
        .iter()
        .filter(|t| t.axis == "expression")
        .count();
    let max = ctx.rules.expression_overload.max_tags;
    if count <= max {
        return;
    }
    out.push(Warning {
        rule: "expression-overload".to_string(),
        severity: ctx.rules.expression_overload.severity,
        message: format!(
            "表情タグが {count} 個あります({max} 個を超えると平均化して逆効果になります)"
        ),
        targets: vec![],
        fix: None,
    });
}

// expression-incoherent: 開目系+開口系の同居(expression 軸内のみ。M3 設計 §2)
fn check_expression_incoherent(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
    for (a, b) in &ctx.rules.expression_incoherent.pairs {
        let ta = board
            .content
            .iter()
            .find(|t| t.axis == "expression" && t.name == *a);
        let tb = board
            .content
            .iter()
            .find(|t| t.axis == "expression" && t.name == *b);
        let (Some(ta), Some(tb)) = (ta, tb) else {
            continue;
        };
        out.push(Warning {
            rule: "expression-incoherent".to_string(),
            severity: ctx.rules.expression_incoherent.severity,
            message: format!("「{a}」と「{b}」は破綻しやすい組み合わせです(開目+開口)"),
            targets: vec![target(ta), target(tb)],
            fix: Some(Fix::ChooseRemove {
                options: vec![target(ta), target(tb)],
            }),
        });
    }
}

// overweight: 重み > max_weight(Deep Fried の恐れ)。fix は上限値への減衰提案
fn check_overweight(board: &CanonicalBoard, ctx: &ValidateContext<'_>, out: &mut Vec<Warning>) {
    let max = ctx.rules.overweight.max_weight;
    for t in board.content.iter().chain(&board.negative) {
        let Some(w) = t.weight else {
            continue;
        };
        if w <= max + 1e-9 {
            continue;
        }
        out.push(Warning {
            rule: "overweight".to_string(),
            severity: ctx.rules.overweight.severity,
            message: format!(
                "「{}」の重み {w} は {max} を超えています(Deep Fried の恐れ)",
                t.source
            ),
            targets: vec![target(t)],
            fix: Some(Fix::ReplaceTag {
                target: target(t),
                to: ReplacementTag {
                    name: t.source.clone(),
                    weight: Some(max),
                },
            }),
        });
    }
}

// neg-overload: ネガ語数(プリセット文字列の分解数 + ユーザー分)の超過
fn check_neg_overload(board: &CanonicalBoard, ctx: &ValidateContext<'_>, out: &mut Vec<Warning>) {
    let count = split_tags(&ctx.preset.negative_preset).len()
        + board.negative.iter().filter(|t| t.included).count();
    let max = ctx.rules.neg_overload.max_tags;
    if count <= max {
        return;
    }
    out.push(Warning {
        rule: "neg-overload".to_string(),
        severity: ctx.rules.neg_overload.severity,
        message: format!("ネガティブが {count} 語あります({max} 語を超えると画が固く暗くなります)"),
        targets: vec![],
        fix: None,
    });
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::LazyLock;

    use rstest::rstest;

    use crate::services::compose::{
        ComposeContext, ComposeOutput, SlotTagIn, canonicalize, serialize_board,
    };
    use crate::services::presets::{GenParams, ModelPreset, QualityPosition, SlotSeeds};
    use crate::services::rules::RuleSet;
    use crate::services::tag_text::{PerTag, TokenInfo};

    use super::*;

    static PRESET: LazyLock<ModelPreset> = LazyLock::new(|| ModelPreset {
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
        negative_preset: "lowres, bad anatomy".into(),
        year_tags: ["newest", "recent", "mid", "early", "oldest"]
            .iter()
            .map(ToString::to_string)
            .collect(),
        gen_params: GenParams {
            cfg: "4".into(),
            steps: "28".into(),
            sampler: "euler".into(),
            notes: String::new(),
        },
        emphasis_policy: "conservative".into(),
        tag_format: "danbooru".into(),
    });
    static ALIASES: LazyLock<HashMap<String, String>> = LazyLock::new(HashMap::new);
    // ルールは実 seeds を使う(コミット済み辞書の値そのものを検証対象にする)
    static RULES: LazyLock<RuleSet> = LazyLock::new(|| {
        RuleSet::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/rules")).unwrap()
    });
    static SEEDS: LazyLock<SlotSeeds> = LazyLock::new(|| {
        SlotSeeds::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/slots")).unwrap()
    });
    static VOCAB: LazyLock<TagVocabulary> = LazyLock::new(|| {
        let names = [
            "smile",
            "light smile",
            "day",
            "night",
            "school uniform",
            "school swimsuit",
            "1girl",
            "no humans",
            "nude",
            "^_^",
        ];
        TagVocabulary {
            names: names.iter().map(ToString::to_string).collect(),
            by_popularity: names.iter().map(ToString::to_string).collect(),
        }
    });

    fn compose_ctx() -> ComposeContext<'static> {
        ComposeContext {
            preset: &PRESET,
            aliases: &ALIASES,
        }
    }

    fn vctx(profile: Profile) -> ValidateContext<'static> {
        ValidateContext {
            preset: &PRESET,
            rules: &RULES,
            vocabulary: &VOCAB,
            seeds: &SEEDS,
            profile,
        }
    }

    /// (axis, name, weight) の列から正準化済みボードを作る
    fn board(entries: &[(&str, &str, Option<f64>)]) -> CanonicalBoard {
        let mut slots: HashMap<String, Vec<SlotTagIn>> = HashMap::new();
        for (axis, name, weight) in entries {
            slots
                .entry((*axis).to_string())
                .or_default()
                .push(SlotTagIn {
                    name: (*name).to_string(),
                    weight: *weight,
                });
        }
        canonicalize(&slots, &compose_ctx()).unwrap()
    }

    fn real_output(b: &CanonicalBoard) -> ComposeOutput {
        serialize_board(b, &compose_ctx())
    }

    /// `per_tag` を合成値で構築した ComposeOutput(トークン境界の厳密検証用。
    /// 実トークナイザの BPE 境界に依存させない — 実出力との整合は Task 9 のスナップショットが担保)
    fn synthetic_output(base: &CanonicalBoard, counts: &[usize]) -> ComposeOutput {
        let mut out = real_output(base);
        let names: Vec<String> = out.tokens.per_tag.iter().map(|p| p.tag.clone()).collect();
        assert_eq!(names.len(), counts.len(), "counts は per_tag と同数を渡す");
        out.tokens = TokenInfo {
            total: counts.iter().sum(),
            per_tag: names
                .iter()
                .zip(counts)
                .map(|(tag, count)| PerTag {
                    tag: tag.clone(),
                    count: *count,
                })
                .collect(),
            chunks: vec![],
        };
        out
    }

    fn rules_of(warnings: &[Warning]) -> Vec<&str> {
        warnings.iter().map(|w| w.rule.as_str()).collect()
    }

    #[rstest]
    #[case::正例_76トークンで発火(76, true)]
    #[case::負例_75トークンちょうどは発火しない(75, false)]
    fn token_overflowは75超過で発火する(#[case] total: usize, #[case] fires: bool) {
        // smile(1) + 品質2語で per_tag 3 エントリ。合計が total になるよう先頭に集約
        let b = board(&[("expression", "smile", None)]);
        let out = synthetic_output(&b, &[total - 4, 2, 2]);
        let warnings = validate(&b, &out, &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"token-overflow"), fires);
        if fires {
            let w = warnings
                .iter()
                .find(|w| w.rule == "token-overflow")
                .unwrap();
            assert_eq!(w.severity, Severity::Warning);
            assert!(w.message.contains("76"));
            assert!(w.fix.is_none());
        }
    }

    #[test]
    fn token_overflowは切り捨てプロファイルでerrorに昇格する() {
        let b = board(&[("expression", "smile", None)]);
        let out = synthetic_output(&b, &[80, 2, 2]);
        let warnings = validate(&b, &out, &vctx(Profile::Truncate));
        let w = warnings
            .iter()
            .find(|w| w.rule == "token-overflow")
            .unwrap();
        assert_eq!(w.severity, Severity::Error);
        // comfyui は連結系のため warning のまま
        let warnings = validate(&b, &out, &vctx(Profile::Comfyui));
        let w = warnings
            .iter()
            .find(|w| w.rule == "token-overflow")
            .unwrap();
        assert_eq!(w.severity, Severity::Warning);
    }

    #[rstest]
    #[case::正例_品質先頭が75以降なら発火(&[80, 2, 2], true)]
    #[case::負例_品質先頭が75未満なら発火しない(&[70, 3, 3], false)]
    fn quality_cutはtail品質が第2チャンクへ落ちると発火する(
        #[case] counts: &[usize],
        #[case] fires: bool,
    ) {
        let b = board(&[("expression", "smile", None)]);
        let out = synthetic_output(&b, counts);
        let warnings = validate(&b, &out, &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"quality-cut"), fires);
        if fires {
            let w = warnings.iter().find(|w| w.rule == "quality-cut").unwrap();
            assert!(w.message.contains("第2チャンク"));
        }
    }

    #[rstest]
    #[case::正例_境界を跨ぐタグを検出(&[70, 10, 2], true)]
    #[case::負例_跨ぎがなければ発火しない(&[70, 5, 2], false)]
    fn chunk_straddleは75境界を跨ぐタグを検出する(
        #[case] counts: &[usize],
        #[case] fires: bool,
    ) {
        // per_tag[1](masterpiece)が 70..80 or 70..75 の区間を占める
        let b = board(&[("expression", "smile", None)]);
        let out = synthetic_output(&b, counts);
        let warnings = validate(&b, &out, &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"chunk-straddle"), fires);
        if fires {
            let w = warnings
                .iter()
                .find(|w| w.rule == "chunk-straddle")
                .unwrap();
            assert_eq!(w.severity, Severity::Info);
            assert_eq!(w.targets[0].axis, "quality");
            assert_eq!(w.targets[0].tag, "masterpiece");
        }
    }

    #[test]
    fn 警告はseverity降順に整列される() {
        let b = board(&[("expression", "smile", None)]);
        // 80 トークン + 跨ぎで token-overflow(warning) と chunk-straddle(info) が同時に出る
        let out = synthetic_output(&b, &[70, 10, 2]);
        let warnings = validate(&b, &out, &vctx(Profile::Truncate));
        let ranks: Vec<Severity> = warnings.iter().map(|w| w.severity).collect();
        let mut sorted = ranks.clone();
        sorted.sort_by_key(|s| match s {
            Severity::Error => 0,
            Severity::Warning => 1,
            Severity::Info => 2,
        });
        assert_eq!(ranks, sorted);
    }

    #[test]
    fn 問題のないボードは警告なし() {
        let b = board(&[("expression", "smile", None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
    }

    #[rstest]
    #[case::正例_score9で発火("score_9", true)]
    #[case::正例_source系でも発火("source_furry", true)]
    #[case::負例_通常タグは発火しない("smile", false)]
    fn dialect_mixはPony方言マーカーを検出する(
        #[case] name: &str,
        #[case] fires: bool,
    ) {
        let b = board(&[("style", name, None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"dialect-mix"), fires);
        if fires {
            let w = warnings.iter().find(|w| w.rule == "dialect-mix").unwrap();
            assert_eq!(w.severity, Severity::Error);
            // targets はリクエスト時の表記
            assert_eq!(w.targets[0].tag, name);
            assert!(matches!(&w.fix, Some(Fix::RemoveTags { targets }) if targets.len() == 1));
        }
    }

    #[test]
    fn dialect_mixはnegativeスロットも対象にする() {
        let b = board(&[("negative", "score_4", None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        let w = warnings.iter().find(|w| w.rule == "dialect-mix").unwrap();
        assert_eq!(w.targets[0].axis, "negative");
    }

    #[rstest]
    #[case::正例_未知タグで発火("nonexistent tag", true)]
    #[case::負例_語彙内は発火しない("smile", false)]
    #[case::負例_ratingシードは除外("general", false)]
    #[case::負例_品質語彙は除外("masterpiece", false)]
    #[case::負例_year_tagsは除外("oldest", false)]
    #[case::負例_顔文字は正規化で壊れず語彙に一致("^_^", false)]
    fn unknown_tagはカタログ非実在タグを検出する(
        #[case] name: &str,
        #[case] fires: bool,
    ) {
        let b = board(&[("appearance", name, None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"unknown-tag"), fires);
    }

    #[test]
    fn unknown_tagは前方一致の人気順候補を最大3件提示する() {
        // "school" は非実在、school uniform / school swimsuit が候補になる
        let b = board(&[("attire", "school", None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        let w = warnings.iter().find(|w| w.rule == "unknown-tag").unwrap();
        assert!(
            w.message.contains("school uniform, school swimsuit"),
            "message: {}",
            w.message
        );
    }

    #[test]
    fn unknown_tagは語彙が空のとき発火しない() {
        // catalog 縮退時(語彙が空)は全タグ未知の誤爆になるため抑止する
        let empty = TagVocabulary::default();
        let ctx = ValidateContext {
            vocabulary: &empty,
            ..vctx(Profile::A1111)
        };
        let b = board(&[("appearance", "nonexistent tag", None)]);
        assert!(!rules_of(&validate(&b, &real_output(&b), &ctx)).contains(&"unknown-tag"));
    }

    #[rstest]
    #[case::正例_dayとnightで発火("day", "night", true)]
    #[case::負例_片方だけでは発火しない("day", "smile", false)]
    fn conflictは矛盾ペアを検出する(
        #[case] a: &str,
        #[case] b_tag: &str,
        #[case] fires: bool,
    ) {
        let b = board(&[("time_weather", a, None), ("location", b_tag, None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"conflict"), fires);
        if fires {
            let w = warnings.iter().find(|w| w.rule == "conflict").unwrap();
            assert_eq!(w.severity, Severity::Warning);
            assert!(matches!(&w.fix, Some(Fix::ChooseRemove { options }) if options.len() == 2));
        }
    }

    #[rstest]
    #[case::正例_同一軸の語包含はinfo("expression", "light smile", true)]
    #[case::負例_別軸なら発火しない("style", "light smile", false)]
    fn conflictの語包含は同一軸内のみinfoで検出する(
        #[case] axis2: &str,
        #[case] name2: &str,
        #[case] fires: bool,
    ) {
        let b = board(&[("expression", "smile", None), (axis2, name2, None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        let inclusion = warnings
            .iter()
            .find(|w| w.rule == "conflict" && w.severity == Severity::Info);
        assert_eq!(inclusion.is_some(), fires);
    }

    #[rstest]
    #[case::正例_否定形で発火しfixが置換("without humans", true)]
    #[case::負例_通常タグは発火しない("no humans", false)]
    fn negative_formは否定形を検出し置換を提案する(
        #[case] name: &str,
        #[case] fires: bool,
    ) {
        let b = board(&[("subject", name, Some(0.8))]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"negative-form"), fires);
        if fires {
            let w = warnings.iter().find(|w| w.rule == "negative-form").unwrap();
            let Some(Fix::ReplaceTag { target, to }) = &w.fix else {
                panic!("ReplaceTag fix が必要: {:?}", w.fix);
            };
            assert_eq!(target.tag, "without humans");
            assert_eq!(to.name, "no humans");
            // 元の重みを引き継ぐ
            assert_eq!(to.weight, Some(0.8));
        }
    }

    #[rstest]
    #[case::正例_品質語彙の手動投入で発火("masterpiece", true)]
    #[case::正例_プリセット外の品質語でも発火("highres", true)]
    #[case::負例_通常タグは発火しない("smile", false)]
    fn quality_positionは品質語彙の手動投入を検出する(
        #[case] name: &str,
        #[case] fires: bool,
    ) {
        let b = board(&[("style", name, None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"quality-position"), fires);
        if fires {
            let w = warnings
                .iter()
                .find(|w| w.rule == "quality-position")
                .unwrap();
            assert!(matches!(&w.fix, Some(Fix::RemoveTags { .. })));
        }
    }

    #[rstest]
    #[case::正例_1_5超で発火(1.8, true)]
    #[case::負例_1_5ちょうどは発火しない(1.5, false)]
    #[case::負例_重みなしは発火しない_見かけ上1_0(1.0, false)]
    fn overweightは重み超過を検出し減衰を提案する(
        #[case] w: f64,
        #[case] fires: bool,
    ) {
        let b = board(&[("expression", "smile", Some(w))]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"overweight"), fires);
        if fires {
            let warn = warnings.iter().find(|w| w.rule == "overweight").unwrap();
            let Some(Fix::ReplaceTag { to, .. }) = &warn.fix else {
                panic!("ReplaceTag fix が必要");
            };
            assert_eq!(to.name, "smile");
            assert_eq!(to.weight, Some(1.5));
        }
    }

    #[test]
    fn overweightはnegativeスロットも対象にする() {
        let b = board(&[("negative", "blurry", Some(2.0))]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        let w = warnings.iter().find(|w| w.rule == "overweight").unwrap();
        assert_eq!(w.targets[0].axis, "negative");
    }

    #[rstest]
    #[case::正例_31語で発火(29, true)]
    #[case::負例_30語は発火しない(28, false)]
    fn neg_overloadはプリセット分とユーザー分の合計で判定する(
        #[case] user_tags: usize,
        #[case] fires: bool,
    ) {
        // テストプリセットのネガは2語(lowres, bad anatomy)。ユーザー分と合計して30/31語
        let entries: Vec<(String, String, Option<f64>)> = (0..user_tags)
            .map(|i| ("negative".to_string(), format!("neg tag {i}"), None))
            .collect();
        let refs: Vec<(&str, &str, Option<f64>)> = entries
            .iter()
            .map(|(a, n, w)| (a.as_str(), n.as_str(), *w))
            .collect();
        let b = board(&refs);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"neg-overload"), fires);
        if fires {
            let w = warnings.iter().find(|w| w.rule == "neg-overload").unwrap();
            assert!(w.message.contains("31"), "message: {}", w.message);
        }
    }

    #[test]
    fn quality_cutは品質先頭が75ちょうどでも発火する() {
        let b = board(&[("expression", "smile", None)]);
        // per_tag = [smile, masterpiece, best quality]。品質先頭 = 75 ちょうど
        let out = synthetic_output(&b, &[75, 2, 2]);
        let warnings = validate(&b, &out, &vctx(Profile::A1111));
        assert!(rules_of(&warnings).contains(&"quality-cut"));
    }

    #[test]
    fn unknown_tagは同一未知タグを1回だけ報告する() {
        let b = board(&[
            ("appearance", "nonexistent tag", None),
            ("style", "nonexistent tag", None),
        ]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        let count = warnings.iter().filter(|w| w.rule == "unknown-tag").count();
        assert_eq!(count, 1);
    }

    #[rstest]
    #[case::正例_6個で発火(6, true)]
    #[case::負例_5個は発火しない(5, false)]
    fn expression_overloadは表情タグの過積載を検出する(
        #[case] n: usize,
        #[case] fires: bool,
    ) {
        let entries: Vec<(String, String, Option<f64>)> = (0..n)
            .map(|i| ("expression".to_string(), format!("expr tag {i}"), None))
            .collect();
        let refs: Vec<(&str, &str, Option<f64>)> = entries
            .iter()
            .map(|(a, name, w)| (a.as_str(), name.as_str(), *w))
            .collect();
        let b = board(&refs);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"expression-overload"), fires);
    }

    #[rstest]
    #[case::正例_開目と開口の同居("wide-eyed", "open mouth", true)]
    #[case::負例_片方のみ("wide-eyed", "smile", false)]
    fn expression_incoherentは破綻ペアを検出する(
        #[case] a: &str,
        #[case] b_tag: &str,
        #[case] fires: bool,
    ) {
        let b = board(&[("expression", a, None), ("expression", b_tag, None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        let hit = warnings.iter().find(|w| w.rule == "expression-incoherent");
        assert_eq!(hit.is_some(), fires);
        if fires {
            let w = hit.unwrap();
            assert_eq!(w.severity, Severity::Info);
            assert!(matches!(&w.fix, Some(Fix::ChooseRemove { options }) if options.len() == 2));
        }
    }

    #[test]
    fn expression_incoherentはexpression軸以外では発火しない() {
        let b = board(&[
            ("framing", "wide-eyed", None),
            ("other", "open mouth", None),
        ]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert!(!rules_of(&warnings).contains(&"expression-incoherent"));
    }
}
