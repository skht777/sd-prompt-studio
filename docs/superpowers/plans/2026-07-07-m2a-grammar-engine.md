# M2a 文法エンジン+モデルプリセット Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** compose をプリセット YAML 駆動(slot_order/品質/ネガ/quality_position)+ エイリアス正準化 + 重複除去 + 重み対応に拡張し、モデルセレクタ・重み編集・subject/rating チップ・ネガ表示を備えた実用ビルダーにする(DoD: 代表5プリセットの直列化 insta スナップショット固定)。

**Architecture:** 起動時ロード方式 — main 起動時に seeds/models/*.yaml(PresetRegistry)・seeds/slots/*.yaml(SlotSeeds)・catalog の aliases 全対(HashMap)をロードして AppState に保持。compose は `(slots, ComposeContext{preset, aliases})` を受ける純粋関数のまま。仕様は `docs/superpowers/specs/2026-07-07-m2-design.md` §1-§5。

**Tech Stack:** Rust axum 0.8 + serde_norway(YAML)/ React 19 + zustand + TanStack Query / Playwright

**重要度: S**(新外部依存 serde_norway + AppState/API のスキーマ拡張。**実行前に codex チェック必須**)

## Global Constraints

- TDD: Red → Green → Refactor。テスト名は日本語で振る舞いを記述(`04_testing.md`)
- 1 論理変更 = 1 コミット(Conventional Commits、scope 例: `feat(compose)` / `feat(builder)` / `feat(catalog)`。`[M2a]` を付記)
- Rust: clippy pedantic を `-D warnings` で通す。`unwrap()`/`expect()` はテスト以外禁止。エラーは thiserror。anyhow は main.rs とテストのみ
- Rust: レイヤー規約 `routers → services`。compose は I/O を持たない純粋関数を維持(プリセット・エイリアスは引数で受ける)
- **モデル固有値のハードコード禁止**: 品質タグ・ネガ・タグ順はすべて seeds/models/*.yaml。Rust/TS コードに書かない
- トークンカウントの意味論(M1c 確立、変更禁止): カウントは CLIP に渡る実体テキスト(エスケープ・重み記法なしのタグ名を ", " 連結)。total = 全体 encode 長、per_tag = prefix 差分コスト(sum = total 厳密)、chunks = 75 機械分割
- TS: oxlint + oxfmt。`any` 禁止。Props は interface。正規表現は `/u` フラグ。コメントは日本語
- スタイリング: `@theme` トークンのみ(`bg-s1..s3`/`text-fg`/`text-muted`/`text-error`/`text-accent`/`border-line`)。タグ名は `font-mono`
- 検証コマンド(全タスク共通):
  - `cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
  - `cd frontend && npm run typecheck && npm test -- --run`
  - `npx oxlint frontend/ e2e/`(ルートから)
- **e2e はタスク5(compose API v2 化)〜タスク16 の間は一時的に RED になる**(後方互換なしの API 変更のため。旧フロントの v1 ペイロードは 422 になる)。タスク17 で新旧 e2e を更新して GREEN に戻す。タスク5-16 の per-task 検証では e2e を実行しない。**cargo test / vitest は全タスクで GREEN を維持する**(テストの無効化は行わない)

## 仕様の要点(spec §1-§5 から転記)

- プリセット YAML: `id / arch / name / slot_order(12コンテンツ軸+quality の13要素) / quality_tags / quality_position(tail|head|both) / negative_preset / year_tags / gen_params / emphasis_policy / tag_format`
- **slot_order の `quality` エントリは実装では無視**し、配置は quality_position が正。`other` は slot_order 非掲載で**コンテンツ末尾固定**(tail 品質はその後)
- リクエスト v2: `{model, slots: {axis: [{name, weight?}]}}`。不明 model → 400 `unknown-model`。`negative` は受理。`quality` キーは従来通り 400 `unknown-slot`(品質はプリセット専任)
- パイプライン: エイリアス正準化(normalize→antecedent→consequent、未登録素通し)→ スロット横断重複除去(直列化順先勝ち、weight も先勝ち)→ プリセット品質タグと重複するユーザータグは除去 → slot_order 整列 → quality 注入 → エスケープ → 重み `(name:w)`(1.0 素通し、小数最大2桁・末尾0除去)→ `", "` 連結
- negative: `negative_preset`(そのまま)+ ユーザー negative(正準化・エスケープ・重み)を `", "` 追記。計数は重み記法ストリッパー経由
- レスポンス: `{prompt, negative, tokens, negative_tokens: {total, chunks}}`
- 静的シード: subject 11語(カタログ存在確認済み)は validate_seeds 突合対象、**rating 4語はカタログ外語彙のため対象外**
- YAML パーサ: **serde_norway 0.9.42**(serde_yaml のドロップイン後継でメンテ継続中・7.6M DL。serde_yaml_ng は 2024-05 以降休眠のため不採用)

## 収録プリセットの実データ(Task 2 で使用。ローカル知見メモ由来)

共通: slot_order は既存 `noobai-xl-vpred.yaml` と同一13要素、quality_position: tail、
quality_tags: `"masterpiece, best quality, amazing quality, very aesthetic, absurdres, newest"`、
year_tags: `[newest, recent, mid, early, oldest]`、emphasis_policy: conservative、tag_format: danbooru

| id | name | negative_preset | gen_params |
|---|---|---|---|
| illustrious-xl-v01 | Illustrious XL v0.1 | `"worst quality, low quality, lowres, bad anatomy, bad hands, jpeg artifacts, signature, watermark"`(簡易セット) | cfg "4-6" / steps "25-30" / sampler "Euler a" / notes "強調記法は控えめに(強調に敏感)" |
| illustrious-xl-v10 | Illustrious XL v1.0 | `"worst quality, comic, multiple views, bad quality, low quality, lowres, displeasing, very displeasing, bad anatomy, bad hands, scan artifacts, monochrome, greyscale, twitter username, jpeg artifacts, 2koma, 4koma, guro, extra digits, fewer digits, jaggy lines, unclear"`(公式) | cfg "4-6" / steps "25-30" / sampler "Euler a" / notes "v1.0: 自然文ハイブリッド部分対応" |
| noobai-xl-epred | NoobAI XL (ε-pred) | 既存 noobai-xl-vpred.yaml と同一文字列 | cfg "5-6" / steps "25-30" / sampler "Euler a" / notes "ε-pred 標準" |
| ntr-mix-recommend | NTR MIX (RECOMMEND) | 既存 noobai-xl-vpred.yaml と同一文字列 | cfg "4-6" / steps "28-35" / sampler "Euler a" / notes "RECOMMEND: 品質タグ末尾のみ" |

arch は illustrious-xl-\* が `illustrious`、noobai-xl-epred / ntr-mix-recommend が `noobai`。

---

### Task 1: serde_norway 導入 + services/presets.rs(型・ローダ・検証)

**Files:**
- Modify: `backend/Cargo.toml`
- Create: `backend/src/services/presets.rs`
- Modify: `backend/src/services/mod.rs`(`pub mod presets;` を追加)

**Interfaces:**
- Consumes: なし
- Produces(Task 4/5/8/9 が利用):
  - `pub struct ModelPreset { pub id: String, pub arch: String, pub name: String, pub slot_order: Vec<String>, pub quality_tags: String, pub quality_position: QualityPosition, pub negative_preset: String, pub year_tags: Vec<String>, pub gen_params: GenParams, pub emphasis_policy: String, pub tag_format: String }`(Deserialize + Serialize + Clone)
  - `pub enum QualityPosition { Tail, Head, Both }`(serde rename_all lowercase)
  - `pub struct PresetRegistry`: `pub fn load(models_dir: &Path) -> Result<Self, PresetError>` / `pub fn get(&self, id: &str) -> Option<&ModelPreset>` / `pub fn all(&self) -> &[ModelPreset]`(ファイル名昇順)
  - `pub struct SlotSeeds { pub subject: Vec<String>, pub rating: Vec<String> }`(Serialize + Clone): `pub fn load(slots_dir: &Path) -> Result<Self, PresetError>` ※ seeds/slots は Task 3 で作成するため、SlotSeeds のテストは Task 3 側で追加する
  - `pub enum PresetError`(thiserror): Io / Parse / DuplicateId / MissingSlotAxis / Empty

- [ ] **Step 1: 依存を追加**

`backend/Cargo.toml` の `[dependencies]`、`serde_json` の後に:

```toml
# seeds YAML の読み込み (serde_yaml のドロップイン後継、メンテ継続中)
serde_norway = "0.9"
```

- [ ] **Step 2: 失敗するテストを書く**

`backend/src/services/presets.rs` を作成(テストモジュールから):

```rust
#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::path::Path;

    use super::*;

    fn seeds_models_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/models")
    }

    #[test]
    fn 既存のnoobaiプリセットをロードできる() {
        let reg = PresetRegistry::load(&seeds_models_dir()).unwrap();
        let p = reg.get("noobai-xl-vpred").unwrap();
        assert_eq!(p.name, "NoobAI XL (V-pred)");
        assert_eq!(p.quality_position, QualityPosition::Tail);
        assert_eq!(p.slot_order.len(), 13);
        assert!(p.quality_tags.contains("masterpiece"));
        assert!(p.negative_preset.contains("lowres"));
    }

    #[test]
    fn 不明なidはNoneを返す() {
        let reg = PresetRegistry::load(&seeds_models_dir()).unwrap();
        assert!(reg.get("no-such-model").is_none());
    }

    #[test]
    fn slot_orderに必須軸が欠けるプリセットはエラー() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("broken.yaml"),
            "id: broken\narch: x\nname: B\nslot_order: [subject, quality]\nquality_tags: \"a\"\nquality_position: tail\nnegative_preset: \"n\"\ngen_params: {cfg: \"1\", steps: \"1\", sampler: \"e\", notes: \"\"}\nemphasis_policy: conservative\ntag_format: danbooru\n",
        )
        .unwrap();
        let err = PresetRegistry::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::MissingSlotAxis { .. }));
    }

    #[test]
    fn idが重複するとエラー() {
        let dir = tempfile::tempdir().unwrap();
        let body = std::fs::read_to_string(seeds_models_dir().join("noobai-xl-vpred.yaml")).unwrap();
        std::fs::write(dir.path().join("a.yaml"), &body).unwrap();
        std::fs::write(dir.path().join("b.yaml"), &body).unwrap();
        let err = PresetRegistry::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::DuplicateId(id) if id == "noobai-xl-vpred"));
    }

    #[test]
    fn プリセットが1つも無いディレクトリはエラー() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            PresetRegistry::load(dir.path()).unwrap_err(),
            PresetError::Empty(_)
        ));
    }
}
```

- [ ] **Step 3: テストが失敗する(コンパイルエラー)ことを確認**

`backend/src/services/mod.rs` に `pub mod presets;` を追加(`catalog` の後、`query_norm` の前)して:

Run: `cd backend && cargo test presets`
Expected: FAIL(型未定義のコンパイルエラー)

- [ ] **Step 4: 実装を書く**

`backend/src/services/presets.rs` の先頭(テストモジュールの前)に:

```rust
//! モデルプリセット・静的シードのロード(seeds/ YAML 駆動。spec-product §2.2 / M2 設計 §1,§3)
//!
//! - 起動時に一度だけロードし AppState に保持する(compose は純粋関数のまま参照を受ける)
//! - slot_order は 12 コンテンツ軸の完備を検証する(quality エントリは任意で、直列化では無視される)
//! - 不正 YAML・id 重複・軸欠けは起動エラー(縮退起動しない — プリセットは機能の中核のため)

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// slot_order が必ず含むべきコンテンツ軸(spec-product §2.1 の subject〜style。
/// other/negative/quality は slot_order の必須対象外)
const REQUIRED_SLOT_AXES: [&str; 12] = [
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
];

#[derive(Debug, thiserror::Error)]
pub enum PresetError {
    #[error("seeds の読み込みに失敗: {0}")]
    Io(#[from] std::io::Error),
    #[error("{file} のパースに失敗: {source}")]
    Parse {
        file: String,
        #[source]
        source: serde_norway::Error,
    },
    #[error("プリセット id が重複: {0}")]
    DuplicateId(String),
    #[error("{file} の slot_order に軸がありません: {axis}")]
    MissingSlotAxis { file: String, axis: String },
    #[error("プリセットが1つもありません: {0}")]
    Empty(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum QualityPosition {
    Tail,
    Head,
    Both,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GenParams {
    pub cfg: String,
    pub steps: String,
    pub sampler: String,
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ModelPreset {
    pub id: String,
    pub arch: String,
    pub name: String,
    pub slot_order: Vec<String>,
    pub quality_tags: String,
    pub quality_position: QualityPosition,
    pub negative_preset: String,
    #[serde(default)]
    pub year_tags: Vec<String>,
    pub gen_params: GenParams,
    pub emphasis_policy: String,
    pub tag_format: String,
}

/// seeds/models/*.yaml の全プリセット(ファイル名昇順。先頭が UI の既定選択)
#[derive(Debug, Clone)]
pub struct PresetRegistry {
    presets: Vec<ModelPreset>,
}

impl PresetRegistry {
    pub fn load(models_dir: &Path) -> Result<Self, PresetError> {
        // entry の読み取りエラーも起動エラーにする(seeds は必須データのため握り潰さない)
        let mut files: Vec<_> = std::fs::read_dir(models_dir)?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "yaml"))
            .collect();
        files.sort();

        let mut presets = Vec::new();
        let mut seen = HashSet::new();
        for path in files {
            let file = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let body = std::fs::read_to_string(&path)?;
            let preset: ModelPreset =
                serde_norway::from_str(&body).map_err(|source| PresetError::Parse {
                    file: file.clone(),
                    source,
                })?;
            for axis in REQUIRED_SLOT_AXES {
                if !preset.slot_order.iter().any(|s| s == axis) {
                    return Err(PresetError::MissingSlotAxis {
                        file,
                        axis: axis.to_string(),
                    });
                }
            }
            if !seen.insert(preset.id.clone()) {
                return Err(PresetError::DuplicateId(preset.id));
            }
            presets.push(preset);
        }
        if presets.is_empty() {
            return Err(PresetError::Empty(models_dir.display().to_string()));
        }
        Ok(Self { presets })
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&ModelPreset> {
        self.presets.iter().find(|p| p.id == id)
    }

    #[must_use]
    pub fn all(&self) -> &[ModelPreset] {
        &self.presets
    }
}

/// subject / rating の静的シード(seeds/slots/*.yaml。M2 設計 §1)
#[derive(Debug, Clone, Serialize)]
pub struct SlotSeeds {
    pub subject: Vec<String>,
    pub rating: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SlotSeedFile {
    tags: Vec<String>,
}

impl SlotSeeds {
    pub fn load(slots_dir: &Path) -> Result<Self, PresetError> {
        let read = |name: &str| -> Result<Vec<String>, PresetError> {
            let path = slots_dir.join(name);
            let body = std::fs::read_to_string(&path)?;
            let f: SlotSeedFile =
                serde_norway::from_str(&body).map_err(|source| PresetError::Parse {
                    file: name.to_string(),
                    source,
                })?;
            Ok(f.tags)
        };
        Ok(Self {
            subject: read("subject.yaml")?,
            rating: read("rating.yaml")?,
        })
    }
}
```

- [ ] **Step 5: テストが通ることを確認**

Run: `cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test presets`
Expected: 5件 PASS(SlotSeeds のテストは Task 3 で追加)

- [ ] **Step 6: Commit**

```bash
git add backend/Cargo.toml backend/Cargo.lock backend/src/services/
git commit -m "feat(compose): プリセットレジストリ(serde_norway導入) [M2a]"
```

---

### Task 2: 残り4プリセット YAML(代表5の完成)

**Files:**
- Create: `seeds/models/illustrious-xl-v01.yaml`
- Create: `seeds/models/illustrious-xl-v10.yaml`
- Create: `seeds/models/noobai-xl-epred.yaml`
- Create: `seeds/models/ntr-mix-recommend.yaml`
- Modify: `backend/src/services/presets.rs`(テスト1件追加)

**Interfaces:**
- Consumes: 既存 `seeds/models/noobai-xl-vpred.yaml` の形式
- Produces: 代表5プリセット(Task 7 のスナップショット・Task 13 のセレクタが利用)

- [ ] **Step 1: 失敗するテストを書く**

`backend/src/services/presets.rs` のテストモジュールに追加:

```rust
    #[test]
    fn 代表5プリセットが揃っている() {
        let reg = PresetRegistry::load(&seeds_models_dir()).unwrap();
        let ids: Vec<&str> = reg.all().iter().map(|p| p.id.as_str()).collect();
        // ファイル名昇順 = UI の既定選択順
        assert_eq!(
            ids,
            [
                "illustrious-xl-v01",
                "illustrious-xl-v10",
                "noobai-xl-epred",
                "noobai-xl-vpred",
                "ntr-mix-recommend"
            ]
        );
    }
```

Run: `cd backend && cargo test 代表5プリセット`
Expected: FAIL(現状1件のみ)

- [ ] **Step 2: 4つの YAML を作成**

`seeds/models/illustrious-xl-v01.yaml`:

```yaml
# モデルプリセット (spec-product §2.2)
id: illustrious-xl-v01
arch: illustrious
name: "Illustrious XL v0.1"
slot_order:
  - subject
  - character
  - rating
  - appearance
  - expression
  - attire
  - activity
  - nsfw_act
  - framing
  - location
  - time_weather
  - style
  - quality
quality_tags: "masterpiece, best quality, amazing quality, very aesthetic, absurdres, newest"
quality_position: tail
negative_preset: "worst quality, low quality, lowres, bad anatomy, bad hands, jpeg artifacts, signature, watermark"
year_tags: [newest, recent, mid, early, oldest]
gen_params:
  cfg: "4-6"
  steps: "25-30"
  sampler: "Euler a"
  notes: "強調記法は控えめに(強調に敏感)"
emphasis_policy: conservative
tag_format: danbooru
```

`seeds/models/illustrious-xl-v10.yaml`:

```yaml
# モデルプリセット (spec-product §2.2)
id: illustrious-xl-v10
arch: illustrious
name: "Illustrious XL v1.0"
slot_order:
  - subject
  - character
  - rating
  - appearance
  - expression
  - attire
  - activity
  - nsfw_act
  - framing
  - location
  - time_weather
  - style
  - quality
quality_tags: "masterpiece, best quality, amazing quality, very aesthetic, absurdres, newest"
quality_position: tail
negative_preset: "worst quality, comic, multiple views, bad quality, low quality, lowres, displeasing, very displeasing, bad anatomy, bad hands, scan artifacts, monochrome, greyscale, twitter username, jpeg artifacts, 2koma, 4koma, guro, extra digits, fewer digits, jaggy lines, unclear"
year_tags: [newest, recent, mid, early, oldest]
gen_params:
  cfg: "4-6"
  steps: "25-30"
  sampler: "Euler a"
  notes: "v1.0: 自然文ハイブリッド部分対応"
emphasis_policy: conservative
tag_format: danbooru
```

`seeds/models/noobai-xl-epred.yaml`:

```yaml
# モデルプリセット (spec-product §2.2)
id: noobai-xl-epred
arch: noobai
name: "NoobAI XL (ε-pred)"
slot_order:
  - subject
  - character
  - rating
  - appearance
  - expression
  - attire
  - activity
  - nsfw_act
  - framing
  - location
  - time_weather
  - style
  - quality
quality_tags: "masterpiece, best quality, amazing quality, very aesthetic, absurdres, newest"
quality_position: tail
negative_preset: "lowres, (worst quality, bad quality:1.2), bad anatomy, sketch, jpeg artifacts, signature, watermark, old, oldest, censored, bar_censor, chibi, simple background"
year_tags: [newest, recent, mid, early, oldest]
gen_params:
  cfg: "5-6"
  steps: "25-30"
  sampler: "Euler a"
  notes: "ε-pred 標準"
emphasis_policy: conservative
tag_format: danbooru
```

`seeds/models/ntr-mix-recommend.yaml`:

```yaml
# モデルプリセット (spec-product §2.2)
id: ntr-mix-recommend
arch: noobai
name: "NTR MIX (RECOMMEND)"
slot_order:
  - subject
  - character
  - rating
  - appearance
  - expression
  - attire
  - activity
  - nsfw_act
  - framing
  - location
  - time_weather
  - style
  - quality
quality_tags: "masterpiece, best quality, amazing quality, very aesthetic, absurdres, newest"
quality_position: tail
negative_preset: "lowres, (worst quality, bad quality:1.2), bad anatomy, sketch, jpeg artifacts, signature, watermark, old, oldest, censored, bar_censor, chibi, simple background"
year_tags: [newest, recent, mid, early, oldest]
gen_params:
  cfg: "4-6"
  steps: "28-35"
  sampler: "Euler a"
  notes: "RECOMMEND: 品質タグ末尾のみ"
emphasis_policy: conservative
tag_format: danbooru
```

- [ ] **Step 3: テストが通ることを確認**

Run: `cd backend && cargo test presets`
Expected: 6件 PASS

- [ ] **Step 4: Commit**

```bash
git add seeds/models/ backend/src/services/presets.rs
git commit -m "feat(compose): 代表5プリセットのseeds整備 [M2a]"
```

---

### Task 3: seeds/slots 静的シード + validate_seeds 拡張(pipeline)

**Files:**
- Create: `seeds/slots/subject.yaml`
- Create: `seeds/slots/rating.yaml`
- Modify: `pipeline/build_catalog.py`(validate_seeds に subject 突合を追加)
- Modify: `pipeline/tests/test_build_catalog.py`(テスト追加)
- Modify: `backend/src/services/presets.rs`(SlotSeeds のロードテスト追加)

**Interfaces:**
- Consumes: `SlotSeeds::load`(Task 1)、pipeline の `validate_seeds` / `normalize_tag_name`(既存)
- Produces: `seeds/slots/subject.yaml` / `rating.yaml`(Task 4 の起動ロード・Task 9 の API・Task 14 のチップが利用)

- [ ] **Step 1: シード YAML を作成**

`seeds/slots/subject.yaml`:

```yaml
# 主体スロットの静的シード(spec-product §2.1)。全語彙が catalog の tags に存在すること
# (pipeline の validate_seeds が突合する)
tags:
  - 1girl
  - 2girls
  - 3girls
  - multiple girls
  - 1boy
  - 2boys
  - multiple boys
  - 1other
  - multiple others
  - solo
  - no humans
```

`seeds/slots/rating.yaml`:

```yaml
# レーティングスロットの静的シード(spec-product §2.1 の4値)。
# レーティング語はタグでなくメタデータ由来で catalog の tags に存在しないため、
# validate_seeds の突合対象外(M2 設計 §1)
tags:
  - general
  - sensitive
  - questionable
  - explicit
```

- [ ] **Step 2: 失敗するテストを書く(pipeline)**

`pipeline/tests/test_build_catalog.py` に追加(既存のテストが使う conn/フィクスチャのパターンに従う。
既存の validate_seeds テストの隣に置く):

```python
def test_validate_seedsはslots_subjectの未知タグを検出する(tmp_path):
    conn = sqlite3.connect(":memory:")
    conn.executescript((ROOT / "catalog_schema.sql").read_text(encoding="utf-8"))
    conn.execute(
        "INSERT INTO tags(name, category, axis, post_count, deprecated) VALUES ('1girl', 0, NULL, 1, 0)"
    )
    seeds = tmp_path / "seeds"
    (seeds / "expressions").mkdir(parents=True)
    (seeds / "styles").mkdir()
    (seeds / "slots").mkdir()
    (seeds / "slots" / "subject.yaml").write_text(
        "tags: [1girl, no_such_subject_tag]\n", encoding="utf-8"
    )
    # rating はカタログ外語彙のため突合されない(存在しない語でもエラーにならない)
    (seeds / "slots" / "rating.yaml").write_text("tags: [general]\n", encoding="utf-8")
    errors = build_catalog.validate_seeds(conn, seeds)
    assert any("no_such_subject_tag" in e for e in errors)
    assert not any("rating" in e for e in errors)
```

注意: 既存テストファイルの import・ヘルパ(ROOT の定義等)を確認し、同じ流儀に合わせること。
`catalog_schema.sql` の tags 列数が上記 INSERT と合わない場合は既存テストの INSERT を踏襲する。

Run: `cd pipeline && python3 -m pytest tests/ -q -k slots_subject`
Expected: FAIL(validate_seeds は slots を見ていない)

- [ ] **Step 3: validate_seeds を拡張**

`pipeline/build_catalog.py` の `validate_seeds` 内、`for sub in ("expressions", "styles"):` ループの後に追加:

```python
    # slots/subject.yaml は Danbooru 語彙のため突合する。
    # rating はレーティング語(タグでなくメタデータ由来)でカタログ外のため対象外(M2 設計 §1)
    subject_yaml = seeds_dir / "slots" / "subject.yaml"
    if subject_yaml.exists():
        data = yaml.safe_load(subject_yaml.read_text(encoding="utf-8"))
        for tag in data.get("tags", []):
            if normalize_tag_name(tag) not in known:
                errors.append(f"slots/subject.yaml: 存在しないタグ: {tag}")
```

- [ ] **Step 4: SlotSeeds のロードテストを追加(backend)**

`backend/src/services/presets.rs` のテストモジュールに追加:

```rust
    #[test]
    fn 静的シードをロードできる() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/slots");
        let seeds = SlotSeeds::load(&dir).unwrap();
        assert!(seeds.subject.contains(&"1girl".to_string()));
        assert_eq!(seeds.rating, ["general", "sensitive", "questionable", "explicit"]);
    }
```

- [ ] **Step 5: テストが通ることを確認**

Run: `cd pipeline && python3 -m pytest tests/ -q`
Run: `cd backend && cargo test presets`
Expected: 全 PASS(pipeline 既存 58 件 + 新規、backend presets 7件)

実カタログがある場合の突合確認(推奨): `cd pipeline && python3 -c "
import sqlite3, build_catalog
from pathlib import Path
conn = sqlite3.connect('../data/catalog.sqlite')
print(build_catalog.validate_seeds(conn, Path('../seeds')))"`
Expected: `[]`(subject 11語が全て存在)

- [ ] **Step 6: Commit**

```bash
git add seeds/slots/ pipeline/build_catalog.py pipeline/tests/test_build_catalog.py backend/src/services/presets.rs
git commit -m "feat(catalog): subject/rating静的シードとvalidate_seeds拡張 [M2a]"
```

---

### Task 4: 起動時ロード配線(load_aliases + AppState + main --seeds)

**Files:**
- Modify: `backend/src/services/catalog.rs`(`load_aliases` 追加)
- Modify: `backend/src/state.rs`
- Modify: `backend/src/main.rs`
- Modify: `backend/src/test_support.rs`(`test_state` ヘルパ追加)
- Modify: `backend/src/routers/tags.rs` / `backend/src/routers/compose.rs` / `backend/src/routers/health.rs`(テストの AppState 構築をヘルパに置換)
- Modify: `Dockerfile`(seeds 同梱 — 起動時ロードが必須になるため。無いと Docker 起動が失敗する)

**Interfaces:**
- Consumes: `PresetRegistry` / `SlotSeeds`(Task 1-3)
- Produces(Task 5/8/9 が利用):
  - `Catalog::load_aliases(&self) -> Result<HashMap<String, String>, CatalogError>`
  - `AppState { pub catalog: Catalog, pub presets: Arc<PresetRegistry>, pub slot_seeds: Arc<SlotSeeds>, pub aliases: Arc<HashMap<String, String>> }`(Clone)
  - `test_support::test_state(cat: &TestCatalog) -> AppState`(実 seeds + テストカタログの aliases)

- [ ] **Step 1: 失敗するテストを書く(load_aliases)**

`backend/src/services/catalog.rs` のテストモジュールに追加:

```rust
    #[test]
    fn エイリアス全対をロードできる() {
        let cat = build_test_catalog();
        let map = Catalog::new(&cat.path).load_aliases().unwrap();
        assert_eq!(map.get("seifuku").map(String::as_str), Some("school uniform"));
    }
```

Run: `cd backend && cargo test エイリアス全対`
Expected: FAIL(メソッド未定義)

- [ ] **Step 2: load_aliases を実装**

`backend/src/services/catalog.rs` の `impl Catalog` 内(`tag_detail` の後)に追加:

```rust
    /// aliases 全対(antecedent → consequent)をロードする。
    /// 起動時に1回呼び、compose のエイリアス正準化に使う(M2 設計: 起動時ロード方式)
    pub fn load_aliases(&self) -> Result<std::collections::HashMap<String, String>, CatalogError> {
        let conn = self.open()?;
        let mut stmt = conn.prepare("SELECT antecedent, consequent FROM aliases")?;
        let map = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(map)
    }
```

Run: `cd backend && cargo test エイリアス全対`
Expected: PASS

- [ ] **Step 3: AppState を拡張**

`backend/src/state.rs` を以下にする:

```rust
//! アプリケーション全体で共有する状態

use std::collections::HashMap;
use std::sync::Arc;

use crate::services::catalog::Catalog;
use crate::services::presets::{PresetRegistry, SlotSeeds};

/// 起動時にロードした読み取り専用データの共有(M2 設計: 起動時ロード方式)
#[derive(Clone)]
pub struct AppState {
    pub catalog: Catalog,
    pub presets: Arc<PresetRegistry>,
    pub slot_seeds: Arc<SlotSeeds>,
    /// aliases 全対(antecedent → consequent)。catalog 不在時は空マップで縮退
    pub aliases: Arc<HashMap<String, String>>,
}
```

- [ ] **Step 4: test_support にヘルパを追加し、既存テストを置換**

`backend/src/test_support.rs` に追加(既存 use に `std::sync::Arc` 等を補う):

```rust
/// ルーター HTTP テスト用の AppState(プリセット・シードは実 seeds、aliases はテストカタログ由来)
pub(crate) fn test_state(cat: &TestCatalog) -> crate::state::AppState {
    use std::sync::Arc;

    use crate::services::catalog::Catalog;
    use crate::services::presets::{PresetRegistry, SlotSeeds};

    let seeds = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds");
    let catalog = Catalog::new(&cat.path);
    let aliases = catalog.load_aliases().unwrap_or_default();
    crate::state::AppState {
        catalog,
        presets: Arc::new(PresetRegistry::load(&seeds.join("models")).expect("test presets")),
        slot_seeds: Arc::new(SlotSeeds::load(&seeds.join("slots")).expect("test slot seeds")),
        aliases: Arc::new(aliases),
    }
}
```

`routers/tags.rs`・`routers/compose.rs`・`routers/health.rs` のテスト内
`AppState { catalog: Catalog::new(&cat.path) }` 構築をすべて
`crate::test_support::test_state(&cat)` に置換する(`use` の整理も行う)。

- [ ] **Step 5: main.rs を配線**

`backend/src/main.rs` の `Cli` に追加:

```rust
    /// seeds ディレクトリ (モデルプリセット・静的シード)
    #[arg(long, env = "SEEDS_DIR", default_value = "../seeds")]
    seeds: std::path::PathBuf,
```

main 内、`let state = AppState { ... }` の箇所を以下に差し替え(use に
`std::sync::Arc` / `sd_prompt_studio_backend::services::presets::{PresetRegistry, SlotSeeds}` を追加):

```rust
    // プリセット・静的シードは起動時ロード(不正 YAML は起動エラー — 機能の中核のため縮退しない)
    let presets = PresetRegistry::load(&cli.seeds.join("models"))
        .map_err(|e| anyhow::anyhow!("プリセットのロードに失敗: {e}"))?;
    let slot_seeds = SlotSeeds::load(&cli.seeds.join("slots"))
        .map_err(|e| anyhow::anyhow!("静的シードのロードに失敗: {e}"))?;
    tracing::info!("プリセット {} 件をロード", presets.all().len());

    let catalog = Catalog::new(cli.catalog);
    // aliases は catalog 由来。catalog 不在時は空マップで縮退(検索 API と同じ縮退方針)
    let aliases = match catalog.load_aliases() {
        Ok(map) => {
            tracing::info!("エイリアス {} 対をロード", map.len());
            map
        }
        Err(e) => {
            tracing::warn!("エイリアスをロードできません({e})。正準化なしで起動します");
            std::collections::HashMap::new()
        }
    };
    let state = AppState {
        catalog,
        presets: Arc::new(presets),
        slot_seeds: Arc::new(slot_seeds),
        aliases: Arc::new(aliases),
    };
```

(既存の `if !cli.catalog.exists()` の warn ブロックは維持。`Catalog::new(cli.catalog)` の move に注意 —
warn ブロックを catalog 構築より前に置く)

- [ ] **Step 6: Dockerfile に seeds を同梱**

起動時ロードが必須になるため、ランタイムイメージに seeds をコピーし SEEDS_DIR を指定する。
`Dockerfile` のランタイムステージ、`COPY --from=frontend /build/dist ./static` の直後に追加:

```dockerfile
# seeds (モデルプリセット・静的シード) — 起動時に必須ロードされる
COPY seeds ./seeds
ENV SEEDS_DIR=/app/seeds
```

- [ ] **Step 7: 全体検証**

Run: `cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: 全 PASS(既存 HTTP テストは test_state 経由で通る)

- [ ] **Step 8: Commit**

```bash
git add backend/src/ Dockerfile
git commit -m "feat(compose): プリセット/シード/エイリアスの起動時ロード [M2a]"
```

---

### Task 5: compose v2 コア(プリセット駆動+重み+正準化+重複除去)

**Files:**
- Modify: `backend/src/services/compose.rs`(全面改修)
- Modify: `backend/src/routers/compose.rs`(同タスクで v2 へ更新 — stub やテスト無効化はしない)
- Delete: `backend/src/services/snapshots/*.snap`(M1c の旧スナップショット。Task 7 で新規作成)

**Interfaces:**
- Consumes: `tokens::count`(既存)、`query_norm::normalize_query`(既存)、`ModelPreset`/`QualityPosition`(Task 1)
- Produces(Task 6/7/8 が利用):
  - `pub struct SlotTagIn { pub name: String, pub weight: Option<f64> }`(Deserialize)
  - `pub struct ComposeContext<'a> { pub preset: &'a ModelPreset, pub aliases: &'a HashMap<String, String> }`
  - `pub fn compose<S: BuildHasher>(slots: &HashMap<String, Vec<SlotTagIn>, S>, ctx: &ComposeContext<'_>) -> Result<ComposeOutput, ComposeError>`
  - `ComposeOutput { prompt, tokens }` は本タスクでは形不変(negative は Task 6 で追加)

- [ ] **Step 1: 失敗するテストを書く**

`backend/src/services/compose.rs` のテストモジュールを以下に全面差し替え(module doc・実装は Step 3):

```rust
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
        compose(s, &ComposeContext { preset: &p, aliases: &a }).unwrap()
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
        let out = compose(&s, &ComposeContext { preset: &p, aliases: &a }).unwrap();
        assert_eq!(out.prompt, "masterpiece, best quality, smile");
    }

    #[test]
    fn quality_positionがbothなら両端に置く() {
        let s = slots(&[("expression", vec![tag("smile")])]);
        let p = preset(QualityPosition::Both);
        let a = aliases();
        let out = compose(&s, &ComposeContext { preset: &p, aliases: &a }).unwrap();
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
        assert!(out.prompt.starts_with("(hatsune miku \\(vocaloid\\):1.2), "));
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
        let err = compose(&s, &ComposeContext { preset: &p, aliases: &a }).unwrap_err();
        assert!(matches!(err, ComposeError::UnknownSlot(k) if k == "quality"));
    }

    #[test]
    fn 未知スロットはUnknownSlotエラーを返す() {
        let s = slots(&[("hairstyle", vec![tag("bob cut")])]);
        let p = preset(QualityPosition::Tail);
        let a = aliases();
        let err = compose(&s, &ComposeContext { preset: &p, aliases: &a }).unwrap_err();
        assert!(matches!(err, ComposeError::UnknownSlot(k) if k == "hairstyle"));
    }

    #[test]
    fn 空のユーザースロットでは品質タグのみのプロンプトになる() {
        let out = compose_tail(&HashMap::new());
        assert_eq!(out.prompt, "masterpiece, best quality");
        assert!(out.tokens.total > 0);
    }
}
```

注意: この時点で `negative` キーのテストは書かない(Task 6 で受理に変わるため。本タスクの実装では
negative キーを「知っているが直列化しない」スロットとして受理だけしておく — 下記実装参照)。

- [ ] **Step 2: テストが失敗することを確認**

Run: `cd backend && cargo test compose`
Expected: FAIL(シグネチャ不一致のコンパイルエラー)

- [ ] **Step 3: 実装を全面改修**

`backend/src/services/compose.rs` のテストモジュールより前を以下に差し替え:

```rust
//! 文法エンジン(compose)— M2a プリセット駆動版
//!
//! スロット構造をモデルプリセットの学習順に直列化する(spec-product §2.2-2.3 / M2 設計 §2)。
//! - 順序: preset.slot_order(quality エントリは無視)+ other をコンテンツ末尾に固定。
//!   品質タグの配置は quality_position(tail/head/both)が正
//! - エイリアス正準化(normalize → antecedent→consequent、未登録は素通し)で表記ゆれを吸収し、
//!   スロット横断の重複を直列化順の先勝ちで除去(weight も先勝ち)。
//!   プリセット品質タグと重複するユーザータグは落とす(品質セットはプリセットの正)
//! - 重み `(name:w)` を付与(1.0 は素通し、小数は最大2桁・末尾0除去)
//! - トークンカウントは CLIP に渡る実体テキスト(重み記法・エスケープなしのタグ名)で行う。
//!   per_tag は prefix 差分コスト(sum = total 厳密。M1c の意味論を維持)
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
pub struct ComposeOutput {
    pub prompt: String,
    pub tokens: TokenInfo,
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
        let Some(tags) = slots.get(*axis) else { continue };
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

    Ok(ComposeOutput { prompt, tokens })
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

/// タグ列を実体テキストとして計数する(per_tag は prefix 差分コスト。M1c の意味論)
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

/// 75トークンで機械的に分割した各チャンクのトークン数(ComfyUI 準拠。0 のときは空)
fn chunk_counts(total: usize) -> Vec<usize> {
    let mut chunks = vec![CHUNK_SIZE; total / CHUNK_SIZE];
    if !total.is_multiple_of(CHUNK_SIZE) {
        chunks.push(total % CHUNK_SIZE);
    }
    chunks
}
```

旧スナップショットを削除: `rm backend/src/services/snapshots/*.snap`

**routers/compose.rs も同タスクで v2 へ更新する**(compose のシグネチャ変更でコンパイルが壊れるため。
stub やテスト無効化はせず、本実装+最小テストまで進める)。本体を以下にする:

```rust
//! compose API(M2a プリセット駆動版)

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;

use crate::routers::support::error_response;
use crate::services::compose::{ComposeContext, ComposeError, SlotTagIn, compose};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/compose", post(handle))
}

#[derive(Deserialize)]
struct ComposeRequest {
    model: String,
    slots: HashMap<String, Vec<SlotTagIn>>,
}

/// POST /api/compose — プリセット駆動でスロット構造を直列化する
/// compose は CPU 軽量(数百トークンの BPE)のため `spawn_blocking` は使わない(spec §3)
async fn handle(State(state): State<AppState>, Json(req): Json<ComposeRequest>) -> Response {
    let Some(preset) = state.presets.get(&req.model) else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "unknown-model",
            &format!("不明なモデルプリセット: {}", req.model),
        );
    };
    let ctx = ComposeContext {
        preset,
        aliases: &state.aliases,
    };
    match compose(&req.slots, &ctx) {
        Ok(out) => Json(out).into_response(),
        Err(ComposeError::UnknownSlot(slot)) => error_response(
            StatusCode::BAD_REQUEST,
            "unknown-slot",
            &format!("不明なスロット: {slot}"),
        ),
    }
}
```

テストモジュールを以下に差し替え(negative のアサーションは Task 8 で拡充):

```rust
#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use crate::test_support::{build_test_catalog, test_state};

    async fn post_json(path: &str, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(path)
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
    async fn composeAPIがプリセット駆動で直列化する() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"attire": [{"name": "school uniform"}], "expression": [{"name": "smile", "weight": 0.8}]}
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let prompt = json["prompt"].as_str().unwrap();
        assert!(prompt.starts_with("(smile:0.8), school uniform, masterpiece"));
    }

    #[tokio::test]
    async fn 不明なモデルは400とunknown_modelを返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({"model": "no-such", "slots": {}}),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-model");
    }

    #[tokio::test]
    async fn qualityスロットは400とunknown_slotを返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({"model": "noobai-xl-vpred", "slots": {"quality": [{"name": "x"}]}}),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-slot");
    }
}
```

- [ ] **Step 4: テストが通ることを確認**

Run: `cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: compose ユニット 14件 + routers::compose 3件 PASS、全体 PASS

- [ ] **Step 5: Commit**

```bash
git add backend/src/services/ backend/src/routers/compose.rs
git commit -m "feat(compose): プリセット駆動直列化(正準化/重複除去/重み) [M2a]"
```

---

### Task 6: negative 出力 + 重みストリッパー + negative_tokens

**Files:**
- Modify: `backend/src/services/compose.rs`

**Interfaces:**
- Consumes: Task 5 の内部関数(canonical_name / render_tag / count_tag_sequence / chunk_counts)
- Produces(Task 8/12 が利用):
  - `ComposeOutput { pub prompt: String, pub negative: String, pub tokens: TokenInfo, pub negative_tokens: NegativeTokens }`
  - `pub struct NegativeTokens { pub total: usize, pub chunks: Vec<usize> }`(Serialize)

- [ ] **Step 1: 失敗するテストを書く**

テストモジュールに追加:

```rust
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
        assert_eq!(out.negative_tokens.total, crate::services::tokens::count(raw));
        assert!(!out.negative_tokens.chunks.is_empty());
    }

    #[test]
    fn 重みストリッパーは括弧と重みを剥がしエスケープとコロン語を保存する() {
        assert_eq!(
            strip_weight_syntax("lowres, (worst quality, bad quality:1.2)"),
            "lowres, worst quality, bad quality"
        );
        assert_eq!(strip_weight_syntax("re:zero"), "re:zero");
        assert_eq!(strip_weight_syntax("watercolor \\(medium\\)"), "watercolor (medium)");
        assert_eq!(strip_weight_syntax("(simple background)"), "simple background");
        // 未エスケープ括弧は A1111 が構文として解釈するため剥がすのが実機に忠実
        assert_eq!(strip_weight_syntax("foo (bar)"), "foo bar");
        // 括弧外・数値でないコロンはそのまま保存される
        assert_eq!(strip_weight_syntax("foo:1.2, bar"), "foo:1.2, bar");
        assert_eq!(strip_weight_syntax("(foo:bar)"), "foo:bar");
    }
```

Run: `cd backend && cargo test negative`
Expected: FAIL(フィールド・関数未定義)

- [ ] **Step 2: 実装を追加**

`ComposeOutput` を差し替え、`NegativeTokens` を追加:

```rust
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
```

`compose()` の末尾、`Ok(ComposeOutput { ... })` の前に追加(ユーザー negative の処理):

```rust
    // negative: プリセット文字列(そのまま)+ ユーザー negative(正準化・重複除去・エスケープ・重み)。
    // プリセット文字列とユーザータグ間の重複除去は行わない(パースしない方針。M2 設計 §2)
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
    let negative = match (ctx.preset.negative_preset.is_empty(), user_rendered.is_empty()) {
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
```

(`slots.get("negative")` の型は `&HashMap<String, Vec<SlotTagIn>, S>` に対して動く。
`render_tag` の引数が `&&ResolvedTag` になる場合は `map(|t| render_tag(t))` に調整)

ストリッパーを追加(escape_tag の近く):

```rust
/// A1111 の重み記法を剥がして CLIP に渡る実体テキストへ変換する(negative_preset の計数用)
/// - 未エスケープの ( ) [ ] を除去し、閉じ括弧直前の :数値 を落とす。
///   A1111 自身が未エスケープ括弧を強調構文として解釈する(リテラル括弧は \\( 必須)ため、
///   括弧を一律に剥がすのが実機の挙動に忠実(深さ追跡は不要)
/// - \\( 等のエスケープは実体の文字として残す(\\ は除去)。"re:zero" のような数値でないコロンは保存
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
```

`Ok(ComposeOutput { prompt, tokens })` を
`Ok(ComposeOutput { prompt, negative, tokens, negative_tokens })` に変更。

- [ ] **Step 3: テストが通ることを確認**

Run: `cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test compose`
Expected: 18件 PASS

- [ ] **Step 4: Commit**

```bash
git add backend/src/services/compose.rs
git commit -m "feat(compose): negative出力と重みストリッパー [M2a]"
```

---

### Task 7: 代表5プリセットの insta スナップショット(DoD)

**Files:**
- Create: `backend/tests/compose_snapshots.rs`(統合テスト。compose.rs の肥大化を避ける)
- Create(insta 生成): `backend/tests/snapshots/*.snap`

**Interfaces:**
- Consumes: `compose`/`ComposeContext`/`SlotTagIn`(Task 5-6)、`PresetRegistry`(Task 1)。
  lib クレート名は `sd_prompt_studio_backend`

- [ ] **Step 1: スナップショットテストを書く**

`backend/tests/compose_snapshots.rs`:

```rust
//! DoD: 代表5プリセットの直列化を insta スナップショットで固定(roadmap M2a)
//! 代表ボード: 重み・括弧タグ・エイリアス入力・重複・other・ユーザーnegative を含む

#![allow(non_snake_case)]

use std::collections::HashMap;
use std::path::Path;

use sd_prompt_studio_backend::services::compose::{ComposeContext, SlotTagIn, compose};
use sd_prompt_studio_backend::services::presets::PresetRegistry;

fn tag(name: &str, weight: Option<f64>) -> SlotTagIn {
    SlotTagIn {
        name: name.to_string(),
        weight,
    }
}

/// 代表ボード(全プリセット共通の入力)
fn representative_slots() -> HashMap<String, Vec<SlotTagIn>> {
    HashMap::from([
        ("subject".to_string(), vec![tag("1girl", None), tag("solo", None)]),
        (
            "character".to_string(),
            vec![tag("hatsune miku (vocaloid)", None)],
        ),
        ("rating".to_string(), vec![tag("general", None)]),
        (
            "expression".to_string(),
            vec![tag("smile", Some(0.8)), tag("blush", None)],
        ),
        // seifuku はエイリアス正準化で school uniform になり、直後の重複が落ちる
        (
            "attire".to_string(),
            vec![tag("seifuku", None), tag("school uniform", None)],
        ),
        ("framing".to_string(), vec![tag("from side", Some(0.5))]),
        ("location".to_string(), vec![tag("classroom", None)]),
        ("other".to_string(), vec![tag("holding book", None)]),
        ("negative".to_string(), vec![tag("extra fingers", None)]),
    ])
}

#[test]
fn 代表5プリセットの直列化スナップショット() {
    let seeds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/models");
    let registry = PresetRegistry::load(&seeds).unwrap();
    // エイリアスは代表1対のみ(実カタログ非依存でテストを決定論化)
    let aliases = HashMap::from([("seifuku".to_string(), "school uniform".to_string())]);

    for preset in registry.all() {
        let out = compose(
            &representative_slots(),
            &ComposeContext {
                preset,
                aliases: &aliases,
            },
        )
        .unwrap();
        insta::assert_json_snapshot!(preset.id.as_str(), out);
    }
}
```

- [ ] **Step 2: スナップショットを生成して目視確認**

Run: `cd backend && INSTA_UPDATE=always cargo test --test compose_snapshots`
Expected: PASS(`backend/tests/snapshots/` に5ファイル生成)

目視確認の要点(全プリセット共通):
- prompt が `1girl, solo, (hatsune miku \(vocaloid\):…なし), general, (smile:0.8), blush, school uniform, (from side:0.5), classroom, holding book, masterpiece, …, newest` の順(品質が末尾、school uniform は1回だけ)
- negative がプリセット文字列 + `, extra fingers` で終わる
- illustrious-xl-v01 と v10 は negative のみ異なる。noobai 系/ntr は negative が同一
- sum(per_tag) == total を数値で確認(スポットチェック)

Run: `cd backend && cargo test --test compose_snapshots`(INSTA_UPDATE なし)
Expected: PASS

- [ ] **Step 3: Commit**

```bash
git add backend/tests/
git commit -m "test(compose): 代表5プリセットの直列化スナップショット [M2a]"
```

---

### Task 8: compose API の契約テスト拡充(negative / エラー系)

**Files:**
- Modify: `backend/src/routers/compose.rs`(テストのみ追加。ハンドラは Task 5 で v2 済み)

**Interfaces:**
- Consumes: Task 5 の router v2 + Task 6 の negative フィールド、`test_state`(Task 4)
- Produces(フロント Task 12 が利用する HTTP 契約の固定): `POST /api/compose` →
  200 `{"prompt", "negative", "tokens": {...}, "negative_tokens": {"total", "chunks"}}` /
  400 `unknown-model` / 400 `unknown-slot`

Task 6 で追加済みの negative 系フィールドを HTTP レベルで固定する特性テスト。
機能は実装済みのため Red フェーズは無い(契約の退行防止が目的)。

- [ ] **Step 1: 契約テストを追加**

`backend/src/routers/compose.rs` のテストモジュールに追加:

```rust
    #[tokio::test]
    async fn composeAPIがネガとそのトークン情報を返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"expression": [{"name": "smile"}]}
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert!(json["negative"].as_str().unwrap().starts_with("lowres"));
        assert!(json["negative_tokens"]["total"].as_u64().unwrap() > 0);
        assert!(json["negative_tokens"]["chunks"].as_array().unwrap().len() >= 1);
    }

    #[tokio::test]
    async fn negativeスロットが受理されネガに追記される() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"negative": [{"name": "extra fingers"}]}
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert!(json["negative"].as_str().unwrap().ends_with("extra fingers"));
    }
```

- [ ] **Step 2: テストが通ることを確認**

Run: `cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test routers::compose`
Expected: 5件 PASS

- [ ] **Step 3: Commit**

```bash
git add backend/src/routers/compose.rs
git commit -m "test(compose): compose APIの契約テスト拡充(negative) [M2a]"
```

---

### Task 9: GET /api/presets/models + GET /api/seeds/slots

**Files:**
- Create: `backend/src/routers/presets.rs`
- Modify: `backend/src/routers/mod.rs` / `backend/src/bootstrap.rs`

**Interfaces:**
- Consumes: `AppState.presets` / `AppState.slot_seeds`(Task 4)
- Produces(フロント Task 10 が利用): `GET /api/presets/models` → `[ModelPreset…]`(YAML 全フィールドの JSON)、
  `GET /api/seeds/slots` → `{"subject": [...], "rating": [...]}`

- [ ] **Step 1: 失敗するテストを書く**

`backend/src/routers/presets.rs`(テストから):

```rust
#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use crate::test_support::{build_test_catalog, test_state};

    async fn get_json(path: &str) -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let res = app
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn プリセット一覧をファイル名順で返す() {
        let (status, json) = get_json("/api/presets/models").await;
        assert_eq!(status, StatusCode::OK);
        let list = json.as_array().unwrap();
        assert_eq!(list.len(), 5);
        assert_eq!(list[0]["id"], "illustrious-xl-v01");
        assert!(list[0]["quality_tags"].as_str().unwrap().contains("masterpiece"));
        assert_eq!(list[3]["gen_params"]["sampler"], "Euler (Karras不可)");
    }

    #[tokio::test]
    async fn 静的シードを返す() {
        let (status, json) = get_json("/api/seeds/slots").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["rating"].as_array().unwrap().len(), 4);
        assert!(json["subject"].as_array().unwrap().iter().any(|v| v == "1girl"));
    }
}
```

`backend/src/routers/mod.rs` に `pub mod presets;`(health の後)を追加して:

Run: `cd backend && cargo test routers::presets`
Expected: FAIL(ルーター未定義 → コンパイルエラー)

- [ ] **Step 2: 実装して配線**

`backend/src/routers/presets.rs` の本体:

```rust
//! モデルプリセット・静的シードの配信 API(M2 設計 §3)

use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/presets/models", get(models))
        .route("/seeds/slots", get(slot_seeds))
}

/// GET /api/presets/models — プリセット一覧(ファイル名昇順。先頭が UI の既定選択)
async fn models(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.presets.all().to_vec())
}

/// GET /api/seeds/slots — subject/rating の静的シード
async fn slot_seeds(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.slot_seeds.as_ref().clone())
}
```

`backend/src/bootstrap.rs` の api Router に `.merge(crate::routers::presets::router())` を追加
(compose と health の間、アルファベット順)。

- [ ] **Step 3: テストが通ることを確認**

Run: `cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: 全 PASS

- [ ] **Step 4: Commit**

```bash
git add backend/src/routers/ backend/src/bootstrap.rs
git commit -m "feat(compose): プリセット一覧と静的シードのAPI [M2a]"
```

---

### Task 10: フロント型 + presets フック + store 拡張

**Files:**
- Modify: `frontend/src/types/slots.ts`(SlotTag に weight)
- Create: `frontend/src/types/presets.ts`
- Create: `frontend/src/hooks/api/presets.ts`
- Modify: `frontend/src/stores/slotStore.ts`(modelId / setModel / setWeight / replaceSlot)
- Test: `frontend/tests/stores/slotStore.test.ts`(追加)

**Interfaces:**
- Consumes: バックエンド Task 9 の API 形
- Produces(Task 12-16 が利用):
  - `interface SlotTag { name: string; weight?: number }`
  - `types/presets.ts`: `GenParams` / `ModelPreset` / `SlotSeeds` interface(バックエンドの JSON と対応)
  - `modelPresetsOptions()` / `slotSeedsOptions()`(queryOptions、staleTime: Infinity)
  - store: `modelId: string | null` / `setModel(id)` / `setWeight(axis, name, weight?)`(1.0 は undefined に丸める)/ `replaceSlot(axis, tags)`

- [ ] **Step 1: 失敗するテストを書く**

`frontend/tests/stores/slotStore.test.ts` の describe 内に追加:

```ts
  it("setWeightで重みを設定し1.0はundefinedに丸める", () => {
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().setWeight("expression", "smile", 0.8);
    expect(useSlotStore.getState().slots.expression[0].weight).toBe(0.8);
    useSlotStore.getState().setWeight("expression", "smile", 1.0);
    expect(useSlotStore.getState().slots.expression[0].weight).toBeUndefined();
  });

  it("setModelで選択プリセットを保持する", () => {
    useSlotStore.getState().setModel("noobai-xl-vpred");
    expect(useSlotStore.getState().modelId).toBe("noobai-xl-vpred");
  });

  it("replaceSlotでスロットを丸ごと差し替える", () => {
    useSlotStore.getState().addTag("rating", "general");
    useSlotStore.getState().replaceSlot("rating", [{ name: "explicit" }]);
    expect(useSlotStore.getState().slots.rating.map((t) => t.name)).toEqual(["explicit"]);
  });
```

beforeEach を `useSlotStore.setState({ slots: emptySlots(), modelId: null });` に更新。

Run: `cd frontend && npm test -- --run tests/stores/slotStore.test.ts`
Expected: FAIL

- [ ] **Step 2: 型・フック・store を実装**

`frontend/src/types/slots.ts` の SlotTag を差し替え:

```ts
// weight: 0.5〜1.5(UI 制約)。undefined/1.0 は直列化で素通し(M2 設計 §2)
export interface SlotTag {
  name: string;
  weight?: number;
}
```

`frontend/src/types/presets.ts`:

```ts
// モデルプリセットの型(backend routers/presets.rs のレスポンスと対応)

export interface GenParams {
  cfg: string;
  steps: string;
  sampler: string;
  notes: string;
}

export interface ModelPreset {
  id: string;
  arch: string;
  name: string;
  slot_order: string[];
  quality_tags: string;
  quality_position: "tail" | "head" | "both";
  negative_preset: string;
  year_tags: string[];
  gen_params: GenParams;
  emphasis_policy: string;
  tag_format: string;
}

export interface SlotSeeds {
  subject: string[];
  rating: string[];
}
```

`frontend/src/hooks/api/presets.ts`:

```ts
import { queryOptions } from "@tanstack/react-query";
import type { ModelPreset, SlotSeeds } from "../../types/presets";

async function fetchJson<T>(url: string): Promise<T> {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`fetch failed: ${url}: ${res.status}`);
  }
  return (await res.json()) as T;
}

// プリセットと静的シードは起動中に変化しないため staleTime: Infinity
export function modelPresetsOptions() {
  return queryOptions({
    queryKey: ["presets", "models"],
    queryFn: () => fetchJson<ModelPreset[]>("/api/presets/models"),
    staleTime: Infinity,
  });
}

export function slotSeedsOptions() {
  return queryOptions({
    queryKey: ["seeds", "slots"],
    queryFn: () => fetchJson<SlotSeeds>("/api/seeds/slots"),
    staleTime: Infinity,
  });
}
```

`frontend/src/stores/slotStore.ts` — `SlotState` に追加:

```ts
  modelId: string | null;
  setModel: (id: string) => void;
  setWeight: (axis: SlotAxis, name: string, weight: number | undefined) => void;
  replaceSlot: (axis: SlotAxis, tags: SlotTag[]) => void;
```

create 内に追加(既存アクションの後):

```ts
  modelId: null,
  setModel: (id) => set({ modelId: id }),
  // 1.0 は「重みなし」と同義のため undefined に丸める(直列化の素通しと表示の一貫性)
  setWeight: (axis, name, weight) =>
    set((s) => {
      const w = weight !== undefined && Math.abs(weight - 1) < 1e-9 ? undefined : weight;
      return {
        slots: {
          ...s.slots,
          [axis]: s.slots[axis].map((t) => (t.name === name ? { ...t, weight: w } : t)),
        },
      };
    }),
  replaceSlot: (axis, tags) => set((s) => ({ slots: { ...s.slots, [axis]: tags } })),
```

- [ ] **Step 3: テストが通ることを確認**

Run: `cd frontend && npm test -- --run && npm run typecheck`、ルートから `npx oxlint frontend/ e2e/`
Expected: 全 PASS

- [ ] **Step 4: Commit**

```bash
git add frontend/src/types/ frontend/src/hooks/api/presets.ts frontend/src/stores/slotStore.ts frontend/tests/stores/slotStore.test.ts
git commit -m "feat(builder): プリセット型/フックとstore拡張(weight/model) [M2a]"
```

---

### Task 11: slotRouting 拡張(静的シード語彙 → subject/rating)

**Files:**
- Modify: `frontend/src/utils/slotRouting.ts`
- Modify: `frontend/tests/utils/slotRouting.test.ts`

**Interfaces:**
- Consumes: `SlotSeeds`(Task 10 の型)
- Produces: `routeTag(hit: Pick<TagHit, "axis" | "category" | "name">, seeds?: SlotSeeds): SlotAxis`
  (seeds 一致判定を最優先。Task 14 の SlotBoard/TagCatalog 配線が利用)

- [ ] **Step 1: 失敗するテストを書く**

`frontend/tests/utils/slotRouting.test.ts` に追加(既存テストは `name` プロパティを持たないため、
既存呼び出しへ `name: "x"` を追加する修正も行う):

```ts
  const SEEDS = { subject: ["1girl", "solo"], rating: ["general", "explicit"] };

  it("静的シード語彙はsubject/ratingへ振り分ける", () => {
    expect(routeTag({ name: "1girl", axis: null, category: 0 }, SEEDS)).toBe("subject");
    expect(routeTag({ name: "general", axis: null, category: 0 }, SEEDS)).toBe("rating");
  });

  it("シード未指定なら従来の規則で振り分ける", () => {
    expect(routeTag({ name: "1girl", axis: null, category: 0 })).toBe("other");
  });
```

Run: `cd frontend && npm test -- --run tests/utils/slotRouting.test.ts`
Expected: FAIL

- [ ] **Step 2: 実装**

`frontend/src/utils/slotRouting.ts` の routeTag を差し替え(import に `SlotSeeds` 型を追加):

```ts
import type { SlotSeeds } from "../types/presets";

// カタログのタグを投入先スロットへ振り分ける(M2 設計 §4)
// - 静的シード語彙(1girl / general 等)は subject/rating へ(チップ投入・decompose と同一規則)
// - category 4(キャラ)/3(作品) → character、1(アーティスト) → style
// - コンテンツ9軸 → 同名スロット、それ以外(軸未分類・meta 等) → other
export function routeTag(
  hit: Pick<TagHit, "axis" | "category"> & { name: string },
  seeds?: SlotSeeds,
): SlotAxis {
  if (seeds?.subject.includes(hit.name)) {
    return "subject";
  }
  if (seeds?.rating.includes(hit.name)) {
    return "rating";
  }
  if (hit.category === 4 || hit.category === 3) {
    return "character";
  }
  if (hit.category === 1) {
    return "style";
  }
  const routed = hit.axis === null ? undefined : CONTENT_AXES[hit.axis];
  return routed ?? "other";
}
```

既存テストの呼び出しに `name` を追加して整合させる。

- [ ] **Step 3: テストが通ることを確認**

Run: `cd frontend && npm test -- --run && npm run typecheck`
Expected: 全 PASS(BuilderPage の routeTag 呼び出しは TagHit 全体を渡しているため型互換)

- [ ] **Step 4: Commit**

```bash
git add frontend/src/utils/slotRouting.ts frontend/tests/utils/slotRouting.test.ts
git commit -m "feat(builder): 静的シード語彙のルーティング対応 [M2a]"
```

---

### Task 12: hooks/api/compose v2(model + weight + negative)

**Files:**
- Modify: `frontend/src/hooks/api/compose.ts`(全面改修)
- Modify: `frontend/tests/hooks/api/compose.test.ts`

**Interfaces:**
- Consumes: `SlotTag {name, weight?}`(Task 10)、バックエンド Task 8 の API 形
- Produces(Task 16 が利用):
  - `interface ComposeResult { prompt: string; negative: string; tokens: {...従来}; negative_tokens: { total: number; chunks: number[] } }`
  - `toComposePayload(slots)`: 空スロットを落とし `{axis: [{name, weight?}]}` に(weight は定義時のみ)
  - `composeOptions(model: string | null, payload)`: `enabled: model !== null && キーあり`、body は `{model, slots: payload}`

- [ ] **Step 1: 失敗するテストを書く**

`frontend/tests/hooks/api/compose.test.ts` を以下に差し替え:

```ts
import { describe, expect, it } from "vitest";
import { composeOptions, toComposePayload } from "../../../src/hooks/api/compose";
import { emptySlots } from "../../../src/stores/slotStore";

describe("toComposePayload", () => {
  it("空スロットを落としweightは定義時のみ含める", () => {
    const slots = emptySlots();
    slots.expression = [{ name: "smile", weight: 0.8 }];
    slots.attire = [{ name: "school uniform" }];
    expect(toComposePayload(slots)).toEqual({
      expression: [{ name: "smile", weight: 0.8 }],
      attire: [{ name: "school uniform" }],
    });
  });

  it("全スロットが空なら空オブジェクトを返す", () => {
    expect(toComposePayload(emptySlots())).toEqual({});
  });
});

describe("composeOptions", () => {
  it("モデル未選択または空payloadのときはクエリを無効化する", () => {
    expect(composeOptions(null, { expression: [{ name: "smile" }] }).enabled).toBe(false);
    expect(composeOptions("noobai-xl-vpred", {}).enabled).toBe(false);
    expect(composeOptions("noobai-xl-vpred", { expression: [{ name: "smile" }] }).enabled).toBe(
      true,
    );
  });
});
```

Run: `cd frontend && npm test -- --run tests/hooks/api/compose.test.ts`
Expected: FAIL

- [ ] **Step 2: 実装を改修**

`frontend/src/hooks/api/compose.ts` を以下にする:

```ts
import { queryOptions } from "@tanstack/react-query";
import type { SlotAxis, SlotTag } from "../../types/slots";

// backend routers/compose.rs (M2a v2) のレスポンスと対応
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
}

export type ComposePayload = Record<string, { name: string; weight?: number }[]>;

// 空スロットを落とした {axis: [{name, weight?}]} リクエストペイロードを作る
// (weight は定義時のみ載せる — queryKey の安定化も兼ねる)
export function toComposePayload(slots: Record<SlotAxis, SlotTag[]>): ComposePayload {
  return Object.fromEntries(
    Object.entries(slots)
      .filter(([, tags]) => tags.length > 0)
      .map(([axis, tags]) => [
        axis,
        tags.map((t) => (t.weight === undefined ? { name: t.name } : { name: t.name, weight: t.weight })),
      ]),
  );
}

async function fetchCompose(model: string, payload: ComposePayload): Promise<ComposeResult> {
  const res = await fetch("/api/compose", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ model, slots: payload }),
  });
  if (!res.ok) {
    throw new Error(`compose failed: ${res.status}`);
  }
  return (await res.json()) as ComposeResult;
}

export function composeOptions(model: string | null, payload: ComposePayload) {
  return queryOptions({
    // オブジェクトの queryKey は TanStack Query がキー順に依存しないハッシュで安定化する
    queryKey: ["compose", model, payload],
    queryFn: () => fetchCompose(model ?? "", payload),
    enabled: model !== null && Object.keys(payload).length > 0,
    // 打鍵・連続操作中に前回結果を保持してちらつきを防ぐ
    placeholderData: (prev: ComposeResult | undefined) => prev,
  });
}
```

- [ ] **Step 3: テストが通ることを確認**

- [ ] **Step 2.5: PreviewPane を v2 呼び出しへ配線(UI 拡張は Task 16)**

`frontend/src/components/PreviewPane.tsx`: store から modelId を取り、composeOptions に渡す。

```tsx
  const modelId = useSlotStore((s) => s.modelId);
  // …
  const compose = useQuery(composeOptions(modelId, debouncedPayload));
```

`frontend/tests/components/PreviewPane.test.tsx`: beforeEach を
`useSlotStore.setState({ slots: emptySlots(), modelId: "noobai-xl-vpred" });` に更新
(モデル未選択だと enabled: false で既存テストが compose を呼ばなくなるため)。
表示ロジック・COMPOSE_RESULT の中身はこの時点では変更不要(prompt/tokens のみ参照)。

Run: `cd frontend && npm test -- --run && npm run typecheck`
Expected: 全 PASS(暫定回避なしで frontend 全体 GREEN を維持)

- [ ] **Step 4: Commit**

```bash
git add frontend/src/hooks/api/compose.ts frontend/tests/hooks/api/compose.test.ts frontend/src/components/PreviewPane.tsx
git commit -m "feat(builder): compose APIフックv2(model/weight/negative) [M2a]"
```

---

### Task 13: ヘッダーモデルセレクタ(App)

**Files:**
- Modify: `frontend/src/App.tsx`
- Modify: `frontend/tests/App.test.tsx`

**Interfaces:**
- Consumes: `modelPresetsOptions`(Task 10)、`useSlotStore.setModel/modelId`(Task 10)
- Produces: ヘッダーの `<select aria-label="モデル">`。初回ロードで一覧先頭を自動選択

- [ ] **Step 1: 失敗するテストを書く**

`frontend/tests/App.test.tsx` — fetch スタブを URL ルーティング型に差し替え、テスト追加。
ファイル冒頭に共通スタブヘルパを追加:

```tsx
const PRESETS = [
  {
    id: "illustrious-xl-v01",
    arch: "illustrious",
    name: "Illustrious XL v0.1",
    slot_order: [],
    quality_tags: "masterpiece",
    quality_position: "tail",
    negative_preset: "lowres",
    year_tags: [],
    gen_params: { cfg: "4-6", steps: "25-30", sampler: "Euler a", notes: "" },
    emphasis_policy: "conservative",
    tag_format: "danbooru",
  },
  {
    id: "noobai-xl-vpred",
    arch: "noobai",
    name: "NoobAI XL (V-pred)",
    slot_order: [],
    quality_tags: "masterpiece",
    quality_position: "tail",
    negative_preset: "lowres",
    year_tags: [],
    gen_params: { cfg: "4-5", steps: "28-35", sampler: "Euler", notes: "RescaleCFG" },
    emphasis_policy: "conservative",
    tag_format: "danbooru",
  },
];

function stubApi() {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      const json = (body: unknown) =>
        Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
      if (url.includes("/api/presets/models")) {
        return json(PRESETS);
      }
      if (url.includes("/api/seeds/slots")) {
        return json({ subject: ["1girl", "solo"], rating: ["general"] });
      }
      return json({ status: "ok", version: "0.1.0" });
    }),
  );
}
```

既存テストの個別 `vi.stubGlobal("fetch", …)` を `stubApi()` に置換し、
「バックエンド未接続時…」テストのみ従来の reject スタブを維持。テスト追加:

```tsx
  it("モデルセレクタが一覧を表示し先頭を既定選択する", async () => {
    stubApi();
    renderApp();
    const select = await screen.findByLabelText("モデル");
    expect(select).toHaveValue("illustrious-xl-v01");
    fireEvent.change(select, { target: { value: "noobai-xl-vpred" } });
    expect(useSlotStore.getState().modelId).toBe("noobai-xl-vpred");
  });
```

(import に `fireEvent`・`useSlotStore`・`emptySlots` を追加し、beforeEach で
`useSlotStore.setState({ slots: emptySlots(), modelId: null })` によるリセットを行う)

Run: `cd frontend && npm test -- --run tests/App.test.tsx`
Expected: FAIL(セレクタ未実装)

- [ ] **Step 2: App.tsx にセレクタを実装**

`frontend/src/App.tsx` を以下にする:

```tsx
import { useQuery } from "@tanstack/react-query";
import { useEffect } from "react";
import { healthQueryOptions } from "./hooks/api/health";
import { modelPresetsOptions } from "./hooks/api/presets";
import BuilderPage from "./pages/BuilderPage";
import { useSlotStore } from "./stores/slotStore";

export function App() {
  const health = useQuery(healthQueryOptions());
  const presets = useQuery(modelPresetsOptions());
  const modelId = useSlotStore((s) => s.modelId);
  const setModel = useSlotStore((s) => s.setModel);

  // 初回ロード時に一覧先頭(ファイル名昇順)を既定選択する
  useEffect(() => {
    if (modelId === null && presets.data !== undefined && presets.data.length > 0) {
      setModel(presets.data[0].id);
    }
  }, [modelId, presets.data, setModel]);

  return (
    <div className="flex h-screen flex-col">
      <header className="flex items-center gap-4 border-b border-line bg-s1 px-5 py-3">
        <h1 className="text-sm font-bold">
          sd-<em className="text-accent not-italic">prompt</em>-studio
        </h1>
        <label className="flex items-center gap-1.5 text-xs text-muted">
          モデル:
          <select
            aria-label="モデル"
            value={modelId ?? ""}
            onChange={(e) => setModel(e.target.value)}
            className="cursor-pointer rounded border border-line bg-s2 px-2 py-1 text-xs text-fg"
          >
            {(presets.data ?? []).map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        <span className="ml-auto text-xs text-muted" data-testid="backend-status">
          backend:{" "}
          {health.isSuccess ? (
            <span className="text-ok">ok (v{health.data.version})</span>
          ) : health.isError ? (
            <span className="text-error">未接続</span>
          ) : (
            "確認中…"
          )}
        </span>
      </header>
      <BuilderPage />
    </div>
  );
}
```

- [ ] **Step 3: テストが通ることを確認**

Run: `cd frontend && npm test -- --run && npm run typecheck`、ルートから `npx oxlint frontend/ e2e/`
Expected: 全 PASS

- [ ] **Step 4: Commit**

```bash
git add frontend/src/App.tsx frontend/tests/App.test.tsx
git commit -m "feat(builder): ヘッダーのモデルセレクタ [M2a]"
```

---

### Task 14: SlotBoard 15セクション(シードチップ+品質+negative)

**Files:**
- Modify: `frontend/src/types/slots.ts`(`VISIBLE_SLOTS` → `EDITABLE_SLOTS` 13軸へ改名・拡張)
- Modify: `frontend/src/components/SlotSection.tsx`(suggestions prop 追加)
- Create: `frontend/src/components/QualitySection.tsx`
- Modify: `frontend/src/components/SlotBoard.tsx`
- Modify: `frontend/src/pages/BuilderPage.tsx`(routeTag に seeds を配線)
- Modify: `frontend/tests/components/SlotBoard.test.tsx`

**Interfaces:**
- Consumes: `slotSeedsOptions`/`modelPresetsOptions`(Task 10)、`replaceSlot`(Task 10)、`routeTag(hit, seeds)`(Task 11)
- Produces: 15セクション(13 editable + quality 読取専用 + negative)。
  `data-testid="slot-quality"`。negative セクション末尾にタグ入力(Enter 追加)

- [ ] **Step 1: 失敗するテストを書く**

`frontend/tests/components/SlotBoard.test.tsx` — 以下の fetch スタブと `renderBoard()` ヘルパを追加
(QueryClientProvider で包む)。既存テストもこのヘルパへ移行する:

```tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";

function stubApi() {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      const json = (body: unknown) =>
        Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
      if (url.includes("/api/presets/models")) {
        return json([
          {
            id: "illustrious-xl-v01",
            arch: "illustrious",
            name: "Illustrious XL v0.1",
            slot_order: [],
            quality_tags: "masterpiece",
            quality_position: "tail",
            negative_preset: "lowres",
            year_tags: [],
            gen_params: { cfg: "4-6", steps: "25-30", sampler: "Euler a", notes: "" },
            emphasis_policy: "conservative",
            tag_format: "danbooru",
          },
        ]);
      }
      if (url.includes("/api/seeds/slots")) {
        return json({ subject: ["1girl", "solo"], rating: ["general", "explicit"] });
      }
      return json({});
    }),
  );
}

function renderBoard() {
  stubApi();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <SlotBoard />
    </QueryClientProvider>,
  );
}
```

テストを以下に差し替え・追加(品質セクションのテストでは `setModel("illustrious-xl-v01")` を使う):

```tsx
  it("15スロットのセクションを固定表示する", async () => {
    renderBoard();
    expect(await screen.findByTestId("slot-quality")).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 3 })).toHaveLength(15);
  });

  it("subjectのシードチップをトグル投入できる", async () => {
    renderBoard();
    const chip = await screen.findByRole("button", { name: "1girl を追加" });
    fireEvent.click(chip);
    expect(useSlotStore.getState().slots.subject.map((t) => t.name)).toEqual(["1girl"]);
    fireEvent.click(screen.getByRole("button", { name: "1girl を外す" }));
    expect(useSlotStore.getState().slots.subject).toHaveLength(0);
  });

  it("ratingは単一選択で置き換わる", async () => {
    renderBoard();
    fireEvent.click(await screen.findByRole("button", { name: "general を追加" }));
    fireEvent.click(screen.getByRole("button", { name: "explicit を追加" }));
    expect(useSlotStore.getState().slots.rating.map((t) => t.name)).toEqual(["explicit"]);
  });

  it("品質セクションは選択プリセットの品質タグを読取専用表示する", async () => {
    useSlotStore.getState().setModel("illustrious-xl-v01");
    renderBoard();
    expect(await screen.findByText("masterpiece")).toBeInTheDocument();
    // 品質チップに削除ボタンは無い
    expect(screen.queryByRole("button", { name: "masterpiece を削除" })).toBeNull();
  });

  it("negative入力でEnter追加できる", async () => {
    renderBoard();
    const input = await screen.findByPlaceholderText("ネガティブタグを追加(Enter)");
    fireEvent.change(input, { target: { value: "extra fingers" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(useSlotStore.getState().slots.negative.map((t) => t.name)).toEqual(["extra fingers"]);
  });
```

(既存の削除・並び替えテストは維持。beforeEach で store を `{slots: emptySlots(), modelId: null}` にリセット)

Run: `cd frontend && npm test -- --run tests/components/SlotBoard.test.tsx`
Expected: FAIL

- [ ] **Step 2: 実装**

`frontend/src/types/slots.ts` — `VISIBLE_SLOTS` を削除し、以下に置換(参照元も追随):

```ts
// SlotBoard に表示する編集可能スロット(§2.1 順の13軸。quality/negative は特殊セクション)
export const EDITABLE_SLOTS = [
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
  "other",
] as const satisfies readonly SlotAxis[];
```

`frontend/src/components/SlotSection.tsx` — Props に suggestions を追加:

```tsx
interface SlotSectionProps {
  axis: SlotAxis;
  tags: SlotTag[];
  onRemove: (axis: SlotAxis, name: string) => void;
  onMoveUp: (axis: SlotAxis, index: number) => void;
  onMoveDown: (axis: SlotAxis, index: number) => void;
  /** 静的シードのトグルチップ(subject/rating 用) */
  suggestions?: string[];
  onSuggestion?: (axis: SlotAxis, name: string) => void;
}
```

見出しの直後・チップリストの前に挿入:

```tsx
      {suggestions !== undefined && suggestions.length > 0 && (
        <div className="mb-1.5 flex flex-wrap gap-1">
          {suggestions.map((name) => {
            const isActive = tags.some((t) => t.name === name);
            return (
              <button
                key={name}
                type="button"
                aria-label={`${name} を${isActive ? "外す" : "追加"}`}
                onClick={() => onSuggestion?.(axis, name)}
                className={`cursor-pointer rounded-full border px-2 py-0.5 font-mono text-[11px] ${
                  isActive ? "border-accent bg-s3 text-fg" : "border-line text-muted hover:bg-s2"
                }`}
              >
                {name}
              </button>
            );
          })}
        </div>
      )}
