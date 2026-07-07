//! 検証エンジン(validate)— compose レスポンスの warnings[] を生成する純粋関数(M2 設計 §6)
//!
//! - 入力: 正準化済みボード(CanonicalBoard)+ 直列化結果(ComposeOutput)+ ルール辞書
//! - 存在・一致の判定は正準名で行い、Warning の targets はリクエスト時の表記(source)で返す
//!   (フロントの slotStore はユーザー入力の表記のまま保持しており、fix はその表記で適用する)
//! - fix は機械適用可能な 3 アクションのみ: `remove_tags` / `replace_tag` / `choose_remove`
//! - token-overflow / quality-cut は出力先プロファイルが切り捨て系のとき error に昇格する
//! - 警告は severity(error → warning → info)の安定ソートで返す(同 severity 内はルール実行順)

use serde::Serialize;

use crate::services::catalog::TagVocabulary;
use crate::services::compose::{CanonicalBoard, ComposeOutput, ordered_entries};
use crate::services::presets::{ModelPreset, QualityPosition, SlotSeeds};
use crate::services::rules::{RuleSet, Severity};
use crate::services::tag_text::CHUNK_SIZE;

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
    check_token_overflow(output, ctx, &mut warnings);
    check_quality_cut(board, output, ctx, &mut warnings);
    check_chunk_straddle(board, output, ctx, &mut warnings);
    warnings.sort_by_key(|w| severity_rank(w.severity));
    warnings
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
}
