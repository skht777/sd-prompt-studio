//! CLIP トークンカウント(instant-clip-tokenizer ラッパ)
//!
//! - カウントは BOS/EOS を含まない(= A1111 の X/75 表示の X と同じ定義)
//! - SDXL の CLIP-L/CLIP-G はテキスト部の BPE が同一のため、本カウンタ1つで両エンコーダをカバーする
//! - トークンカウントはエスケープ前の実体テキストに対して行う(呼び出し側の規約。spec §3)

use std::sync::LazyLock;

use instant_clip_tokenizer::Tokenizer;

// Tokenizer::new() は vocab(3.2MB 同梱)の HashMap 構築が高コストのため、プロセスで1回だけ生成する
static TOKENIZER: LazyLock<Tokenizer> = LazyLock::new(Tokenizer::new);

/// テキストの CLIP トークン数を返す(BOS/EOS を含まない)
pub fn count(text: &str) -> usize {
    let mut tokens = Vec::new();
    TOKENIZER.encode(text, &mut tokens);
    tokens.len()
}

/// 初回リクエストのレイテンシを避けるため、起動時に vocab 構築を先行実行する
pub fn warmup() {
    LazyLock::force(&TOKENIZER);
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use rstest::rstest;

    use super::*;

    // 既知ベクタの出典: HF CLIPTokenizerFast("openai/clip-vit-large-patch14")で算出(2026-07-07)。
    // len(input_ids) - 2 で BOS/EOS を除外(A1111 の X/75 の X と同じ定義)。
    // "Hi there" は instant-clip-tokenizer ドキュメントの例とも一致する
    #[rstest]
    #[case("", 0)]
    #[case(",", 1)]
    #[case("Hi there", 2)]
    #[case("1girl", 2)]
    #[case("solo", 1)]
    #[case("school uniform", 2)]
    #[case("looking at viewer", 3)]
    #[case("hatsune miku (vocaloid)", 7)]
    #[case("watercolor (medium)", 4)]
    #[case("1girl, solo", 4)]
    #[case("hatsune miku (vocaloid), smile", 8)]
    #[case("hatsune miku (vocaloid), smile, school uniform", 11)]
    #[case("watercolor (medium), re:zero [special]", 10)]
    #[case(
        "1girl, solo, long hair, looking at viewer, smile, school uniform, classroom",
        18
    )]
    fn 既知プロンプトのトークン数がA1111定義と一致する(
        #[case] text: &str,
        #[case] expected: usize,
    ) {
        assert_eq!(count(text), expected);
    }

    #[test]
    fn 文字で終わるタグの区切りカンマは1トークンとして加算される() {
        assert_eq!(count("1girl, solo"), count("1girl") + count("solo") + 1);
    }

    #[test]
    fn 記号で終わるタグは区切りカンマとBPEマージされ単体和より小さくなる() {
        // ")," が1トークンにマージされるため、単体和 7+1 + 区切り1 = 9 ではなく 8 になる。
        // これが per_tag を「単体カウント」ではなく「差分コスト」で定義する根拠(spec §3)
        assert!(
            count("hatsune miku (vocaloid), smile")
                < count("hatsune miku (vocaloid)") + count("smile") + 1
        );
    }
}