```

`frontend/src/components/QualitySection.tsx`:

```tsx
import { useQuery } from "@tanstack/react-query";
import { modelPresetsOptions } from "../hooks/api/presets";
import { useSlotStore } from "../stores/slotStore";

// 品質スロット: プリセット自動・読取専用(モックの「品質(プリセット自動)」準拠)
export function QualitySection() {
  const modelId = useSlotStore((s) => s.modelId);
  const presets = useQuery(modelPresetsOptions());
  const preset = presets.data?.find((p) => p.id === modelId);
  // backend の split_tags と同じ規則(", " 固定にしない)
  const tags =
    preset === undefined
      ? []
      : preset.quality_tags
          .split(",")
          .map((t) => t.trim())
          .filter((t) => t !== "");

  return (
    <section className="border-b border-line/50 px-4 py-2 opacity-85" data-testid="slot-quality">
      <h3 className="mb-1.5 text-xs font-bold text-muted">品質(プリセット自動)</h3>
      {tags.length === 0 ? (
        <p className="text-xs text-muted/60">モデルを選択してください</p>
      ) : (
        <ul className="flex flex-wrap gap-1.5">
          {tags.map((t) => (
            <li
              key={t}
              className="rounded-lg border border-line bg-s2 px-2 py-1 font-mono text-xs"
            >
              {t}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
```

`frontend/src/components/SlotBoard.tsx` を以下にする:

```tsx
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { slotSeedsOptions } from "../hooks/api/presets";
import { useSlotStore } from "../stores/slotStore";
import { EDITABLE_SLOTS } from "../types/slots";
import type { SlotAxis } from "../types/slots";
import { QualitySection } from "./QualitySection";
import { SlotSection } from "./SlotSection";

// スロットボード: 13 編集軸 + 品質(読取専用) + negative(手動追加)の15セクション(M2 設計 §4)
export function SlotBoard() {
  const slots = useSlotStore((s) => s.slots);
  const addTag = useSlotStore((s) => s.addTag);
  const removeTag = useSlotStore((s) => s.removeTag);
  const replaceSlot = useSlotStore((s) => s.replaceSlot);
  const moveUp = useSlotStore((s) => s.moveUp);
  const moveDown = useSlotStore((s) => s.moveDown);
  const seeds = useQuery(slotSeedsOptions());

  // シードチップのトグル。rating は単一選択(general と explicit の同居は矛盾するため)
  const toggleSeed = (axis: SlotAxis, name: string) => {
    if (slots[axis].some((t) => t.name === name)) {
      removeTag(axis, name);
    } else if (axis === "rating") {
      replaceSlot(axis, [{ name }]);
    } else {
      addTag(axis, name);
    }
  };

  const suggestionsFor = (axis: SlotAxis): string[] | undefined => {
    if (axis === "subject") {
      return seeds.data?.subject;
    }
    if (axis === "rating") {
      return seeds.data?.rating;
    }
    return undefined;
  };

  return (
    <div className="min-h-0 overflow-y-auto">
      {EDITABLE_SLOTS.map((axis) => (
        <SlotSection
          key={axis}
          axis={axis}
          tags={slots[axis]}
          onRemove={removeTag}
          onMoveUp={moveUp}
          onMoveDown={moveDown}
          suggestions={suggestionsFor(axis)}
          onSuggestion={toggleSeed}
        />
      ))}
      <QualitySection />
      <SlotSection
        axis="negative"
        tags={slots.negative}
        onRemove={removeTag}
        onMoveUp={moveUp}
        onMoveDown={moveDown}
      />
      <NegativeInput onAdd={(name) => addTag("negative", name)} />
    </div>
  );
}

interface NegativeInputProps {
  onAdd: (name: string) => void;
}

// negative の手動追加(カタログ経由では negative に投入できないため自由入力を置く)
function NegativeInput({ onAdd }: NegativeInputProps) {
  const [value, setValue] = useState("");
  return (
    <input
      type="text"
      value={value}
      placeholder="ネガティブタグを追加(Enter)"
      onChange={(e) => setValue(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === "Enter" && value.trim() !== "") {
          onAdd(value.trim());
          setValue("");
        }
      }}
      className="mx-4 my-2 w-[calc(100%-2rem)] rounded border border-line bg-s2 px-2 py-1 text-xs"
    />
  );
}
```

`frontend/src/pages/BuilderPage.tsx` — routeTag に seeds を配線:

```tsx
import { useQuery } from "@tanstack/react-query";
import { PreviewPane } from "../components/PreviewPane";
import { SlotBoard } from "../components/SlotBoard";
import { TagCatalog } from "../components/TagCatalog";
import { slotSeedsOptions } from "../hooks/api/presets";
import { useSlotStore } from "../stores/slotStore";
import { routeTag } from "../utils/slotRouting";

// ビルダー画面: カタログ | スロットボード | プレビュー の3カラム(builder モック準拠)
export default function BuilderPage() {
  const addTag = useSlotStore((s) => s.addTag);
  const seeds = useQuery(slotSeedsOptions());

  return (
    <div className="grid min-h-0 flex-1 grid-cols-[290px_1fr_400px]">
      <TagCatalog onSelect={(hit) => addTag(routeTag(hit, seeds.data), hit.name)} />
      <SlotBoard />
      <PreviewPane />
    </div>
  );
}
```

- [ ] **Step 3: テストが通ることを確認**

Run: `cd frontend && npm test -- --run && npm run typecheck`、ルートから `npx oxlint frontend/ e2e/`
Expected: 全 PASS(`VISIBLE_SLOTS` の参照が残っていれば typecheck が検出する)

- [ ] **Step 4: Commit**

```bash
git add frontend/src/ frontend/tests/components/SlotBoard.test.tsx
git commit -m "feat(builder): 15セクション化(シードチップ/品質/negative) [M2a]"
```

---

### Task 15: 重みポップオーバースライダー

**Files:**
- Create: `frontend/src/components/WeightPopover.tsx`
- Modify: `frontend/src/components/SlotSection.tsx`(チップ名クリックで開閉、`:0.8` 表示)
- Test: `frontend/tests/components/WeightPopover.test.tsx`

**Interfaces:**
- Consumes: `setWeight`(Task 10)
- Produces: チップ名 button(`aria-label="<name> の重みを編集"`)→ ポップオーバー(スライダー 0.5〜1.5 step 0.05、`aria-label="<name> の重み"`、リセット、閉じる)

- [ ] **Step 1: 失敗するテストを書く**

`frontend/tests/components/WeightPopover.test.tsx`:

```tsx
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { SlotSection } from "../../src/components/SlotSection";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

function renderSection() {
  const s = useSlotStore.getState();
  return render(
    <SlotSection
      axis="expression"
      tags={useSlotStore.getState().slots.expression}
      onRemove={s.removeTag}
      onMoveUp={s.moveUp}
      onMoveDown={s.moveDown}
    />,
  );
}

describe("重みポップオーバー", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots(), modelId: null });
    useSlotStore.getState().addTag("expression", "smile");
  });

  it("チップ名クリックでスライダーが開き重みを設定できる", () => {
    renderSection();
    fireEvent.click(screen.getByRole("button", { name: "smile の重みを編集" }));
    const slider = screen.getByRole("slider", { name: "smile の重み" });
    fireEvent.change(slider, { target: { value: "0.8" } });
    expect(useSlotStore.getState().slots.expression[0].weight).toBe(0.8);
  });

  it("重み付きチップは値を表示しリセットで戻る", () => {
    useSlotStore.getState().setWeight("expression", "smile", 0.8);
    renderSection();
    expect(screen.getByText(":0.8")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "smile の重みを編集" }));
    fireEvent.click(screen.getByRole("button", { name: "リセット" }));
    expect(useSlotStore.getState().slots.expression[0].weight).toBeUndefined();
  });
});
```

注意: SlotSection の tags は render 時のスナップショットなので、ストア更新後の再取得が必要な
断定はストア側 state を見る(上記の形)。

Run: `cd frontend && npm test -- --run tests/components/WeightPopover.test.tsx`
Expected: FAIL

- [ ] **Step 2: 実装**

`frontend/src/components/WeightPopover.tsx`:

```tsx
import { useSlotStore } from "../stores/slotStore";
import type { SlotAxis, SlotTag } from "../types/slots";

