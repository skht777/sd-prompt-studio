//! 文法エンジン(compose)— M2b 正準化/直列化分離版
//!
//! スロット構造をモデルプリセットの学習順に直列化する(spec-product §2.2-2.3 / M2 設計 §2)。
//! validate(M2b)は「正準化後の slots」を入力とするため(M2 設計 §6)、本モジュールは
//! `canonicalize()`(正準化: エイリアス解決・重複除去・品質重複除外)と
//! `serialize_board()`(直列化: `quality_position` 適用・重み描画・トークン計数)に分割する。
//! `compose()` は両者の合成として外部挙動を完全に維持する。
//! - 順序: `preset.slot_order`(quality エントリは無視)+ `other` をコンテンツ末尾に固定。
//!   品質タグの配置は `quality_position`(tail/head/both)が正
//! - エイリアス正準化(normalize → antecedent→consequent、未登録は素通し)で表記ゆれを吸収し、
//!   スロット横断の重複を直列化順の先勝ちで除去(weight も先勝ち)。
//!   プリセット品質タグと重複するユーザータグは落とす(品質セットはプリセットの正)。
//!   落ちたタグも `included: false` で `CanonicalBoard` に残す(検証対象のため)
//! - 重み `(name:w)` を付与(1.0 は素通し、小数は最大2桁・末尾0除去)
//! - トークンカウントは CLIP に渡る実体テキスト(重み記法・エスケープなしのタグ名)で行う。
//!   `per_tag` は prefix 差分コスト(sum = total 厳密。M1c の意味論を維持)

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

use serde::{Deserialize, Serialize};

use crate::services::presets::{ModelPreset, QualityPosition};
use crate::services::tag_text::{
    canonical_name, chunk_counts, count_tag_sequence, escape_tag, format_weight, split_tags,
    strip_weight_syntax,
};
use crate::services::tokens;

// 公開パス互換のため(routers・統合テストの services::compose::{PerTag,TokenInfo} 参照を壊さない)
pub use super::tag_text::{PerTag, TokenInfo};

#[derive(Debug, thiserror::Error)]
pub enum ComposeError {
    #[error("不明なスロット: {0}")]
    UnknownSlot(String),
}

/// リクエストのタグ1個(spec-product §2.1 の {name, weight} サブセット)。
/// レシピの `slots_json` 保存にも使うため Serialize も持つ(weight なしはキー自体を省く)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlotTagIn {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
}

/// compose リクエスト・レシピ保存で共用する `LoRA` 参照(登録エンティティは services/loras)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoraIn {
    pub name: String,
    pub model_weight: f64,
    pub clip_weight: f64,
}

/// compose が参照する読み取り専用コンテキスト(起動時ロード済みデータ。純粋関数を保つ)
pub struct ComposeContext<'a> {
    pub preset: &'a ModelPreset,
    pub aliases: &'a HashMap<String, String>,
}

#[derive(Debug, Serialize)]
pub struct NegativeTokens {
    pub total: usize,
    pub chunks: Vec<usize>,
}

#[derive(Debug, Serialize)]
pub struct ComposeOutput {
    pub prompt: String,
    pub negative: String,
    pub tokens: TokenInfo,
    pub negative_tokens: NegativeTokens,
}

/// 正準化済みのタグ1個(compose と validate が共有する中間表現。M2b 設計 §6)
/// - `source` はリクエスト時の表記。Warning の targets はこの表記で返す(UI スロットと一致)
/// - `included` が false のタグ(横断重複・品質重複)は直列化に載らないが検証対象には残る
#[derive(Debug, Clone)]
pub struct CanonicalTag {
    pub axis: String,
    pub source: String,
    pub name: String,
    pub weight: Option<f64>,
    pub included: bool,
}

/// 正準化済みボード。`canonicalize()` の出力で、`serialize_board()` と `validate()` の入力
#[derive(Debug)]
pub struct CanonicalBoard {
    /// 直列化順(`slot_order` → other)の全コンテンツタグ
    pub content: Vec<CanonicalTag>,
    /// ユーザー negative(重複は included=false)
    pub negative: Vec<CanonicalTag>,
    /// プリセット品質タグ(正準名)
    pub quality: Vec<String>,
}

