//! 文法エンジン(compose)— M2a プリセット駆動版
//!
//! スロット構造をモデルプリセットの学習順に直列化する(spec-product §2.2-2.3 / M2 設計 §2)。
//! - 順序: `preset.slot_order`(quality エントリは無視)+ `other` をコンテンツ末尾に固定。
//!   品質タグの配置は `quality_position`(tail/head/both)が正
//! - エイリアス正準化(normalize → antecedent→consequent、未登録は素通し)で表記ゆれを吸収し、
//!   スロット横断の重複を直列化順の先勝ちで除去(weight も先勝ち)。
//!   プリセット品質タグと重複するユーザータグは落とす(品質セットはプリセットの正)
//! - 重み `(name:w)` を付与(1.0 は素通し、小数は最大2桁・末尾0除去)
//! - トークンカウントは CLIP に渡る実体テキスト(重み記法・エスケープなしのタグ名)で行う。
//!   `per_tag` は prefix 差分コスト(sum = total 厳密。M1c の意味論を維持)
//! - negative の直列化は本ファイル内の negative 系関数(Task 6)が担う

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

use serde::{Deserialize, Serialize};

use crate::services::presets::{ModelPreset, QualityPosition};
use crate::services::{query_norm, tokens};

/// 1チャンクのトークン上限(CLIP 77 から BOS/EOS を除いた実効値。spec-product §2.4)
const CHUNK_SIZE: usize = 75;

#[derive(Debug, thiserror::Error)]
pub enum ComposeError {
    #[error("不明なスロット: {0}")]
    UnknownSlot(String),
}

/// リクエストのタグ1個(spec-product §2.1 の {name, weight} サブセット)
#[derive(Debug, Clone, Deserialize)]
pub struct SlotTagIn {
    pub name: String,
    #[serde(default)]
    pub weight: Option<f64>,
}

/// compose が参照する読み取り専用コンテキスト(起動時ロード済みデータ。純粋関数を保つ)
pub struct ComposeContext<'a> {
    pub preset: &'a ModelPreset,
    pub aliases: &'a HashMap<String, String>,
}