interface WeightPopoverProps {
  axis: SlotAxis;
  tag: SlotTag;
  onClose: () => void;
}

// 重み編集ポップオーバー: スライダー 0.5〜1.5(0.05刻み)+ リセット(spec-product §3.1 / M2 設計 §4)
export function WeightPopover({ axis, tag, onClose }: WeightPopoverProps) {
  const setWeight = useSlotStore((s) => s.setWeight);
  const value = tag.weight ?? 1.0;

  return (
    <div className="absolute top-full left-0 z-10 mt-1 w-56 rounded-lg border border-line bg-s2 p-3 shadow-lg">
      <div className="mb-1 flex items-center justify-between gap-2">
        <span className="truncate font-mono text-xs">{tag.name}</span>
        <span className="font-mono text-xs text-accent">{value.toFixed(2)}</span>
      </div>
      <input
        type="range"
        min={0.5}
        max={1.5}
        step={0.05}
        value={value}
        aria-label={`${tag.name} の重み`}
        onChange={(e) => setWeight(axis, tag.name, Number(e.target.value))}
        className="w-full cursor-pointer"
      />
      <div className="mt-1 flex justify-between">
        <button
          type="button"
          onClick={() => setWeight(axis, tag.name, undefined)}
          className="cursor-pointer text-xs text-muted hover:text-fg"
        >
          リセット
        </button>
        <button
          type="button"
          onClick={onClose}
          className="cursor-pointer text-xs text-muted hover:text-fg"
        >
          閉じる
        </button>
      </div>
    </div>
  );
}
```

`frontend/src/components/SlotSection.tsx` — `useState` を導入し、チップの `<span className="font-mono">` を
開閉ボタンに差し替え(li に `relative` を追加):

```tsx
// li の className に "relative" を追加した上で、タグ名表示を以下に置換:
              <button
                type="button"
                aria-label={`${tag.name} の重みを編集`}
                onClick={() => setOpenWeight(openWeight === tag.name ? null : tag.name)}
                className="cursor-pointer font-mono hover:text-accent"
              >
                {tag.name}
                {tag.weight !== undefined && (
                  <span className="text-accent">:{formatWeight(tag.weight)}</span>
                )}
              </button>
              {openWeight === tag.name && (
                <WeightPopover axis={axis} tag={tag} onClose={() => setOpenWeight(null)} />
              )}
