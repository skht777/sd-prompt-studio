# M2b 検証エンジン+decompose+レシピ保存 実装プラン

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** compose レスポンスに 11 ルールの警告(ワンクリック修正付き)を載せ、既存プロンプトの逆分解取り込み(decompose)と user.sqlite へのレシピ保存を実装して M2(ドッグフーディング開始条件)を完成させる。

**Architecture:** compose を「正準化(CanonicalBoard)→ 直列化」に内部分割し、検証エンジンは CanonicalBoard と直列化結果を入力とする純粋関数 `validate()` として services に置く(ルーターが合成)。ルールの閾値・辞書は `seeds/rules/*.yaml`(起動時ロード)。decompose は catalog 照会を伴う service(spawn_blocking)。レシピは新設 user.sqlite(WAL)に保存し、書き込みは user.sqlite のみ(catalog は読み取り専用の規約を維持)。

**Tech Stack:** Rust axum 0.8 + rusqlite(bundled)+ serde_norway + rstest/insta / React 19 + TanStack Query + zustand + vitest / Playwright

**重要度: S**(新規データストア user.sqlite・スキーマ新設・API 多数追加)→ **codex チェック必須**(`06_planning.md`)

**ブランチ:** `feat/m2b-validation-recipes`(main から作成)

**上位仕様:** `docs/superpowers/specs/2026-07-07-m2-design.md` §6-§9 / `docs/spec-product.md` §3.4, §3.6

## Global Constraints

以下は全タスクの暗黙の要求事項。逸脱はレビューで差し戻す。

1. **トークン計数の意味論(M1c/M2a 確立・不変)**: カウント対象は CLIP に渡る実体テキスト(重み記法・エスケープを剥がしたタグ名の `", "` 連結)。`per_tag` は prefix 差分コスト(`sum(per_tag) == total` 厳密)。チャンクは 75 で機械分割。**既存の既知ベクタテスト・insta スナップショット 5 件は 1 バイトも変えない**(compose 直列化の外部挙動は不変)。
2. **純粋関数の規約**(`01_architecture.md`): compose / validate は I/O を持たない純粋関数として `services/` に置く。decompose は catalog 照会を伴うが、パーサ部(構文処理)は純粋関数として分離しテストを厚くする。
3. **プリセット駆動・辞書駆動**: ルールの閾値(30 語・1.5 等)・方言マーカー・矛盾ペア・否定形置換・品質語彙はすべて `seeds/rules/*.yaml` に置く。**Rust/TS コードに値をハードコードしない**(75 トークン境界のみ CLIP の仕様値として `tag_text::CHUNK_SIZE` を使う)。
4. **Warning の契約**: `warnings[]` は compose レスポンスに載せる(独立 API なし)。`Warning = {rule, severity: error|warning|info, message, targets: [{axis, tag}], fix?}`。**`targets.tag` はリクエスト時の表記(source)**を返す — フロントの slotStore はユーザーが入力した表記のまま保持しており、fix はその表記で `removeTag`/置換するため。fix は `remove_tags` / `replace_tag` / `choose_remove` の 3 アクションのみ。
5. **DB の規約**(`backend-rust.md`): catalog.sqlite は読み取り専用。書き込みは user.sqlite のみ。rusqlite 操作は `tokio::task::spawn_blocking` 内。SQL は必ずパラメータバインド(`?1` 形式。IN 句はプレースホルダ生成+`params_from_iter`)。
6. **エラーモデル**: `{"error": str, "code": str}`(`routers/support.rs::error_response`)。不明モデル=400 `unknown-model`、不明スロット=400 `unknown-slot`、不明プロファイル=400 `unknown-profile`、レシピ不存在=404 `recipe-not-found`。
7. **コード品質**: clippy pedantic(`-D warnings`)、`unwrap()`/`expect()` はテスト以外禁止、`thiserror` でサービス層エラー、テスト名は日本語、コメントは仕様(why/what)を日本語で。TS は oxlint/`any` 禁止、Props は interface。
8. **ファイル 500 行目安**(空行・コメント除外)。compose.rs は Task 1 で分割する。
9. **1 論理変更 = 1 コミット**(Conventional Commits、scope 例: `feat(validate)` / `feat(decompose)` / `feat(recipes)` / `refactor(compose)`)。コミット前にテストが通っていること。リファクタと機能追加は別コミット(Tidy First)。
10. **e2e**: 専用ポート 8801/5874。user.sqlite は e2e 起動時に一時パスで新規作成。
11. **外部資産の実パス・出典をコミット対象ファイルに書かない**(`07_data_rules.md`)。seeds/rules の辞書値は本プランに記載の確定値をそのまま使う(実カタログ突合済み)。

## File Structure

```
backend/src/services/tag_text.rs     新規: タグ文字列プリミティブ(escape/weight/計数/正準化)— Task 1
backend/src/services/compose.rs      変更: canonicalize/serialize_board 分割(Task 6)
backend/src/services/rules.rs        新規: seeds/rules ローダ(RuleSet)— Task 5
backend/src/services/validate.rs     新規: 検証エンジン(Warning/Fix/Profile/validate)— Task 7-9
backend/src/services/decompose.rs    新規: 逆分解(パーサ+軸振り分け)— Task 10-11
backend/src/services/user_db.rs      新規: user.sqlite 接続・スキーマ — Task 12
backend/src/services/recipes.rs      新規: レシピ CRUD — Task 12
backend/src/services/catalog.rs      変更: load_tag_vocabulary / lookup_axes 追加 — Task 4, 11
backend/src/services/presets.rs      変更: slot_order 値域検証 — Task 2
backend/src/routers/compose.rs       変更: profile 受理+warnings 出力 — Task 7
backend/src/routers/decompose.rs     新規 — Task 11
backend/src/routers/recipes.rs       新規 — Task 13
backend/src/state.rs                 変更: vocabulary/rules/user_db 追加 — Task 4, 5, 12
backend/src/main.rs                  変更: 起動ロード+--user-db — Task 4, 5, 12
backend/src/test_support.rs          変更: test_state 拡張 — Task 4, 5, 12
backend/tests/validate_snapshots.rs  新規: 警告スナップショット — Task 9
seeds/rules/*.yaml                   新規: 11 ルール辞書 — Task 5
pipeline/build_catalog.py            変更: negative-form 置換先の突合 — Task 5
pipeline/tests/test_build_catalog.py 変更: フィクスチャ統一(Task 3)+ rules 突合テスト(Task 5)
frontend/src/types/validate.ts       新規: Warning/Fix/Profile 型 — Task 14
frontend/src/types/recipes.ts        新規: Recipe 型 — Task 17
frontend/src/hooks/api/compose.ts    変更: warnings/profile — Task 14
frontend/src/hooks/api/decompose.ts  新規 — Task 16
frontend/src/hooks/api/recipes.ts    新規 — Task 17
frontend/src/stores/slotStore.ts     変更: setSlots/applyFix/profile/dismissed/レシピメタ — Task 14
frontend/src/components/WarningList.tsx   新規 — Task 15
frontend/src/components/ImportModal.tsx   新規 — Task 16
frontend/src/components/RecipeControls.tsx 新規(保存モーダル込み)— Task 17
frontend/src/components/RecipeListModal.tsx 新規 — Task 18
frontend/src/components/PreviewPane.tsx   変更: 警告リスト+インポート — Task 15, 16
frontend/src/App.tsx                 変更: 出力先セレクタ+レシピヘッダ — Task 15, 17
e2e/playwright.config.ts             変更: --user-db 一時パス — Task 19
e2e/tests/recipe-decompose.test.ts   新規 — Task 19
Dockerfile                           変更: ENV USER_DB_PATH — Task 12
```

依存方向: Task 1-3(Tidy First)→ Task 4-5(起動時ロード基盤)→ Task 6(compose 分割)→ Task 7-9(validate)→ Task 10-11(decompose)→ Task 12-13(recipes)→ Task 14-18(フロント)→ Task 19-20(e2e・最終検証)。

---

### Task 1: [Tidy First] compose.rs のプリミティブを tag_text.rs へ分割 + strip_weight_syntax 修正

M2a 最終レビューの持ち越し。compose.rs(669 行)からタグ文字列のプリミティブを `services/tag_text.rs` へ抽出する(**refactor コミット、振る舞い不変**)。その後、既知バグ `foo:1:bar` で先行数値バッファが消える件を修正する(**fix コミット、別コミット**)。

**Files:**
- Create: `backend/src/services/tag_text.rs`
- Modify: `backend/src/services/compose.rs`(抽出元。関数・型・テストを移設)
- Modify: `backend/src/services/mod.rs`(`pub mod tag_text;` 追加)

**Interfaces:**
- Produces(後続タスクが依存): `tag_text::{CHUNK_SIZE, PerTag, TokenInfo, canonical_name, split_tags, escape_tag, format_weight, strip_weight_syntax, count_tag_sequence, chunk_counts}`。compose.rs は `pub use super::tag_text::{PerTag, TokenInfo};` で既存の公開パスを維持する。

- [ ] **Step 1: tag_text.rs を新規作成し、compose.rs から以下を移設する**

compose.rs から `CHUNK_SIZE` 定数、`PerTag` / `TokenInfo` 構造体、`canonical_name` / `split_tags` / `format_weight` / `count_tag_sequence` / `escape_tag` / `strip_weight_syntax` / `chunk_counts` 関数を**そのままの実装で**移動する(可視性は `pub` に統一)。ファイル先頭:

```rust
//! タグ文字列のプリミティブ(正準化・エスケープ・重み整形・トークン計数)
//!
//! compose / validate / decompose が共有する純粋関数群。トークン計数の意味論
//! (実体テキスト計数・per_tag は prefix 差分コスト・75 チャンク機械分割)は
//! M1c で確立した規約であり、変更時は既知ベクタテストの再実測を伴うこと。

use std::collections::HashMap;

use serde::Serialize;

use crate::services::{query_norm, tokens};

/// 1チャンクのトークン上限(CLIP 77 から BOS/EOS を除いた実効値。spec-product §2.4)
pub const CHUNK_SIZE: usize = 75;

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
```

続けて各関数を移動(実装は compose.rs の現行そのまま。doc コメントも一緒に移す):
`pub fn canonical_name(name: &str, aliases: &HashMap<String, String>) -> String`、
`pub fn split_tags(text: &str) -> Vec<String>`、
`pub fn format_weight(weight: Option<f64>) -> Option<String>`、
`pub fn count_tag_sequence<'a>(names: impl Iterator<Item = &'a str>) -> TokenInfo`、
`pub fn escape_tag(name: &str) -> String`、
`pub fn strip_weight_syntax(text: &str) -> String`、
`pub fn chunk_counts(total: usize) -> Vec<usize>`。

compose.rs 側は以下に変更:
- 移設した定義を削除し、`use crate::services::tag_text::{self, CHUNK_SIZE};` 等で参照(呼び出し箇所は `tag_text::canonical_name(...)` のように修飾するか use で個別 import)
- 公開パス互換のため compose.rs に `pub use super::tag_text::{PerTag, TokenInfo};` を残す(routers・統合テストの `services::compose::TokenInfo` 参照を壊さない)
- compose.rs 内のテストのうち `重みストリッパーは括弧と重みを剥がしエスケープとコロン語を保存する` を tag_text.rs の `#[cfg(test)]` へ移設(それ以外の compose テストは compose.rs に残す)

- [ ] **Step 2: 全テストが GREEN のままであることを確認**

Run: `cd backend && cargo test`
Expected: 既存テスト全件 PASS(移設のみで挙動不変。スナップショット 5 件も PASS)

Run: `cd backend && cargo clippy --all-targets -- -D warnings && cargo fmt --check`
Expected: warning なし

- [ ] **Step 3: refactor コミット**

```bash
git add backend/src/services/tag_text.rs backend/src/services/compose.rs backend/src/services/mod.rs
git commit -m "refactor(compose): タグ文字列プリミティブをtag_textへ分割 [M2b]"
```

- [ ] **Step 4: strip_weight_syntax の foo:1:bar バグの失敗テストを書く**

tag_text.rs のテストに追加:

```rust
#[test]
fn 重みストリッパーはコロン数値の直後の再コロンでも先行部分を失わない() {
    // "foo:1:bar" — 1つ目の ":1" は数値バッファに入るが、2つ目の ":" が来た時点で
    // 数値でないコロン語と確定するため ":1" を書き戻してから続行する
    assert_eq!(strip_weight_syntax("foo:1:bar"), "foo:1:bar");
    assert_eq!(strip_weight_syntax("a:1.5:b, c"), "a:1.5:b, c");
}
```

Run: `cd backend && cargo test 重みストリッパーはコロン数値の直後の再コロンでも先行部分を失わない`
Expected: FAIL(現行実装は `:` が来ると `colon_buf = Some(String::new())` で先行バッファを破棄するため `foo:bar` になる)

- [ ] **Step 5: 最小修正を実装**

`strip_weight_syntax` の `':' =>` アームを次に変更:

```rust
            ':' => {
                // 数値保留中に再度コロンが来た場合、保留分は重みでないと確定するため書き戻す
                if let Some(buf) = colon_buf.take() {
                    out.push(':');
                    out.push_str(&buf);
                }
                colon_buf = Some(String::new());
            }
```

- [ ] **Step 6: テストが通ることを確認**

Run: `cd backend && cargo test strip`(tag_text の全ストリッパーテスト)
Expected: 既存ケース含め全 PASS

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS

- [ ] **Step 7: fix コミット**

```bash
git add backend/src/services/tag_text.rs
git commit -m "fix(compose): 重みストリッパーのコロン数値再コロンで先行部分が消える件を修正 [M2b]"
```

---

### Task 2: [Tidy First] presets の slot_order 値域検証

M2a 最終レビューの持ち越し(negative 掲載ハザード: slot_order に `negative` 等の未知軸を書くと compose の直列化対象に混入する)。`slot_order` の各エントリが「12 コンテンツ軸 + quality」以外なら起動エラーにする。

**Files:**
- Modify: `backend/src/services/presets.rs`

**Interfaces:**
- Produces: `PresetError::UnknownSlotAxis { file: String, axis: String }`(新バリアント)

- [ ] **Step 1: 失敗するテストを書く**

presets.rs のテストに追加:

```rust
#[test]
fn slot_orderに未知の軸があるプリセットはエラー() {
    let dir = tempfile::tempdir().unwrap();
    let body = std::fs::read_to_string(seeds_models_dir().join("noobai-xl-vpred.yaml"))
        .unwrap()
        .replace("  - quality", "  - quality\n  - negative");
    std::fs::write(dir.path().join("bad.yaml"), body).unwrap();
    let err = PresetRegistry::load(dir.path()).unwrap_err();
    assert!(matches!(err, PresetError::UnknownSlotAxis { axis, .. } if axis == "negative"));
}
```

Run: `cd backend && cargo test slot_orderに未知の軸があるプリセットはエラー`
Expected: FAIL(現行はロード成功してしまう)

- [ ] **Step 2: 実装**

`PresetError` にバリアント追加:

```rust
    #[error("{file} の slot_order に未知の軸があります: {axis}")]
    UnknownSlotAxis { file: String, axis: String },
```

`PresetRegistry::load` の必須軸チェックの直後(`seen.insert` の前)に追加:

```rust
            // slot_order は 12 コンテンツ軸 + quality のみ許容する
            // (negative や other を書くと直列化対象に混入するため起動エラーにする)
            for axis in &preset.slot_order {
                if axis != "quality" && !REQUIRED_SLOT_AXES.contains(&axis.as_str()) {
                    return Err(PresetError::UnknownSlotAxis {
                        file,
                        axis: axis.clone(),
                    });
                }
            }
```

注意: `file` の move が二重にならないよう、既存の `MissingSlotAxis` ループと同様に `file.clone()` が必要なら調整する(両ループとも `file` を消費し得るため、先に検査する側で `file.clone()`)。

- [ ] **Step 3: テストが通ることを確認**

Run: `cd backend && cargo test presets && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS(実 seeds 5 プリセットは 13 エントリすべて許容内のため既存テストも PASS)

- [ ] **Step 4: コミット**

```bash
git add backend/src/services/presets.rs
git commit -m "feat(presets): slot_orderの値域検証を追加(未知軸は起動エラー) [M2b]"
```

---

### Task 3: [Tidy First] pipeline テストのフィクスチャ統一

M2a Task 3 の持ち越し。`test_validate_seedsはslots_subjectの未知タグを検出する` が in-memory DB を独自構築しており、共有フィクスチャ `db_with_tags` と重複している。統一する(`04_testing.md`: フィクスチャ共有)。

**Files:**
- Modify: `pipeline/tests/test_build_catalog.py`

- [ ] **Step 1: テストを db_with_tags フィクスチャへ書き換える**

`test_validate_seedsはslots_subjectの未知タグを検出する` を以下に置換(fixtures/danbooru.csv には 1girl が含まれるため同じ検証が可能):

```python
def test_validate_seedsはslots_subjectの未知タグを検出する(db_with_tags, tmp_path):
    _write_seed(tmp_path / "slots", "subject.yaml", "tags: [1girl, no_such_subject_tag]\n")
    # rating はカタログ外語彙のため突合されない(存在しない語でもエラーにならない)
    _write_seed(tmp_path / "slots", "rating.yaml", "tags: [general]\n")
    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)
    assert any("no_such_subject_tag" in e for e in errors)
    assert not any("rating" in e for e in errors)
```

(`import sqlite3` が他で未使用になる場合は import も整理する — 他のテストで使用中なら残す)

- [ ] **Step 2: pipeline テストが通ることを確認**

Run: `cd pipeline && python3 -m pytest tests/ -v`
Expected: 全 PASS

- [ ] **Step 3: コミット**

```bash
git add pipeline/tests/test_build_catalog.py
git commit -m "test(pipeline): validate_seedsテストをdb_with_tagsフィクスチャへ統一 [M2b]"
```

---

### Task 4: 顔文字正規化の pipeline 整合 + タグ語彙の起動時ロード(unknown-tag 判定基盤)

2 つの独立コミットからなる。

**(a) 顔文字タグの正規化不一致の修正**: `query_norm::normalize_query` は `_`→スペースを無条件に適用するため、`^_^` が `^ ^` になり catalog の正準名(`^_^` のまま格納)と一致しない。pipeline の `normalize_tag_name` は「`_` 区切りのパーツに 2 文字以上があるときだけ変換」する規約(顔文字 `^_^` / `o_o` / `+_+` / `@_@` を保持。`pipeline/tests` のパラメータ表が正)。このままだと M2b の unknown-tag が顔文字タグで誤発火し、compose の正準化出力も `^ ^` に壊れるため、backend 側を pipeline 規約に揃える。

**(b) タグ語彙の起動時ロード**: catalog の tags 名を起動時に全ロードして AppState に保持する(M2 設計 §6 unknown-tag)。`names`(存在判定用 HashSet)と `by_popularity`(post_count 降順 Vec — 近傍候補の上位 3 件抽出用)の二本立て。catalog 不在時は空で縮退(unknown-tag ルールは語彙が空なら発火しない — Task 8)。

**Files:**
- Modify: `backend/src/services/query_norm.rs`(顔文字保持)
- Modify: `backend/src/services/catalog.rs`(TagVocabulary + load_tag_vocabulary)
- Modify: `backend/src/state.rs`(`vocabulary: Arc<TagVocabulary>`)
- Modify: `backend/src/main.rs`(起動ロード+縮退 warn)
- Modify: `backend/src/test_support.rs`(test_state に組み込み)

**Interfaces:**
- Produces: `catalog::TagVocabulary { pub names: HashSet<String>, pub by_popularity: Vec<String> }`(`Default` 派生)、`Catalog::load_tag_vocabulary() -> Result<TagVocabulary, CatalogError>`、`AppState.vocabulary: Arc<TagVocabulary>`

- [ ] **Step 1: 顔文字正規化の失敗するテストを書く(query_norm.rs の rstest ケースに追加)**

```rust
    #[case::顔文字はアンダースコアを保持("^_^", "^_^")]
    #[case::顔文字2("+_+", "+_+")]
    #[case::パーツに2文字以上があれば変換("d.va_(overwatch)", "d.va (overwatch)")]
```

Run: `cd backend && cargo test クエリを正規化する`
Expected: FAIL(`^_^` → `^ ^` になる)

- [ ] **Step 2: normalize_query を pipeline 規約に揃える**

`normalize_query` の per-char `'_' => ' '` 変換を削除し、文字列全体での判定に変更:

```rust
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

