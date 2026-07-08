//! 検証ルールの個別チェック関数群(validate.rs の check_* + 補助関数を分離。M3b Tidy First)
//!
//! - 各 `check_*` は 1 ルールを評価して `out` に Warning を積む純粋関数(挙動は分離前と完全に同一)
//! - 型定義(Warning/Fix/ReplacementTag/ValidateContext/WarningTarget/Profile)は `validate.rs` 側に残し、
//!   本ファイルはそれらを `use` で逆参照する(`validate.rs` → `validate_checks.rs` の一方向依存)

use std::collections::HashSet;

use crate::services::compose::{CanonicalBoard, CanonicalTag, ComposeOutput, ordered_entries};
use crate::services::presets::QualityPosition;
use crate::services::rules::Severity;
use crate::services::tag_text::{CHUNK_SIZE, split_tags};
use crate::services::validate::{
    Fix, Profile, ReplacementTag, ValidateContext, Warning, WarningTarget,
};

/// Warning の targets はリクエスト時の表記(source)で返す(Global Constraints #4)
pub(crate) fn target(tag: &CanonicalTag) -> WarningTarget {
    WarningTarget {
        axis: tag.axis.clone(),
        tag: tag.source.clone(),
    }
}

/// 切り捨て系プロファイルでは超過が実害(後半無視)になるため error へ昇格する
pub(crate) fn escalate_for_profile(base: Severity, profile: Profile) -> Severity {
    if profile.is_truncating() {
        Severity::Error
    } else {
        base
    }
}

// token-overflow: 直列化結果が 75 トークンを超えた(spec-product §2.4, §3.4)
pub(crate) fn check_token_overflow(
    output: &ComposeOutput,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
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
pub(crate) fn check_quality_cut(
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
pub(crate) fn check_chunk_straddle(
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
pub(crate) fn check_dialect_mix(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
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
// (Rust側)。プリセットの year_tags・styles.year(画風デザイナーの年代シード)は
// 「カタログ外だが学習済みの語」のため除外する(M2/M3 設計 §6。
// year 系・品質系タグは pipeline の除外分類で catalog に入らないことを実カタログで確認済み)。
// catalog 縮退時(語彙が空)は全タグ未知の誤爆になるため発火しない
pub(crate) fn check_unknown_tag(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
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
        .chain(&ctx.styles.year)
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
pub(crate) fn check_conflict(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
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
pub(crate) fn word_contains(haystack: &str, needle: &str) -> bool {
    format!(" {haystack} ").contains(&format!(" {needle} "))
}

// negative-form: 否定形表現の検出と肯定形タグへの置換提案(コンテンツスロットのみ対象)
pub(crate) fn check_negative_form(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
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
pub(crate) fn check_quality_position(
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
pub(crate) fn check_expression_overload(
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
pub(crate) fn check_expression_incoherent(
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
pub(crate) fn check_overweight(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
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
pub(crate) fn check_neg_overload(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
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

// lora-overload: LoRA の model 側 strength 合計が上限超過(Deep Fried — M3 設計 §7)
pub(crate) fn check_lora_overload(ctx: &ValidateContext<'_>, out: &mut Vec<Warning>) {
    let total: f64 = ctx.loras.iter().map(|l| l.model_weight).sum();
    let max = ctx.rules.lora_overload.max_total;
    if total <= max + 1e-9 {
        return;
    }
    out.push(Warning {
        rule: "lora-overload".to_string(),
        severity: ctx.rules.lora_overload.severity,
        message: format!(
            "LoRA の strength 合計 {total:.2} が {max} を超えています(Deep Fried の恐れ)"
        ),
        targets: vec![],
        fix: None,
    });
}
