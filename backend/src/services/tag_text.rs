//! タグ文字列のプリミティブ(正準化・エスケープ・重み整形・トークン計数)
//!
//! compose / validate / decompose が共有する純粋関数群。トークン計数の意味論
//! (実体テキスト計数・`per_tag` は prefix 差分コスト・75 チャンク機械分割)は
//! M1c で確立した規約であり、変更時は既知ベクタテストの再実測を伴うこと。

use std::collections::HashMap;
use std::hash::BuildHasher;

use serde::Serialize;

use crate::services::{query_norm, tokens};

/// 1チャンクのトークン上限(CLIP 77 から BOS/EOS を除いた実効値。spec-product §2.4)
pub const CHUNK_SIZE: usize = 75;

#[derive(Debug, Serialize)]
pub struct PerTag {
    pub tag: String,
    /// 由来スロット軸(quality 注入分は "quality"。バジェットバーの色分けに使う — M3 設計 §8)
    pub axis: String,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct TokenInfo {
    pub total: usize,
    pub per_tag: Vec<PerTag>,
    pub chunks: Vec<usize>,
}

/// タグ名を正準化する: normalize(NFKC・小文字・_→スペース等)→ エイリアス解決(未登録は素通し)
#[must_use]
pub fn canonical_name<S: BuildHasher>(name: &str, aliases: &HashMap<String, String, S>) -> String {
    let normalized = query_norm::normalize_query(name);
    aliases.get(&normalized).cloned().unwrap_or(normalized)
}

/// ", " 区切りのプリセット文字列を個別タグへ分解する
#[must_use]
pub fn split_tags(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// 重みの表示形式: 1.0 は None(素通し)、その他は最大2桁・末尾0除去
#[must_use]
pub fn format_weight(weight: Option<f64>) -> Option<String> {
    let w = weight?;
    if (w - 1.0).abs() < 1e-9 {
        return None;
    }
    let s = format!("{w:.2}");
    Some(s.trim_end_matches('0').trim_end_matches('.').to_string())
}

/// タグ列を実体テキストとして計数する(`per_tag` は prefix 差分コスト。M1c の意味論)。
/// entries は (name, axis) — 順序は直列化順(`ordered_entries`)と同一が契約
#[must_use]
pub fn count_tag_sequence<'a>(entries: impl Iterator<Item = (&'a str, &'a str)>) -> TokenInfo {
    let mut per_tag = Vec::new();
    let mut prefix = String::new();
    let mut prev = 0;
    for (name, axis) in entries {
        if !prefix.is_empty() {
            prefix.push_str(", ");
        }
        prefix.push_str(name);
        let counted = tokens::count(&prefix);
        per_tag.push(PerTag {
            tag: name.to_string(),
            axis: axis.to_string(),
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
#[must_use]
pub fn escape_tag(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if matches!(c, '(' | ')' | '[' | ']' | ':') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// タグ1個をエスケープ+重み記法で描画する(compose / export が共有)
#[must_use]
pub fn render_tag(name: &str, weight: Option<f64>) -> String {
    let escaped = escape_tag(name);
    match format_weight(weight) {
        Some(w) => format!("({escaped}:{w})"),
        None => escaped,
    }
}

/// A1111 の重み記法を剥がして CLIP に渡る実体テキストへ変換する(`negative_preset` の計数用)
/// - 未エスケープの ( ) [ ] を除去し、閉じ括弧直前の :数値 を落とす。
///   A1111 自身が未エスケープ括弧を強調構文として解釈する(リテラル括弧は \( 必須)ため、
///   括弧を一律に剥がすのが実機の挙動に忠実(深さ追跡は不要)
/// - \( 等のエスケープは実体の文字として残す(\ は除去)。"re:zero" のような数値でないコロンは保存
/// - 単層のみ対応(seeds のプリセット文字列が対象。入れ子は想定外)
#[must_use]
pub fn strip_weight_syntax(text: &str) -> String {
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
            ':' => {
                // 数値保留中に再度コロンが来た場合、保留分は重みでないと確定するため書き戻す
                if let Some(buf) = colon_buf.take() {
                    out.push(':');
                    out.push_str(&buf);
                }
                colon_buf = Some(String::new());
            }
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
#[must_use]
pub fn chunk_counts(total: usize) -> Vec<usize> {
    let mut chunks = vec![CHUNK_SIZE; total / CHUNK_SIZE];
    if !total.is_multiple_of(CHUNK_SIZE) {
        chunks.push(total % CHUNK_SIZE);
    }
    chunks
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn render_tagは重みとエスケープを合成して描画する() {
        assert_eq!(render_tag("smile", Some(0.8)), "(smile:0.8)");
        assert_eq!(render_tag("smile", Some(1.0)), "smile");
        assert_eq!(render_tag("smile", None), "smile");
        assert_eq!(
            render_tag("hatsune miku (vocaloid)", Some(1.2)),
            "(hatsune miku \\(vocaloid\\):1.2)"
        );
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

    #[test]
    fn 重みストリッパーはコロン数値の直後の再コロンでも先行部分を失わない() {
        // "foo:1:bar" — 1つ目の ":1" は数値バッファに入るが、2つ目の ":" が来た時点で
        // 数値でないコロン語と確定するため ":1" を書き戻してから続行する
        assert_eq!(strip_weight_syntax("foo:1:bar"), "foo:1:bar");
        assert_eq!(strip_weight_syntax("a:1.5:b, c"), "a:1.5:b, c");
    }
}