/// pipeline の normalize_tag_name と同じ規約: `_` 区切りのパーツに 2 文字以上が
/// あるときだけスペースへ変換する(顔文字 `^_^` / `o_o` / `+_+` を壊さない)
fn fold_underscores(s: &str) -> String {
    if s.contains('_') && s.split('_').any(|p| p.chars().count() >= 2) {
        s.replace('_', " ")
    } else {
        s.to_string()
    }
}
```

あわせて `backend/src/services/catalog.rs` の既存テスト `顔文字クエリでも構文エラーにならない` 内の
陳腐化するコメント(「^_^ は正規化で "^ ^"(3文字)になり…」)を実態(`^_^` のまま FTS に渡る)へ更新する。

Run: `cd backend && cargo test`
Expected: 全 PASS(`school_uniform` 等の既存ケース・M1b 検索テスト・compose 既知ベクタは無修正で PASS。`顔文字クエリでも構文エラーにならない` は「エラーにならない」ことのみの検証のため影響なし)

- [ ] **Step 3: (a) をコミット**

```bash
git add backend/src/services/query_norm.rs backend/src/services/catalog.rs
git commit -m "fix(catalog): 顔文字タグの正規化をpipeline規約に整合(^_^を保持) [M2b]"
```

- [ ] **Step 4: タグ語彙ロードの失敗するテストを書く**

catalog.rs のテストに追加(件数はフィクスチャ増減に耐えるよう固定しない):

```rust
    #[test]
    fn タグ語彙をpost数降順でロードできる() {
        let cat = build_test_catalog();
        let vocab = Catalog::new(&cat.path).load_tag_vocabulary().unwrap();
        assert!(vocab.names.contains("school uniform"));
        assert_eq!(vocab.names.len(), vocab.by_popularity.len());
        // post_count 降順: 1girl(4114588) が先頭
        assert_eq!(vocab.by_popularity[0], "1girl");
    }
```

Run: `cd backend && cargo test タグ語彙をpost数降順でロードできる`
Expected: FAIL(コンパイルエラー: `load_tag_vocabulary` 未定義)

- [ ] **Step 5: 実装**

catalog.rs に追加(`use std::collections::{HashMap, HashSet};` へ拡張):

```rust
/// 起動時にロードする catalog の全タグ語彙(M2 設計 §6 unknown-tag 判定用)
/// - `names`: 存在判定用。空 = catalog 縮退(unknown-tag ルールは発火させない)
/// - `by_popularity`: post_count 降順。前方一致の近傍候補を先頭から拾うと人気順になる
#[derive(Debug, Default)]
pub struct TagVocabulary {
    pub names: HashSet<String>,
    pub by_popularity: Vec<String>,
}

impl Catalog {
    /// tags 全名を post_count 降順でロードする(起動時に1回)
    pub fn load_tag_vocabulary(&self) -> Result<TagVocabulary, CatalogError> {
        let conn = self.open()?;
        let mut stmt = conn.prepare("SELECT name FROM tags ORDER BY post_count DESC, name")?;
        let by_popularity: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let names = by_popularity.iter().cloned().collect();
        Ok(TagVocabulary {
            names,
            by_popularity,
        })
    }
}
```

(既存 `impl Catalog` ブロック内にメソッドとして追加してよい)

state.rs に `pub vocabulary: Arc<TagVocabulary>,` を追加(`use crate::services::catalog::{Catalog, TagVocabulary};`)。

main.rs の aliases ロードの直後に追加:

```rust
    // タグ語彙(unknown-tag 判定用)。catalog 不在時は空で縮退(ルール側で発火抑止)
    let vocabulary = match catalog.load_tag_vocabulary() {
        Ok(v) => {
            tracing::info!("タグ語彙 {} 件をロード", v.by_popularity.len());
            v
        }
        Err(e) => {
            tracing::warn!("タグ語彙をロードできません({e})。unknown-tag 検証は無効になります");
            sd_prompt_studio_backend::services::catalog::TagVocabulary::default()
        }
    };
```

`AppState` 構築に `vocabulary: Arc::new(vocabulary),` を追加。

test_support.rs の `test_state` に追加:

```rust
    let vocabulary = catalog.load_tag_vocabulary().unwrap_or_default();
```

と `vocabulary: Arc::new(vocabulary),`。

- [ ] **Step 6: テスト・lint 確認**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS

- [ ] **Step 7: (b) をコミット**

```bash
git add backend/src/services/catalog.rs backend/src/state.rs backend/src/main.rs backend/src/test_support.rs
git commit -m "feat(catalog): タグ語彙の起動時ロードを追加(unknown-tag基盤) [M2b]"
```

---

### Task 5: seeds/rules 11 ファイル + RuleSet ローダ + pipeline 突合

検証ルールの辞書 YAML(1 ルール 1 ファイル、スキーマ `{rule, severity, params}`)と、起動時ロードの `services/rules.rs` を作る。負荷値・辞書値は以下の確定値をそのまま使う(**実カタログ突合済み**: conflict ペア・negative-form 置換先は実在確認済み、negative-form 検出キーと dialect マーカーはカタログ非実在の語で構成)。pipeline の `validate_seeds` に negative-form 置換先の突合を追加する(置換先はユーザーに提示するタグのため `07_data_rules.md` の混入禁止規約の対象)。

**Files:**
- Create: `seeds/rules/token-overflow.yaml` / `quality-cut.yaml` / `chunk-straddle.yaml` / `unknown-tag.yaml` / `conflict.yaml` / `dialect-mix.yaml` / `negative-form.yaml` / `neg-overload.yaml` / `overweight.yaml` / `quality-position.yaml` / `escape.yaml`
- Create: `backend/src/services/rules.rs`
- Modify: `backend/src/services/mod.rs`(`pub mod rules;`)
- Modify: `backend/src/state.rs` / `backend/src/main.rs` / `backend/src/test_support.rs`(起動ロード配線)
- Modify: `pipeline/build_catalog.py`(validate_seeds 拡張)+ `pipeline/tests/test_build_catalog.py`

**Interfaces:**
- Produces: `rules::{Severity, RuleSet, RuleError}`。`RuleSet::load(rules_dir: &Path) -> Result<RuleSet, RuleError>`。フィールド(Task 7-9 が参照):
  - `token_overflow/quality_cut/chunk_straddle/unknown_tag/escape: RuleMeta { severity }`
  - `conflict: ConflictRule { severity, pairs: Vec<(String, String)> }`
  - `dialect_mix: DialectRule { severity, applies_to_arch: Vec<String>, markers: Vec<String> }`
  - `negative_form: NegativeFormRule { severity, replacements: BTreeMap<String, String> }`
  - `neg_overload: NegOverloadRule { severity, max_tags: usize }`
  - `overweight: OverweightRule { severity, max_weight: f64 }`
  - `quality_position: QualityPositionRule { severity, vocab: Vec<String> }`
- `AppState.rules: Arc<RuleSet>`

- [ ] **Step 1: seeds/rules の 11 YAML を作成(以下の内容をバイト単位でそのまま)**

`seeds/rules/token-overflow.yaml`:

```yaml
# 75トークン超過(spec-product §3.4)。切り捨て系プロファイルでは error に昇格(Rust側)
rule: token-overflow
severity: warning
```

`seeds/rules/quality-cut.yaml`:

```yaml
# 末尾品質タグが第2チャンク以降へ落ちた(spec-product §3.4)。切り捨て系では error に昇格
rule: quality-cut
severity: warning
```

`seeds/rules/chunk-straddle.yaml`:

```yaml
# タグが75トークン境界を跨いで分断された(spec-product §3.4)
rule: chunk-straddle
severity: info
```

`seeds/rules/unknown-tag.yaml`:

```yaml
# カタログに存在しないタグ(spec-product §3.4)。静的シード・品質語彙は判定対象外(Rust側)
rule: unknown-tag
severity: warning
```

`seeds/rules/conflict.yaml`:

```yaml
# 矛盾ペア(spec-product §3.4)。同一軸内の語包含(smile ⊂ light smile)は info で別扱い(Rust側)
# ペアは正準名(スペース区切り)で記載。初期は物理的に両立しない少数ペアのみ、YAML追加で拡張
rule: conflict
severity: warning
params:
  pairs:
    - [day, night]
    - [indoors, outdoors]
    - [open mouth, closed mouth]
    - [standing, sitting]
    - [from above, from below]
    - [solo, multiple girls]
    - [solo, multiple boys]
```

`seeds/rules/dialect-mix.yaml`:

```yaml
# Pony系方言タグ × Illustrious/NoobAI系プリセット(spec-product §3.4)
# マーカーは正準名(underscore→スペース変換後)。score系・source系・rating系はPony V6の学習語彙
rule: dialect-mix
severity: error
params:
  applies_to_arch: [illustrious, noobai]
  markers:
    - score 9
    - score 8
    - score 7
    - score 6
    - score 5
    - score 4
    - score 8 up
    - score 7 up
    - score 6 up
    - score 5 up
    - score 4 up
    - source anime
    - source cartoon
    - source furry
    - source pony
    - rating safe
    - rating questionable
    - rating explicit
```

`seeds/rules/negative-form.yaml`:

```yaml
# 否定形表現 → Danbooru の肯定形タグへの置換提案(spec-product §3.4)
# キーはカタログに存在しない否定形(実カタログで非実在を確認済み)、
# 値は実在する正準タグ(pipeline validate_seeds で突合される)
rule: negative-form
severity: warning
params:
  replacements:
    without humans: no humans
    no clothes: nude
    without clothes: nude
    no sleeves: sleeveless
    no background: simple background
    without background: simple background
```

`seeds/rules/neg-overload.yaml`:

```yaml
# ネガティブの語数超過(spec-product §3.4)。プリセット分+ユーザー分の合計で判定
rule: neg-overload
severity: warning
params:
  max_tags: 30
```

`seeds/rules/overweight.yaml`:

```yaml
# 重み超過 = Deep Fried の恐れ(spec-product §3.4)。実用レンジ上限 1.5
rule: overweight
severity: warning
params:
  max_weight: 1.5
```

`seeds/rules/quality-position.yaml`:

```yaml
# 品質語彙のスロット手動投入を検出(spec-product §3.4 quality-position)
# 品質タグはプリセットが quality_position に従い自動配置するため、手動分は削除を提案する
rule: quality-position
severity: warning
params:
  vocab:
    - masterpiece
    - best quality
    - amazing quality
    - very aesthetic
    - absurdres
    - newest
    - highres
    - high quality
    - ultra-detailed
```

`seeds/rules/escape.yaml`:

```yaml
# 未エスケープ括弧(spec-product §3.4)。compose は自動エスケープするため、
# 検出面は decompose の入力テキスト(取り込み時に自動修正して notes で通知)
rule: escape
severity: warning
```

- [ ] **Step 2: rules.rs の失敗するテストを書く**

`backend/src/services/rules.rs` を作成しテストから書く:

```rust
#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::path::Path;

    use super::*;

    fn rules_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/rules")
    }

    #[test]
    fn 実seedsの11ルールをロードできる() {
        let rules = RuleSet::load(&rules_dir()).unwrap();
        assert_eq!(rules.dialect_mix.severity, Severity::Error);
        assert!(rules.dialect_mix.markers.contains(&"score 9".to_string()));
        assert_eq!(rules.dialect_mix.applies_to_arch, ["illustrious", "noobai"]);
        assert_eq!(rules.neg_overload.max_tags, 30);
        assert!((rules.overweight.max_weight - 1.5).abs() < 1e-9);
        assert_eq!(
            rules.negative_form.replacements.get("without humans"),
            Some(&"no humans".to_string())
        );
        assert!(
            rules
                .conflict
                .pairs
                .contains(&("day".to_string(), "night".to_string()))
        );
        assert!(rules.quality_position.vocab.contains(&"masterpiece".to_string()));
        assert_eq!(rules.token_overflow.severity, Severity::Warning);
        assert_eq!(rules.chunk_straddle.severity, Severity::Info);
    }

    #[test]
    fn ルールファイルが欠けていると起動エラー() {
        let dir = tempfile::tempdir().unwrap();
        let err = RuleSet::load(dir.path()).unwrap_err();
        assert!(matches!(err, RuleError::Io { .. }));
    }

    #[test]
    fn 辞書値は正準形へ正規化される() {
        // 判定は正準名どうしのため、underscore・大文字の混入は load 時に吸収する
        let dir = tempfile::tempdir().unwrap();
        for name in RULE_FILES {
            std::fs::copy(rules_dir().join(name), dir.path().join(name)).unwrap();
        }
        std::fs::write(
            dir.path().join("dialect-mix.yaml"),
            "rule: dialect-mix\nseverity: error\nparams:\n  applies_to_arch: [illustrious]\n  markers: [Score_9]\n",
        )
        .unwrap();
        let rules = RuleSet::load(dir.path()).unwrap();
        assert_eq!(rules.dialect_mix.markers, ["score 9"]);
    }

    #[test]
    fn ruleフィールドとファイル名の不一致はエラー() {
        let dir = tempfile::tempdir().unwrap();
        for name in RULE_FILES {
            let src = rules_dir().join(name);
            std::fs::copy(&src, dir.path().join(name)).unwrap();
        }
        std::fs::write(
            dir.path().join("token-overflow.yaml"),
            "rule: overweight\nseverity: warning\n",
        )
        .unwrap();
        let err = RuleSet::load(dir.path()).unwrap_err();
        assert!(matches!(err, RuleError::NameMismatch { .. }));
    }
}
```

Run: `cd backend && cargo test rules`
Expected: FAIL(コンパイルエラー)

- [ ] **Step 3: rules.rs を実装**

```rust
//! 検証ルール辞書のロード(seeds/rules/*.yaml、M2 設計 §6)
//!
//! - 1 ルール 1 ファイル。スキーマ {rule, severity, params}(params の構造はルールごとに固有)
//! - 閾値・方言マーカー・矛盾ペア・置換辞書はすべて YAML 側に置く(Rust にハードコードしない)
//! - 起動時に一度だけロードし AppState に保持。欠落・不正 YAML は起動エラー
//!   (検証エンジンは M2b の中核機能のため縮退しない — presets と同方針)

use std::collections::BTreeMap;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// RuleSet が要求する全ファイル(欠落は起動エラー)
pub const RULE_FILES: [&str; 11] = [
    "token-overflow.yaml",
    "quality-cut.yaml",
    "chunk-straddle.yaml",
    "unknown-tag.yaml",
    "conflict.yaml",
    "dialect-mix.yaml",
    "negative-form.yaml",
    "neg-overload.yaml",
    "overweight.yaml",
    "quality-position.yaml",
    "escape.yaml",
];

#[derive(Debug, thiserror::Error)]
pub enum RuleError {
    #[error("ルール {file} の読み込みに失敗: {source}")]
    Io {
        file: String,
        #[source]
        source: std::io::Error,
    },
    #[error("ルール {file} のパースに失敗: {source}")]
    Parse {
        file: String,
        #[source]
        source: serde_norway::Error,
    },
    #[error("ルール {file} の rule フィールドがファイル名と不一致: {rule}")]
    NameMismatch { file: String, rule: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone)]
pub struct RuleMeta {
    pub severity: Severity,
}