```

コンポーネント冒頭に `const [openWeight, setOpenWeight] = useState<string | null>(null);`、
ファイル末尾にフォーマッタ:

```tsx
// 表示用の重み整形(0.80 → 0.8、1.25 はそのまま)
function formatWeight(w: number): string {
  return w.toFixed(2).replace(/0$/u, "").replace(/\.$/u, "");
}
```

- [ ] **Step 3: テストが通ることを確認**

Run: `cd frontend && npm test -- --run && npm run typecheck`、ルートから `npx oxlint frontend/ e2e/`
Expected: 全 PASS(SlotBoard 既存テストの aria 変更に注意 — タグ名が button 化されるため、
既存テストで `getByText("school uniform")` 等を使っていた箇所が壊れないか確認し、必要なら
`getByRole("button", { name: "school uniform の重みを編集" })` へ更新)

- [ ] **Step 4: Commit**

```bash
git add frontend/src/components/ frontend/tests/components/WeightPopover.test.tsx frontend/tests/components/SlotBoard.test.tsx
git commit -m "feat(builder): 重みポップオーバースライダー [M2a]"
```

---

### Task 16: PreviewPane 拡張(negative 欄 + gen_params)

**Files:**
- Modify: `frontend/src/components/PreviewPane.tsx`
- Modify: `frontend/tests/components/PreviewPane.test.tsx`

**Interfaces:**
- Consumes: `composeOptions(model, payload)` / `ComposeResult`(Task 12)、`modelPresetsOptions`(Task 10)、store `modelId`
- Produces: ネガティブ欄(`data-testid="negative-preview"`、コピー button `aria-label="ネガティブをコピー"`、
  X/75 表示 `data-testid="negative-total"`)+ 推奨生成パラメータ表示

- [ ] **Step 1: 失敗するテストを書く**

`frontend/tests/components/PreviewPane.test.tsx` — fetch スタブを URL ルーティング型に変更。
スタブヘルパをファイル内に定義:

```tsx
function stubApi() {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      const json = (body: unknown) =>
        Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
      if (url.includes("/api/compose")) {
        return json(COMPOSE_RESULT);
      }
      if (url.includes("/api/presets/models")) {
        return json([
          {
            id: "noobai-xl-vpred",
            arch: "noobai",
            name: "NoobAI XL (V-pred)",
            slot_order: [],
            quality_tags: "masterpiece",
            quality_position: "tail",
            negative_preset: "lowres",
            year_tags: [],
            gen_params: {
              cfg: "4-5",
              steps: "28-35",
              sampler: "Euler",
              notes: "V-pred: RescaleCFG(0.2)",
            },
            emphasis_policy: "conservative",
            tag_format: "danbooru",
          },
        ]);
      }
      return json({});
    }),
  );
}
```

`COMPOSE_RESULT` を v2 形に更新:

```tsx
const COMPOSE_RESULT = {
  prompt: "smile, school uniform, masterpiece",
  negative: "lowres, extra fingers",
  tokens: {
    total: 6,
    per_tag: [
      { tag: "smile", count: 1 },
      { tag: "school uniform", count: 3 },
      { tag: "masterpiece", count: 2 },
    ],
    chunks: [6],
  },
  negative_tokens: { total: 4, chunks: [4] },
};
```

beforeEach を `useSlotStore.setState({ slots: emptySlots(), modelId: "noobai-xl-vpred" })` に更新。
既存3テストの断定を v2 に合わせ(プロンプト文字列・total 表示)、テスト追加:

```tsx
  it("ネガティブ欄とそのトークン数を表示しコピーできる", async () => {
    stubApi();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();

    expect(await screen.findByText("lowres, extra fingers")).toBeInTheDocument();
    expect(screen.getByTestId("negative-total")).toHaveTextContent("4 / 75");
    fireEvent.click(screen.getByRole("button", { name: "ネガティブをコピー" }));
    expect(writeText).toHaveBeenCalledWith("lowres, extra fingers");
  });

  it("推奨生成パラメータを表示する", async () => {
    stubApi();
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    expect(await screen.findByText("CFG 4-5")).toBeInTheDocument();
    expect(screen.getByText(/RescaleCFG/u)).toBeInTheDocument();
  });

  it("モデル未選択のときはcompose APIを呼ばない", () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.setState({ modelId: null });
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    expect(
      fetchMock.mock.calls.filter((c) => String(c[0]).includes("/api/compose")),
    ).toHaveLength(0);
  });
