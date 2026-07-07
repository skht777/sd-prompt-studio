//! 検索クエリの正規化と FTS5 クエリ文字列の組み立て
//!
//! pipeline 側の `ja_norm` 生成(NFKC + カタカナ→ひらがな + 小文字)と同じ規約で
//! クエリを正規化する。規約がずれると FTS がヒットしない。

use unicode_normalization::UnicodeNormalization;

/// 検索クエリを正規化する: NFKC → 小文字 → カタカナ→ひらがな → `_`→スペース(顔文字は保持)→ trim
/// (pipeline の `normalize_ja` / `normalize_tag_name` と整合する検索側の規約)
#[must_use]
pub fn normalize_query(raw: &str) -> String {
    let nfkc: String = raw.nfkc().collect();
    let folded: String = nfkc
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            _ => c,
        })
        .collect();
    fold_underscores(folded.trim())
}

/// pipeline の `normalize_tag_name` と同じ規約: `_` 区切りのパーツに 2 文字以上が
/// あるときだけスペースへ変換する(顔文字 `^_^` / `o_o` / `+_+` を壊さない)
fn fold_underscores(s: &str) -> String {
    if s.contains('_') && s.split('_').any(|p| p.chars().count() >= 2) {
        s.replace('_', " ")
    } else {
        s.to_string()
    }
}

/// FTS5 の MATCH に安全に渡す文字列リテラルへ変換する。
/// `^_^` 等の記号タグが構文エラーになるため必須(実機検証済み)。
#[must_use]
pub fn fts_phrase(normalized: &str) -> String {
    format!("\"{}\"", normalized.replace('"', "\"\""))
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::カタカナ折り畳み("セーラー", "せーらー")]
    #[case::全角と大文字("ＡＢＣ", "abc")]
    #[case::アンダースコア吸収("school_uniform", "school uniform")]
    #[case::前後空白("  Smile ", "smile")]
    #[case::漢字はそのまま("制服", "制服")]
    #[case::顔文字はアンダースコアを保持("^_^", "^_^")]
    #[case::顔文字2("+_+", "+_+")]
    #[case::パーツに2文字以上があれば変換("d.va_(overwatch)", "d.va (overwatch)")]
    fn クエリを正規化する(#[case] raw: &str, #[case] expected: &str) {
        assert_eq!(normalize_query(raw), expected);
    }

    #[rstest]
    #[case::顔文字("^_^", "\"^_^\"")]
    #[case::内部クォート("se\"ifuku", "\"se\"\"ifuku\"")]
    #[case::通常語("seifuku", "\"seifuku\"")]
    fn FTSリテラルはダブルクォートで包む(#[case] q: &str, #[case] expected: &str) {
        assert_eq!(fts_phrase(q), expected);
    }
}