#[derive(Debug, Clone)]
pub struct ConflictRule {
    pub severity: Severity,
    pub pairs: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct DialectRule {
    pub severity: Severity,
    pub applies_to_arch: Vec<String>,
    pub markers: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct NegativeFormRule {
    pub severity: Severity,
    /// 否定形(正準名)→ 置換先タグ。BTreeMap で警告の出力順を決定論化する
    pub replacements: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct NegOverloadRule {
    pub severity: Severity,
    pub max_tags: usize,
}

#[derive(Debug, Clone)]
pub struct OverweightRule {
    pub severity: Severity,
    pub max_weight: f64,
}

#[derive(Debug, Clone)]
pub struct QualityPositionRule {
    pub severity: Severity,
    pub vocab: Vec<String>,
}

/// 全 11 ルールの設定(起動時ロード済み)
#[derive(Debug, Clone)]
pub struct RuleSet {
    pub token_overflow: RuleMeta,
    pub quality_cut: RuleMeta,
    pub chunk_straddle: RuleMeta,
    pub unknown_tag: RuleMeta,
    pub escape: RuleMeta,
    pub conflict: ConflictRule,
    pub dialect_mix: DialectRule,
    pub negative_form: NegativeFormRule,
    pub neg_overload: NegOverloadRule,
    pub overweight: OverweightRule,
    pub quality_position: QualityPositionRule,
}

/// YAML の共通枠 {rule, severity, params}
#[derive(Deserialize)]
struct RuleFile<P> {
    rule: String,
    severity: Severity,
    #[serde(default)]
    params: P,
}

#[derive(Default, Deserialize)]
struct EmptyParams {}

#[derive(Default, Deserialize)]
struct ConflictParams {
    pairs: Vec<(String, String)>,
}

#[derive(Default, Deserialize)]
struct DialectParams {
    applies_to_arch: Vec<String>,
    markers: Vec<String>,
}

#[derive(Default, Deserialize)]
struct NegativeFormParams {
    replacements: BTreeMap<String, String>,
}

#[derive(Default, Deserialize)]
struct NegOverloadParams {
    max_tags: usize,
}

#[derive(Default, Deserialize)]
struct OverweightParams {
    max_weight: f64,
}

#[derive(Default, Deserialize)]
struct QualityPositionParams {
    vocab: Vec<String>,
}

/// 辞書値を検索側の正準形へ揃える(underscore・大文字・全角の混入を吸収)。
/// 判定は正準名どうしで行うため、辞書側の表記ゆれは「静かな不発火」につながる — load 時に吸収する
fn norm(s: &str) -> String {
    crate::services::query_norm::normalize_query(s)
}

fn load_rule<P: DeserializeOwned + Default>(
    dir: &Path,
    file: &str,
) -> Result<(Severity, P), RuleError> {
    let body = std::fs::read_to_string(dir.join(file)).map_err(|source| RuleError::Io {
        file: file.to_string(),
        source,
    })?;
    let parsed: RuleFile<P> =
        serde_norway::from_str(&body).map_err(|source| RuleError::Parse {
            file: file.to_string(),
            source,
        })?;
    // ファイル名(拡張子除く)と rule フィールドの一致を検証する(取り違え防止)
    let stem = file.trim_end_matches(".yaml");
    if parsed.rule != stem {
        return Err(RuleError::NameMismatch {
            file: file.to_string(),
            rule: parsed.rule,
        });
    }
    Ok((parsed.severity, parsed.params))
}

impl RuleSet {
    pub fn load(rules_dir: &Path) -> Result<Self, RuleError> {
        let (token_overflow, EmptyParams {}) = load_rule(rules_dir, "token-overflow.yaml")?;
        let (quality_cut, EmptyParams {}) = load_rule(rules_dir, "quality-cut.yaml")?;
        let (chunk_straddle, EmptyParams {}) = load_rule(rules_dir, "chunk-straddle.yaml")?;
        let (unknown_tag, EmptyParams {}) = load_rule(rules_dir, "unknown-tag.yaml")?;
        let (escape, EmptyParams {}) = load_rule(rules_dir, "escape.yaml")?;
        let (conflict_sev, conflict): (_, ConflictParams) = load_rule(rules_dir, "conflict.yaml")?;
        let (dialect_sev, dialect): (_, DialectParams) = load_rule(rules_dir, "dialect-mix.yaml")?;
        let (nf_sev, nf): (_, NegativeFormParams) = load_rule(rules_dir, "negative-form.yaml")?;
        let (no_sev, no): (_, NegOverloadParams) = load_rule(rules_dir, "neg-overload.yaml")?;
        let (ow_sev, ow): (_, OverweightParams) = load_rule(rules_dir, "overweight.yaml")?;
        let (qp_sev, qp): (_, QualityPositionParams) =
            load_rule(rules_dir, "quality-position.yaml")?;
        Ok(Self {
            token_overflow: RuleMeta {
                severity: token_overflow,
            },
            quality_cut: RuleMeta {
                severity: quality_cut,
            },
            chunk_straddle: RuleMeta {
                severity: chunk_straddle,
            },
            unknown_tag: RuleMeta {
                severity: unknown_tag,
            },
            escape: RuleMeta { severity: escape },
            conflict: ConflictRule {
                severity: conflict_sev,
                pairs: conflict
                    .pairs
                    .into_iter()
                    .map(|(a, b)| (norm(&a), norm(&b)))
                    .collect(),
            },
            dialect_mix: DialectRule {
                severity: dialect_sev,
                applies_to_arch: dialect.applies_to_arch,
                markers: dialect.markers.iter().map(|m| norm(m)).collect(),
            },
            negative_form: NegativeFormRule {
                severity: nf_sev,
                replacements: nf
                    .replacements
                    .into_iter()
                    .map(|(k, v)| (norm(&k), norm(&v)))
                    .collect(),
            },
            neg_overload: NegOverloadRule {
                severity: no_sev,
                max_tags: no.max_tags,
            },
            overweight: OverweightRule {
                severity: ow_sev,
                max_weight: ow.max_weight,
            },
            quality_position: QualityPositionRule {
                severity: qp_sev,
                vocab: qp.vocab.iter().map(|v| norm(v)).collect(),
            },
        })
    }
}
```

注意: `let (sev, EmptyParams {}) = ...` の分配 let が clippy/コンパイルで問題になる場合は `let (sev, _params): (_, EmptyParams) = ...` 形式に揃える。

`services/mod.rs` に `pub mod rules;` を追加し、ヘッダコメントの「M2 以降でモジュールを追加する」行を実態に合わせて更新する。

state.rs に `pub rules: Arc<RuleSet>,`(`use crate::services::rules::RuleSet;`)。

main.rs のプリセットロード群に追加(不正・欠落は起動エラー):

```rust
    let rules = sd_prompt_studio_backend::services::rules::RuleSet::load(&cli.seeds.join("rules"))
        .map_err(|e| anyhow::anyhow!("検証ルールのロードに失敗: {e}"))?;
```

`AppState` 構築に `rules: Arc::new(rules),`。test_support.rs の `test_state` にも同様に追加:

```rust
        rules: Arc::new(
            crate::services::rules::RuleSet::load(&seeds.join("rules")).expect("test rules"),
        ),
```

- [ ] **Step 4: バックエンドのテスト・lint 確認**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS

- [ ] **Step 5: pipeline validate_seeds の失敗するテストを書く**

`pipeline/tests/test_build_catalog.py` に追加:

```python
def test_seeds検証はrulesの置換先タグを突合する(db_with_tags, tmp_path):
    # negative-form の置換先はユーザーに提示するタグのため実在を要求する
    _write_seed(
        tmp_path / "rules",
        "negative-form.yaml",
        "rule: negative-form\nseverity: warning\n"
        "params:\n  replacements:\n    no wings: no_such_replacement\n",
    )
    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)
    assert any("no_such_replacement" in e for e in errors)


def test_seeds検証はrulesの検出キーを突合しない(db_with_tags, tmp_path):
    # 検出キー(否定形)はカタログ非実在が前提のため突合対象外。置換先が実在すればエラーなし
    _write_seed(
        tmp_path / "rules",
        "negative-form.yaml",
        "rule: negative-form\nseverity: warning\n"
        "params:\n  replacements:\n    without any hair: long hair\n",
    )
    assert build_catalog.validate_seeds(db_with_tags, tmp_path) == []
```

Run: `cd pipeline && python3 -m pytest tests/ -k rules -v`
Expected: FAIL(validate_seeds は rules を見ていない)

- [ ] **Step 6: validate_seeds を拡張**

`pipeline/build_catalog.py` の `validate_seeds` の `return errors` 直前に追加:

```python
    # rules/negative-form.yaml の置換先はユーザーに提示するタグのため突合する(M2b 設計 §6)。
    # 検出キー(否定形)はカタログ非実在が前提のため対象外
    negative_form = seeds_dir / "rules" / "negative-form.yaml"
    if negative_form.exists():
        data = yaml.safe_load(negative_form.read_text(encoding="utf-8"))
        replacements = (data.get("params") or {}).get("replacements") or {}
        for replacement in replacements.values():
            if normalize_tag_name(replacement) not in known:
                errors.append(f"rules/negative-form.yaml: 存在しないタグ: {replacement}")
```

- [ ] **Step 7: pipeline テスト確認**

Run: `cd pipeline && python3 -m pytest tests/ -v`
Expected: 全 PASS

- [ ] **Step 8: 実カタログで seeds 全体を突合(手動確認)**

Run: `cd pipeline && python3 -c "
import sqlite3, pathlib, build_catalog
conn = sqlite3.connect('../data/catalog.sqlite')
print(build_catalog.validate_seeds(conn, pathlib.Path('../seeds')))
"`
Expected: `[]`(negative-form の置換先 6 語すべて実在)

- [ ] **Step 9: コミット**

```bash
git add seeds/rules/ backend/src/services/rules.rs backend/src/services/mod.rs backend/src/state.rs backend/src/main.rs backend/src/test_support.rs pipeline/build_catalog.py pipeline/tests/test_build_catalog.py
git commit -m "feat(validate): seeds/rules 11ルール辞書とRuleSetローダを追加 [M2b]"
```

---

### Task 6: [Tidy First] compose を canonicalize / serialize_board に分割(CanonicalBoard 導入)

validate は「正準化後の slots」を入力とする(M2 設計 §6)。compose 内部の正準化フェーズを公開関数 `canonicalize()` として分離し、直列化を `serialize_board()` にする。既存 `compose()` は両者の合成として維持(**外部挙動は完全不変** — 既存テスト・スナップショット 5 件は無修正で PASS すること)。重複・品質重複で落ちたタグも `included: false` で保持する(UI のスロットには残っており検証対象になるため)。

**Files:**
- Modify: `backend/src/services/compose.rs`

**Interfaces:**
- Produces(Task 7-9 が依存):
  - `CanonicalTag { pub axis: String, pub source: String, pub name: String, pub weight: Option<f64>, pub included: bool }`(source = リクエスト時の表記)
  - `CanonicalBoard { pub content: Vec<CanonicalTag>, pub negative: Vec<CanonicalTag>, pub quality: Vec<String> }`
  - `pub fn canonicalize<S: BuildHasher>(slots, ctx) -> Result<CanonicalBoard, ComposeError>`
  - `pub fn serialize_board(board: &CanonicalBoard, ctx: &ComposeContext) -> ComposeOutput`
  - `OrderedEntry<'a> { pub axis: &'a str, pub source: &'a str, pub name: &'a str, pub weight: Option<f64> }`(Clone, Copy)
  - `pub fn ordered_entries<'a>(board, preset) -> Vec<OrderedEntry<'a>>` — **prompt 描画・per_tag 計数・検証の位置計算が共有する唯一の順序定義**(quality エントリは axis="quality"、source=正準名)

- [ ] **Step 1: 失敗するテストを書く(compose.rs のテストに追加)**

```rust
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
            ["masterpiece", "best quality", "smile", "masterpiece", "best quality"]
        );
        let out = serialize_board(&board, &ctx);
        let per: Vec<&str> = out.tokens.per_tag.iter().map(|p| p.tag.as_str()).collect();
        assert_eq!(names, per);
    }
```

Run: `cd backend && cargo test canonicalize`
Expected: FAIL(コンパイルエラー: `canonicalize` 未定義)

- [ ] **Step 2: compose.rs を再構成する**

`ResolvedTag` を廃止し、以下の実装に置き換える(`compose_negative` / `render_tag` も同時に置換。既存の doc コメントの趣旨は維持しつつ M2b の分割を反映):

```rust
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

/// 正準化済みボード。canonicalize() の出力で、serialize_board() と validate() の入力
#[derive(Debug)]
pub struct CanonicalBoard {
    /// 直列化順(slot_order → other)の全コンテンツタグ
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

/// 直列化順(quality_position 適用後)のエントリ列。
/// prompt 描画・per_tag 計数・検証の位置計算が共有する唯一の順序定義(per_tag と同順が契約)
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
pub fn serialize_board(board: &CanonicalBoard, ctx: &ComposeContext<'_>) -> ComposeOutput {
    let ordered = ordered_entries(board, ctx.preset);
    let prompt = ordered
        .iter()
        .map(|e| render_tag(e.name, e.weight))
        .collect::<Vec<_>>()
        .join(", ");
    let tokens = count_tag_sequence(ordered.iter().map(|e| e.name));
    let (negative, negative_tokens) = compose_negative(board, ctx);
    ComposeOutput {
        prompt,
        negative,
        tokens,
        negative_tokens,
    }
}

/// スロット構造をプリセット駆動で直列化してトークン情報を返す(canonicalize + serialize_board)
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
```

Task 1 で tag_text へ移した関数は `use crate::services::tag_text::{canonical_name, chunk_counts, count_tag_sequence, escape_tag, format_weight, split_tags, strip_weight_syntax};` で参照する(未使用 import は削除)。

- [ ] **Step 3: 全テスト GREEN を確認(スナップショット無修正で PASS が必須)**

Run: `cd backend && cargo test`
Expected: 全 PASS。`compose_snapshots` の 5 件が **.snap の変更なしで** PASS すること(`cargo insta` の pending が無いこと)

Run: `cd backend && cargo clippy --all-targets -- -D warnings && cargo fmt --check`
Expected: warning なし

- [ ] **Step 4: コミット**

```bash
git add backend/src/services/compose.rs
git commit -m "refactor(compose): 正準化(CanonicalBoard)と直列化を分離 [M2b]"
```

---

### Task 7: validate 骨格 + トークン系 3 ルール + compose ルーター統合(profile / warnings)

`services/validate.rs` を新設し、Warning/Fix/Profile 型とトークン系ルール(token-overflow / quality-cut / chunk-straddle)を実装する。ルーターは canonicalize → serialize_board → validate を合成し、レスポンスに `warnings` を追加、リクエストに `profile`(省略時 a1111)を追加する。

**設計メモ**: トークン系ルールの単体テストは **TokenInfo を合成値で構築**して境界を厳密に検証する(実トークナイザの BPE 境界に依存させない)。実 compose 出力との整合は Task 9 のスナップショットが担保する。

**Files:**
- Create: `backend/src/services/validate.rs`
- Modify: `backend/src/services/mod.rs`(`pub mod validate;`)
- Modify: `backend/src/routers/compose.rs`

**Interfaces:**
- Produces(Task 8-9・フロントが依存):
  - `validate::{Profile, Severity 再エクスポート不要(rules::Severity を使用), WarningTarget, ReplacementTag, Fix, Warning, ValidateContext}`
  - `Profile::parse(&str) -> Option<Profile>`("a1111" / "comfyui" / "truncate")
  - `pub fn validate(board: &CanonicalBoard, output: &ComposeOutput, ctx: &ValidateContext) -> Vec<Warning>`
  - レスポンス JSON: `{prompt, negative, tokens, negative_tokens, warnings: [{rule, severity, message, targets: [{axis, tag}], fix?}]}`。fix は `{action: "remove_tags", targets}` / `{action: "replace_tag", target, to: {name, weight?}}` / `{action: "choose_remove", options}`

- [ ] **Step 1: validate.rs の失敗するテストを書く**

ファイルを作成し、型スケルトンより先にテストを書く(テストヘルパごと):

```rust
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
            slots.entry((*axis).to_string()).or_default().push(SlotTagIn {
                name: (*name).to_string(),
                weight: *weight,
            });
        }
        canonicalize(&slots, &compose_ctx()).unwrap()
    }

    fn real_output(b: &CanonicalBoard) -> ComposeOutput {
        serialize_board(b, &compose_ctx())
    }

    /// per_tag を合成値で構築した ComposeOutput(トークン境界の厳密検証用。
    /// 実トークナイザの BPE 境界に依存させない — 実出力との整合は validate_snapshots が担保)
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
            let w = warnings.iter().find(|w| w.rule == "token-overflow").unwrap();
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
        let w = warnings.iter().find(|w| w.rule == "token-overflow").unwrap();
        assert_eq!(w.severity, Severity::Error);
        // comfyui は連結系のため warning のまま
        let warnings = validate(&b, &out, &vctx(Profile::Comfyui));
        let w = warnings.iter().find(|w| w.rule == "token-overflow").unwrap();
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
    fn chunk_straddleは75境界を跨ぐタグを検出する(#[case] counts: &[usize], #[case] fires: bool) {
        // per_tag[1](masterpiece)が 70..80 or 70..75 の区間を占める
        let b = board(&[("expression", "smile", None)]);
        let out = synthetic_output(&b, counts);
        let warnings = validate(&b, &out, &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"chunk-straddle"), fires);
        if fires {
            let w = warnings.iter().find(|w| w.rule == "chunk-straddle").unwrap();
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
```

Run: `cd backend && cargo test validate`
Expected: FAIL(コンパイルエラー)

- [ ] **Step 2: validate.rs を実装**

```rust
//! 検証エンジン(validate)— compose レスポンスの warnings[] を生成する純粋関数(M2 設計 §6)
//!
//! - 入力: 正準化済みボード(CanonicalBoard)+ 直列化結果(ComposeOutput)+ ルール辞書
//! - 存在・一致の判定は正準名で行い、Warning の targets はリクエスト時の表記(source)で返す
//!   (フロントの slotStore はユーザー入力の表記のまま保持しており、fix はその表記で適用する)
//! - fix は機械適用可能な 3 アクションのみ: remove_tags / replace_tag / choose_remove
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
fn check_token_overflow(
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
```

`services/mod.rs` に `pub mod validate;` を追加。

Run: `cd backend && cargo test validate`
Expected: 全 PASS

- [ ] **Step 3: ルーターの失敗するテストを書く(routers/compose.rs のテストに追加)**

```rust
    #[tokio::test]
    async fn composeAPIがwarningsを返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"expression": [{"name": "smile"}]}
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert!(json["warnings"].as_array().is_some());
    }

    #[tokio::test]
    async fn 不明なプロファイルは400とunknown_profileを返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({"model": "noobai-xl-vpred", "profile": "sd-webui", "slots": {}}),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-profile");
    }

    #[tokio::test]
    async fn 方言タグの警告がAPI経由で返る() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"style": [{"name": "score_9"}]}
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let warnings = json["warnings"].as_array().unwrap();
        let dialect = warnings
            .iter()
            .find(|w| w["rule"] == "dialect-mix");
        assert!(dialect.is_some(), "dialect-mix が返ること: {warnings:?}");
        let w = dialect.unwrap();
        assert_eq!(w["severity"], "error");
        // targets はリクエスト時の表記(source)
        assert_eq!(w["targets"][0]["tag"], "score_9");
        assert_eq!(w["fix"]["action"], "remove_tags");
    }
```

注意: 3 本目は Task 8(dialect-mix 実装)まで RED のまま。**Task 7 の終了時点では `#[ignore = "Task 8 で dialect-mix 実装後に解除"]` を付けてコミット**し、Task 8 で ignore を外す。

Run: `cd backend && cargo test composeAPIがwarningsを返す`
Expected: FAIL(レスポンスに warnings が無い)

- [ ] **Step 4: ルーターを実装**

`backend/src/routers/compose.rs` の本体を以下に変更:

```rust
//! compose API(M2a プリセット駆動版 + M2b 検証統合)

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::routers::support::error_response;
use crate::services::compose::{
    ComposeContext, ComposeError, ComposeOutput, SlotTagIn, canonicalize, serialize_board,
};
use crate::services::validate::{Profile, ValidateContext, Warning, validate};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/compose", post(handle))
}

#[derive(Deserialize)]
struct ComposeRequest {
    model: String,
    /// 出力先プロファイル(省略時 = a1111。連結系/切り捨て系で警告の重大度が変わる)
    #[serde(default)]
    profile: Option<String>,
    slots: HashMap<String, Vec<SlotTagIn>>,
}

#[derive(Serialize)]
struct ComposeResponse {
    #[serde(flatten)]
    output: ComposeOutput,
    warnings: Vec<Warning>,
}

/// POST /api/compose — プリセット駆動でスロット構造を直列化し、検証結果を warnings に載せる
/// compose/validate は CPU 軽量のため `spawn_blocking` は使わない(spec §3)
async fn handle(State(state): State<AppState>, Json(req): Json<ComposeRequest>) -> Response {
    let Some(preset) = state.presets.get(&req.model) else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "unknown-model",
            &format!("不明なモデルプリセット: {}", req.model),
        );
    };
    let profile = match req.profile.as_deref() {
        None => Profile::A1111,
        Some(s) => match Profile::parse(s) {
            Some(p) => p,
            None => {
                return error_response(
                    StatusCode::BAD_REQUEST,
                    "unknown-profile",
                    &format!("不明な出力先プロファイル: {s}"),
                );
            }
        },
    };
    let ctx = ComposeContext {
        preset,
        aliases: &state.aliases,
    };
    let board = match canonicalize(&req.slots, &ctx) {
        Ok(board) => board,
        Err(ComposeError::UnknownSlot(slot)) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "unknown-slot",
                &format!("不明なスロット: {slot}"),
            );
        }
    };
    let output = serialize_board(&board, &ctx);
    let warnings = validate(
        &board,
        &output,
        &ValidateContext {
            preset,
            rules: &state.rules,
            vocabulary: &state.vocabulary,
            seeds: &state.slot_seeds,
            profile,
        },
    );
    Json(ComposeResponse { output, warnings }).into_response()
}
```

(既存テスト群はそのまま残す — レスポンスは flatten のため既存アサーションは全部通る)

- [ ] **Step 5: テスト・lint 確認**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS(`方言タグの警告がAPI経由で返る` は ignore、スナップショット 5 件は無修正 PASS)

- [ ] **Step 6: コミット**

```bash
git add backend/src/services/validate.rs backend/src/services/mod.rs backend/src/routers/compose.rs
git commit -m "feat(validate): 検証骨格とトークン系3ルール+composeへのwarnings統合 [M2b]"
```

---

### Task 8: タグ系ルール(dialect-mix / unknown-tag / conflict / negative-form / quality-position)

**Files:**
- Modify: `backend/src/services/validate.rs`
- Modify: `backend/src/routers/compose.rs`(Task 7 の `#[ignore]` を解除)

**Interfaces:**
- Consumes: Task 5 の RuleSet フィールド、Task 4 の TagVocabulary、Task 6 の CanonicalBoard

- [ ] **Step 1: 失敗するテストを書く(validate.rs のテストに追加)**

```rust
    #[rstest]
    #[case::正例_score9で発火("score_9", true)]
    #[case::正例_source系でも発火("source_furry", true)]
    #[case::負例_通常タグは発火しない("smile", false)]
    fn dialect_mixはPony方言マーカーを検出する(#[case] name: &str, #[case] fires: bool) {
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
    fn unknown_tagはカタログ非実在タグを検出する(#[case] name: &str, #[case] fires: bool) {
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
    fn conflictは矛盾ペアを検出する(#[case] a: &str, #[case] b_tag: &str, #[case] fires: bool) {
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
    fn negative_formは否定形を検出し置換を提案する(#[case] name: &str, #[case] fires: bool) {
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
    fn quality_positionは品質語彙の手動投入を検出する(#[case] name: &str, #[case] fires: bool) {
        let b = board(&[("style", name, None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"quality-position"), fires);
        if fires {
            let w = warnings.iter().find(|w| w.rule == "quality-position").unwrap();
            assert!(matches!(&w.fix, Some(Fix::RemoveTags { .. })));
        }
    }
```

補足: `ValidateContext { vocabulary: &empty, ..vctx(...) }` の構文が参照フィールドのため使えない場合は、全フィールドを明示して構築する。

Run: `cd backend && cargo test validate`
Expected: 新規テストが FAIL

- [ ] **Step 2: 5 ルールを実装し validate() の呼び出し列に加える**

validate.rs の import を拡張し、targets 生成の共通ヘルパを追加する:

```rust
use std::collections::HashSet;

use crate::services::compose::{CanonicalBoard, CanonicalTag, ComposeOutput, ordered_entries};
```

```rust
/// Warning の targets はリクエスト時の表記(source)で返す(Global Constraints #4)
fn target(tag: &CanonicalTag) -> WarningTarget {
    WarningTarget {
        axis: tag.axis.clone(),
        tag: tag.source.clone(),
    }
}
```

validate() の先頭部を以下の順に変更(トークン系より前に追加):

```rust
    let mut warnings = Vec::new();
    check_dialect_mix(board, ctx, &mut warnings);
    check_unknown_tag(board, ctx, &mut warnings);
    check_conflict(board, ctx, &mut warnings);
    check_negative_form(board, ctx, &mut warnings);
    check_quality_position(board, ctx, &mut warnings);
    check_token_overflow(output, ctx, &mut warnings);
    check_quality_cut(board, output, ctx, &mut warnings);
    check_chunk_straddle(board, output, ctx, &mut warnings);
```

実装(validate.rs に追加。`use std::collections::HashSet;` を追加):

```rust
// dialect-mix: Pony 系方言マーカー × 対象アーキテクチャ(ポジ・ネガ両方を対象)
fn check_dialect_mix(board: &CanonicalBoard, ctx: &ValidateContext<'_>, out: &mut Vec<Warning>) {
    let rule = &ctx.rules.dialect_mix;
    if !rule.applies_to_arch.iter().any(|a| *a == ctx.preset.arch) {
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

// unknown-tag: catalog 語彙に存在しない正準名。静的シード(subject/rating)・品質語彙・
// プリセットの year_tags は「カタログ外だが学習済みの語」のため除外する(M2 設計 §6。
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
```

- [ ] **Step 3: ルーターの ignore を解除しテスト確認**

routers/compose.rs の `方言タグの警告がAPI経由で返る` から `#[ignore]` を外す。

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS

- [ ] **Step 4: コミット**

```bash
git add backend/src/services/validate.rs backend/src/routers/compose.rs
git commit -m "feat(validate): タグ系5ルール(dialect/unknown/conflict/negative-form/quality-position) [M2b]"
```

---

### Task 9: 重み・ネガ系ルール(overweight / neg-overload)+ 警告スナップショット固定

残る 2 ルールを実装し、代表「問題ボード」の警告リストを insta スナップショットで固定する(実 compose 出力 × 実 seeds/rules — validate と compose の統合面の回帰防止)。

**Files:**
- Modify: `backend/src/services/validate.rs`
- Create: `backend/tests/validate_snapshots.rs`(+ 生成される `backend/tests/snapshots/validate_snapshots__*.snap`)

- [ ] **Step 1: 失敗するテストを書く(validate.rs のテストに追加)**

```rust
    #[rstest]
    #[case::正例_1_5超で発火(1.8, true)]
    #[case::負例_1_5ちょうどは発火しない(1.5, false)]
    #[case::負例_重みなしは発火しない_見かけ上1_0(1.0, false)]
    fn overweightは重み超過を検出し減衰を提案する(#[case] w: f64, #[case] fires: bool) {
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
```

補足: `neg tag {i}` は VOCAB に無いが、negative スロットのタグは unknown-tag の対象でもあるため unknown-tag 警告も同時に出る。このテストでは `rules_of().contains` で neg-overload の有無のみを見る。

Run: `cd backend && cargo test validate`
Expected: 新規テストが FAIL

- [ ] **Step 2: 2 ルールを実装**

validate() の呼び出し列で `check_quality_position` の後に追加:

```rust
    check_overweight(board, ctx, &mut warnings);
    check_neg_overload(board, ctx, &mut warnings);
```

実装(`use crate::services::tag_text::{CHUNK_SIZE, split_tags};` に拡張):

```rust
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
        message: format!(
            "ネガティブが {count} 語あります({max} 語を超えると画が固く暗くなります)"
        ),
        targets: vec![],
        fix: None,
    });
}
```

Run: `cd backend && cargo test validate`
Expected: 全 PASS

- [ ] **Step 3: 警告スナップショットの統合テストを書く**

`backend/tests/validate_snapshots.rs` を新規作成:

```rust
//! 代表「問題ボード」の警告リストを insta で固定する(M2b DoD の統合面)。
//! 実 seeds/rules × 実プリセット(illustrious-xl-v01)× 実 compose 出力で
//! validate の出力全体(ルール・severity・message・targets・fix)の回帰を防ぐ。

#![allow(non_snake_case)]

use std::collections::HashMap;
use std::path::Path;

use sd_prompt_studio_backend::services::catalog::TagVocabulary;
use sd_prompt_studio_backend::services::compose::{
    ComposeContext, SlotTagIn, canonicalize, serialize_board,
};
use sd_prompt_studio_backend::services::presets::{PresetRegistry, SlotSeeds};
use sd_prompt_studio_backend::services::rules::RuleSet;
use sd_prompt_studio_backend::services::validate::{Profile, ValidateContext, validate};

fn tag(name: &str, weight: Option<f64>) -> SlotTagIn {
    SlotTagIn {
        name: name.to_string(),
        weight,
    }
}

#[test]
fn 代表問題ボードの警告スナップショット() {
    let seeds_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds");
    let registry = PresetRegistry::load(&seeds_dir.join("models")).unwrap();
    let preset = registry.get("illustrious-xl-v01").unwrap();
    let rules = RuleSet::load(&seeds_dir.join("rules")).unwrap();
    let slot_seeds = SlotSeeds::load(&seeds_dir.join("slots")).unwrap();
    // 語彙は固定リスト(実カタログ非依存でテストを決定論化)
    let names = ["smile", "light smile", "day", "night", "1girl", "blurry"];
    let vocabulary = TagVocabulary {
        names: names.iter().map(ToString::to_string).collect(),
        by_popularity: names.iter().map(ToString::to_string).collect(),
    };
    let aliases: HashMap<String, String> = HashMap::new();

    // 問題ボード: 方言(score_9)・矛盾(day+night)・語包含(smile⊂light smile)・
    // 否定形(without humans)・品質手動(masterpiece)・重み超過(1.8)・未知タグ
    let slots = HashMap::from([
        ("subject".to_string(), vec![tag("1girl", None)]),
        (
            "expression".to_string(),
            vec![tag("smile", Some(1.8)), tag("light smile", None)],
        ),
        ("style".to_string(), vec![tag("score_9", None)]),
        ("time_weather".to_string(), vec![tag("day", None), tag("night", None)]),
        ("other".to_string(), vec![tag("without humans", None), tag("masterpiece", None)]),
        ("negative".to_string(), vec![tag("blurry", Some(2.0))]),
    ]);

    let ctx = ComposeContext {
        preset,
        aliases: &aliases,
    };
    let board = canonicalize(&slots, &ctx).unwrap();
    let output = serialize_board(&board, &ctx);
    let warnings = validate(
        &board,
        &output,
        &ValidateContext {
            preset,
            rules: &rules,
            vocabulary: &vocabulary,
            seeds: &slot_seeds,
            profile: Profile::A1111,
        },
    );
    insta::assert_json_snapshot!("problem-board-warnings", warnings);
}
```

Run: `cd backend && cargo test --test validate_snapshots`
Expected: 初回は snapshot 生成のため FAIL(pending)

- [ ] **Step 4: スナップショットを目視レビューして受理**

Run: `cd backend && cargo insta review`(または pending .snap を確認して `cargo insta accept`)

**受理前に必ず確認**: dialect-mix(error, score_9, remove_tags)/ conflict(day+night, choose_remove)/ conflict(info, smile⊂light smile)/ negative-form(without humans→no humans, replace_tag)/ quality-position(masterpiece, remove_tags)/ overweight(smile 1.8→1.5, blurry 2.0→1.5)/ unknown-tag(without humans, score 9 — 語彙外のため)が全て入っており、severity 順(error 先頭)に並んでいること。targets の tag が `score_9`(source 表記)であること。

Run: `cd backend && cargo test`
Expected: 全 PASS(5 回連続実行でも同一 — 決定論確認: `for i in 1 2 3 4 5; do cargo test --test validate_snapshots -q || break; done`)

- [ ] **Step 5: コミット**

```bash
git add backend/src/services/validate.rs backend/tests/validate_snapshots.rs backend/tests/snapshots/
git commit -m "feat(validate): overweight/neg-overloadと警告スナップショット固定 [M2b]"
```

---

### Task 10: decompose の純粋パーサ部(構文処理)

`services/decompose.rs` を新設し、プロンプト文字列の構文処理(トップレベル分割・重み記法・BREAK・lora)を**catalog 非依存の純粋関数**として実装する。名前解決(エスケープ復元・正準化・軸振り分け)は Task 11。

**Files:**
- Create: `backend/src/services/decompose.rs`
- Modify: `backend/src/services/mod.rs`(`pub mod decompose;`)

**Interfaces:**
- Produces(Task 11 が使用、モジュール内 `pub(crate)`):
  - `ParsedTag { pub raw: String, pub weight: Option<f64> }`(raw = エスケープを保持したままの残余文字列)
  - `fn parse_prompt(text: &str) -> (Vec<ParsedTag>, Vec<String>)`(第2要素 = notes)

- [ ] **Step 1: 失敗するテストを書く**

decompose.rs を作成しテストから書く:

```rust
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
    fn 重み記法をパースする(#[case] text: &str, #[case] raw: &str, #[case] weight: Option<f64>) {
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
}
```

Run: `cd backend && cargo test decompose`
Expected: FAIL(コンパイルエラー)

- [ ] **Step 2: パーサを実装**

```rust
//! 逆分解(decompose)— 既存プロンプト文字列をスロット構造へ取り込む(M2 設計 §7)
//!
//! 本ファイルは2層で構成する:
//! - 純粋パーサ部(parse_prompt): トップレベルカンマ分割(括弧深度・エスケープ考慮、
//!   BREAK は区切り)→ 重み記法パース((tag:1.2) は数値、単層 (tag)/[tag] は 1.1/0.9 換算、
//!   ネストは乗算)→ <lora:…> はスキップして notes へ
//! - 統合部(decompose、Task 11): エスケープ復元 → 正準化 → 品質タグ除去 →
//!   catalog 照会による軸振り分け(フロント utils/slotRouting.ts と同一規則)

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
```

`services/mod.rs` に `pub mod decompose;` を追加。

- [ ] **Step 3: テスト・lint 確認**

Run: `cd backend && cargo test decompose && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS

- [ ] **Step 4: コミット**

```bash
git add backend/src/services/decompose.rs backend/src/services/mod.rs
git commit -m "feat(decompose): プロンプト構文の純粋パーサ(重み/BREAK/lora) [M2b]"
```

---

### Task 11: decompose 統合(軸振り分け・エスケープ復元)+ POST /api/decompose

catalog のバッチ照会 `lookup_axes` を追加し、decompose の名前解決と軸振り分けを実装、ルーターを配線する。未エスケープ括弧は**カタログに実在するリテラルタグとして解釈できる場合のみ復元し notes で通知**する(escape ルールの検出面 — M2 設計 §6)。軸振り分けはフロント `utils/slotRouting.ts` の routeTag と同一規則(相互参照コメント+同一ケース表のテストで同期を担保。TS 側の突合テストは Task 14 で追加)。

**Files:**
- Modify: `backend/src/services/catalog.rs`(`TagRouteInfo` + `lookup_axes`)
- Modify: `backend/src/services/decompose.rs`(統合部)
- Create: `backend/src/routers/decompose.rs`
- Modify: `backend/src/routers/mod.rs` / `backend/src/bootstrap.rs`(ルーター登録)
- Modify: `backend/src/test_support.rs`(fixture に括弧タグを 1 件追加)+ `backend/src/services/catalog.rs` の既存テスト(件数 8→9)

**Interfaces:**
- Produces:
  - `catalog::TagRouteInfo { pub axis: Option<String>, pub category: i64 }`、`Catalog::lookup_axes(&self, names: &[String]) -> Result<HashMap<String, TagRouteInfo>, CatalogError>`
  - `decompose::{SlotTagOut { name, weight? }, DecomposeOutcome { slots: BTreeMap<String, Vec<SlotTagOut>>, notes: Vec<String>, warnings: Vec<Warning> }, DecomposeContext<'a> { preset, aliases, seeds, rules }, pub fn decompose(text, catalog, ctx) -> Result<DecomposeOutcome, CatalogError>}`
  - **escape ルールは構造化 Warning として返す**(spec §6「自動修正しつつ warning で通知」/ `rules.escape.severity` を使用 — escape.yaml を死に設定にしない)。fix は None(自動修正済みのため)。lora スキップ・品質除去は従来通り notes(string)
  - API: `POST /api/decompose {text, model}` → `{slots: {axis: [{name, weight?}]}, notes: [string], warnings: [Warning]}`(slots の name は**正準名**)。400 `unknown-model` / 503 `catalog-unavailable`(catalog 不在)

- [ ] **Step 1: test_support の fixture に括弧タグを追加**

`build_test_catalog` の tags INSERT に 1 行追加(エスケープ復元テスト用):

```sql
          ('watercolor (medium)', 0, NULL, 60000),
```

(`('^_^', 0, 'expression', 71068);` の前に挿入し、行末カンマを調整)

catalog.rs の既存テスト `カタログを読み取り専用で開ける` の件数アサーションを `assert_eq!(n, 9);` に更新する。

Run: `cd backend && cargo test`
Expected: 全 PASS

- [ ] **Step 2: lookup_axes の失敗するテストを書く(catalog.rs のテスト)**

```rust
    #[test]
    fn 複数タグのaxisとcategoryを一括で引ける() {
        let cat = build_test_catalog();
        let catalog = Catalog::new(&cat.path);
        let names = vec![
            "smile".to_string(),
            "wlop".to_string(),
            "no such tag".to_string(),
        ];
        let map = catalog.lookup_axes(&names).unwrap();
        assert_eq!(map.len(), 2);
        assert_eq!(map["smile"].axis.as_deref(), Some("expression"));
        assert_eq!(map["wlop"].category, 1);
        assert!(!map.contains_key("no such tag"));
    }

    #[test]
    fn 空のタグ名リストは空マップを返す() {
        let cat = build_test_catalog();
        assert!(Catalog::new(&cat.path).lookup_axes(&[]).unwrap().is_empty());
    }
```

Run: `cd backend && cargo test lookup`
Expected: FAIL(コンパイルエラー)

- [ ] **Step 3: lookup_axes を実装(catalog.rs)**

```rust
/// decompose の軸振り分けに使うタグ情報
#[derive(Debug, Clone)]
pub struct TagRouteInfo {
    pub axis: Option<String>,
    pub category: i64,
}
```

`impl Catalog` に追加:

```rust
    /// 複数タグ名の axis/category を1クエリで引く(decompose の軸振り分け用)
    pub fn lookup_axes(
        &self,
        names: &[String],
    ) -> Result<std::collections::HashMap<String, TagRouteInfo>, CatalogError> {
        if names.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        let conn = self.open()?;
        // IN 句のプレースホルダを件数分生成(値はすべてバインド — SQL 構造は固定形)
        let placeholders = vec!["?"; names.len()].join(", ");
        let sql =
            format!("SELECT name, axis, category FROM tags WHERE name IN ({placeholders})");
        let mut stmt = conn.prepare(&sql)?;
        let map = stmt
            .query_map(rusqlite::params_from_iter(names.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    TagRouteInfo {
                        axis: r.get(1)?,
                        category: r.get(2)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(map)
    }
```

Run: `cd backend && cargo test lookup`
Expected: PASS

- [ ] **Step 4: decompose 統合部の失敗するテストを書く(decompose.rs のテストに追加)**

```rust
    // ---- 統合部(catalog 照会を伴う)----

    use std::collections::HashMap;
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
        assert!(!out.slots.values().flatten().any(|t| t.name == "masterpiece"));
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
```

Run: `cd backend && cargo test decompose`
Expected: 新規テストが FAIL

- [ ] **Step 5: 統合部を実装(decompose.rs に追加)**

ファイル先頭の use 群と公開型:

```rust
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

/// プロンプト文字列をスロット構造へ逆分解する(catalog 照会を伴う — ルーターは
/// spawn_blocking で呼ぶこと)
pub fn decompose(
    text: &str,
    catalog: &Catalog,
    ctx: &DecomposeContext<'_>,
) -> Result<DecomposeOutcome, CatalogError> {
    let (parsed, mut notes) = parse_prompt(text);

    // 名前候補: リテラル解釈(エスケープだけ剥がす)と強調剥がし解釈の両方を正準化して照会
    struct Candidate {
        literal: String,
        stripped: String,
        ambiguous: bool,
        weight: Option<f64>,
    }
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
            notes.push(format!("品質タグを除去しました(プリセットが自動付与): {name}"));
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
        slots
            .entry(axis.to_string())
            .or_default()
            .push(SlotTagOut {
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
/// frontend/src/utils/slotRouting.ts の routeTag と同一規則を保つこと
/// (変更時は両方を更新し、route_slotはフロントのrouteTagと同一規則 テストも更新する)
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
```


- [ ] **Step 6: ルーターの失敗するテストを書く**

`backend/src/routers/decompose.rs` を作成:

```rust
//! decompose API — 既存プロンプト文字列の逆分解(M2 設計 §7)

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;

use crate::routers::support::error_response;
use crate::services::catalog::CatalogError;
use crate::services::decompose::{DecomposeContext, decompose};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/decompose", post(handle))
}

#[derive(Deserialize)]
struct DecomposeRequest {
    text: String,
    model: String,
}

/// POST /api/decompose — catalog 照会(rusqlite 同期)を伴うため spawn_blocking で実行する
async fn handle(State(state): State<AppState>, Json(req): Json<DecomposeRequest>) -> Response {
    let Some(preset) = state.presets.get(&req.model).cloned() else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "unknown-model",
            &format!("不明なモデルプリセット: {}", req.model),
        );
    };
    let catalog = state.catalog.clone();
    let aliases = state.aliases.clone();
    let seeds = state.slot_seeds.clone();
    let rules = state.rules.clone();
    let result = tokio::task::spawn_blocking(move || {
        decompose(
            &req.text,
            &catalog,
            &DecomposeContext {
                preset: &preset,
                aliases: &aliases,
                seeds: &seeds,
                rules: &rules,
            },
        )
    })
    .await;
    match result {
        Ok(Ok(outcome)) => Json(outcome).into_response(),
        // catalog 不在は一時的な状態(pipeline 未実行)のため 503 を返す
        Ok(Err(CatalogError::Open(e))) => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "catalog-unavailable",
            &format!("カタログを開けません: {e}"),
        ),
        Ok(Err(e)) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "catalog-error",
            &e.to_string(),
        ),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "catalog-error",
            &e.to_string(),
        ),
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use crate::test_support::{build_test_catalog, test_state};

    async fn post_json(body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/decompose")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn decomposeAPIがスロット構造とnotesを返す() {
        let (status, json) = post_json(serde_json::json!({
            "text": "1girl, seifuku, (smile:0.8), masterpiece",
            "model": "noobai-xl-vpred"
        }))
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["slots"]["subject"][0]["name"], "1girl");
        assert_eq!(json["slots"]["attire"][0]["name"], "school uniform");
        assert_eq!(json["slots"]["expression"][0]["weight"], 0.8);
        // 実プリセットの品質タグ masterpiece は除去され notes へ
        assert!(
            json["notes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n.as_str().unwrap().contains("品質タグ"))
        );
        // escape 警告なしのケースでも warnings フィールドは常に配列で返る
        assert!(json["warnings"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn 不明なモデルは400を返す() {
        let (status, json) =
            post_json(serde_json::json!({"text": "1girl", "model": "no-such"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-model");
    }
}
```

`routers/mod.rs` に `pub mod decompose;` を追加し、bootstrap.rs の api Router に `.merge(crate::routers::decompose::router())` を追加。

Run: `cd backend && cargo test decomposeAPI`
Expected: 実装済みなら PASS(サービス実装が先のため。RED を確認したい場合は Step 5 の前にルーターテストだけ書いてもよいが、コンパイル依存があるためこの順とする)

- [ ] **Step 7: 全テスト・lint 確認**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check`
Expected: 全 PASS

- [ ] **Step 8: コミット**

```bash
git add backend/src/services/decompose.rs backend/src/services/catalog.rs backend/src/routers/decompose.rs backend/src/routers/mod.rs backend/src/bootstrap.rs backend/src/test_support.rs
git commit -m "feat(decompose): 軸振り分け・エスケープ復元とPOST /api/decompose [M2b]"
```

---

### Task 12: user.sqlite(UserDb)+ レシピ CRUD サービス + 起動配線

user.sqlite を新設する(スキーマは M2 設計 §8 で凍結)。`--user-db`(env `USER_DB_PATH`、既定 `../data/user.sqlite`)。無ければ起動時に作成(WAL)。**書き込みは user.sqlite のみ**。Dockerfile に `ENV USER_DB_PATH` を追加する(既定値の `../data` は WORKDIR /app からは `/data` に解決されてしまうため明示が必須。**同じ理由で catalog も `ENV CATALOG_PATH` が無いと Docker 内で不在になる潜在バグがあるため、同時に追加する**)。

**Files:**
- Create: `backend/src/services/user_db.rs` / `backend/src/services/recipes.rs`
- Modify: `backend/src/services/mod.rs`(2 モジュール追加)
- Modify: `backend/src/services/compose.rs`(`SlotTagIn` に Serialize 追加)
- Modify: `backend/src/services/presets.rs`(`REQUIRED_SLOT_AXES` を pub 化 — slots 軸検証の正)
- Modify: `backend/src/state.rs` / `backend/src/main.rs` / `backend/src/test_support.rs`
- Modify: `Dockerfile`

**Interfaces:**
- Produces:
  - `user_db::{UserDb, UserDbError}`。`UserDb::init(path) -> Result<UserDb, UserDbError>`(親ディレクトリ作成+スキーマ適用)、`UserDb::open() -> Result<Connection, UserDbError>`(WAL)。`UserDb: Clone`
  - `recipes::{RecipeError(NotFound/EmptyName/UnknownSlot/...), RecipeInput { name, model, memo, slots: HashMap<String, Vec<SlotTagIn>> }, RecipeSummary { id, name, model, memo, created_at, updated_at }, Recipe { id, name, model, memo, slots: serde_json::Value, created_at, updated_at }}`(slots の軸は 12 コンテンツ軸 + other + negative のみ受理 — quality/未知軸は UnknownSlot)
  - `recipes::{create(conn, &RecipeInput) -> Result<Recipe>, list(conn) -> Result<Vec<RecipeSummary>>, get(conn, id) -> Result<Recipe>, update(conn, id, &RecipeInput) -> Result<Recipe>, duplicate(conn, id) -> Result<Recipe>, delete(conn, id) -> Result<()>}`
  - `AppState.user_db: UserDb`

- [ ] **Step 1: SlotTagIn に Serialize を追加(compose.rs)**

```rust
/// リクエストのタグ1個(spec-product §2.1 の {name, weight} サブセット)。
/// レシピの slots_json 保存にも使うため Serialize も持つ(weight なしはキー自体を省く)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlotTagIn {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
}
```

Run: `cd backend && cargo test`
Expected: 全 PASS(既存挙動不変)

- [ ] **Step 2: user_db.rs / recipes.rs の失敗するテストを書く**

recipes.rs のテスト:

```rust
#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::collections::HashMap;

    use crate::services::compose::SlotTagIn;
    use crate::services::user_db::UserDb;

    use super::*;

    fn test_db() -> (tempfile::TempDir, UserDb) {
        let dir = tempfile::tempdir().unwrap();
        let db = UserDb::init(dir.path().join("user.sqlite")).unwrap();
        (dir, db)
    }

    fn input(name: &str) -> RecipeInput {
        RecipeInput {
            name: name.to_string(),
            model: "noobai-xl-vpred".to_string(),
            memo: "メモ".to_string(),
            slots: HashMap::from([(
                "expression".to_string(),
                vec![
                    SlotTagIn {
                        name: "smile".to_string(),
                        weight: Some(0.8),
                    },
                    SlotTagIn {
                        name: "blush".to_string(),
                        weight: None,
                    },
                ],
            )]),
        }
    }

    #[test]
    fn 保存して取得できる() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("学園もの")).unwrap();
        let got = get(&conn, saved.id).unwrap();
        assert_eq!(got.name, "学園もの");
        assert_eq!(got.model, "noobai-xl-vpred");
        assert_eq!(got.slots["expression"][0]["name"], "smile");
        assert_eq!(got.slots["expression"][0]["weight"], 0.8);
        // weight なしのタグは weight キー自体を持たない(1.0 の混入を防ぐ)
        assert!(got.slots["expression"][1].get("weight").is_none());
        // ミリ秒精度の UTC ISO8601(同一秒更新でも一覧順が安定する)
        assert!(got.created_at.ends_with('Z') && got.created_at.contains('.'));
    }

    #[test]
    fn 未知のスロット軸を含むslotsはUnknownSlotエラー() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let mut bad = input("x");
        bad.slots = HashMap::from([("bogus".to_string(), vec![])]);
        assert!(matches!(
            create(&conn, &bad),
            Err(RecipeError::UnknownSlot(axis)) if axis == "bogus"
        ));
        // quality はプリセット専任のため compose 同様に拒否する
        let mut quality = input("y");
        quality.slots = HashMap::from([("quality".to_string(), vec![])]);
        assert!(matches!(
            create(&conn, &quality),
            Err(RecipeError::UnknownSlot(_))
        ));
    }

    #[test]
    fn 一覧はupdated_at降順で返る() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let first = create(&conn, &input("最初")).unwrap();
        let second = create(&conn, &input("あと")).unwrap();
        let names: Vec<(i64, String)> = list(&conn)
            .unwrap()
            .into_iter()
            .map(|r| (r.id, r.name))
            .collect();
        // 同時刻の場合は id 降順がタイブレーク
        assert_eq!(names, [(second.id, "あと".into()), (first.id, "最初".into())]);
    }

    #[test]
    fn 上書きで内容が更新される() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("v1")).unwrap();
        let updated = update(&conn, saved.id, &input("v2")).unwrap();
        assert_eq!(updated.id, saved.id);
        assert_eq!(updated.name, "v2");
        assert_eq!(updated.created_at, saved.created_at);
    }

    #[test]
    fn 複製はコピーサフィックス付きの新規レコードになる() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("原本")).unwrap();
        let copy = duplicate(&conn, saved.id).unwrap();
        assert_ne!(copy.id, saved.id);
        assert_eq!(copy.name, "原本 (コピー)");
        assert_eq!(copy.slots, saved.slots);
    }

    #[test]
    fn 削除後の取得はNotFoundになる() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let saved = create(&conn, &input("消す")).unwrap();
        delete(&conn, saved.id).unwrap();
        assert!(matches!(get(&conn, saved.id), Err(RecipeError::NotFound(_))));
        assert!(matches!(delete(&conn, saved.id), Err(RecipeError::NotFound(_))));
    }

    #[test]
    fn 空白のみの名前はEmptyNameエラー() {
        let (_dir, db) = test_db();
        let conn = db.open().unwrap();
        let mut bad = input("  ");
        bad.name = "  ".to_string();
        assert!(matches!(create(&conn, &bad), Err(RecipeError::EmptyName)));
    }

    #[test]
    fn initは再実行してもデータを保持する() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        let db = UserDb::init(&path).unwrap();
        let conn = db.open().unwrap();
        create(&conn, &input("残る")).unwrap();
        drop(conn);
        // 再起動相当: CREATE TABLE IF NOT EXISTS のため既存データは残る
        let db2 = UserDb::init(&path).unwrap();
        let conn2 = db2.open().unwrap();
        assert_eq!(list(&conn2).unwrap().len(), 1);
    }
}
```

Run: `cd backend && cargo test recipes`
Expected: FAIL(コンパイルエラー)

- [ ] **Step 3: user_db.rs を実装**

```rust
//! user.sqlite への接続とスキーマ管理(M2 設計 §8)
//!
//! - 書き込みは user.sqlite のみ(catalog.sqlite は読み取り専用の規約を維持)
//! - 起動時に init() でファイル・スキーマを作成する(WAL)。接続はリクエストごとに開く
//! - rusqlite は同期のため、ルーターからは必ず spawn_blocking 経由で使うこと