#[derive(Debug, Serialize)]
pub struct PerTag {
    pub tag: String,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct TokenInfo {
    pub total: usize,
    pub per_tag: Vec<PerTag>,
    pub chunks: Vec<usize>,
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

/// 正準化・重み解決済みのタグ
struct ResolvedTag {
    name: String,
    weight: Option<f64>,
}

/// スロット構造をプリセット駆動で直列化してトークン情報を返す
pub fn compose<S: BuildHasher>(
    slots: &HashMap<String, Vec<SlotTagIn>, S>,
    ctx: &ComposeContext<'_>,
) -> Result<ComposeOutput, ComposeError> {
    // 直列化順 = slot_order(quality を除く)+ other(コンテンツ末尾固定)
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

    // 品質タグはプリセット文字列を個別タグに分解して注入する(per_tag にも1タグずつ載る)。
    // ユーザータグとの重複判定を正規形どうしで行うため、品質側も正準化を通す
    let quality: Vec<ResolvedTag> = split_tags(&ctx.preset.quality_tags)
        .into_iter()
        .map(|name| ResolvedTag {
            name: canonical_name(&name, ctx.aliases),
            weight: None,
        })
        .collect();
    let quality_names: HashSet<&str> = quality.iter().map(|t| t.name.as_str()).collect();

    // ユーザータグ: 正準化 → 横断重複除去(先勝ち)→ 品質タグとの重複除去
    let mut seen: HashSet<String> = HashSet::new();
    let mut content: Vec<ResolvedTag> = Vec::new();
    for axis in &positive_order {
        let Some(tags) = slots.get(*axis) else {
            continue;
        };
        for t in tags {
            let name = canonical_name(&t.name, ctx.aliases);
            if quality_names.contains(name.as_str()) || !seen.insert(name.clone()) {
                continue;
            }
            content.push(ResolvedTag {
                name,
                weight: t.weight,
            });
        }
    }

    // quality_position に従って結合(spec §1: 配置は quality_position が正)
    let ordered: Vec<&ResolvedTag> = match ctx.preset.quality_position {
        QualityPosition::Tail => content.iter().chain(quality.iter()).collect(),
        QualityPosition::Head => quality.iter().chain(content.iter()).collect(),
        QualityPosition::Both => quality
            .iter()
            .chain(content.iter())
            .chain(quality.iter())
            .collect(),
    };

    let prompt = ordered
        .iter()
        .map(|t| render_tag(t))
        .collect::<Vec<_>>()
        .join(", ");
    let tokens = count_tag_sequence(ordered.iter().map(|t| t.name.as_str()));
    let (negative, negative_tokens) = compose_negative(slots, ctx);

    Ok(ComposeOutput {
        prompt,
        negative,
        tokens,
        negative_tokens,
    })
}

/// negative を直列化する: プリセット文字列(そのまま)+ ユーザー negative(正準化・重複除去・
/// エスケープ・重み)。プリセット文字列とユーザータグ間の重複除去は行わない
/// (パースしない方針。M2 設計 §2)。計数は実体テキスト(重み記法を剥がした文字列)で行う
fn compose_negative<S: BuildHasher>(
    slots: &HashMap<String, Vec<SlotTagIn>, S>,
    ctx: &ComposeContext<'_>,
) -> (String, NegativeTokens) {
    let mut neg_seen: HashSet<String> = HashSet::new();
    let user_negative: Vec<ResolvedTag> = slots
        .get("negative")
        .map(|tags| {
            tags.iter()
                .filter_map(|t| {
                    let name = canonical_name(&t.name, ctx.aliases);
                    neg_seen.insert(name.clone()).then_some(ResolvedTag {
                        name,
                        weight: t.weight,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let user_rendered = user_negative
        .iter()
        .map(render_tag)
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

/// タグ名を正準化する: normalize(NFKC・小文字・_→スペース等)→ エイリアス解決(未登録は素通し)
fn canonical_name(name: &str, aliases: &HashMap<String, String>) -> String {
    let normalized = query_norm::normalize_query(name);
    aliases.get(&normalized).cloned().unwrap_or(normalized)
}

/// ", " 区切りのプリセット文字列を個別タグへ分解する
fn split_tags(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// タグ1個をエスケープ+重み記法で描画する
fn render_tag(t: &ResolvedTag) -> String {
    let escaped = escape_tag(&t.name);
    match format_weight(t.weight) {
        Some(w) => format!("({escaped}:{w})"),
        None => escaped,
    }
}

/// 重みの表示形式: 1.0 は None(素通し)、その他は最大2桁・末尾0除去
fn format_weight(weight: Option<f64>) -> Option<String> {
    let w = weight?;
    if (w - 1.0).abs() < 1e-9 {
        return None;
    }
    let s = format!("{w:.2}");
    Some(s.trim_end_matches('0').trim_end_matches('.').to_string())
}

/// タグ列を実体テキストとして計数する(`per_tag` は prefix 差分コスト。M1c の意味論)
fn count_tag_sequence<'a>(names: impl Iterator<Item = &'a str>) -> TokenInfo {
    let mut per_tag = Vec::new();
    let mut prefix = String::new();
    let mut prev = 0;
    for name in names {
        if !prefix.is_empty() {
            prefix.push_str(", ");
        }
        prefix.push_str(name);
        let counted = tokens::count(&prefix);
        per_tag.push(PerTag {
            tag: name.to_string(),
            count: counted - prev,
        });
        prev = counted;
    }
    TokenInfo {
        total: prev,
        per_tag,
        chunks: chunk_counts(prev),
    }
}

/// A1111/ComfyUI の重み記法と衝突する記号を \ でエスケープする
fn escape_tag(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if matches!(c, '(' | ')' | '[' | ']' | ':') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A1111 の重み記法を剥がして CLIP に渡る実体テキストへ変換する(`negative_preset` の計数用)
/// - 未エスケープの ( ) [ ] を除去し、閉じ括弧直前の :数値 を落とす。
///   A1111 自身が未エスケープ括弧を強調構文として解釈する(リテラル括弧は \( 必須)ため、
///   括弧を一律に剥がすのが実機の挙動に忠実(深さ追跡は不要)
/// - \( 等のエスケープは実体の文字として残す(\ は除去)。"re:zero" のような数値でないコロンは保存
/// - 単層のみ対応(seeds のプリセット文字列が対象。入れ子は想定外)
fn strip_weight_syntax(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut escaped = false;
    // '(' 内で ':' を見たら数値を保留し、閉じ括弧なら捨て、数値以外が来たら書き戻す
    let mut colon_buf: Option<String> = None;
    for c in text.chars() {
        if escaped {
            out.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '(' | '[' => {}
            ')' | ']' => colon_buf = None,
            ':' => colon_buf = Some(String::new()),
            _ => {
                if let Some(buf) = &mut colon_buf {
                    if c.is_ascii_digit() || c == '.' {
                        buf.push(c);
                        continue;
                    }
                    out.push(':');
                    out.push_str(buf);
                    colon_buf = None;
                }
                out.push(c);
            }
        }
    }
    if let Some(buf) = &colon_buf {
        out.push(':');
        out.push_str(buf);
    }
    out
}

/// 75トークンで機械的に分割した各チャンクのトークン数(ComfyUI 準拠。0 のときは空)
fn chunk_counts(total: usize) -> Vec<usize> {
    let mut chunks = vec![CHUNK_SIZE; total / CHUNK_SIZE];
    if !total.is_multiple_of(CHUNK_SIZE) {
        chunks.push(total % CHUNK_SIZE);
    }
    chunks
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
    fn 重みストリッパーは括弧と重みを剥がしエスケープとコロン語を保存する() {
        assert_eq!(
            strip_weight_syntax("lowres, (worst quality, bad quality:1.2)"),
            "lowres, worst quality, bad quality"
        );
        assert_eq!(strip_weight_syntax("re:zero"), "re:zero");
        assert_eq!(
            strip_weight_syntax("watercolor \\(medium\\)"),
            "watercolor (medium)"
        );
        assert_eq!(
            strip_weight_syntax("(simple background)"),
            "simple background"
        );
        // 未エスケープ括弧は A1111 が構文として解釈するため剥がすのが実機に忠実
        assert_eq!(strip_weight_syntax("foo (bar)"), "foo bar");
        // 括弧外・数値でないコロンはそのまま保存される
        assert_eq!(strip_weight_syntax("foo:1.2, bar"), "foo:1.2, bar");
        assert_eq!(strip_weight_syntax("(foo:bar)"), "foo:bar");
    }
}
