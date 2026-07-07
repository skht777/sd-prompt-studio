//! 文法エンジン(compose)— M1c 最小版
//!
//! スロット構造を固定スロット順で直列化し、CLIP トークン情報を付けて返す(spec §3)。
//! - 順序: spec-product §2.1 の表の順(negative を除く14スロット、other は末尾)
//! - スロット内はリクエストの並び順を保持。区切りは ", "
//! - タグ名の ( ) [ ] : は \ でエスケープ(A1111/ComfyUI の重み記法と衝突するため)
//! - トークンカウントはエスケープ前の実体テキストで行う
//!   (A1111/ComfyUI は \( をリテラル ( に解釈してから CLIP へ渡すため)
//! - エイリアス正準化・重複除去・重み・プリセットは M2a(ここでは行わない)

use std::collections::HashMap;
use std::hash::BuildHasher;

use serde::Serialize;

use crate::services::tokens;

/// 1チャンクのトークン上限(CLIP 77 から BOS/EOS を除いた実効値。spec-product §2.4)
const CHUNK_SIZE: usize = 75;

/// 直列化順(spec-product §2.1。negative はポジティブプロンプトに含めない)
const SLOT_ORDER: [&str; 14] = [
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
    "other",
];

#[derive(Debug, thiserror::Error)]
pub enum ComposeError {
    #[error("不明なスロット: {0}")]
    UnknownSlot(String),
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
pub struct ComposeOutput {
    pub prompt: String,
    pub tokens: TokenInfo,
}

/// スロット構造を直列化してトークン情報を返す
/// - prompt: エスケープ済みのコピー用文字列
/// - tokens: エスケープ前の実体テキストに対するカウント(A1111 の X/75 と一致)
pub fn compose<S: BuildHasher>(
    slots: &HashMap<String, Vec<String>, S>,
) -> Result<ComposeOutput, ComposeError> {
    // 未知キー(negative 含む)はエラー。決定的な報告のため辞書順の先頭を返す
    let mut unknown: Vec<&String> = slots
        .keys()
        .filter(|k| !SLOT_ORDER.contains(&k.as_str()))
        .collect();
    unknown.sort();
    if let Some(key) = unknown.first() {
        return Err(ComposeError::UnknownSlot((*key).clone()));
    }

    // 固定スロット順に平坦化(スロット内はリクエストの並び順を保持)
    let raw_tags: Vec<&str> = SLOT_ORDER
        .iter()
        .filter_map(|axis| slots.get(*axis))
        .flatten()
        .map(String::as_str)
        .collect();

    let prompt = raw_tags
        .iter()
        .map(|t| escape_tag(t))
        .collect::<Vec<_>>()
        .join(", ");

    // per_tag は直列化文脈での差分コスト: 実体テキストの prefix を1タグずつ伸ばし、
    // カウントの増分を各タグに帰属させる(2番目以降は区切り ", " のコストを含む)。
    // タグ単体カウントの和 + 区切り数では total と一致しない —
    // タグ末尾の記号と区切りカンマが BPE でマージされるため(例: ")," が1トークン)。
    // 差分方式なら sum(per_tag) = total が厳密に成り立つ(spec §3)
    let mut per_tag = Vec::with_capacity(raw_tags.len());
    let mut prefix = String::new();
    let mut prev = 0;
    for tag in &raw_tags {
        if !prefix.is_empty() {
            prefix.push_str(", ");
        }
        prefix.push_str(tag);
        let counted = tokens::count(&prefix);
        per_tag.push(PerTag {
            tag: (*tag).to_string(),
            count: counted - prev,
        });
        prev = counted;
    }
    // 最終 prefix は実体テキスト全体と同一なので、prev がそのまま total(A1111 の X/75 の X)
    let total = prev;

    Ok(ComposeOutput {
        prompt,
        tokens: TokenInfo {
            total,
            per_tag,
            chunks: chunk_counts(total),
        },
    })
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

    use super::*;

    fn slots(pairs: &[(&str, &[&str])]) -> HashMap<String, Vec<String>> {
        pairs
            .iter()
            .map(|(axis, tags)| {
                (
                    (*axis).to_string(),
                    tags.iter().map(|t| (*t).to_string()).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn 固定スロット順で直列化する() {
        // character(#2) → expression(#5) → attire(#6) の順(リクエストのキー順に依存しない)
        let s = slots(&[
            ("attire", &["school uniform"]),
            ("character", &["hatsune miku (vocaloid)"]),
            ("expression", &["smile"]),
        ]);
        let out = compose(&s).unwrap();
        assert_eq!(
            out.prompt,
            "hatsune miku \\(vocaloid\\), smile, school uniform"
        );
    }

    #[test]
    fn スロット内はリクエストの並び順を保持する() {
        let s = slots(&[("attire", &["school uniform", "pleated skirt"])]);
        let out = compose(&s).unwrap();
        assert_eq!(out.prompt, "school uniform, pleated skirt");
    }

    #[test]
    fn 括弧コロンをエスケープして出力する() {
        let s = slots(&[
            ("style", &["watercolor (medium)"]),
            ("other", &["re:zero [special]"]),
        ]);
        let out = compose(&s).unwrap();
        assert_eq!(
            out.prompt,
            "watercolor \\(medium\\), re\\:zero \\[special\\]"
        );
    }

    #[test]
    fn 未知スロットはUnknownSlotエラーを返す() {
        // negative は M1c ではポジティブ直列化の対象外なので未知キー扱い(M2a で拡張)
        let s = slots(&[("negative", &["lowres"])]);
        let err = compose(&s).unwrap_err();
        assert!(matches!(err, ComposeError::UnknownSlot(k) if k == "negative"));
    }

    #[test]
    fn 空のスロット構造は空プロンプトと0トークンを返す() {
        let out = compose(&HashMap::new()).unwrap();
        assert_eq!(out.prompt, "");
        assert_eq!(out.tokens.total, 0);
        assert!(out.tokens.per_tag.is_empty());
        assert!(out.tokens.chunks.is_empty());
    }

    #[test]
    fn per_tagは差分コストで2番目以降は区切りを含む() {
        // 既知ベクタ: "1girl, solo" = 4。per_tag = [2, 2](1girl=2、solo=1+区切りカンマ1)
        let s = slots(&[("subject", &["1girl", "solo"])]);
        let out = compose(&s).unwrap();
        assert_eq!(out.tokens.total, 4);
        let counts: Vec<usize> = out.tokens.per_tag.iter().map(|p| p.count).collect();
        assert_eq!(counts, vec![2, 2]);
    }

    #[test]
    fn 記号末尾タグとカンマのBPEマージでもper_tagの和はtotalに厳密一致する() {
        // 既知ベクタ: "hatsune miku (vocaloid), smile, school uniform" = 11。
        // 単体和10+区切り2=12 にはならない(")," が1トークンにマージされるため)
        let s = slots(&[
            ("character", &["hatsune miku (vocaloid)"]),
            ("expression", &["smile"]),
            ("attire", &["school uniform"]),
        ]);
        let out = compose(&s).unwrap();
        assert_eq!(out.tokens.total, 11);
        let sum: usize = out.tokens.per_tag.iter().map(|p| p.count).sum();
        assert_eq!(sum, out.tokens.total);
    }

    #[test]
    fn per_tagはエスケープ前のタグ名でカウントする() {
        // 先頭タグの差分コスト = 単体カウント。"hatsune miku (vocaloid)" は実体テキストで
        // 7 トークン(エスケープ後の \ を数えない)
        let s = slots(&[("character", &["hatsune miku (vocaloid)"])]);
        let out = compose(&s).unwrap();
        assert_eq!(out.tokens.per_tag[0].tag, "hatsune miku (vocaloid)");
        assert_eq!(out.tokens.per_tag[0].count, 7);
        assert_eq!(out.tokens.total, 7);
    }

    #[test]
    fn chunksは75トークンで機械的に分割する() {
        // "looking at viewer" = 3 トークン。19個 + 区切り18 = 75 → [75]、20個 + 19 = 79 → [75, 4]
        let nineteen: Vec<&str> = vec!["looking at viewer"; 19];
        let s = slots(&[("framing", &nineteen)]);
        assert_eq!(compose(&s).unwrap().tokens.chunks, vec![75]);

        let twenty: Vec<&str> = vec!["looking at viewer"; 20];
        let s = slots(&[("framing", &twenty)]);
        let out = compose(&s).unwrap();
        assert_eq!(out.tokens.total, 79);
        assert_eq!(out.tokens.chunks, vec![75, 4]);
    }

    #[test]
    fn 代表的なスロット構造のスナップショット() {
        let s = slots(&[
            ("subject", &["1girl", "solo"]),
            ("character", &["hatsune miku (vocaloid)"]),
            ("expression", &["smile"]),
            ("attire", &["school uniform"]),
            ("location", &["classroom"]),
        ]);
        insta::assert_json_snapshot!(compose(&s).unwrap());
    }
}