use std::path::PathBuf;

use rusqlite::Connection;

#[derive(Debug, thiserror::Error)]
pub enum UserDbError {
    #[error("user.sqlite の親ディレクトリを作成できません: {0}")]
    CreateDir(#[source] std::io::Error),
    #[error("user.sqlite を開けません: {0}")]
    Open(#[source] rusqlite::Error),
    #[error("user.sqlite のスキーマ初期化に失敗: {0}")]
    Schema(#[source] rusqlite::Error),
}

/// スキーマ v1(M2 設計 §8 で凍結。user_translations 等は将来追加)
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS recipes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  model TEXT NOT NULL,
  memo TEXT NOT NULL DEFAULT '',
  slots_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
INSERT INTO meta(key, value) VALUES ('schema_version', '1')
  ON CONFLICT(key) DO NOTHING;
";

/// user.sqlite への接続ファクトリ(Clone して spawn_blocking へ渡す)
#[derive(Clone)]
pub struct UserDb {
    path: PathBuf,
}

impl UserDb {
    /// ファイル・スキーマを作成して接続可能な状態にする(起動時に1回)
    pub fn init(path: impl Into<PathBuf>) -> Result<Self, UserDbError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(UserDbError::CreateDir)?;
        }
        let db = Self { path };
        let conn = db.open()?;
        conn.execute_batch(SCHEMA).map_err(UserDbError::Schema)?;
        Ok(db)
    }

    pub fn open(&self) -> Result<Connection, UserDbError> {
        let conn = Connection::open(&self.path).map_err(UserDbError::Open)?;
        // WAL: 読み取りの並行性を確保する(backend-rust.md)。
        // 書き込みどうしは直列化されるため、busy_timeout なしでは連打で即 SQLITE_BUSY になる
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(UserDbError::Open)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(UserDbError::Open)?;
        Ok(conn)
    }
}
```

- [ ] **Step 4: recipes.rs を実装**

```rust
//! レシピ CRUD(user.sqlite。M2 設計 §8)
//!
//! - slots は {axis: [{name, weight?}]} の JSON 文字列で保存する(SlotTagIn で型検証してから
//!   直列化。不正な構造の JSON を DB に入れない)
//! - model はプリセット存在を検証しない(YAML 削除後もレシピは開ける — フロントで対処)
//! - 時刻は SQLite strftime による UTC ISO8601(依存クレート追加を避ける)
//! - 検索・エクスポートは M4(本モジュールは保存・一覧・取得・上書き・複製・削除の最小形)

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::services::compose::SlotTagIn;
use crate::services::user_db::UserDbError;

#[derive(Debug, thiserror::Error)]
pub enum RecipeError {
    #[error("レシピが見つかりません: {0}")]
    NotFound(i64),
    #[error("レシピ名が空です")]
    EmptyName,
    #[error("不明なスロット軸: {0}")]
    UnknownSlot(String),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
    #[error(transparent)]
    UserDb(#[from] UserDbError),
    #[error("slots の直列化に失敗: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Deserialize)]
pub struct RecipeInput {
    pub name: String,
    pub model: String,
    #[serde(default)]
    pub memo: String,
    pub slots: HashMap<String, Vec<SlotTagIn>>,
}

#[derive(Debug, Serialize)]
pub struct RecipeSummary {
    pub id: i64,
    pub name: String,
    pub model: String,
    pub memo: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct Recipe {
    pub id: i64,
    pub name: String,
    pub model: String,
    pub memo: String,
    pub slots: serde_json::Value,
    pub created_at: String,
    pub updated_at: String,
}

pub fn create(conn: &Connection, input: &RecipeInput) -> Result<Recipe, RecipeError> {
    validate_input(input)?;
    let slots_json = serde_json::to_string(&input.slots)?;
    conn.execute(
        "INSERT INTO recipes(name, model, memo, slots_json, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4,
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
        params![input.name, input.model, input.memo, slots_json],
    )?;
    get(conn, conn.last_insert_rowid())
}

pub fn list(conn: &Connection) -> Result<Vec<RecipeSummary>, RecipeError> {
    let mut stmt = conn.prepare(
        "SELECT id, name, model, memo, created_at, updated_at
         FROM recipes ORDER BY updated_at DESC, id DESC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(RecipeSummary {
                id: r.get(0)?,
                name: r.get(1)?,
                model: r.get(2)?,
                memo: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn get(conn: &Connection, id: i64) -> Result<Recipe, RecipeError> {
    let row = conn
        .query_row(
            "SELECT id, name, model, memo, slots_json, created_at, updated_at
             FROM recipes WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                ))
            },
        )
        .optional()?;
    let Some((rid, name, model, memo, slots_json, created_at, updated_at)) = row else {
        return Err(RecipeError::NotFound(id));
    };
    Ok(Recipe {
        id: rid,
        name,
        model,
        memo,
        slots: serde_json::from_str(&slots_json)?,
        created_at,
        updated_at,
    })
}

pub fn update(conn: &Connection, id: i64, input: &RecipeInput) -> Result<Recipe, RecipeError> {
    validate_input(input)?;
    let slots_json = serde_json::to_string(&input.slots)?;
    let n = conn.execute(
        "UPDATE recipes
         SET name = ?1, model = ?2, memo = ?3, slots_json = ?4,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?5",
        params![input.name, input.model, input.memo, slots_json, id],
    )?;
    if n == 0 {
        return Err(RecipeError::NotFound(id));
    }
    get(conn, id)
}

pub fn duplicate(conn: &Connection, id: i64) -> Result<Recipe, RecipeError> {
    // 元レシピの存在確認を兼ねて取得する(不存在は NotFound)
    let src = get(conn, id)?;
    conn.execute(
        "INSERT INTO recipes(name, model, memo, slots_json, created_at, updated_at)
         SELECT name || ' (コピー)', model, memo, slots_json,
                strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         FROM recipes WHERE id = ?1",
        [src.id],
    )?;
    get(conn, conn.last_insert_rowid())
}

pub fn delete(conn: &Connection, id: i64) -> Result<(), RecipeError> {
    let n = conn.execute("DELETE FROM recipes WHERE id = ?1", [id])?;
    if n == 0 {
        return Err(RecipeError::NotFound(id));
    }
    Ok(())
}

fn validate_input(input: &RecipeInput) -> Result<(), RecipeError> {
    if input.name.trim().is_empty() {
        return Err(RecipeError::EmptyName);
    }
    // 既知の軸のみ永続化する(開いたとき compose が unknown-slot にならないよう入口で弾く。
    // quality はプリセット専任のため compose と同じく拒否)
    for axis in input.slots.keys() {
        let known = axis == "other"
            || axis == "negative"
            || REQUIRED_SLOT_AXES.contains(&axis.as_str());
        if !known {
            return Err(RecipeError::UnknownSlot(axis.clone()));
        }
    }
    Ok(())
}
```

recipes.rs の use 群に `use crate::services::presets::REQUIRED_SLOT_AXES;` を追加し、
`backend/src/services/presets.rs` の `const REQUIRED_SLOT_AXES` を `pub const` に変更する
(モジュール外から軸の正を参照するため。値・doc コメントは不変)。

`services/mod.rs` に `pub mod recipes;` と `pub mod user_db;` を追加。

Run: `cd backend && cargo test recipes user_db`
Expected: 全 PASS

- [ ] **Step 5: 起動配線(main.rs / state.rs / test_support.rs / Dockerfile)**

state.rs に `pub user_db: UserDb,`(`use crate::services::user_db::UserDb;`)。

main.rs の Cli に追加:

```rust
    /// user.sqlite のパス (レシピ等のユーザーデータ。無ければ起動時に作成)
    #[arg(long, env = "USER_DB_PATH", default_value = "../data/user.sqlite")]
    user_db: std::path::PathBuf,
```

起動処理(rules ロードの後):

```rust
    // user.sqlite はユーザーデータの置き場のため必ず作成する(失敗は起動エラー)
    let user_db = sd_prompt_studio_backend::services::user_db::UserDb::init(&cli.user_db)
        .map_err(|e| anyhow::anyhow!("user.sqlite の初期化に失敗: {e}"))?;
    tracing::info!("user.sqlite: {}", cli.user_db.display());
```

`AppState` 構築に `user_db,` を追加。test_support.rs の `test_state`:

```rust
        user_db: crate::services::user_db::UserDb::init(
            cat.path
                .parent()
                .expect("tempdir parent")
                .join("user.sqlite"),
        )
        .expect("test user db"),
```

Dockerfile の `ENV SEEDS_DIR=/app/seeds` の直後に追加(**2 コミットに分ける**: CATALOG_PATH は既存の潜在バグ修正、USER_DB_PATH はレシピ機能の一部):

```dockerfile
# WORKDIR /app からは既定値 ../data が /data に解決されてしまうため、両 DB とも明示する
ENV CATALOG_PATH=/app/data/catalog.sqlite
ENV USER_DB_PATH=/app/data/user.sqlite
```

CATALOG_PATH の行を先にコミットする:

```bash
git add Dockerfile
git commit -m "fix(docker): CATALOG_PATHのENV明示(既定値がWORKDIR相対で/dataに解決される) [M2b]"
```

- [ ] **Step 6: 全テスト・lint 確認**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check`
Expected: 全 PASS

- [ ] **Step 7: コミット**

```bash
git add backend/src/services/user_db.rs backend/src/services/recipes.rs backend/src/services/mod.rs backend/src/services/compose.rs backend/src/state.rs backend/src/main.rs backend/src/test_support.rs Dockerfile
git commit -m "feat(recipes): user.sqlite新設とレシピCRUDサービス [M2b]"
```

---

### Task 13: レシピ API(routers/recipes.rs)

CRUD + 複製の 6 エンドポイント。全ハンドラで spawn_blocking(rusqlite は同期)。ステータスは既存 API と同様に成功 200(delete のみ 204)。

**Files:**
- Create: `backend/src/routers/recipes.rs`
- Modify: `backend/src/routers/mod.rs` / `backend/src/bootstrap.rs`

**Interfaces:**
- Produces(フロント Task 17-18 が使用):
  - `POST /api/recipes`(body: `{name, model, memo?, slots}`)→ 200 Recipe
  - `GET /api/recipes` → 200 `[RecipeSummary]`(updated_at 降順)
  - `GET /api/recipes/{id}` → 200 Recipe / 404 `recipe-not-found`
  - `PUT /api/recipes/{id}` → 200 Recipe / 404
  - `POST /api/recipes/{id}/duplicate` → 200 Recipe / 404
  - `DELETE /api/recipes/{id}` → 204 / 404
  - 名前が空・未知のスロット軸 → 400 `invalid-recipe`

- [ ] **Step 1: 失敗するテストを書く**

`backend/src/routers/recipes.rs` を作成(テスト先行):

```rust
#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use crate::test_support::{build_test_catalog, test_state};

    /// 1つの app(= 1つの user.sqlite)に対して複数リクエストを送るヘルパ
    async fn send(
        app: &axum::Router,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> (StatusCode, serde_json::Value) {
        let mut builder = Request::builder().method(method).uri(path);
        let request = match body {
            Some(json) => {
                builder = builder.header("content-type", "application/json");
                builder.body(Body::from(json.to_string())).unwrap()
            }
            None => builder.body(Body::empty()).unwrap(),
        };
        let res = app.clone().oneshot(request).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = if bytes.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        (status, json)
    }

    fn recipe_body(name: &str) -> serde_json::Value {
        serde_json::json!({
            "name": name,
            "model": "noobai-xl-vpred",
            "memo": "テスト",
            "slots": {"expression": [{"name": "smile", "weight": 0.8}]}
        })
    }

    #[tokio::test]
    async fn レシピのCRUDと複製が一連で動く() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));

        // 保存
        let (status, saved) =
            send(&app, "POST", "/api/recipes", Some(recipe_body("学園もの"))).await;
        assert_eq!(status, StatusCode::OK);
        let id = saved["id"].as_i64().unwrap();
        assert_eq!(saved["name"], "学園もの");
        assert_eq!(saved["slots"]["expression"][0]["name"], "smile");

        // 一覧
        let (status, listed) = send(&app, "GET", "/api/recipes", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(listed.as_array().unwrap().len(), 1);

        // 取得
        let (status, got) = send(&app, "GET", &format!("/api/recipes/{id}"), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(got["memo"], "テスト");

        // 上書き
        let (status, updated) = send(
            &app,
            "PUT",
            &format!("/api/recipes/{id}"),
            Some(recipe_body("学園もの v2")),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(updated["name"], "学園もの v2");

        // 複製
        let (status, copy) = send(
            &app,
            "POST",
            &format!("/api/recipes/{id}/duplicate"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(copy["name"], "学園もの v2 (コピー)");

        // 削除 → 404
        let (status, _) = send(&app, "DELETE", &format!("/api/recipes/{id}"), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, err) = send(&app, "GET", &format!("/api/recipes/{id}"), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(err["code"], "recipe-not-found");
    }

    #[tokio::test]
    async fn 空の名前は400を返す() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let (status, err) = send(&app, "POST", "/api/recipes", Some(recipe_body("  "))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(err["code"], "invalid-recipe");
    }

    #[tokio::test]
    async fn 未知のスロット軸を含むレシピは400を返す() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let mut body = recipe_body("x");
        body["slots"] = serde_json::json!({"bogus": [{"name": "y"}]});
        let (status, err) = send(&app, "POST", "/api/recipes", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(err["code"], "invalid-recipe");
    }

    #[tokio::test]
    async fn 存在しないidは404を返す() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let (status, err) = send(&app, "PUT", "/api/recipes/999", Some(recipe_body("x"))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(err["code"], "recipe-not-found");
    }
}
```

Run: `cd backend && cargo test レシピのCRUD`
Expected: FAIL(コンパイルエラー)

- [ ] **Step 2: ルーターを実装**

```rust
//! レシピ API(user.sqlite への CRUD。M2 設計 §8)

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use crate::routers::support::error_response;
use crate::services::recipes::{self, RecipeError, RecipeInput};
use crate::services::user_db::UserDb;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/recipes", post(create).get(list))
        .route("/recipes/{id}", get(get_one).put(update).delete(remove))
        .route("/recipes/{id}/duplicate", post(duplicate))
}

/// rusqlite は同期のため spawn_blocking で実行し、結果を JSON へ変換する共通ヘルパ
async fn run_blocking<T, F>(user_db: UserDb, f: F) -> Response
where
    T: serde::Serialize + Send + 'static,
    F: FnOnce(&rusqlite::Connection) -> Result<T, RecipeError> + Send + 'static,
{
    let result = tokio::task::spawn_blocking(move || {
        let conn = user_db.open()?;
        f(&conn)
    })
    .await;
    match result {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => recipe_error(&e),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "recipe-error",
            &e.to_string(),
        ),
    }
}

fn recipe_error(e: &RecipeError) -> Response {
    match e {
        RecipeError::NotFound(_) => {
            error_response(StatusCode::NOT_FOUND, "recipe-not-found", &e.to_string())
        }
        RecipeError::EmptyName | RecipeError::UnknownSlot(_) => {
            error_response(StatusCode::BAD_REQUEST, "invalid-recipe", &e.to_string())
        }
        _ => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "recipe-error",
            &e.to_string(),
        ),
    }
}

async fn create(State(state): State<AppState>, Json(input): Json<RecipeInput>) -> Response {
    run_blocking(state.user_db.clone(), move |conn| {
        recipes::create(conn, &input)
    })
    .await
}

async fn list(State(state): State<AppState>) -> Response {
    run_blocking(state.user_db.clone(), recipes::list).await
}

async fn get_one(State(state): State<AppState>, Path(id): Path<i64>) -> Response {
    run_blocking(state.user_db.clone(), move |conn| recipes::get(conn, id)).await
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<RecipeInput>,
) -> Response {
    run_blocking(state.user_db.clone(), move |conn| {
        recipes::update(conn, id, &input)
    })
    .await
}

async fn duplicate(State(state): State<AppState>, Path(id): Path<i64>) -> Response {
    run_blocking(state.user_db.clone(), move |conn| {
        recipes::duplicate(conn, id)
    })
    .await
}

/// DELETE は成功時 204(ボディなし)のため run_blocking を使わない
async fn remove(State(state): State<AppState>, Path(id): Path<i64>) -> Response {
    let user_db = state.user_db.clone();
    let result = tokio::task::spawn_blocking(move || {
        let conn = user_db.open()?;
        recipes::delete(&conn, id)
    })
    .await;
    match result {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(e)) => recipe_error(&e),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "recipe-error",
            &e.to_string(),
        ),
    }
}
```

`routers/mod.rs` に `pub mod recipes;`、bootstrap.rs に `.merge(crate::routers::recipes::router())` を追加。

- [ ] **Step 3: テスト・lint 確認**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS

- [ ] **Step 4: コミット**

```bash
git add backend/src/routers/recipes.rs backend/src/routers/mod.rs backend/src/bootstrap.rs
git commit -m "feat(recipes): レシピCRUD+複製API [M2b]"
```

---

### Task 14: フロント基盤(Warning/Profile 型・compose v2.1・slotStore 拡張)

Warning/Fix/Profile の型、compose フックへの warnings/profile 追加、slotStore の `setSlots`(decompose/レシピ用の一括反映+重み正規化)・`applyFix`・`profile`・`dismissed` を実装する。M2a 持ち越しの **replaceSlot の weight 1.0 正規化**もここで回収する。slotRouting の Rust 突合テスト(Task 11 の表のミラー)も追加する。

**Files:**
- Create: `frontend/src/types/validate.ts`
- Modify: `frontend/src/types/slots.ts`(`isSlotAxis` 追加)
- Modify: `frontend/src/hooks/api/compose.ts`(warnings / profile)
- Modify: `frontend/src/stores/slotStore.ts`
- Modify: `frontend/src/components/PreviewPane.tsx`(composeOptions の引数追加のみ — UI は Task 15)
- Test: `frontend/tests/stores/slotStore.test.ts` / `frontend/tests/utils/slotRouting.test.ts` / `frontend/tests/components/PreviewPane.test.tsx`(COMPOSE_RESULT に warnings 追加)

**Interfaces:**
- Produces:
  - `types/validate.ts`: `Severity` / `WarningTarget` / `Fix`(3 アクションの判別共用体)/ `AutoFix` / `ComposeWarning` / `OUTPUT_PROFILES` / `OutputProfile` / `warningKey(w)`
  - `slotStore`: `profile: OutputProfile`(初期値 "a1111")/ `setProfile(p)` / `dismissed: string[]` / `dismissWarning(key)` / `setSlots(partial)`(全軸置換・未指定軸は空・weight 1.0→undefined)/ `applyFix(fix: AutoFix)`
  - `composeOptions(model, payload, profile)`(queryKey に profile を含む)/ `ComposeResult.warnings: ComposeWarning[]`

- [ ] **Step 1: types/validate.ts を作成**

```ts
// 検証エンジンの型(backend services/validate.rs のレスポンスと対応)

export type Severity = "error" | "warning" | "info";

export interface WarningTarget {
  axis: string;
  tag: string;
}

export type Fix =
  | { action: "remove_tags"; targets: WarningTarget[] }
  | { action: "replace_tag"; target: WarningTarget; to: { name: string; weight?: number } }
  | { action: "choose_remove"; options: WarningTarget[] };

// slotStore.applyFix が機械適用できるアクション(choose_remove はユーザー選択のため UI が扱う)
export type AutoFix = Extract<Fix, { action: "remove_tags" | "replace_tag" }>;

export interface ComposeWarning {
  rule: string;
  severity: Severity;
  message: string;
  targets: WarningTarget[];
  fix?: Fix;
}

// 出力先プロファイル(spec-product §2.4。truncate のみ切り捨て系 = 警告が error に昇格)
export const OUTPUT_PROFILES = [
  { id: "a1111", label: "A1111/Forge" },
  { id: "comfyui", label: "ComfyUI" },
  { id: "truncate", label: "75切り捨て系" },
] as const;

export type OutputProfile = (typeof OUTPUT_PROFILES)[number]["id"];

// 「無視」のセッション内 dismiss キー(rule + 対象。M2 設計 §6)
export function warningKey(w: ComposeWarning): string {
  return `${w.rule}|${w.targets.map((t) => `${t.axis}:${t.tag}`).join(",")}`;
}
```

types/slots.ts の末尾に追加:

```ts
// バックエンドからの axis 文字列を SlotAxis に絞り込む(warning targets / decompose slots 用)
export function isSlotAxis(value: string): value is SlotAxis {
  return (SLOT_AXES as readonly string[]).includes(value);
}
```

- [ ] **Step 2: 失敗するテストを書く(slotStore.test.ts に追加)**

```ts
  it("setSlotsは全軸を置換し未指定軸を空にする", () => {
    useSlotStore.getState().addTag("attire", "old tag");
    useSlotStore.getState().setSlots({ expression: [{ name: "smile", weight: 0.8 }] });
    expect(useSlotStore.getState().slots.expression).toEqual([{ name: "smile", weight: 0.8 }]);
    expect(useSlotStore.getState().slots.attire).toEqual([]);
  });

  it("setSlotsはweight1.0をundefinedに正規化する", () => {
    useSlotStore.getState().setSlots({ expression: [{ name: "smile", weight: 1.0 }] });
    expect(useSlotStore.getState().slots.expression).toEqual([{ name: "smile" }]);
  });

  it("replaceSlotもweight1.0をundefinedに正規化する", () => {
    useSlotStore.getState().replaceSlot("expression", [{ name: "smile", weight: 1.0 }]);
    expect(useSlotStore.getState().slots.expression).toEqual([{ name: "smile" }]);
  });

  it("applyFixのremove_tagsは対象タグを削除する", () => {
    useSlotStore.getState().addTag("style", "score_9");
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().applyFix({
      action: "remove_tags",
      targets: [{ axis: "style", tag: "score_9" }],
    });
    expect(useSlotStore.getState().slots.style).toEqual([]);
    expect(useSlotStore.getState().slots.expression).toHaveLength(1);
  });

  it("applyFixのreplace_tagはタグを置換し重みを引き継ぐ", () => {
    useSlotStore.getState().addTag("subject", "without humans");
    useSlotStore.getState().applyFix({
      action: "replace_tag",
      target: { axis: "subject", tag: "without humans" },
      to: { name: "no humans", weight: 0.8 },
    });
    expect(useSlotStore.getState().slots.subject).toEqual([{ name: "no humans", weight: 0.8 }]);
  });

  it("applyFixは未知のaxisを無視する", () => {
    useSlotStore.getState().applyFix({
      action: "remove_tags",
      targets: [{ axis: "bogus", tag: "x" }],
    });
    // 例外にならず何も変わらない
    expect(useSlotStore.getState().slots.other).toEqual([]);
  });

  it("dismissWarningはキーを蓄積しprofileの初期値はa1111", () => {
    expect(useSlotStore.getState().profile).toBe("a1111");
    useSlotStore.getState().dismissWarning("unknown-tag|style:foo");
    expect(useSlotStore.getState().dismissed).toContain("unknown-tag|style:foo");
  });

  it("profileの切替はdismissedをリセットする", () => {
    useSlotStore.getState().dismissWarning("unknown-tag|style:foo");
    // severity が profile で変わり得るため、切替時に無視状態をリセットする
    useSlotStore.getState().setProfile("truncate");
    expect(useSlotStore.getState().profile).toBe("truncate");
    expect(useSlotStore.getState().dismissed).toEqual([]);
  });
```

`beforeEach` の setState を `useSlotStore.setState({ slots: emptySlots(), modelId: null, profile: "a1111", dismissed: [] });` に更新する。

Run: `cd frontend && npm test`
Expected: 新規テストが FAIL

- [ ] **Step 3: slotStore を実装**

`SlotState` に追加:

```ts
  profile: OutputProfile;
  setProfile: (profile: OutputProfile) => void;
  dismissed: string[];
  dismissWarning: (key: string) => void;
  setSlots: (incoming: Partial<Record<SlotAxis, SlotTag[]>>) => void;
  applyFix: (fix: AutoFix) => void;
```

実装(import に `isSlotAxis` / `AutoFix` / `OutputProfile` を追加):

```ts
// 1.0 は「重みなし」と同義のため undefined に丸める(直列化の素通しと表示の一貫性)
function normalizeWeight(weight: number | undefined): number | undefined {
  return weight !== undefined && Math.abs(weight - 1) < 1e-9 ? undefined : weight;
}

function normalizeTags(tags: SlotTag[]): SlotTag[] {
  return tags.map((t) => {
    const w = normalizeWeight(t.weight);
    return w === undefined ? { name: t.name } : { name: t.name, weight: w };
  });
}
```

ストア本体に追加(setWeight は既存の丸め処理を `normalizeWeight` 呼び出しに置き換え、replaceSlot は `normalizeTags` を通す):

```ts
  replaceSlot: (axis, tags) =>
    set((s) => ({ slots: { ...s.slots, [axis]: normalizeTags(tags) } })),
  profile: "a1111",
  // profile 切替で warning の severity が変わり得るため、無視状態はリセットする
  setProfile: (profile) => set({ profile, dismissed: [] }),
  dismissed: [],
  dismissWarning: (key) => set((s) => ({ dismissed: [...s.dismissed, key] })),
  // decompose / レシピ読込の一括反映。未指定の軸は空へ戻す(全置換)
  setSlots: (incoming) =>
    set(() => {
      const next = emptySlots();
      for (const [axis, tags] of Object.entries(incoming)) {
        if (isSlotAxis(axis) && tags !== undefined) {
          next[axis] = normalizeTags(tags);
        }
      }
      return { slots: next };
    }),
  // 警告のワンクリック修正(M2 設計 §6)。targets.tag はスロット上の表記と一致する契約
  applyFix: (fix) =>
    set((s) => {
      const slots = { ...s.slots };
      if (fix.action === "remove_tags") {
        for (const t of fix.targets) {
          if (isSlotAxis(t.axis)) {
            slots[t.axis] = slots[t.axis].filter((tag) => tag.name !== t.tag);
          }
        }
      } else {
        const { axis, tag } = fix.target;
        if (isSlotAxis(axis)) {
          const w = normalizeWeight(fix.to.weight);
          slots[axis] = slots[axis].map((t) =>
            t.name === tag
              ? w === undefined
                ? { name: fix.to.name }
                : { name: fix.to.name, weight: w }
              : t,
          );
        }
      }
      return { slots };
    }),
```

- [ ] **Step 4: compose フックを v2.1 にする**

`hooks/api/compose.ts`:

```ts
import { queryOptions } from "@tanstack/react-query";
import type { SlotAxis, SlotTag } from "../../types/slots";
import type { ComposeWarning, OutputProfile } from "../../types/validate";

// backend routers/compose.rs (M2b v2.1) のレスポンスと対応
export interface ComposeResult {
  prompt: string;
  negative: string;
  tokens: {
    total: number;
    per_tag: { tag: string; count: number }[];
    chunks: number[];
  };
  negative_tokens: {
    total: number;
    chunks: number[];
  };
  warnings: ComposeWarning[];
}
```

(toComposePayload は変更なし)

```ts
async function fetchCompose(
  model: string,
  payload: ComposePayload,
  profile: OutputProfile,
): Promise<ComposeResult> {
  const res = await fetch("/api/compose", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ model, profile, slots: payload }),
  });
  if (!res.ok) {
    throw new Error(`compose failed: ${res.status}`);
  }
  return (await res.json()) as ComposeResult;
}

export function composeOptions(
  model: string | null,
  payload: ComposePayload,
  profile: OutputProfile,
) {
  return queryOptions({
    // オブジェクトの queryKey は TanStack Query がキー順に依存しないハッシュで安定化する
    queryKey: ["compose", model, profile, payload],
    queryFn: () => fetchCompose(model ?? "", payload, profile),
    enabled: model !== null && Object.keys(payload).length > 0,
    // 打鍵・連続操作中に前回結果を保持してちらつきを防ぐ
    placeholderData: (prev: ComposeResult | undefined) => prev,
  });
}
```

PreviewPane.tsx の呼び出しを更新(この 2 行のみ。UI は Task 15):

```ts
  const profile = useSlotStore((s) => s.profile);
  const compose = useQuery(composeOptions(modelId, debouncedPayload, profile));
```

`frontend/tests/components/PreviewPane.test.tsx` の `COMPOSE_RESULT` に `warnings: []` を追加(型エラー解消)。

**既存の `frontend/tests/hooks/api/compose.test.ts` も更新する**: `composeOptions` の呼び出しに第3引数 `"a1111"` を追加し、リクエストボディに `profile: "a1111"` が載ることのアサーションを既存のボディ検証テストへ追加する(既存テストの構成に合わせて最小修正)。

- [ ] **Step 5: slotRouting の Rust 突合テストを追加(tests/utils/slotRouting.test.ts)**

既存 describe と並べて追加:

```ts
// backend/src/services/decompose.rs の route_slot と同一のケース表。
// 片方を変えたらもう片方も変えること(Rust/TS 二重管理の同期担保。M2 設計 §7)
describe("route_slot(Rust)との突合ケース", () => {
  const seeds = { subject: ["1girl"], rating: ["general"] };
  it.each([
    ["1girl", null, 0, "subject"],
    ["general", null, 0, "rating"],
    ["hatsune miku", null, 4, "character"],
    ["some copyright", null, 3, "character"],
    ["wlop", null, 1, "style"],
    ["smile", "expression", 0, "expression"],
    ["holding book", "other_content", 0, "other"],
    ["mystery tag", null, 0, "other"],
  ] as const)("%s (axis=%s, category=%s) → %s", (name, axis, category, expected) => {
    expect(routeTag({ name, axis, category }, seeds)).toBe(expected);
  });
});
```

- [ ] **Step 6: テスト・lint・typecheck 確認**

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS

- [ ] **Step 7: コミット**

```bash
git add frontend/src/types/validate.ts frontend/src/types/slots.ts frontend/src/hooks/api/compose.ts frontend/src/stores/slotStore.ts frontend/src/components/PreviewPane.tsx frontend/tests/
git commit -m "feat(builder): Warning/Profile型とslotStore拡張(setSlots/applyFix) [M2b]"
```

---

### Task 15: 出力先セレクタ + 警告リスト UI(ワンクリック修正・無視)

ヘッダに出力先プロファイルセレクタ、PreviewPane に警告リストを追加する。fix は slotStore に適用して再 compose(結果をローカルで再計算しない)。「無視」はセッション内 dismiss。**isStale 中は警告を表示しない**(古い警告への fix 適用は no-op で安全だが、誤解を防ぐため M2a のコピー保護と同方針)。

**Files:**
- Create: `frontend/src/components/WarningList.tsx`
- Modify: `frontend/src/App.tsx`(出力先セレクタ)
- Modify: `frontend/src/components/PreviewPane.tsx`(警告リスト設置)
- Test: `frontend/tests/components/WarningList.test.tsx`(新規)/ `frontend/tests/App.test.tsx`(セレクタ)/ `frontend/tests/components/PreviewPane.test.tsx`(警告表示)

- [ ] **Step 1: 失敗するテストを書く(WarningList.test.tsx)**

```tsx
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { WarningList } from "../../src/components/WarningList";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";
import type { ComposeWarning } from "../../src/types/validate";

const DIALECT: ComposeWarning = {
  rule: "dialect-mix",
  severity: "error",
  message: "Pony 系の方言タグは illustrious 系モデルでは機能しません: score 9",
  targets: [{ axis: "style", tag: "score_9" }],
  fix: { action: "remove_tags", targets: [{ axis: "style", tag: "score_9" }] },
};

const NEGATIVE_FORM: ComposeWarning = {
  rule: "negative-form",
  severity: "warning",
  message: "「without humans」は否定形の表現です。「no humans」への置換を推奨します",
  targets: [{ axis: "subject", tag: "without humans" }],
  fix: {
    action: "replace_tag",
    target: { axis: "subject", tag: "without humans" },
    to: { name: "no humans" },
  },
};

const CONFLICT: ComposeWarning = {
  rule: "conflict",
  severity: "warning",
  message: "「day」と「night」は矛盾する可能性があります",
  targets: [
    { axis: "time_weather", tag: "day" },
    { axis: "time_weather", tag: "night" },
  ],
  fix: {
    action: "choose_remove",
    options: [
      { axis: "time_weather", tag: "day" },
      { axis: "time_weather", tag: "night" },
    ],
  },
};

describe("WarningList", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots(), dismissed: [] });
  });

  it("severityラベルとメッセージを表示する", () => {
    render(<WarningList warnings={[DIALECT, NEGATIVE_FORM]} />);
    expect(screen.getByText(/Pony 系の方言タグ/u)).toBeInTheDocument();
    expect(screen.getByText("エラー")).toBeInTheDocument();
    expect(screen.getByText("警告")).toBeInTheDocument();
  });

  it("remove_tagsのfixボタンで対象タグがストアから消える", () => {
    useSlotStore.getState().addTag("style", "score_9");
    render(<WarningList warnings={[DIALECT]} />);
    fireEvent.click(screen.getByRole("button", { name: "まとめて削除" }));
    expect(useSlotStore.getState().slots.style).toEqual([]);
  });

  it("replace_tagのfixボタンでタグが置換される", () => {
    useSlotStore.getState().addTag("subject", "without humans");
    render(<WarningList warnings={[NEGATIVE_FORM]} />);
    fireEvent.click(screen.getByRole("button", { name: "「no humans」に置換" }));
    expect(useSlotStore.getState().slots.subject).toEqual([{ name: "no humans" }]);
  });

  it("choose_removeは選択肢ごとの削除ボタンを出す", () => {
    useSlotStore.getState().addTag("time_weather", "day");
    useSlotStore.getState().addTag("time_weather", "night");
    render(<WarningList warnings={[CONFLICT]} />);
    fireEvent.click(screen.getByRole("button", { name: "「night」を削除" }));
    expect(useSlotStore.getState().slots.time_weather).toEqual([{ name: "day" }]);
  });

  it("無視で警告が消えdismissedに記録される", () => {
    render(<WarningList warnings={[DIALECT]} />);
    fireEvent.click(screen.getByRole("button", { name: "dialect-mix を無視" }));
    expect(screen.queryByText(/Pony 系の方言タグ/u)).not.toBeInTheDocument();
    expect(useSlotStore.getState().dismissed).toHaveLength(1);
  });

  it("警告が空なら何も描画しない", () => {
    const { container } = render(<WarningList warnings={[]} />);
    expect(container).toBeEmptyDOMElement();
  });
});
```

Run: `cd frontend && npm test`
Expected: FAIL(WarningList 未定義)

- [ ] **Step 2: WarningList.tsx を実装**

```tsx
import { useSlotStore } from "../stores/slotStore";
import { isSlotAxis } from "../types/slots";
import { warningKey } from "../types/validate";
import type { ComposeWarning, Severity } from "../types/validate";

interface WarningListProps {
  warnings: ComposeWarning[];
}

const SEVERITY_STYLES: Record<Severity, string> = {
  error: "border-error/50 text-error",
  warning: "border-warn/50 text-warn",
  info: "border-line text-muted",
};

const SEVERITY_LABELS: Record<Severity, string> = {
  error: "エラー",
  warning: "警告",
  info: "情報",
};

const FIX_BUTTON =
  "cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-fg hover:bg-s2";

// 警告リスト(M2 設計 §6): fix ボタンで slotStore に適用して再 compose を誘発する
// (結果をローカルで再計算しない)。「無視」はセッション内 dismiss(rule+target キー)
export function WarningList({ warnings }: WarningListProps) {
  const applyFix = useSlotStore((s) => s.applyFix);
  const removeTag = useSlotStore((s) => s.removeTag);
  const dismissed = useSlotStore((s) => s.dismissed);
  const dismissWarning = useSlotStore((s) => s.dismissWarning);

  const visible = warnings.filter((w) => !dismissed.includes(warningKey(w)));
  if (visible.length === 0) {
    return null;
  }
  return (
    <ul className="flex flex-col gap-1.5" data-testid="warning-list">
      {visible.map((w) => {
        const fix = w.fix;
        return (
          <li
            key={warningKey(w)}
            className={`rounded border px-2 py-1.5 text-xs ${SEVERITY_STYLES[w.severity]}`}
          >
            <div className="flex items-start justify-between gap-2">
              <p>
                <span className="font-bold">{SEVERITY_LABELS[w.severity]}</span> {w.message}
              </p>
              <button
                type="button"
                aria-label={`${w.rule} を無視`}
                onClick={() => dismissWarning(warningKey(w))}
                className="cursor-pointer text-muted hover:text-fg"
              >
                ×
              </button>
            </div>
            {fix !== undefined && (
              <div className="mt-1 flex flex-wrap gap-1">
                {fix.action === "remove_tags" && (
                  <button type="button" onClick={() => applyFix(fix)} className={FIX_BUTTON}>
                    まとめて削除
                  </button>
                )}
                {fix.action === "replace_tag" && (
                  <button type="button" onClick={() => applyFix(fix)} className={FIX_BUTTON}>
                    「{fix.to.name}」に置換
                  </button>
                )}
                {fix.action === "choose_remove" &&
                  fix.options.map((o) => (
                    <button
                      key={`${o.axis}:${o.tag}`}
                      type="button"
                      onClick={() => {
                        if (isSlotAxis(o.axis)) {
                          removeTag(o.axis, o.tag);
                        }
                      }}
                      className={FIX_BUTTON}
                    >
                      「{o.tag}」を削除
                    </button>
                  ))}
              </div>
            )}
          </li>
        );
      })}
    </ul>
  );
}
```

- [ ] **Step 3: PreviewPane に警告リストを設置**

PreviewPane.tsx: `const warnings = isEmpty || isStale ? [] : (compose.data?.warnings ?? []);` を追加し、トークンバジェット表示(`<p data-testid="token-total">…</p>`)の直後に `<WarningList warnings={warnings} />` を挿入。import 追加。

PreviewPane.test.tsx に追加(COMPOSE_RESULT はローカルコピーを作って warnings を注入):

```tsx
  it("compose結果のwarningsを警告リストに表示する", async () => {
    const withWarnings = {
      ...COMPOSE_RESULT,
      warnings: [
        {
          rule: "conflict",
          severity: "warning",
          message: "「day」と「night」は矛盾する可能性があります",
          targets: [
            { axis: "time_weather", tag: "day" },
            { axis: "time_weather", tag: "night" },
          ],
        },
      ],
    };
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL) => {
        const url = String(input);
        if (url.includes("/api/compose")) {
          return jsonResponse(withWarnings);
        }
        return jsonResponse([]);
      }),
    );
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    expect(await screen.findByTestId("warning-list")).toHaveTextContent("矛盾する可能性");
  });
```

(beforeEach の setState に `dismissed: []` と `profile: "a1111"` を追加)

- [ ] **Step 4: App.tsx に出力先セレクタを追加 + テスト**

App.tsx のモデルセレクタ label の直後に追加(import: `OUTPUT_PROFILES` / `OutputProfile`):

```tsx
        <label className="flex items-center gap-1.5 text-xs text-muted">
          出力先:
          <select
            aria-label="出力先"
            value={profile}
            onChange={(e) => setProfile(e.target.value as OutputProfile)}
            className="cursor-pointer rounded border border-line bg-s2 px-2 py-1 text-xs text-fg"
          >
            {OUTPUT_PROFILES.map((p) => (
              <option key={p.id} value={p.id}>
                {p.label}
              </option>
            ))}
          </select>
        </label>
```

(`const profile = useSlotStore((s) => s.profile);` / `const setProfile = useSlotStore((s) => s.setProfile);` を追加)

App.test.tsx に追加:

```tsx
  it("出力先セレクタでプロファイルを切り替えられる", async () => {
    renderApp();
    fireEvent.change(screen.getByLabelText("出力先"), { target: { value: "truncate" } });
    expect(useSlotStore.getState().profile).toBe("truncate");
  });
```

(App.test.tsx の既存レンダリングヘルパ・fetch スタブに合わせて調整する。renderApp 相当が無ければ既存テストのパターンをそのまま使う)

- [ ] **Step 5: テスト・lint 確認**

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS

- [ ] **Step 6: コミット**

```bash
git add frontend/src/components/WarningList.tsx frontend/src/components/PreviewPane.tsx frontend/src/App.tsx frontend/tests/
git commit -m "feat(builder): 警告リスト(ワンクリック修正/無視)と出力先セレクタ [M2b]"
```

---

### Task 16: インポートモーダル(decompose)

PreviewPane に「インポート」ボタンを置き、テキストエリアモーダル → `POST /api/decompose` → `setSlots` 一括反映 + notes 表示(M2 設計 §7)。

**Files:**
- Create: `frontend/src/hooks/api/decompose.ts` / `frontend/src/components/ImportModal.tsx`
- Modify: `frontend/src/components/PreviewPane.tsx`(ボタン+モーダル開閉)
- Test: `frontend/tests/components/ImportModal.test.tsx`(新規)

- [ ] **Step 1: 失敗するテストを書く(ImportModal.test.tsx)**

```tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ImportModal } from "../../src/components/ImportModal";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

const DECOMPOSE_RESULT = {
  slots: {
    subject: [{ name: "1girl" }],
    expression: [{ name: "smile", weight: 0.8 }],
  },
  notes: ["品質タグを除去しました(プリセットが自動付与): masterpiece"],
  warnings: [
    {
      rule: "escape",
      severity: "warning",
      message: "未エスケープの括弧をタグ名として解釈しました: watercolor (medium)(\\( エスケープを推奨)",
      targets: [{ axis: "other", tag: "watercolor (medium)" }],
    },
  ],
};

function renderModal(onClose = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <ImportModal onClose={onClose} />
    </QueryClientProvider>,
  );
}

describe("ImportModal", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots(), modelId: "noobai-xl-vpred" });
  });

  it("取り込みでdecompose結果をスロットへ一括反映しnotesを表示する", async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve({ ok: true, json: () => Promise.resolve(DECOMPOSE_RESULT) }),
    );
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.getState().addTag("attire", "old tag");
    renderModal();

    fireEvent.change(screen.getByPlaceholderText(/既存のプロンプトを貼り付け/u), {
      target: { value: "masterpiece, 1girl, (smile:0.8)" },
    });
    fireEvent.click(screen.getByRole("button", { name: "取り込む" }));

    expect(await screen.findByText("スロットへ反映しました")).toBeInTheDocument();
    expect(screen.getByText(/品質タグを除去しました/u)).toBeInTheDocument();
    // escape 警告(自動修正済み)も表示される
    expect(screen.getByText(/未エスケープの括弧/u)).toBeInTheDocument();
    const slots = useSlotStore.getState().slots;
    expect(slots.subject).toEqual([{ name: "1girl" }]);
    expect(slots.expression).toEqual([{ name: "smile", weight: 0.8 }]);
    // 全置換: 取り込み前のタグは消える
    expect(slots.attire).toEqual([]);
    // リクエストは選択中モデルで送られる
    const body = JSON.parse(String(fetchMock.mock.calls[0][1]?.body));
    expect(body.model).toBe("noobai-xl-vpred");
  });

  it("空テキストでは取り込むボタンが無効", () => {
    renderModal();
    expect(screen.getByRole("button", { name: "取り込む" })).toBeDisabled();
  });

  it("失敗時はエラーメッセージを表示する", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(() => Promise.resolve({ ok: false, status: 503, json: () => Promise.resolve({}) })),
    );
    renderModal();
    fireEvent.change(screen.getByPlaceholderText(/既存のプロンプトを貼り付け/u), {
      target: { value: "1girl" },
    });
    fireEvent.click(screen.getByRole("button", { name: "取り込む" }));
    expect(await screen.findByText("取り込みに失敗しました")).toBeInTheDocument();
  });
});
```

Run: `cd frontend && npm test`
Expected: FAIL

- [ ] **Step 2: hooks/api/decompose.ts を実装**

```ts
// backend routers/decompose.rs のリクエスト/レスポンスと対応
import type { ComposeWarning } from "../../types/validate";

export interface DecomposeResult {
  slots: Record<string, { name: string; weight?: number }[]>;
  notes: string[];
  // escape ルール(取り込み時に自動修正済み・fix なし)の通知
  warnings: ComposeWarning[];
}

export async function fetchDecompose(model: string, text: string): Promise<DecomposeResult> {
  const res = await fetch("/api/decompose", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ model, text }),
  });
  if (!res.ok) {
    throw new Error(`decompose failed: ${res.status}`);
  }
  return (await res.json()) as DecomposeResult;
}
```

- [ ] **Step 3: ImportModal.tsx を実装**

```tsx
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { fetchDecompose } from "../hooks/api/decompose";
import { useSlotStore } from "../stores/slotStore";
import type { SlotAxis, SlotTag } from "../types/slots";

interface ImportModalProps {
  onClose: () => void;
}

// 既存プロンプトの取り込みモーダル(M2 設計 §7): decompose API → setSlots で全置換
export function ImportModal({ onClose }: ImportModalProps) {
  const [text, setText] = useState("");
  const modelId = useSlotStore((s) => s.modelId);
  const setSlots = useSlotStore((s) => s.setSlots);
  const decompose = useMutation({
    mutationFn: () => fetchDecompose(modelId ?? "", text),
    onSuccess: (result) => {
      setSlots(result.slots as Partial<Record<SlotAxis, SlotTag[]>>);
    },
  });

  return (
    <div
      className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
      role="dialog"
      aria-label="プロンプトをインポート"
    >
      <div className="w-[560px] max-w-[90vw] rounded-lg border border-line bg-s1 p-4">
        <h2 className="mb-2 text-sm font-bold">プロンプトをインポート</h2>
        <textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="既存のプロンプトを貼り付け(カンマ区切り。重み記法・BREAK・<lora:…> に対応)"
          className="h-32 w-full rounded border border-line bg-s2 p-2 font-mono text-xs"
        />
        {decompose.isError && (
          <p className="mt-2 text-xs text-error">取り込みに失敗しました</p>
        )}
        {decompose.isSuccess && (
          <div className="mt-2 text-xs text-muted">
            <p className="text-ok">スロットへ反映しました</p>
            {decompose.data.warnings.length > 0 && (
              <ul className="mt-1 list-inside list-disc text-warn">
                {decompose.data.warnings.map((w) => (
                  <li key={w.message}>{w.message}</li>
                ))}
              </ul>
            )}
            {decompose.data.notes.length > 0 && (
              <ul className="mt-1 list-inside list-disc">
                {decompose.data.notes.map((n) => (
                  <li key={n}>{n}</li>
                ))}
              </ul>
            )}
          </div>
        )}
        <div className="mt-3 flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer rounded border border-line px-3 py-1 text-xs text-muted hover:bg-s2"
          >
            閉じる
          </button>
          <button
            type="button"
            onClick={() => decompose.mutate()}
            disabled={text.trim() === "" || modelId === null || decompose.isPending}
            className="cursor-pointer rounded border border-accent/60 bg-s2 px-3 py-1 text-xs text-fg hover:bg-s3 disabled:cursor-default disabled:opacity-30"
          >
            取り込む
          </button>
        </div>
      </div>
    </div>
  );
}
```

- [ ] **Step 4: PreviewPane にインポートボタンを追加**

PreviewPane.tsx: `const [importOpen, setImportOpen] = useState(false);` を追加し、「トークンバジェット」ヘッダ行の右端(チャンク表示の隣)に:

```tsx
        <button
          type="button"
          onClick={() => setImportOpen(true)}
          className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2"
        >
          インポート
        </button>
```

を追加し、コンポーネント末尾(`</aside>` の直前)に `{importOpen && <ImportModal onClose={() => setImportOpen(false)} />}` を追加。

- [ ] **Step 5: テスト・lint 確認**

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS

- [ ] **Step 6: コミット**

```bash
git add frontend/src/hooks/api/decompose.ts frontend/src/components/ImportModal.tsx frontend/src/components/PreviewPane.tsx frontend/tests/components/ImportModal.test.tsx
git commit -m "feat(builder): decomposeインポートモーダル [M2b]"
```

---

### Task 17: レシピ保存(hooks + ヘッダ表示 + 保存モーダル)

ヘッダにレシピ名+未保存インジケータ・保存ボタンを置く(M2 設計 §8)。保存モーダル(名前・メモ)で新規は POST、開いているレシピは PUT。slotStore にレシピメタ(recipeId/recipeName/savedSnapshot)を追加する。

**Files:**
- Create: `frontend/src/types/recipes.ts` / `frontend/src/hooks/api/recipes.ts` / `frontend/src/components/RecipeControls.tsx`(保存モーダル込み)
- Modify: `frontend/src/stores/slotStore.ts`(レシピメタ)/ `frontend/src/App.tsx`(ヘッダ設置)
- Test: `frontend/tests/components/RecipeControls.test.tsx`(新規)/ `frontend/tests/stores/slotStore.test.ts`(markSaved)

**Interfaces:**
- Produces:
  - `types/recipes.ts`: `RecipeSummary { id, name, model, memo, created_at, updated_at }` / `Recipe extends RecipeSummary { slots }` / `RecipeInput { name, model, memo, slots }`
  - `hooks/api/recipes.ts`: `recipesListOptions()` / `fetchRecipe(id)` / `createRecipe(input)` / `updateRecipe(id, input)` / `duplicateRecipe(id)` / `deleteRecipe(id)`
  - `slotStore`: `recipeId: number | null` / `recipeName: string | null` / `recipeMemo: string` / `savedSnapshot: string | null` / `markSaved(id, name, memo)`(現在の modelId+slots からスナップショット記録。memo は上書き保存時に既存値を消さないため保持する)
  - `recipeSnapshot(modelId, slots)`(dirty 判定用、slotStore からエクスポート)
  - `RecipeControls` は Task 18 の `RecipeListModal` を開くボタンも持つ(Task 17 時点ではプレースホルダではなく**ボタン自体を出さない** — Task 18 で追加)

- [ ] **Step 1: 失敗するテストを書く(slotStore.test.ts に追加)**

```ts
  it("markSavedでレシピメタとスナップショットが記録されdirtyが解消する", () => {
    useSlotStore.setState({ modelId: "noobai-xl-vpred" });
    useSlotStore.getState().addTag("expression", "smile");
    const s1 = useSlotStore.getState();
    expect(recipeSnapshot(s1.modelId, s1.slots)).not.toBe(s1.savedSnapshot);

    useSlotStore.getState().markSaved(1, "学園もの", "大事なメモ");
    const s2 = useSlotStore.getState();
    expect(s2.recipeId).toBe(1);
    expect(s2.recipeName).toBe("学園もの");
    expect(s2.recipeMemo).toBe("大事なメモ");
    expect(recipeSnapshot(s2.modelId, s2.slots)).toBe(s2.savedSnapshot);

    // 変更すると snapshot と一致しなくなる(= dirty)
    useSlotStore.getState().addTag("expression", "blush");
    const s3 = useSlotStore.getState();
    expect(recipeSnapshot(s3.modelId, s3.slots)).not.toBe(s3.savedSnapshot);
  });
```

(import に `recipeSnapshot` を追加。beforeEach の setState に `recipeId: null, recipeName: null, savedSnapshot: null` を追加)

Run: `cd frontend && npm test`
Expected: FAIL

- [ ] **Step 2: slotStore にレシピメタを実装**

`SlotState` に追加:

```ts
  recipeId: number | null;
  recipeName: string | null;
  recipeMemo: string;
  savedSnapshot: string | null;
  markSaved: (id: number, name: string, memo: string) => void;
```

実装:

```ts
// dirty 判定用スナップショット(保存対象 = モデル+スロットのみ。profile 等の UI 状態は含めない)
export function recipeSnapshot(
  modelId: string | null,
  slots: Record<SlotAxis, SlotTag[]>,
): string {
  return JSON.stringify({ modelId, slots });
}
```

ストア本体:

```ts
  recipeId: null,
  recipeName: null,
  // 開いているレシピの memo(保存モーダルの初期値。上書き保存で memo を消さないための保持)
  recipeMemo: "",
  savedSnapshot: null,
  markSaved: (id, name, memo) =>
    set((s) => ({
      recipeId: id,
      recipeName: name,
      recipeMemo: memo,
      savedSnapshot: recipeSnapshot(s.modelId, s.slots),
    })),
```

- [ ] **Step 3: types/recipes.ts と hooks/api/recipes.ts を実装**

`frontend/src/types/recipes.ts`:

```ts
// レシピの型(backend services/recipes.rs のレスポンスと対応)
import type { SlotAxis, SlotTag } from "./slots";

export interface RecipeSummary {
  id: number;
  name: string;
  model: string;
  memo: string;
  created_at: string;
  updated_at: string;
}

export interface Recipe extends RecipeSummary {
  slots: Partial<Record<SlotAxis, SlotTag[]>>;
}

export interface RecipeInput {
  name: string;
  model: string;
  memo: string;
  slots: Partial<Record<SlotAxis, SlotTag[]>>;
}
```

`frontend/src/hooks/api/recipes.ts`:

```ts
import { queryOptions } from "@tanstack/react-query";
import type { Recipe, RecipeInput, RecipeSummary } from "../../types/recipes";

async function jsonOrThrow<T>(res: Response, context: string): Promise<T> {
  if (!res.ok) {
    throw new Error(`${context} failed: ${res.status}`);
  }
  return (await res.json()) as T;
}

const JSON_HEADERS = { "Content-Type": "application/json" };

export function recipesListOptions() {
  return queryOptions({
    queryKey: ["recipes"],
    queryFn: async () => jsonOrThrow<RecipeSummary[]>(await fetch("/api/recipes"), "recipes list"),
  });
}

export async function fetchRecipe(id: number): Promise<Recipe> {
  return jsonOrThrow(await fetch(`/api/recipes/${id}`), "recipe get");
}

export async function createRecipe(input: RecipeInput): Promise<Recipe> {
  return jsonOrThrow(
    await fetch("/api/recipes", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify(input),
    }),
    "recipe create",
  );
}

export async function updateRecipe(id: number, input: RecipeInput): Promise<Recipe> {
  return jsonOrThrow(
    await fetch(`/api/recipes/${id}`, {
      method: "PUT",
      headers: JSON_HEADERS,
      body: JSON.stringify(input),
    }),
    "recipe update",
  );
}

export async function duplicateRecipe(id: number): Promise<Recipe> {
  return jsonOrThrow(
    await fetch(`/api/recipes/${id}/duplicate`, { method: "POST" }),
    "recipe duplicate",
  );
}

export async function deleteRecipe(id: number): Promise<void> {
  const res = await fetch(`/api/recipes/${id}`, { method: "DELETE" });
  if (!res.ok) {
    throw new Error(`recipe delete failed: ${res.status}`);
  }
}
```

- [ ] **Step 4: 失敗するテストを書く(RecipeControls.test.tsx)**

```tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RecipeControls } from "../../src/components/RecipeControls";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

const SAVED_RECIPE = {
  id: 1,
  name: "学園もの",
  model: "noobai-xl-vpred",
  memo: "",
  slots: { expression: [{ name: "smile" }] },
  created_at: "2026-07-08T00:00:00Z",
  updated_at: "2026-07-08T00:00:00Z",
};

function renderControls() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <RecipeControls />
    </QueryClientProvider>,
  );
}

describe("RecipeControls", () => {
  beforeEach(() => {
    useSlotStore.setState({
      slots: emptySlots(),
      modelId: "noobai-xl-vpred",
      recipeId: null,
      recipeName: null,
      recipeMemo: "",
      savedSnapshot: null,
    });
  });

  it("未保存の変更があると未保存インジケータを出す", () => {
    useSlotStore.getState().addTag("expression", "smile");
    renderControls();
    expect(screen.getByTestId("recipe-name")).toHaveTextContent("無題");
    expect(screen.getByTitle("未保存の変更")).toBeInTheDocument();
  });

  it("保存モーダルからPOSTしヘッダに名前が反映される", async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve({ ok: true, json: () => Promise.resolve(SAVED_RECIPE) }),
    );
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.getState().addTag("expression", "smile");
    renderControls();

    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    fireEvent.change(screen.getByLabelText("レシピ名"), { target: { value: "学園もの" } });
    fireEvent.click(screen.getByRole("button", { name: "保存する" }));

    await waitFor(() => {
      expect(useSlotStore.getState().recipeId).toBe(1);
    });
    expect(screen.getByTestId("recipe-name")).toHaveTextContent("学園もの");
    expect(screen.queryByTitle("未保存の変更")).not.toBeInTheDocument();
    // 空スロットは落として送る(compose payload と同じ規則)
    const body = JSON.parse(String(fetchMock.mock.calls[0][1]?.body));
    expect(body.slots).toEqual({ expression: [{ name: "smile" }] });
    expect(String(fetchMock.mock.calls[0][0])).toBe("/api/recipes");
  });

  it("開いているレシピがあればPUTで上書きする", async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve({ ok: true, json: () => Promise.resolve(SAVED_RECIPE) }),
    );
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().markSaved(1, "学園もの", "大事なメモ");
    renderControls();

    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    fireEvent.click(screen.getByRole("button", { name: "保存する" }));

    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalled();
    });
    expect(String(fetchMock.mock.calls[0][0])).toBe("/api/recipes/1");
    expect(fetchMock.mock.calls[0][1]?.method).toBe("PUT");
    // 開いているレシピの memo が初期値として引き継がれ、上書きで消えない
    const body = JSON.parse(String(fetchMock.mock.calls[0][1]?.body));
    expect(body.memo).toBe("大事なメモ");
  });

  it("名前が空のままでは保存できない", () => {
    renderControls();
    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    expect(screen.getByRole("button", { name: "保存する" })).toBeDisabled();
  });
});
```

Run: `cd frontend && npm test`
Expected: FAIL

- [ ] **Step 5: RecipeControls.tsx を実装(保存モーダル込み)**

```tsx
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { createRecipe, updateRecipe } from "../hooks/api/recipes";
import { recipeSnapshot, useSlotStore } from "../stores/slotStore";
import type { SlotAxis, SlotTag } from "../types/slots";

// 空スロットを落としたレシピ保存用 slots(compose payload と同じ規則)
function toRecipeSlots(
  slots: Record<SlotAxis, SlotTag[]>,
): Partial<Record<SlotAxis, SlotTag[]>> {
  return Object.fromEntries(Object.entries(slots).filter(([, tags]) => tags.length > 0));
}

// ヘッダのレシピ操作(M2 設計 §8): レシピ名+未保存インジケータ+保存モーダル
export function RecipeControls() {
  const modelId = useSlotStore((s) => s.modelId);
  const slots = useSlotStore((s) => s.slots);
  const recipeName = useSlotStore((s) => s.recipeName);
  const savedSnapshot = useSlotStore((s) => s.savedSnapshot);
  const [saveOpen, setSaveOpen] = useState(false);

  const hasContent = Object.values(slots).some((tags) => tags.length > 0);
  const isDirty =
    savedSnapshot === null ? hasContent : recipeSnapshot(modelId, slots) !== savedSnapshot;

  return (
    <div className="flex items-center gap-2 text-xs">
      <span className="text-muted" data-testid="recipe-name">
        {recipeName ?? "無題"}
        {isDirty && (
          <span className="ml-1 text-warn" title="未保存の変更">
            ●
          </span>
        )}
      </span>
      <button
        type="button"
        onClick={() => setSaveOpen(true)}
        className="cursor-pointer rounded border border-line px-2 py-1 text-xs text-muted hover:bg-s2"
      >
        保存
      </button>
      {saveOpen && <RecipeSaveModal onClose={() => setSaveOpen(false)} />}
    </div>
  );
}

interface RecipeSaveModalProps {
  onClose: () => void;
}

// 保存モーダル: 新規は POST、開いているレシピ(recipeId あり)は PUT で上書き
function RecipeSaveModal({ onClose }: RecipeSaveModalProps) {
  const modelId = useSlotStore((s) => s.modelId);
  const slots = useSlotStore((s) => s.slots);
  const recipeId = useSlotStore((s) => s.recipeId);
  const recipeName = useSlotStore((s) => s.recipeName);
  const recipeMemo = useSlotStore((s) => s.recipeMemo);
  const markSaved = useSlotStore((s) => s.markSaved);
  const [name, setName] = useState(recipeName ?? "");
  // 開いているレシピの memo を初期値にする(空で初期化すると上書き保存で memo が消える)
  const [memo, setMemo] = useState(recipeMemo);
  const queryClient = useQueryClient();
  const save = useMutation({
    mutationFn: () => {
      const input = {
        name: name.trim(),
        model: modelId ?? "",
        memo,
        slots: toRecipeSlots(slots),
      };
      return recipeId === null ? createRecipe(input) : updateRecipe(recipeId, input);
    },
    onSuccess: (saved) => {
      markSaved(saved.id, saved.name, saved.memo);
      queryClient.invalidateQueries({ queryKey: ["recipes"] });
      onClose();
    },
  });

  return (
    <div
      className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
      role="dialog"
      aria-label="レシピを保存"
    >
      <div className="w-[400px] max-w-[90vw] rounded-lg border border-line bg-s1 p-4">
        <h2 className="mb-2 text-sm font-bold">レシピを保存</h2>
        <label className="mb-2 block text-xs text-muted">
          レシピ名
          <input
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            className="mt-1 w-full rounded border border-line bg-s2 px-2 py-1 text-xs text-fg"
          />
        </label>
        <label className="mb-2 block text-xs text-muted">
          メモ
          <input
            type="text"
            value={memo}
            onChange={(e) => setMemo(e.target.value)}
            className="mt-1 w-full rounded border border-line bg-s2 px-2 py-1 text-xs text-fg"
          />
        </label>
        {save.isError && <p className="text-xs text-error">保存に失敗しました</p>}
        <div className="mt-3 flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer rounded border border-line px-3 py-1 text-xs text-muted hover:bg-s2"
          >
            閉じる
          </button>
          <button
            type="button"
            onClick={() => save.mutate()}
            disabled={name.trim() === "" || modelId === null || save.isPending}
            className="cursor-pointer rounded border border-accent/60 bg-s2 px-3 py-1 text-xs text-fg hover:bg-s3 disabled:cursor-default disabled:opacity-30"
          >
            保存する
          </button>
        </div>
      </div>
    </div>
  );
}
```

App.tsx のヘッダ(出力先セレクタの後・backend-status の前)に `<RecipeControls />` を追加。

- [ ] **Step 6: テスト・lint 確認**

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS

- [ ] **Step 7: コミット**

```bash
git add frontend/src/types/recipes.ts frontend/src/hooks/api/recipes.ts frontend/src/components/RecipeControls.tsx frontend/src/stores/slotStore.ts frontend/src/App.tsx frontend/tests/
git commit -m "feat(builder): レシピ保存(ヘッダ+保存モーダル) [M2b]"
```

---

### Task 18: レシピ一覧モーダル(開く / 複製 / 削除)

**Files:**
- Create: `frontend/src/components/RecipeListModal.tsx`
- Modify: `frontend/src/components/RecipeControls.tsx`(「レシピ一覧」ボタン+開閉)
- Test: `frontend/tests/components/RecipeListModal.test.tsx`(新規)

- [ ] **Step 1: 失敗するテストを書く(RecipeListModal.test.tsx)**

```tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RecipeListModal } from "../../src/components/RecipeListModal";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

const SUMMARIES = [
  {
    id: 1,
    name: "学園もの",
    model: "noobai-xl-vpred",
    memo: "制服セット",
    created_at: "2026-07-08T00:00:00Z",
    updated_at: "2026-07-08T00:00:00Z",
  },
];

const FULL_RECIPE = {
  ...SUMMARIES[0],
  slots: { expression: [{ name: "smile", weight: 0.8 }] },
};

function stubApi(onCall?: (url: string, init?: RequestInit) => void) {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      onCall?.(url, init);
      if (url === "/api/recipes/1" && (init?.method ?? "GET") === "GET") {
        return Promise.resolve({ ok: true, json: () => Promise.resolve(FULL_RECIPE) });
      }
      if (url === "/api/recipes/1" && init?.method === "DELETE") {
        return Promise.resolve({ ok: true, json: () => Promise.resolve(null) });
      }
      return Promise.resolve({ ok: true, json: () => Promise.resolve(SUMMARIES) });
    }),
  );
}

function renderModal(onClose = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <RecipeListModal onClose={onClose} />
    </QueryClientProvider>,
  );
}

describe("RecipeListModal", () => {
  beforeEach(() => {
    useSlotStore.setState({
      slots: emptySlots(),
      modelId: null,
      recipeId: null,
      recipeName: null,
      recipeMemo: "",
      savedSnapshot: null,
    });
  });

  it("一覧を表示する", async () => {
    stubApi();
    renderModal();
    expect(await screen.findByText("学園もの")).toBeInTheDocument();
    expect(screen.getByText("制服セット")).toBeInTheDocument();
  });

  it("開くでモデルとスロットが読み込まれメタが記録される", async () => {
    stubApi();
    const onClose = vi.fn();
    renderModal(onClose);
    await screen.findByText("学園もの");

    fireEvent.click(screen.getByRole("button", { name: "学園もの を開く" }));

    await waitFor(() => {
      expect(useSlotStore.getState().recipeId).toBe(1);
    });
    const s = useSlotStore.getState();
    expect(s.modelId).toBe("noobai-xl-vpred");
    expect(s.slots.expression).toEqual([{ name: "smile", weight: 0.8 }]);
    expect(s.recipeName).toBe("学園もの");
    expect(s.recipeMemo).toBe("制服セット");
    expect(onClose).toHaveBeenCalled();
  });

  it("削除でDELETEが送られる", async () => {
    const calls: [string, string][] = [];
    stubApi((url, init) => calls.push([url, init?.method ?? "GET"]));
    renderModal();
    await screen.findByText("学園もの");

    fireEvent.click(screen.getByRole("button", { name: "学園もの を削除" }));

    await waitFor(() => {
      expect(calls).toContainEqual(["/api/recipes/1", "DELETE"]);
    });
  });

  it("複製でduplicate APIが呼ばれる", async () => {
    const calls: [string, string][] = [];
    stubApi((url, init) => calls.push([url, init?.method ?? "GET"]));
    renderModal();
    await screen.findByText("学園もの");

    fireEvent.click(screen.getByRole("button", { name: "学園もの を複製" }));

    await waitFor(() => {
      expect(calls).toContainEqual(["/api/recipes/1/duplicate", "POST"]);
    });
  });
});
```

Run: `cd frontend && npm test`
Expected: FAIL

- [ ] **Step 2: RecipeListModal.tsx を実装**

```tsx
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  deleteRecipe,
  duplicateRecipe,
  fetchRecipe,
  recipesListOptions,
} from "../hooks/api/recipes";
import { useSlotStore } from "../stores/slotStore";

interface RecipeListModalProps {
  onClose: () => void;
}

// レシピ一覧モーダル(M2 設計 §8): 開く / 複製 / 削除(削除は即時 — M2b 最小形)
export function RecipeListModal({ onClose }: RecipeListModalProps) {
  const recipes = useQuery(recipesListOptions());
  const queryClient = useQueryClient();
  const setModel = useSlotStore((s) => s.setModel);
  const setSlots = useSlotStore((s) => s.setSlots);
  const markSaved = useSlotStore((s) => s.markSaved);

  // 開く: モデル切替 → スロット全置換 → メタ記録(markSaved は set 適用後の状態を読む)
  const open = useMutation({
    mutationFn: fetchRecipe,
    onSuccess: (recipe) => {
      setModel(recipe.model);
      setSlots(recipe.slots);
      markSaved(recipe.id, recipe.name, recipe.memo);
      onClose();
    },
  });
  const duplicate = useMutation({
    mutationFn: duplicateRecipe,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["recipes"] }),
  });
  const remove = useMutation({
    mutationFn: deleteRecipe,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["recipes"] }),
  });

  const items = recipes.data ?? [];
  return (
    <div
      className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
      role="dialog"
      aria-label="レシピ一覧"
    >
      <div className="max-h-[70vh] w-[560px] max-w-[90vw] overflow-y-auto rounded-lg border border-line bg-s1 p-4">
        <div className="mb-2 flex items-center justify-between">
          <h2 className="text-sm font-bold">レシピ一覧</h2>
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2"
          >
            閉じる
          </button>
        </div>
        {recipes.isError && <p className="text-xs text-error">一覧の取得に失敗しました</p>}
        {items.length === 0 && !recipes.isError ? (
          <p className="text-xs text-muted">保存されたレシピはまだありません</p>
        ) : (
          <ul className="flex flex-col gap-1.5">
            {items.map((r) => (
              <li
                key={r.id}
                className="flex items-center gap-2 rounded border border-line bg-s2 px-2 py-1.5 text-xs"
              >
                <div className="min-w-0 flex-1">
                  <p className="truncate font-bold text-fg">{r.name}</p>
                  <p className="truncate text-muted">
                    {r.model} ・ {r.updated_at}
                    {r.memo !== "" && <span> ・ {r.memo}</span>}
                  </p>
                </div>
                <button
                  type="button"
                  aria-label={`${r.name} を開く`}
                  onClick={() => open.mutate(r.id)}
                  className="cursor-pointer rounded border border-accent/60 px-2 py-0.5 text-fg hover:bg-s3"
                >
                  開く
                </button>
                <button
                  type="button"
                  aria-label={`${r.name} を複製`}
                  onClick={() => duplicate.mutate(r.id)}
                  className="cursor-pointer rounded border border-line px-2 py-0.5 text-muted hover:bg-s3"
                >
                  複製
                </button>
                <button
                  type="button"
                  aria-label={`${r.name} を削除`}
                  onClick={() => remove.mutate(r.id)}
                  className="cursor-pointer rounded border border-line px-2 py-0.5 text-muted hover:text-error"
                >
                  削除
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
```

RecipeControls.tsx に「レシピ一覧」ボタンと開閉 state を追加:

```tsx
  const [listOpen, setListOpen] = useState(false);
```

保存ボタンの後に:

```tsx
      <button
        type="button"
        onClick={() => setListOpen(true)}
        className="cursor-pointer rounded border border-line px-2 py-1 text-xs text-muted hover:bg-s2"
      >
        レシピ一覧
      </button>
```

モーダル描画: `{listOpen && <RecipeListModal onClose={() => setListOpen(false)} />}`(import 追加)。

- [ ] **Step 3: テスト・lint 確認**

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS

- [ ] **Step 4: コミット**

```bash
git add frontend/src/components/RecipeListModal.tsx frontend/src/components/RecipeControls.tsx frontend/tests/components/RecipeListModal.test.tsx
git commit -m "feat(builder): レシピ一覧モーダル(開く/複製/削除) [M2b]"
```

---

### Task 19: e2e(インポート → 警告修正 → 保存 → 一覧)

M2b の DoD フロー「decompose 貼り付け → スロット反映 → 警告のワンクリック修正 → 保存 → 一覧に表示」の e2e を 1 本追加する。user.sqlite は e2e 起動時に**一時パスで新規作成**(既存の DoD 通り、フィクスチャ不要)。

**前提(ミニカタログの語彙)**: `1girl / smile(expression) / classroom(location) / masterpiece` はミニカタログに存在。`score_9` は存在しない(→ 正準化で `score 9` になり other 行き + dialect-mix が辞書ベースで発火)。既定モデルは一覧先頭 = `illustrious-xl-v01`(arch=illustrious → dialect-mix 対象)。

**Files:**
- Modify: `e2e/playwright.config.ts`
- Create: `e2e/tests/recipe-decompose.test.ts`

- [ ] **Step 1: playwright.config.ts の backend 起動コマンドを更新**

webServer の backend command を以下に変更(user.sqlite を毎回削除してから専用パスで起動):

```ts
      command: `bash -c "python3 ../pipeline/build_catalog.py --mini --out ../e2e/fixtures/catalog-mini.sqlite && rm -f ../e2e/fixtures/user-e2e.sqlite ../e2e/fixtures/user-e2e.sqlite-wal ../e2e/fixtures/user-e2e.sqlite-shm && exec cargo run -- --port ${BACKEND_PORT} --catalog ../e2e/fixtures/catalog-mini.sqlite --user-db ../e2e/fixtures/user-e2e.sqlite"`,
```

- [ ] **Step 2: e2e テストを書く**

`e2e/tests/recipe-decompose.test.ts`:

```ts
import { expect, test } from "@playwright/test";

// M2b DoD: インポート(decompose)→ スロット反映 → 警告のワンクリック修正 → 保存 → 一覧に表示
test("インポート→警告修正→レシピ保存の主要フローが通る", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByLabel("モデル")).not.toHaveValue("");

  // インポート: ミニカタログの語彙 + プリセット品質タグ + Pony 方言タグ
  await page.getByRole("button", { name: "インポート" }).click();
  await page
    .getByPlaceholder(/既存のプロンプトを貼り付け/u)
    .fill("masterpiece, 1girl, (smile:0.8), classroom, score_9");
  await page.getByRole("button", { name: "取り込む" }).click();
  await expect(page.getByText("スロットへ反映しました")).toBeVisible();
  // 品質タグの除去が notes で通知される
  await expect(page.getByText(/品質タグを除去しました/u)).toBeVisible();
  await page.getByRole("button", { name: "閉じる" }).click();

  await expect(page.getByTestId("slot-subject")).toContainText("1girl");
  await expect(page.getByTestId("slot-expression")).toContainText("smile");
  await expect(page.getByTestId("slot-location")).toContainText("classroom");
  await expect(page.getByTestId("slot-other")).toContainText("score 9");

  // 警告: dialect-mix(error)が出て、ワンクリック修正でタグごと消える
  await expect(page.getByTestId("warning-list")).toContainText("Pony 系の方言タグ", {
    timeout: 10_000,
  });
  await page.getByRole("button", { name: "まとめて削除" }).click();
  await expect(page.getByTestId("slot-other")).not.toContainText("score 9");
  await expect(page.getByTestId("warning-list")).not.toContainText("Pony 系の方言タグ");

  // レシピ保存 → ヘッダ名反映 → 一覧に表示
  await page.getByRole("button", { name: "保存", exact: true }).click();
  await page.getByLabel("レシピ名").fill("e2e レシピ");
  await page.getByRole("button", { name: "保存する" }).click();
  await expect(page.getByTestId("recipe-name")).toContainText("e2e レシピ");

  await page.getByRole("button", { name: "レシピ一覧" }).click();
  await expect(page.getByRole("dialog", { name: "レシピ一覧" })).toContainText("e2e レシピ");
});
```

- [ ] **Step 3: e2e を実行して GREEN を確認(既存 6 本も含めて)**

Run: `npm run test:e2e`
Expected: 全 7 テスト PASS

- [ ] **Step 4: フレーク検査(新規テストを 5 回連続)**

Run: `for i in 1 2 3 4 5; do npm run test:e2e -- recipe-decompose || break; done`
Expected: 5 回連続 PASS

- [ ] **Step 5: コミット**

```bash
git add e2e/playwright.config.ts e2e/tests/recipe-decompose.test.ts
git commit -m "test(e2e): インポート→警告修正→レシピ保存のM2bフロー [M2b]"
```

---

### Task 20: 全スイート最終検証 + Docker + 実カタログ手動確認 + ドキュメント更新

**Files:**
- Modify: `CLAUDE.md`(「現在の状態」を M2b 完了に更新)

- [ ] **Step 1: 全自動テストスイート**

Run(各コマンドの Expected: 全 PASS / warning なし):

```bash
cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd frontend && npm run typecheck && npm test && npm run build
npx oxlint frontend/ e2e/          # リポジトリルートで
cd pipeline && python3 -m pytest tests/ -v
npm run test:e2e                   # リポジトリルートで(7本)
```

- [ ] **Step 2: 実カタログでの手動確認(開発サーバー)**

`cd backend && cargo run`(実カタログ ../data/catalog.sqlite)で起動し:

```bash
# 1) 検証: score_9 で dialect-mix(error)、without humans で negative-form が返る
curl -s localhost:8000/api/compose -X POST -H 'content-type: application/json' \
  -d '{"model":"illustrious-xl-v01","slots":{"style":[{"name":"score_9"}],"subject":[{"name":"without humans"}]}}' | python3 -m json.tool
# 2) profile 切替: truncate で token-overflow が error になる(75超のボードで)
# 3) decompose: エイリアス正準化と品質除去
curl -s localhost:8000/api/decompose -X POST -H 'content-type: application/json' \
  -d '{"model":"illustrious-xl-v01","text":"masterpiece, 1girl, seifuku, (smile:0.8), hatsune miku (vocaloid)"}' | python3 -m json.tool
#    期待: attire に school uniform、character に hatsune miku (vocaloid)(リテラル復元+notes)、masterpiece は notes
# 4) recipes: 保存→一覧→複製→削除の一巡(curl)
curl -s localhost:8000/api/recipes -X POST -H 'content-type: application/json' \
  -d '{"name":"手動確認","model":"illustrious-xl-v01","slots":{"expression":[{"name":"smile","weight":0.8}]}}'
curl -s localhost:8000/api/recipes
# 5) UI: ブラウザで警告リスト表示・ワンクリック修正・dismiss・インポート・保存・一覧を目視確認
```

確認後、`data/user.sqlite` が作成されていること(gitignored のままであること)を確認: `git status --short`(user.sqlite が出ないこと)。

- [ ] **Step 3: Docker 検証**

```bash
docker compose build
HOST_PORT=8100 docker compose up -d
curl -fsS localhost:8100/api/health
curl -s localhost:8100/api/recipes            # [](user.sqlite が /app/data に作成される)
curl -s localhost:8100/api/tags/search?q=uniform | head -c 200   # CATALOG_PATH 修正の確認(実カタログで検索が動く)
docker compose down
```

Expected: すべて成功。`./data/user.sqlite` がホスト側 volume に作成される。

- [ ] **Step 4: CLAUDE.md の「現在の状態」を更新**

「M2b(検証エンジン・decompose・レシピ保存)はこれから」の記述を M2b 完了(検証11ルール+decompose+レシピ保存、ドッグフーディング開始可能)に更新する。

- [ ] **Step 5: コミット**

```bash
git add CLAUDE.md
git commit -m "docs: M2b完了を反映(検証エンジン/decompose/レシピ保存) [M2b]"
```

---

## Verification(プラン全体)

- **DoD(roadmap M2b)**: ①ルールごとに正例・負例のパラメータ化テスト → Task 7-9 の rstest ケース群 + Task 10-11 の decompose 経由 escape 正例・負例。②UI でワンクリック修正が動く → Task 15 のコンポーネントテスト + Task 19 の e2e
- **11 ルールとテストの対応表**:

| ルール | 実装 | 正例・負例テスト |
|---|---|---|
| token-overflow | Task 7 | Task 7 rstest(76/75 境界+profile 昇格) |
| quality-cut | Task 7 | Task 7 rstest(品質先頭 80/70) |
| chunk-straddle | Task 7 | Task 7 rstest(跨ぎ有無) |
| unknown-tag | Task 8 | Task 8 rstest(未知/語彙内/シード除外/品質除外)+ 候補提示 + 縮退抑止 |
| conflict | Task 8 | Task 8 rstest(ペア/片方のみ、包含 info/別軸) |
| dialect-mix | Task 8 | Task 8 rstest(score/source/通常、negative 対象) |
| negative-form | Task 8 | Task 8 rstest(否定形/正準タグ) |
| quality-position | Task 8 | Task 8 rstest(品質語/プリセット外品質語/通常) |
| overweight | Task 9 | Task 9 rstest(1.8/1.5/1.0 境界、negative 対象) |
| neg-overload | Task 9 | Task 9 rstest(31/30 境界) |
| escape | Task 10-11(decompose 検出面、構造化 Warning・自動修正済みのため fix なし) | Task 11(実在→リテラル復元+escape 警告 / 非実在→強調剥がし・警告なし / エスケープ済み→警告なし) |

- **スナップショット**: 既存 compose 5 件は**全タスクを通じて無修正**(Task 1/6 のリファクタで壊れたら実装ミス)。新規 validate 1 件(Task 9)
- **手動確認**: Task 20 Step 2-3(実カタログ・Docker・UI 目視)

## プラン自己レビュー済み事項(実装者への注意)

1. **targets.tag は source 表記**: canonicalize が保持する `source`(リクエスト時の表記)を必ず使う。正準名を返すとフロントの removeTag が no-op になり、ワンクリック修正が壊れる(Task 8 の dialect テストが `score_9` を要求するのはこのため)
2. **ordered_entries が唯一の順序定義**: per_tag・prompt・chunk-straddle の位置計算はすべてここを通す。別実装を作らない
3. **seeds/rules の値はプランの記載をバイト単位で転記**: conflict ペア・negative-form 置換は実カタログ突合済みの確定値。独自の値を追加しない(追加は将来の運用タスク)
4. **decompose の slots は正準名**、Warning targets は source 表記 — 役割が違う(decompose はこれから slotStore に入る名前、Warning は既に slotStore にある名前を指す)
5. **clippy pedantic** で `too_many_lines` / `wildcard_in_or_patterns` 等が出た場合は関数分割・パターン明示で対応(`#[allow]` をソースに書かない — 規約)
6. **プリセットのタグ順テストへの影響なし**: M2b は compose の直列化外部挙動を一切変えない(warnings はルーター層で追加)

## Execution Handoff

Plan complete and saved to `docs/superpowers/plans/2026-07-08-m2b-validation-decompose-recipes.md`.

実行は superpowers:subagent-driven-development(タスクごとに実装サブエージェント+レビュー)で行う。**重要度 S のため実行前に codex によるプランチェックが必須**(plan-reviewer agent 経由)。