```

Run: `cd frontend && npm test -- --run tests/components/PreviewPane.test.tsx`
Expected: FAIL

- [ ] **Step 2: 実装**

`frontend/src/components/PreviewPane.tsx` を以下にする(コピー処理は共通化):

```tsx
import { useQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { composeOptions, toComposePayload } from "../hooks/api/compose";
import { modelPresetsOptions } from "../hooks/api/presets";
import { useDebouncedValue } from "../hooks/useDebouncedValue";
import { useSlotStore } from "../stores/slotStore";

type CopyState = "idle" | "copied" | "failed";

// プレビューペイン: ポジ/ネガの直列化・X/75・コピー・推奨パラメータ(M2 設計 §4)
// スロット変更は 300ms debounce してから compose API を呼ぶ(結果をローカルで再計算しない)
export function PreviewPane() {
  const slots = useSlotStore((s) => s.slots);
  const modelId = useSlotStore((s) => s.modelId);
  const payload = useMemo(() => toComposePayload(slots), [slots]);
  const debouncedPayload = useDebouncedValue(payload, 300);
  const compose = useQuery(composeOptions(modelId, debouncedPayload));
  const presets = useQuery(modelPresetsOptions());
  const preset = presets.data?.find((p) => p.id === modelId);
  const [positiveCopy, setPositiveCopy] = useState<CopyState>("idle");
  const [negativeCopy, setNegativeCopy] = useState<CopyState>("idle");

  // placeholderData は enabled: false でも直前の成功 data を残すため、
  // 空ペイロード時は表示を明示的に空へ戻す(古い結果のコピー事故を防ぐ)
  const isEmpty = Object.keys(debouncedPayload).length === 0;
  const prompt = isEmpty ? "" : (compose.data?.prompt ?? "");
  const negative = isEmpty ? "" : (compose.data?.negative ?? "");
  const total = isEmpty ? 0 : (compose.data?.tokens.total ?? 0);
  const negativeTotal = isEmpty ? 0 : (compose.data?.negative_tokens.total ?? 0);
  const chunkCount = isEmpty ? 0 : (compose.data?.tokens.chunks.length ?? 0);

  // クリップボード未対応(非セキュアコンテキスト)や許可拒否でも例外を漏らさない
  const copy = async (text: string, set: (s: CopyState) => void) => {
    try {
      await navigator.clipboard.writeText(text);
      set("copied");
    } catch {
      set("failed");
    }
    setTimeout(() => set("idle"), 2000);
  };

  const copyLabel = (state: CopyState) =>
    state === "copied" ? "コピーしました" : state === "failed" ? "コピーできませんでした" : "コピー";

  return (
    <aside className="flex h-full min-h-0 flex-col gap-3 overflow-y-auto border-l border-line bg-s1 p-4">
      <div className="flex items-baseline justify-between">
        <h2 className="text-xs font-bold text-muted">トークンバジェット</h2>
        <span className="text-xs text-muted">チャンク {Math.max(chunkCount, 1)}</span>
      </div>
      <p
        className={`font-mono text-2xl ${total > 75 ? "text-error" : "text-fg"}`}
        data-testid="token-total"
      >
        {total} <span className="text-sm text-muted">/ 75</span>
      </p>
      <div className="flex items-center justify-between">
        <h2 className="text-xs font-bold text-muted">ポジティブ</h2>
        <button
          type="button"
          onClick={() => copy(prompt, setPositiveCopy)}
          disabled={prompt === ""}
          className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2 disabled:cursor-default disabled:opacity-30"
        >
          {copyLabel(positiveCopy)}
        </button>
      </div>
      <p
        className="min-h-0 shrink-0 font-mono text-xs break-words whitespace-pre-wrap"
        data-testid="prompt-preview"
      >
        {prompt === "" ? (
          <span className="font-sans text-muted">
            タグを追加するとここに直列化結果が表示されます
          </span>
        ) : (
          prompt
        )}
      </p>
      <div className="flex items-center justify-between">
        <h2 className="text-xs font-bold text-muted">
          ネガティブ(プリセット+手動){" "}
          <span className="font-mono font-normal" data-testid="negative-total">
            {negativeTotal} / 75
          </span>
        </h2>
        <button
          type="button"
          aria-label="ネガティブをコピー"
          onClick={() => copy(negative, setNegativeCopy)}
          disabled={negative === ""}
          className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2 disabled:cursor-default disabled:opacity-30"
        >
          {copyLabel(negativeCopy)}
        </button>
      </div>
      <p
        className="min-h-0 shrink-0 font-mono text-xs break-words whitespace-pre-wrap text-muted"
        data-testid="negative-preview"
      >
        {negative === "" ? <span className="font-sans">—</span> : negative}
      </p>
      {preset !== undefined && (
        <div className="mt-auto">
          <h2 className="mb-1.5 text-xs font-bold text-muted">
            推奨生成パラメータ({preset.name})
          </h2>
          <div className="grid grid-cols-2 gap-1.5 text-xs">
            <div className="rounded border border-line bg-s2 px-2 py-1">CFG {preset.gen_params.cfg}</div>
            <div className="rounded border border-line bg-s2 px-2 py-1">
              Steps {preset.gen_params.steps}
            </div>
            <div className="rounded border border-line bg-s2 px-2 py-1">
              {preset.gen_params.sampler}
            </div>
            <div className="truncate rounded border border-line bg-s2 px-2 py-1">
              {preset.gen_params.notes === "" ? "—" : preset.gen_params.notes}
            </div>
          </div>
        </div>
      )}
    </aside>
  );
}
```

- [ ] **Step 3: テストが通ることを確認**

Run: `cd frontend && npm test -- --run && npm run typecheck && npm run build`、ルートから `npx oxlint frontend/ e2e/`
Expected: 全 PASS

- [ ] **Step 4: Commit**

```bash
git add frontend/src/components/PreviewPane.tsx frontend/tests/components/PreviewPane.test.tsx
git commit -m "feat(builder): ネガティブ欄と推奨パラメータ表示 [M2a]"
```

---

### Task 17: e2e 更新+追加(モデル切替 → 品質/ネガ)

**Files:**
- Modify: `e2e/tests/builder-flow.test.ts`(v2 の実挙動に追随)
- Create: `e2e/tests/preset-switch.test.ts`

**Interfaces:**
- Consumes: 実 seeds(バックエンドの既定 `--seeds ../seeds`)、ミニカタログ、Task 13-16 の UI

- [ ] **Step 1: 既存 builder-flow を v2 に更新**

`e2e/tests/builder-flow.test.ts` を以下にする(品質タグが自動付与されるため厳密一致 → 包含に変更):

```ts
import { expect, test } from "@playwright/test";

// M1c DoD: 「タグ選択 → 直列化 → コピー」の主要フロー(M2a でプリセット品質タグが自動付与される)
test("検索→投入→直列化→コピーの主要フローが通る", async ({ context, page }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto("/");

  await page.getByPlaceholder("タグを検索(日本語可)").fill("せいふく");
  await page
    .getByRole("button", { name: /school uniform/u })
    .first()
    .click();
  await expect(page.getByTestId("slot-attire")).toContainText("school uniform");

  // 直列化: ユーザータグ + プリセット品質タグ(既定 = 一覧先頭のプリセット)
  await expect(page.getByTestId("prompt-preview")).toContainText("school uniform", {
    timeout: 10_000,
  });
  await expect(page.getByTestId("prompt-preview")).toContainText("masterpiece");
  await expect(page.getByTestId("token-total")).toContainText("/ 75");

  await page.getByRole("button", { name: "コピー", exact: true }).first().click();
  const clipboard = await page.evaluate(() => navigator.clipboard.readText());
  expect(clipboard).toContain("school uniform");
  expect(clipboard).toContain("masterpiece");
});
```

- [ ] **Step 2: プリセット切替の e2e を追加**

`e2e/tests/preset-switch.test.ts`:

```ts
import { expect, test } from "@playwright/test";

// M2a: モデル切替で品質タグ・ネガ・推奨パラメータが即座に再計算される(spec-product §3.1)
test("モデル切替でネガと推奨パラメータが変わりネガをコピーできる", async ({ context, page }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto("/");

  // タグを1つ投入して compose を発火させる
  await page.getByPlaceholder("タグを検索(日本語可)").fill("smile");
  await page.getByRole("button", { name: /^smile/u }).first().click();
  await expect(page.getByTestId("prompt-preview")).toContainText("smile", { timeout: 10_000 });

  // 既定(Illustrious v0.1)→ NoobAI V-pred へ切替
  await page.getByLabel("モデル").selectOption("noobai-xl-vpred");
  await expect(page.getByText(/RescaleCFG/u)).toBeVisible();
  await expect(page.getByTestId("negative-preview")).toContainText("bar_censor", {
    timeout: 10_000,
  });

  // ネガのコピー
  await page.getByRole("button", { name: "ネガティブをコピー" }).click();
  const clip = await page.evaluate(() => navigator.clipboard.readText());
  expect(clip).toContain("lowres");
});
```

注意: TagCatalog の行は Task 15 以降もカタログ側は変更していない(行全体が button)。
`{ name: /^smile/u }` が軸チップ等と衝突する場合は `getByRole("button", { name: /smile 笑顔/u })` 等、
ミニカタログの実表示に合わせて調整してよい(調整した場合はレポートに記録)。

- [ ] **Step 3: e2e 全体を実行**

Run: `npm run test:e2e`(リポジトリルート)
Expected: 全 PASS(smoke 2 + catalog-search 2 + builder-flow 1 + preset-switch 1 = 6件)

- [ ] **Step 4: Commit**

```bash
git add e2e/tests/
git commit -m "test(e2e): プリセット切替フローとbuilder-flowのv2追随 [M2a]"
```

---

### Task 18: ドキュメント更新 + 全体検証(DoD 確認)

**Files:**
- Modify: `CLAUDE.md`(現在の状態)

- [ ] **Step 1: CLAUDE.md を更新**

「## 現在の状態」の冒頭段落を以下に差し替え(spec へのポインタ箇条書きは維持):

```markdown
M1 完了(catalog pipeline / タグ検索 / 最小ビルダー)、M2a 完了(プリセット駆動文法エンジン:
seeds/models 5プリセット・エイリアス正準化・重み・ネガ出力・モデルセレクタ)。
M2b(検証エンジン・decompose・レシピ保存)はこれから。まず docs/ の仕様書を読むこと:
```

- [ ] **Step 2: 全体検証(DoD 確認)**

```bash
# サブシェルで実行(cd の連鎖でカレントディレクトリが壊れないように)
(cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test)
(cd frontend && npm run typecheck && npm test -- --run && npm run build)
npx oxlint frontend/ e2e/
(cd pipeline && python3 -m pytest tests/ -q)
npm run test:e2e
ls backend/tests/snapshots/*.snap | wc -l   # → 5(DoD: 代表5プリセットのスナップショット)
# Docker: seeds 同梱(Task 4)の確認 — 起動時ロードが失敗しないこと
docker compose up --build -d && sleep 10 && curl -fsS localhost:8000/api/presets/models | head -c 200 && docker compose down
```

Expected: 全 PASS + スナップショット5件

- [ ] **Step 3: 実カタログでの動作確認(推奨)**

```bash
cd backend && cargo run -- --port 8010 --catalog ../data/catalog.sqlite &
sleep 5
curl -s -X POST localhost:8010/api/compose -H 'content-type: application/json' \
  -d '{"model":"illustrious-xl-v10","slots":{"attire":[{"name":"seifuku"}],"expression":[{"name":"smile","weight":0.8}]}}'
# → prompt が "(smile:0.8), school uniform, masterpiece, …" で始まり、negative が公式ネガであること
curl -s localhost:8010/api/presets/models | python3 -c "import json,sys; print([p['id'] for p in json.load(sys.stdin)])"
kill %1
```

- [ ] **Step 4: Commit**

```bash
git add CLAUDE.md
git commit -m "docs: M2a完了の状態を反映 [M2a]"
```

---

## Verification(プラン全体)

- バックエンド: presets ローダ(7件)+ compose v2 ユニット(18件)+ 5プリセットスナップショット(DoD)+
  ルーター oneshot(compose 4件 / presets 2件)
- フロント: store(weight/model/replaceSlot)/ slotRouting(seeds)/ compose フック v2 / セレクタ /
  SlotBoard 15セクション / 重みポップオーバー / PreviewPane(ネガ+パラメータ)
- e2e: builder-flow v2 追随 + preset-switch 追加(計6件)。pipeline: validate_seeds slots 対応
- 手動確認: 実カタログ + 実 seeds で compose(エイリアス正準化・重み・ネガ)を curl 検証(Task 18)

## 実行メモ(SDD 向け)

- 実装サブエージェントのモデル: 定型転記タスク(2, 3, 9, 10, 11)は haiku、
  統合・改修が絡むタスク(1, 4, 5, 6, 7, 8, 12, 13, 14, 15, 16, 17, 18)は sonnet を推奨
- **Task 5 は compose.rs の全面改修**。M1c の意味論(per_tag 差分コスト・実体テキスト計数)を
  壊さないことが最重要。既知ベクタ(smile=1 等)は M1c の tokens.rs テストに固定済み
- Task 5 は compose.rs と routers/compose.rs を同時に v2 化する(stub・テスト無効化はしない)。
  Task 8 は negative 契約の特性テスト追加のみ(Red フェーズなし)
- e2e はタスク5〜16 の間 RED(API v2 非互換)。per-task 検証では実行せず、Task 17 で復旧
- Task 15 で SlotSection のタグ名が button 化されるため、SlotBoard/既存テストのセレクタ調整が
  必要になったら「変更内容と理由」をレポートに記録すること
- 期待値(トークン数)が絡むテストで失敗した場合は期待値を書き換えず実装を疑い、
  解決しなければ BLOCKED でエスカレーション(M1c と同じ規律)