/// スロット構造を正準化する: エイリアス正準化 → スロット横断の重複除去(先勝ち)→
/// プリセット品質タグと重複するユーザータグの除外。除外タグも included=false で保持する
pub fn canonicalize<S: BuildHasher>(
    slots: &HashMap<String, Vec<SlotTagIn>, S>,
    ctx: &ComposeContext<'_>,
) -> Result<CanonicalBoard, ComposeError> {
    let positive_order: Vec<&str> = ctx
        .preset
        .slot_order
        .iter()
        .map(String::as_str)
        .filter(|s| *s != "quality")
        .chain(std::iter::once("other"))
        .collect();

    // 受理するキー = 直列化対象 + negative(quality はプリセット専任のため未知扱い)
    let mut unknown: Vec<&String> = slots
        .keys()
        .filter(|k| k.as_str() != "negative" && !positive_order.contains(&k.as_str()))
        .collect();
    unknown.sort();
    if let Some(key) = unknown.first() {
        return Err(ComposeError::UnknownSlot((*key).clone()));
    }

    // 品質タグはプリセット文字列を個別タグに分解し、重複判定を正規形どうしで行うため正準化する
    let quality: Vec<String> = split_tags(&ctx.preset.quality_tags)
        .iter()
        .map(|name| canonical_name(name, ctx.aliases))
        .collect();
    let quality_names: HashSet<&str> = quality.iter().map(String::as_str).collect();

    let mut seen: HashSet<String> = HashSet::new();
    let mut content: Vec<CanonicalTag> = Vec::new();
    for axis in &positive_order {
        let Some(tags) = slots.get(*axis) else {
            continue;
        };
        for t in tags {
            let name = canonical_name(&t.name, ctx.aliases);
            let included = !quality_names.contains(name.as_str()) && seen.insert(name.clone());
            content.push(CanonicalTag {
                axis: (*axis).to_string(),
                source: t.name.clone(),
                name,
                weight: t.weight,
                included,
            });
        }
    }

    let mut neg_seen: HashSet<String> = HashSet::new();
    let negative: Vec<CanonicalTag> = slots
        .get("negative")
        .map(|tags| {
            tags.iter()
                .map(|t| {
                    let name = canonical_name(&t.name, ctx.aliases);
                    let included = neg_seen.insert(name.clone());
                    CanonicalTag {
                        axis: "negative".to_string(),
                        source: t.name.clone(),
                        name,
                        weight: t.weight,
                        included,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(CanonicalBoard {
        content,
        negative,
        quality,
    })
}

/// 直列化順のエントリ(参照ビュー)
#[derive(Debug, Clone, Copy)]
pub struct OrderedEntry<'a> {
    pub axis: &'a str,
    pub source: &'a str,
    pub name: &'a str,
    pub weight: Option<f64>,
}

/// 直列化順(`quality_position` 適用後)のエントリ列。
/// prompt 描画・`per_tag` 計数・検証の位置計算が共有する唯一の順序定義(`per_tag` と同順が契約)
#[must_use]
pub fn ordered_entries<'a>(
    board: &'a CanonicalBoard,
    preset: &ModelPreset,
) -> Vec<OrderedEntry<'a>> {
    let content: Vec<OrderedEntry<'a>> = board
        .content
        .iter()
        .filter(|t| t.included)
        .map(|t| OrderedEntry {
            axis: &t.axis,
            source: &t.source,
            name: &t.name,
            weight: t.weight,
        })
        .collect();
    let quality: Vec<OrderedEntry<'a>> = board
        .quality
        .iter()
        .map(|n| OrderedEntry {
            axis: "quality",
            source: n,
            name: n,
            weight: None,
        })
        .collect();
    match preset.quality_position {
        QualityPosition::Tail => [content, quality].concat(),
        QualityPosition::Head => [quality, content].concat(),
        QualityPosition::Both => [quality.clone(), content, quality].concat(),
    }
}

/// 正準化済みボードを直列化してトークン情報を返す
#[must_use]
pub fn serialize_board(board: &CanonicalBoard, ctx: &ComposeContext<'_>) -> ComposeOutput {
    let ordered = ordered_entries(board, ctx.preset);
    let prompt = ordered
        .iter()
        .map(|e| render_tag(e.name, e.weight))
        .collect::<Vec<_>>()
        .join(", ");
    let tokens = count_tag_sequence(ordered.iter().map(|e| (e.name, e.axis)));
    let (negative, negative_tokens) = compose_negative(board, ctx);
    ComposeOutput {
        prompt,
        negative,
        tokens,
        negative_tokens,
    }
}

/// スロット構造をプリセット駆動で直列化してトークン情報を返す(`canonicalize` + `serialize_board`)
pub fn compose<S: BuildHasher>(
    slots: &HashMap<String, Vec<SlotTagIn>, S>,
    ctx: &ComposeContext<'_>,
) -> Result<ComposeOutput, ComposeError> {
    Ok(serialize_board(&canonicalize(slots, ctx)?, ctx))
}

/// negative を直列化する: プリセット文字列(そのまま)+ ユーザー negative(正準化・重複除去・
/// エスケープ・重み)。プリセット文字列とユーザータグ間の重複除去は行わない(M2 設計 §2)
fn compose_negative(board: &CanonicalBoard, ctx: &ComposeContext<'_>) -> (String, NegativeTokens) {
    let user_negative: Vec<&CanonicalTag> = board.negative.iter().filter(|t| t.included).collect();
    let user_rendered = user_negative
        .iter()
        .map(|t| render_tag(&t.name, t.weight))
        .collect::<Vec<_>>()
        .join(", ");
    let negative = match (
        ctx.preset.negative_preset.is_empty(),
        user_rendered.is_empty(),
    ) {
        (true, _) => user_rendered.clone(),
        (false, true) => ctx.preset.negative_preset.clone(),
        (false, false) => format!("{}, {}", ctx.preset.negative_preset, user_rendered),
    };

    // 計数は実体テキスト: プリセットは重み記法を剥がし、ユーザー分は正準名を連結
    let mut neg_raw = strip_weight_syntax(&ctx.preset.negative_preset);
    for t in &user_negative {
        if !neg_raw.is_empty() {
            neg_raw.push_str(", ");
        }
        neg_raw.push_str(&t.name);
    }
    let neg_total = tokens::count(&neg_raw);
    let negative_tokens = NegativeTokens {
        total: neg_total,
        chunks: chunk_counts(neg_total),
    };
    (negative, negative_tokens)
}

/// タグ1個をエスケープ+重み記法で描画する
fn render_tag(name: &str, weight: Option<f64>) -> String {
    let escaped = escape_tag(name);
    match format_weight(weight) {
        Some(w) => format!("({escaped}:{w})"),
        None => escaped,
    }
}

/// `LoRA` 参照列を A1111 記法へ直列化する(`<lora:name:model:clip>` を空白連結)。
/// プロンプト本文・トークン計数とは独立の別レーン(M3 設計 §7)
#[must_use]
pub fn lora_suffix(loras: &[LoraIn]) -> String {
    loras
        .iter()
        .map(|l| {
            format!(
                "<lora:{}:{}:{}>",
                l.name,
                format_lora_weight(l.model_weight),
                format_lora_weight(l.clip_weight)
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `LoRA` の重み表示(常時表示。最大2桁・末尾0除去 — `format_weight` と同じ整形規則)
fn format_lora_weight(w: f64) -> String {
    let s = format!("{w:.2}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::collections::HashMap;

    use crate::services::presets::{GenParams, ModelPreset, QualityPosition};

    use super::*;

    /// テスト用の最小プリセット(モデル固有値のハードコード禁止はプロダクションコードの規約。
    /// テストの入力値としての固定値は可)
    fn preset(position: QualityPosition) -> ModelPreset {
        ModelPreset {
            id: "test".into(),
            arch: "test".into(),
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
            quality_position: position,
            negative_preset: "lowres, (worst quality, bad quality:1.2)".into(),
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

    fn aliases() -> HashMap<String, String> {
        HashMap::from([("seifuku".to_string(), "school uniform".to_string())])
    }

    fn tag(name: &str) -> SlotTagIn {
        SlotTagIn {
            name: name.to_string(),
            weight: None,
        }
    }

    fn wtag(name: &str, w: f64) -> SlotTagIn {
        SlotTagIn {
            name: name.to_string(),
            weight: Some(w),
        }
    }

    fn slots(pairs: &[(&str, Vec<SlotTagIn>)]) -> HashMap<String, Vec<SlotTagIn>> {
        pairs
            .iter()
            .map(|(axis, tags)| ((*axis).to_string(), tags.clone()))
            .collect()
    }

    fn compose_tail(s: &HashMap<String, Vec<SlotTagIn>>) -> ComposeOutput {
        let p = preset(QualityPosition::Tail);
        let a = aliases();
        compose(
            s,
            &ComposeContext {
                preset: &p,
                aliases: &a,
            },
        )
        .unwrap()
    }

    #[test]
    fn プリセットのslot_orderで直列化し品質タグを末尾に置く() {
        let s = slots(&[
            ("attire", vec![tag("school uniform")]),
            ("expression", vec![tag("smile")]),
            ("other", vec![tag("holding book")]),
        ]);
        let out = compose_tail(&s);
        // expression → attire → other(コンテンツ末尾)→ 品質(tail)
        assert_eq!(
            out.prompt,
            "smile, school uniform, holding book, masterpiece, best quality"
        );
    }

    #[test]
    fn quality_positionがheadなら品質タグを先頭に置く() {
        let s = slots(&[("expression", vec![tag("smile")])]);
        let p = preset(QualityPosition::Head);
        let a = aliases();
        let out = compose(
            &s,
            &ComposeContext {
                preset: &p,
                aliases: &a,
            },
        )
        .unwrap();
        assert_eq!(out.prompt, "masterpiece, best quality, smile");
    }

    #[test]
    fn quality_positionがbothなら両端に置く() {
        let s = slots(&[("expression", vec![tag("smile")])]);
        let p = preset(QualityPosition::Both);
        let a = aliases();
        let out = compose(
            &s,
            &ComposeContext {
                preset: &p,
                aliases: &a,
            },
        )
        .unwrap();
        assert_eq!(
            out.prompt,
            "masterpiece, best quality, smile, masterpiece, best quality"
        );
    }

    #[test]
    fn エイリアスを正準化してから直列化する() {
        // seifuku → school uniform(表記ゆれ Seifuku / SEIFUKU も normalize で吸収)
        let s = slots(&[("attire", vec![tag("Seifuku")])]);
        let out = compose_tail(&s);
        assert!(out.prompt.starts_with("school uniform, "));
    }

    #[test]
    fn スロット横断の重複は直列化順で先勝ちする() {
        // expression(先) の weight 付き smile が勝ち、attire(後) の素の smile は落ちる
        let s = slots(&[
            ("expression", vec![wtag("smile", 0.8)]),
            ("attire", vec![tag("smile"), tag("school uniform")]),
        ]);
        let out = compose_tail(&s);
        assert_eq!(
            out.prompt,
            "(smile:0.8), school uniform, masterpiece, best quality"
        );
    }

    #[test]
    fn エイリアス経由でも重複除去される() {
        // seifuku は school uniform に正準化されるため2つ目は落ちる
        let s = slots(&[("attire", vec![tag("school uniform"), tag("seifuku")])]);
        let out = compose_tail(&s);
        assert_eq!(out.prompt, "school uniform, masterpiece, best quality");
    }

    #[test]
    fn プリセット品質タグと重複するユーザータグは落ちる() {
        let s = slots(&[("other", vec![tag("masterpiece"), tag("holding book")])]);
        let out = compose_tail(&s);
        assert_eq!(out.prompt, "holding book, masterpiece, best quality");
    }

    #[test]
    fn 重みの整形は小数最大2桁で末尾0を除去し1は素通しする() {
        let s = slots(&[(
            "framing",
            vec![
                wtag("from side", 0.5),
                wtag("from above", 1.25),
                wtag("from below", 1.0),
                wtag("dutch angle", 1.5),
            ],
        )]);
        let out = compose_tail(&s);
        assert_eq!(
            out.prompt,
            "(from side:0.5), (from above:1.25), from below, (dutch angle:1.5), masterpiece, best quality"
        );
    }

    #[test]
    fn 重み付きでも括弧タグはエスケープされる() {
        let s = slots(&[("character", vec![wtag("hatsune miku (vocaloid)", 1.2)])]);
        let out = compose_tail(&s);
        assert!(
            out.prompt
                .starts_with("(hatsune miku \\(vocaloid\\):1.2), ")
        );
    }

    #[test]
    fn トークンカウントは重みとエスケープを剥がした実体テキストで行う() {
        // 実体 = "hatsune miku (vocaloid), smile, masterpiece, best quality"
        // 既知ベクタ: "hatsune miku (vocaloid), smile" = 8(M1c 実測)
        let s = slots(&[
            ("character", vec![wtag("hatsune miku (vocaloid)", 1.2)]),
            ("expression", vec![wtag("smile", 0.8)]),
        ]);
        let out = compose_tail(&s);
        let sum: usize = out.tokens.per_tag.iter().map(|p| p.count).sum();
        assert_eq!(sum, out.tokens.total);
        assert_eq!(out.tokens.per_tag[0].tag, "hatsune miku (vocaloid)");
        assert_eq!(out.tokens.per_tag[0].count, 7);
        assert_eq!(out.tokens.per_tag[1].count, 1); // "),"マージで smile は 1
    }

    #[test]
    fn qualityスロットキーは未知スロット扱いのまま() {
        // 品質はプリセット専任(M2 設計 §2)
        let s = slots(&[("quality", vec![tag("masterpiece")])]);
        let p = preset(QualityPosition::Tail);
        let a = aliases();
        let err = compose(
            &s,
            &ComposeContext {
                preset: &p,
                aliases: &a,
            },
        )
        .unwrap_err();
        assert!(matches!(err, ComposeError::UnknownSlot(k) if k == "quality"));
    }

    #[test]
    fn 未知スロットはUnknownSlotエラーを返す() {
        let s = slots(&[("hairstyle", vec![tag("bob cut")])]);
        let p = preset(QualityPosition::Tail);
        let a = aliases();
        let err = compose(
            &s,
            &ComposeContext {
                preset: &p,
                aliases: &a,
            },
        )
        .unwrap_err();
        assert!(matches!(err, ComposeError::UnknownSlot(k) if k == "hairstyle"));
    }

    #[test]
    fn 空のユーザースロットでは品質タグのみのプロンプトになる() {
        let out = compose_tail(&HashMap::new());
        assert_eq!(out.prompt, "masterpiece, best quality");
        assert!(out.tokens.total > 0);
    }

    #[test]
    fn negativeはプリセットにユーザータグを追記して出力する() {
        let s = slots(&[("negative", vec![tag("extra fingers"), wtag("blurry", 1.3)])]);
        let out = compose_tail(&s);
        assert_eq!(
            out.negative,
            "lowres, (worst quality, bad quality:1.2), extra fingers, (blurry:1.3)"
        );
    }

    #[test]
    fn ユーザーnegativeが空ならプリセットのみを出力する() {
        let out = compose_tail(&HashMap::new());
        assert_eq!(out.negative, "lowres, (worst quality, bad quality:1.2)");
    }

    #[test]
    fn negative_tokensは重み記法を剥がした実体テキストで計数する() {
        // 実体 = "lowres, worst quality, bad quality" (重み括弧と :1.2 は CLIP に渡らない)
        let out = compose_tail(&HashMap::new());
        let raw = "lowres, worst quality, bad quality";
        assert_eq!(
            out.negative_tokens.total,
            crate::services::tokens::count(raw)
        );
        assert!(!out.negative_tokens.chunks.is_empty());
    }

    #[test]
    fn chunksが75トークンちょうどで単一チャンクになる() {
        // compose は正準名単位で横断重複除去するため、境界値検証には同一名の水増しではなく
        // 実際に異なる正準名を持つタグを並べる必要がある("looking at viewer N" で数字部分を
        // ユニーク化)。13個(添字0-12)+ "1girl" + 品質タグ(tail)で合計75トークンちょうど(実測)
        let mut tags: Vec<SlotTagIn> = (0..13)
            .map(|i| tag(&format!("looking at viewer {i}")))
            .collect();
        tags.push(tag("1girl"));
        let s = slots(&[("framing", tags)]);
        let out = compose_tail(&s);
        assert_eq!(out.tokens.total, 75);
        assert_eq!(out.tokens.chunks, vec![75]);
    }

    #[test]
    fn chunksは75トークンで機械的に分割する() {
        // 14個(添字0-13)のユニークタグ + 品質タグ(tail)で75を跨ぎ [75, 3] に分割される(実測)
        let tags: Vec<SlotTagIn> = (0..14)
            .map(|i| tag(&format!("looking at viewer {i}")))
            .collect();
        let s = slots(&[("framing", tags)]);
        let out = compose_tail(&s);
        assert_eq!(out.tokens.total, 78);
        assert_eq!(out.tokens.chunks, vec![75, 3]);
    }

    #[test]
    fn canonicalizeは重複タグをincluded_falseで保持しsourceに元表記を残す() {
        let s = slots(&[
            ("expression", vec![wtag("smile", 0.8)]),
            (
                "attire",
                vec![tag("Seifuku"), tag("school uniform"), tag("masterpiece")],
            ),
        ]);
        let p = preset(QualityPosition::Tail);
        let a = aliases();
        let board = canonicalize(
            &s,
            &ComposeContext {
                preset: &p,
                aliases: &a,
            },
        )
        .unwrap();
        let by_source: Vec<(&str, &str, bool)> = board
            .content
            .iter()
            .map(|t| (t.source.as_str(), t.name.as_str(), t.included))
            .collect();
        assert_eq!(
            by_source,
            [
                ("smile", "smile", true),
                ("Seifuku", "school uniform", true),
                // エイリアス経由の先勝ちで重複、プリセット品質タグと重複 — いずれも保持される
                ("school uniform", "school uniform", false),
                ("masterpiece", "masterpiece", false),
            ]
        );
        assert_eq!(board.quality, ["masterpiece", "best quality"]);
    }

    #[test]
    fn ordered_entriesはper_tagと同順で品質を配置する() {
        let s = slots(&[("expression", vec![tag("smile")])]);
        let p = preset(QualityPosition::Both);
        let a = aliases();
        let ctx = ComposeContext {
            preset: &p,
            aliases: &a,
        };
        let board = canonicalize(&s, &ctx).unwrap();
        let names: Vec<&str> = ordered_entries(&board, &p).iter().map(|e| e.name).collect();
        assert_eq!(
            names,
            [
                "masterpiece",
                "best quality",
                "smile",
                "masterpiece",
                "best quality"
            ]
        );
        let out = serialize_board(&board, &ctx);
        let per: Vec<&str> = out.tokens.per_tag.iter().map(|p| p.tag.as_str()).collect();
        assert_eq!(names, per);
    }

    fn lora(name: &str, model_weight: f64, clip_weight: f64) -> LoraIn {
        LoraIn {
            name: name.to_string(),
            model_weight,
            clip_weight,
        }
    }

    #[test]
    fn lora_suffixはA1111記法へ直列化する() {
        let out = lora_suffix(&[lora("HS-Rhapsodic", 0.7, 0.4)]);
        assert_eq!(out, "<lora:HS-Rhapsodic:0.7:0.4>");
    }

    #[test]
    fn lora_suffixは複数件を空白連結する() {
        let out = lora_suffix(&[lora("a", 0.7, 0.4), lora("b", 0.5, 0.5)]);
        assert_eq!(out, "<lora:a:0.7:0.4> <lora:b:0.5:0.5>");
    }

    #[test]
    fn lora_suffixは空配列で空文字を返す() {
        assert_eq!(lora_suffix(&[]), "");
    }

    #[test]
    fn lora_suffixは重み1_0でも常時表示する() {
        // format_weight と異なり、1.0 も省略しない(常時表示)
        let out = lora_suffix(&[lora("x", 1.0, 1.0)]);
        assert_eq!(out, "<lora:x:1:1>");
    }
}
