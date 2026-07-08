# M3b 画風デザイナー+LoRA 最小形+バジェットバー 実装プラン

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 画風デザイナー(アーティスト検索+効き予測バッジ・年代/メディアタグ・重みブレンド)、LoRA 最小形(user.sqlite v2・別レーン `lora_suffix`・lora-overload 警告)、バジェットバー(per_tag.axis によるスロット別色分け+75/150 マーカー)を実装し M3 を完成させる。

**Architecture:** seeds/styles 3 ファイルを起動時ロード(StyleSeeds)。LoRA はタグと別レーン — compose リクエストの `loras[]` からルーターが `lora_suffix` を組み立て、トークン計数に一切影響しない。user.sqlite は schema_version を読む段階的マイグレーションを初導入。バジェットバーは `per_tag` への `axis` 追加(ordered_entries 由来)で実現。

**Tech Stack:** 既存スタックのみ(新規依存なし)

**重要度: S**(user.sqlite スキーマ変更 v1→v2 + compose API 拡張)→ codex チェック必須

**ブランチ:** `feat/m3b-style-designer`(main から作成)

**上位仕様:** `docs/superpowers/specs/2026-07-08-m3-design.md` §6-§10 + M3a 送り Tidy First(台帳)

## Global Constraints

1. **辞書は実カタログ突合済みの確定値をバイト単位転記**(07_data_rules)。media.yaml は post 500 以上の実在タグのみ(M3a と同じ低頻度除外基準)で **validate_seeds の突合対象**。**突合除外と unknown-tag 免除は styles/year.yaml の 6 語(newest/recent/mid/early/oldest/very awa)のみ**(カタログ非実在の学習メタタグ)
2. **LoRA はトークン計数に影響しない構造を保証**: `lora_suffix` は ComposeResponse(ルーター層)で付加し、`prompt`/`tokens` に混ぜない。M1c/M2a のトークン計数意味論(per_tag=prefix 差分、sum=total)は不変
3. **per_tag への `axis` 追加はフィールド追加のみ**(tag/count の値・順序は不変)。insta スナップショット(compose 5+validate 1)は**差分が axis 追加のみであることを目視確認して**受理する
4. **user.sqlite マイグレーション**: `meta.schema_version` を読んで v1→v2 を適用。**既存 v1 DB のデータ(recipes)は保持**(テストで実証)。ALTER TABLE はバージョンガード下でのみ実行(非冪等のため)
5. 閾値・辞書は seeds 側(artist_bands.yaml の 500/100、lora-overload.yaml の 1.5)。ハードコード禁止
6. **e2e / コンポーネントテストのボタンクエリはコンテナスコープ必須**(M3a 申し送り: 軸チップ「画風」とボタン名「🎨 画風デザイナー」の部分一致衝突を防ぐ。`page.getByTestId("slot-style").getByRole(...)` / `within(...)` を使う)
7. clippy pedantic -D warnings・`#[allow]` 禁止・unwrap はテストのみ・テスト名日本語・1 論理変更 1 コミット(summary 50 字以内)・oxlint は既存許容 warning を増やさない(M3b 完了時に 0 件へ)
8. e2e 既存 8 本を回帰させない。専用ポート 8801/5874、user.sqlite は一時パス(既存 config)
9. サーバー状態を zustand に置かない(登録済み LoRA 一覧は TanStack Query。slotStore の `loras` は「選択中」の UI 状態)
10. 外部資産の実パス・知見メモのファイル名をコミット対象に書かない

## File Structure

```
seeds/styles/{media,year,artist_bands}.yaml     新規 — Task 3
seeds/rules/lora-overload.yaml                  新規 — Task 7
backend/src/services/validate_checks.rs         新規(check 群の分離)— Task 1
backend/src/services/styles.rs                  新規: StyleSeeds ローダ — Task 3
backend/src/services/{user_db,recipes}.rs       変更: v2 マイグレーション/loras — Task 4-5
backend/src/services/loras.rs                   新規: LoRA CRUD — Task 4
backend/src/routers/loras.rs                    新規 — Task 5
backend/src/services/{tag_text,compose,validate,rules}.rs  変更 — Task 1,6,7
backend/src/routers/{compose,presets}.rs        変更 — Task 3,7
backend/src/{state,main,test_support}.rs        変更 — Task 3,4
pipeline/build_catalog.py                       変更: year.yaml 除外 — Task 3
frontend/src/components/ExpressionDesigner.tsx  変更: サブコンポーネント分割 — Task 2
frontend/src/types/{styles,loras}.ts            新規 — Task 8
frontend/src/hooks/api/{styles,loras}.ts        新規 — Task 8
frontend/src/stores/slotStore.ts                変更: loras — Task 8
frontend/src/hooks/api/compose.ts               変更: v2.2 — Task 8
frontend/src/components/BudgetBar.tsx           新規 — Task 9
frontend/src/components/PreviewPane.tsx         変更: バー+lora_suffix — Task 9
frontend/src/components/StyleDesigner.tsx       新規 — Task 10
frontend/src/components/{SlotBoard,RecipeControls,RecipeListModal,ImportModal}.tsx  変更 — Task 8,10
e2e/tests/style-designer.test.ts                新規 — Task 11
Task 12: 最終検証 + spec-architecture/CLAUDE.md
```

---

### Task 1: [Tidy First] validate.rs の check 群分離 + groups id 重複テスト

M3a 送り。validate.rs は非テスト実効 477 行で、Task 7 の lora-overload 追加により 500 行目安を超えるため先に分割する(**refactor、挙動不変** — スナップショット無変更で PASS)。

**Files:**
- Create: `backend/src/services/validate_checks.rs`
- Modify: `backend/src/services/validate.rs` / `backend/src/services/mod.rs`(`pub(crate) mod validate_checks;` を追加)
- Modify: `backend/src/services/expressions.rs`(groups id 重複テスト 1 件)

- [ ] **Step 1: check 群を validate_checks.rs へ移設(refactor コミット)**

`backend/src/services/validate_checks.rs` を新規作成し、validate.rs から **check_* 関数 12 本と補助関数(`escalate_for_profile` / `target` / `word_contains`)をそのままの実装で**移動する。可視性は `pub(crate)`。validate.rs 側:

- 冒頭に `use crate::services::validate_checks::*;` を追加し、`validate()`・型定義(Warning/Fix/Profile/ValidateContext/severity_rank)・テストを残す
- validate_checks.rs は `use crate::services::validate::{Fix, ReplacementTag, ValidateContext, Warning, WarningTarget};` 等で逆参照(型は validate.rs が持つ — 循環しない)
- `services/mod.rs` に `pub(crate) mod validate_checks;` を追加(外部公開しない)

注意: `escalate_for_profile` が `Profile::is_truncating`(private メソッド)を呼ぶため、`is_truncating` を `pub(crate)` に昇格する。テストは validate.rs に残したまま全 GREEN であること。

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS(.snap 変更なし)

```bash
git add backend/src/services/validate.rs backend/src/services/validate_checks.rs backend/src/services/mod.rs
git commit -m "refactor(validate): check群をvalidate_checksへ分離 [M3b]"
```

- [ ] **Step 2: groups id 重複のローダテストを追加(test コミット)**

expressions.rs のテストに追加(既存の破損系と同型):

```rust
    #[test]
    fn グループidが重複するとエラー() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(seeds_dir().join("presets.yaml"), dir.path().join("presets.yaml")).unwrap();
        std::fs::copy(seeds_dir().join("links.yaml"), dir.path().join("links.yaml")).unwrap();
        std::fs::write(
            dir.path().join("parts.yaml"),
            "groups:\n  - { id: eyes, label: a, tags: [smile] }\n  - { id: eyes, label: b, tags: [frown] }\n",
        )
        .unwrap();
        let err = ExpressionSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::DuplicateId(id) if id == "eyes"));
    }
```

(`seeds_dir()` ヘルパが無ければ既存テストの実 seeds パス取得と同じ式を使う)

Run: `cd backend && cargo test expressions`
Expected: PASS

```bash
git add backend/src/services/expressions.rs
git commit -m "test(designer): グループid重複のローダテスト追加 [M3b]"
```

---

### Task 2: [Tidy First] ExpressionDesigner 分割 + e2e u フラグ + コメント精度

M3a 送り 3 件。**3 論理変更 = 3 コミット**。

**Files:**
- Modify: `frontend/src/components/ExpressionDesigner.tsx` / `e2e/tests/expression-designer.test.ts` / `frontend/src/utils/expressionDraft.ts`

- [ ] **Step 1: ExpressionDesigner のサブコンポーネント分割(refactor)**

`max-lines-per-function`(213/200 行)解消のため、同一ファイル内のプライベートコンポーネントへ分割する(SlotBoard の `NegativeInput`・RecipeControls の `RecipeSaveModal` と同じ前例。**ファイル分割はしない** — 1 コンポーネント 1 ファイル規約の「公開コンポーネント」単位を維持):

- `DesignerLeftPane`(props: `{ seeds, draft, emotion, onEmotion, onPreset, onPart }`)— 感情グリッド+プリセットカード+パーツ 8 グループ
- `DesignerRightPane`(props: `{ seeds, draft, tags, suggestions, guards, onStrength, onAddExtra }`)— 構成中チップ+強度+連動+ガード

親 `ExpressionDesigner` はデータ取得・draft 状態・適用フッター・モーダルシェルのみ(~80 行)。**JSX の描画結果・テスト・セレクタは一切変えない**(既存テスト 6 件+e2e が無修正 GREEN であることが受け入れ条件)。

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS、**max-lines-per-function warning が消えること**

```bash
git add frontend/src/components/ExpressionDesigner.tsx
git commit -m "refactor(designer): 左右ペインをサブコンポーネントへ分割 [M3b]"
```

- [ ] **Step 2: e2e の u フラグ(refactor)**

expression-designer.test.ts の `/^喜び/` → `/^喜び/u`。

Run: `npx oxlint frontend/ e2e/` → **warning 0 件**。e2e の再実行は Task 11 でまとめて行う(正規表現の u フラグは挙動同一)。

```bash
git add e2e/tests/expression-designer.test.ts
git commit -m "refactor(test): e2e正規表現にuフラグ付与(oxlint) [M3b]"
```

- [ ] **Step 3: draftFromSlot のコメント精度(docs 相当の refactor)**

expressionDraft.ts のコメント「(0.5〜1.5 = スライダー範囲)のときだけ strength に復元し」を実装どおりに修正:

```
// weight は全タグ一様のときだけ strength に復元し(範囲検査はしない — スライダー外の値は
// range input 表示上 clamp されるが、未操作なら適用時にそのまま保持される)、
// 非一様の場合は strength=1 とする(適用時に全体強度へ統一される仕様)
```

Run: `cd frontend && npm test` → PASS

```bash
git add frontend/src/utils/expressionDraft.ts
git commit -m "refactor(designer): draftFromSlotのコメントを実装に整合 [M3b]"
```

補足(見送りの記録): guardMessages の非正準 extras 問題は**見送り**(フロントに正準化基盤がなく、適用後の validate が正で発火するため。中途半端な近似は害)。

---

### Task 3: seeds/styles 3 ファイル + StyleSeeds ローダ + 配信 API + unknown-tag 免除

**Files:**
- Create: `seeds/styles/media.yaml` / `year.yaml` / `artist_bands.yaml`
- Create: `backend/src/services/styles.rs`
- Modify: `backend/src/services/mod.rs` / `backend/src/routers/presets.rs` / `backend/src/{state,main,test_support}.rs`
- Modify: `backend/src/services/validate.rs` または `validate_checks.rs`(unknown-tag 免除)
- Modify: `pipeline/build_catalog.py` + テスト(year.yaml 除外)

**Interfaces:**
- `styles::{StyleSeeds { media: Vec<String>, year: Vec<String>, bands: ArtistBands }, ArtistBands { strong: i64, moderate: i64 }}`。`StyleSeeds::load(dir) -> Result<Self, PresetError>`(media/year は `tags:` スキーマ、bands は `bands: {strong, moderate}`。欠落=Io、strong <= moderate は InvalidValue)
- API: `GET /api/seeds/styles` → `{media, year, bands: {strong, moderate}}`
- `AppState.styles: Arc<StyleSeeds>`。`ValidateContext` に `styles: &'a StyleSeeds` を追加し、unknown-tag の免除集合に `styles.year` を chain(**media は実在タグのため免除不要**)

- [ ] **Step 1: 辞書 3 ファイル(バイト単位転記。全語 実カタログ突合済み 2026-07-08、500 post 未満は除外済み)**

`seeds/styles/media.yaml`:

```yaml
# メディア/スタイルタグ辞書(M3 設計 §6)。実カタログで存在確認済み・500 post 以上のみ
# (2000s (style)/oil painting (medium)/cel shading/impressionism 等の低頻度語は除外し
#  ドッグフーディング後に再評価)
tags:
  - watercolor (medium)
  - anime screencap
  - flat color
  - sketch
  - traditional media
  - monochrome
  - greyscale
  - lineart
  - pixel art
  - retro artstyle
  - 1990s (style)
  - marker (medium)
  - realistic
  - photorealistic
  - pastel colors
  - limited palette
```

`seeds/styles/year.yaml`:

```yaml
# 年代タグ(M3 設計 §6)。Danbooru タグではなく Illustrious/NoobAI の学習メタタグのため
# カタログに存在しない — validate_seeds の突合対象外・unknown-tag の免除対象(rating と同じ扱い)
tags:
  - newest
  - recent
  - mid
  - early
  - oldest
  - very awa
```

`seeds/styles/artist_bands.yaml`:

```yaml
# 効き予測バッジの閾値(M3 設計 §6。実カタログ分布: >=500 は約1,200作家)
# strong 以上 = ◎ 画風把握済み / moderate 以上 = ○ 機能する / 未満 = △ LoRA 推奨
bands:
  strong: 500
  moderate: 100
```

- [ ] **Step 2: pipeline の year.yaml 除外(RED→GREEN)**

現行 `validate_seeds` は `("expressions", "styles")` を走査するため、**year.yaml の非実在 6 語がエラーになる**。除外を追加:

テスト:

```python
def test_seeds検証はstylesのyearを突合対象外にする(db_with_tags, tmp_path):
    # 年代タグは学習メタタグでカタログ非実在(rating と同じ扱い。M3 設計 §6)
    _write_seed(tmp_path / "styles", "year.yaml", "tags: [newest, very awa]\n")
    _write_seed(tmp_path / "styles", "media.yaml", "tags: [no_such_media_tag]\n")
    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)
    assert any("no_such_media_tag" in e for e in errors)
    assert not any("newest" in e or "very awa" in e for e in errors)
```

実装(expressions/styles ループ内、ファイル走査時に skip):

```python
    for sub in ("expressions", "styles"):
        for yf in sorted((seeds_dir / sub).glob("*.yaml")):
            # styles/year.yaml は学習メタタグ(カタログ非実在)のため突合しない(M3 設計 §6)
            if sub == "styles" and yf.name == "year.yaml":
                continue
```

Run: `cd pipeline && python3 -m pytest tests/ -v` → 全 PASS。
実カタログ突合(必須): `python3 -c "import sqlite3, pathlib, build_catalog; print(build_catalog.validate_seeds(sqlite3.connect('../data/catalog.sqlite'), pathlib.Path('../seeds')))"` → `[]`

- [ ] **Step 3: styles.rs ローダ(RED→GREEN。expressions.rs と同型)**

```rust
//! 画風の静的シード(seeds/styles/*.yaml。M3 設計 §6)
//!
//! - media/year: `tags:` スキーマ。year はカタログ非実在の学習メタタグ(unknown-tag 免除対象)
//! - artist_bands: 効き予測バッジの閾値(strong/moderate)。ハードコード禁止の受け皿

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::services::presets::PresetError;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ArtistBands {
    pub strong: i64,
    pub moderate: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StyleSeeds {
    pub media: Vec<String>,
    pub year: Vec<String>,
    pub bands: ArtistBands,
}

#[derive(Deserialize)]
struct TagFile {
    tags: Vec<String>,
}

#[derive(Deserialize)]
struct BandsFile {
    bands: ArtistBands,
}

impl StyleSeeds {
    pub fn load(dir: &Path) -> Result<Self, PresetError> {
        let read = |name: &str| -> Result<String, PresetError> {
            std::fs::read_to_string(dir.join(name)).map_err(PresetError::Io)
        };
        let parse_tags = |name: &str| -> Result<Vec<String>, PresetError> {
            let f: TagFile = serde_norway::from_str(&read(name)?).map_err(|source| {
                PresetError::Parse {
                    file: name.to_string(),
                    source,
                }
            })?;
            Ok(f.tags)
        };
        let bands_file: BandsFile =
            serde_norway::from_str(&read("artist_bands.yaml")?).map_err(|source| {
                PresetError::Parse {
                    file: "artist_bands.yaml".to_string(),
                    source,
                }
            })?;
        let bands = bands_file.bands;
        // strong は moderate より大きい(バッジ判定の順序が崩れると UI が誤表示になる)
        if bands.strong <= bands.moderate {
            return Err(PresetError::InvalidValue {
                file: "artist_bands.yaml".to_string(),
                detail: format!("strong({}) は moderate({}) より大きいこと", bands.strong, bands.moderate),
            });
        }
        Ok(Self {
            media: parse_tags("media.yaml")?,
            year: parse_tags("year.yaml")?,
            bands,
        })
    }
}
```

テスト: 実 seeds ロード(media 16 語・year 6 語・bands 500/100)/ artist_bands 欠落=Io / strong<=moderate=InvalidValue の 3 件(tempdir + matches!)。

注意: `PresetError::Io` が `#[from] std::io::Error` の場合は `.map_err(PresetError::Io)` でなく `?` で直接伝播できる — 現行 presets.rs の形に合わせること。

- [ ] **Step 4: 配線 + API + unknown-tag 免除(RED→GREEN)**

- state.rs: `pub styles: Arc<StyleSeeds>,`。main.rs: presets と同じ起動エラー方針で `StyleSeeds::load(&cli.seeds.join("styles"))`。test_support: `expect("test style seeds")`
- **`backend/tests/validate_snapshots.rs` の `ValidateContext { … }` はリテラル構築のため、`styles` フィールド追加を同時に反映**(実 seeds の StyleSeeds をロードして渡す。忘れるとビルドが通らない)
- routers/presets.rs: `GET /api/seeds/styles` → `Json(state.styles.as_ref().clone())`。テスト: media 16 件・year に very awa・bands.strong 500
- ValidateContext に `pub styles: &'a StyleSeeds,` を追加し、unknown-tag の exempt へ `.chain(&ctx.styles.year)` を追加(**check_unknown_tag の変更 — validate_checks.rs 側**)。routers/compose.rs の ValidateContext 構築に `styles: &state.styles`。validate.rs テストの `vctx` ヘルパにも static STYLES(実 seeds ロード)を追加
- unknown-tag テスト追加: `#[case::負例_year_tagsシードは除外("very awa", false)]`

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS(既存スナップショット無変更)

- [ ] **Step 5: コミット**

```bash
git add seeds/styles/ backend/src/services/styles.rs backend/src/services/mod.rs backend/src/services/validate.rs backend/src/services/validate_checks.rs backend/src/routers/presets.rs backend/src/routers/compose.rs backend/src/state.rs backend/src/main.rs backend/src/test_support.rs pipeline/
git commit -m "feat(designer): seeds/stylesとStyleSeedsローダ・配信API [M3b]"
```

---

### Task 4: user.sqlite v2 マイグレーション + LoRA CRUD サービス

**Files:**
- Modify: `backend/src/services/user_db.rs`(段階的マイグレーションの初導入)
- Create: `backend/src/services/loras.rs`
- Modify: `backend/src/services/mod.rs`

**Interfaces:**
- `loras::{LoraError(NotFound/EmptyName/Db/UserDb), LoraInput { name, trigger_words, model_weight, clip_weight, memo }, Lora { id, name, trigger_words, model_weight, clip_weight, memo, created_at, updated_at }}` + `create/list/update/delete`(recipes.rs と同型の `&Connection` 関数群)

- [ ] **Step 1: マイグレーションの RED→GREEN(user_db.rs)**

テスト(user_db.rs に新設 — 従来 recipes 経由の間接検証だったが v2 からは直接テストする):

```rust
#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn version(conn: &Connection) -> String {
        conn.query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn 新規DBはv2で作成されlorasとloras_json列を持つ() {
        let dir = tempfile::tempdir().unwrap();
        let db = UserDb::init(dir.path().join("user.sqlite")).unwrap();
        let conn = db.open().unwrap();
        assert_eq!(version(&conn), "2");
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM loras", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
        // recipes.loras_json 列が存在し既定 '[]'
        conn.execute(
            "INSERT INTO recipes(name, model, slots_json, created_at, updated_at)
             VALUES ('x', 'm', '{}', 't', 't')",
            [],
        )
        .unwrap();
        let loras_json: String = conn
            .query_row("SELECT loras_json FROM recipes WHERE name = 'x'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(loras_json, "[]");
    }

    #[test]
    fn v1のDBはデータを保持したままv2へ移行される() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        // v1 相当の DB を手組みする(M2b 時点のスキーマ)
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE recipes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL,
                   model TEXT NOT NULL, memo TEXT NOT NULL DEFAULT '', slots_json TEXT NOT NULL,
                   created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
                 CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta(key, value) VALUES ('schema_version', '1');
                 INSERT INTO recipes(name, model, slots_json, created_at, updated_at)
                   VALUES ('既存レシピ', 'm', '{}', 't', 't');",
            )
            .unwrap();
        }
        let db = UserDb::init(&path).unwrap();
        let conn = db.open().unwrap();
        assert_eq!(version(&conn), "2");
        let name: String = conn
            .query_row("SELECT name FROM recipes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "既存レシピ");
        let loras_json: String = conn
            .query_row("SELECT loras_json FROM recipes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(loras_json, "[]");
    }

    #[test]
    fn 移行が途中失敗しても中間状態を残さない() {
        // v1 のふりをした DB に「別スキーマの loras」を仕込むと MIGRATE_V2 の
        // CREATE TABLE が失敗する — トランザクションにより version は '1' のまま・
        // recipes 無傷・ALTER 未適用であること(原子性の検証)
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE recipes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL,
                   model TEXT NOT NULL, memo TEXT NOT NULL DEFAULT '', slots_json TEXT NOT NULL,
                   created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
                 CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta(key, value) VALUES ('schema_version', '1');
                 INSERT INTO recipes(name, model, slots_json, created_at, updated_at)
                   VALUES ('無傷であること', 'm', '{}', 't', 't');
                 CREATE TABLE loras (dummy TEXT);",
            )
            .unwrap();
        }
        assert!(UserDb::init(&path).is_err());
        let conn = Connection::open(&path).unwrap();
        assert_eq!(version(&conn), "1");
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM recipes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        // ALTER 未適用(loras_json 列が無い)
        assert!(
            conn.query_row("SELECT loras_json FROM recipes", [], |r| r.get::<_, String>(0))
                .is_err()
        );
    }

    #[test]
    fn 未知のschema_versionはエラーになる() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta(key, value) VALUES ('schema_version', '9');",
            )
            .unwrap();
        }
        assert!(matches!(
            UserDb::init(&path).unwrap_err(),
            UserDbError::UnsupportedVersion(v) if v == "9"
        ));
    }

    #[test]
    fn initは再実行しても冪等でデータを保持する() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.sqlite");
        UserDb::init(&path).unwrap();
        let db = UserDb::init(&path).unwrap(); // 2回目(v2→v2)
        let conn = db.open().unwrap();
        assert_eq!(version(&conn), "2");
    }
}
```

実装 — SCHEMA を SCHEMA_V1 に改名し、v2 マイグレーションを追加:

```rust
/// スキーマ v1(M2b で凍結)。冪等(IF NOT EXISTS / ON CONFLICT DO NOTHING)
const SCHEMA_V1: &str = "\
CREATE TABLE IF NOT EXISTS recipes ( ...既存のまま... );
CREATE TABLE IF NOT EXISTS meta ( ...既存のまま... );
INSERT INTO meta(key, value) VALUES ('schema_version', '1')
  ON CONFLICT(key) DO NOTHING;
";

/// v1 → v2(M3b: LoRA 登録 + レシピへの loras_json 追加)。
/// ALTER TABLE は非冪等のため schema_version のガード下でのみ実行し、
/// **BEGIN IMMEDIATE〜COMMIT で原子適用**する(途中失敗で「loras はあるが version=1」の
/// 中間状態が残ると次回 init の CREATE TABLE が失敗して起動不能になるため)
const MIGRATE_V2: &str = "\
BEGIN IMMEDIATE;
CREATE TABLE loras (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  trigger_words TEXT NOT NULL DEFAULT '',
  model_weight REAL NOT NULL,
  clip_weight REAL NOT NULL,
  memo TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
ALTER TABLE recipes ADD COLUMN loras_json TEXT NOT NULL DEFAULT '[]';
UPDATE meta SET value = '2' WHERE key = 'schema_version';
COMMIT;
";
```

`UserDbError` に新バリアント
`#[error("未対応の schema_version: {0}(新しいアプリで作成された DB の可能性)")] UnsupportedVersion(String)`
を追加する。`init()` は `SCHEMA_V1` 適用後に version を読み、`"1"` なら `MIGRATE_V2` を適用、
`"2"` 以外の未知値は `UnsupportedVersion` で失敗させる:

```rust
        let conn = db.open()?;
        conn.execute_batch(SCHEMA_V1).map_err(UserDbError::Schema)?;
        // schema_version を読んで段階的に適用する(将来の v3 も同じ形で足す)
        let version: String = conn
            .query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get(0))
            .map_err(UserDbError::Schema)?;
        if version == "1" {
            conn.execute_batch(MIGRATE_V2).map_err(UserDbError::Schema)?;
        } else if version != "2" {
            // 未知の schema_version(将来版・破損値)を成功扱いすると後続 CRUD が壊れる
            return Err(UserDbError::UnsupportedVersion(version));
        }
        Ok(db)
```

- [ ] **Step 2: loras.rs の RED→GREEN(recipes.rs と同型)**

```rust
//! LoRA 登録の CRUD(user.sqlite v2。M3 設計 §7)
//!
//! - LoRA はタグと別レーン(直列化は compose の lora_suffix、トークン計数外)
//! - trigger_words はカンマ区切りタグ列(デザイナーが「タグとして投入」する際に分解)

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::services::user_db::UserDbError;

#[derive(Debug, thiserror::Error)]
pub enum LoraError {
    #[error("LoRA が見つかりません: {0}")]
    NotFound(i64),
    #[error("LoRA 名が空です")]
    EmptyName,
    #[error("LoRA 名に使用できない文字があります(: < >): {0}")]
    InvalidName(String),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
    #[error(transparent)]
    UserDb(#[from] UserDbError),
}

#[derive(Debug, Deserialize)]
pub struct LoraInput {
    pub name: String,
    #[serde(default)]
    pub trigger_words: String,
    pub model_weight: f64,
    pub clip_weight: f64,
    #[serde(default)]
    pub memo: String,
}

#[derive(Debug, Serialize)]
pub struct Lora {
    pub id: i64,
    pub name: String,
    pub trigger_words: String,
    pub model_weight: f64,
    pub clip_weight: f64,
    pub memo: String,
    pub created_at: String,
    pub updated_at: String,
}

pub fn create(conn: &Connection, input: &LoraInput) -> Result<Lora, LoraError> {
    validate_input(input)?;
    conn.execute(
        "INSERT INTO loras(name, trigger_words, model_weight, clip_weight, memo, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5,
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
        params![input.name, input.trigger_words, input.model_weight, input.clip_weight, input.memo],
    )?;
    get(conn, conn.last_insert_rowid())
}

pub fn list(conn: &Connection) -> Result<Vec<Lora>, LoraError> {
    let mut stmt = conn.prepare(
        "SELECT id, name, trigger_words, model_weight, clip_weight, memo, created_at, updated_at
         FROM loras ORDER BY updated_at DESC, id DESC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Lora {
                id: r.get(0)?,
                name: r.get(1)?,
                trigger_words: r.get(2)?,
                model_weight: r.get(3)?,
                clip_weight: r.get(4)?,
                memo: r.get(5)?,
                created_at: r.get(6)?,
                updated_at: r.get(7)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn get(conn: &Connection, id: i64) -> Result<Lora, LoraError> {
    let row = conn
        .query_row(
            "SELECT id, name, trigger_words, model_weight, clip_weight, memo, created_at, updated_at
             FROM loras WHERE id = ?1",
            [id],
            |r| {
                Ok(Lora {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    trigger_words: r.get(2)?,
                    model_weight: r.get(3)?,
                    clip_weight: r.get(4)?,
                    memo: r.get(5)?,
                    created_at: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            },
        )
        .optional()?;
    row.ok_or(LoraError::NotFound(id))
}

pub fn update(conn: &Connection, id: i64, input: &LoraInput) -> Result<Lora, LoraError> {
    validate_input(input)?;
    let n = conn.execute(
        "UPDATE loras SET name = ?1, trigger_words = ?2, model_weight = ?3, clip_weight = ?4,
             memo = ?5, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?6",
        params![input.name, input.trigger_words, input.model_weight, input.clip_weight, input.memo, id],
    )?;
    if n == 0 {
        return Err(LoraError::NotFound(id));
    }
    get(conn, id)
}

pub fn delete(conn: &Connection, id: i64) -> Result<(), LoraError> {
    let n = conn.execute("DELETE FROM loras WHERE id = ?1", [id])?;
    if n == 0 {
        return Err(LoraError::NotFound(id));
    }
    Ok(())
}

fn validate_input(input: &LoraInput) -> Result<(), LoraError> {
    if input.name.trim().is_empty() {
        return Err(LoraError::EmptyName);
    }
    // <lora:name:mw:cw> 構文を壊す文字を登録段階で弾く(compose 側は登録経由が正規経路)
    if input.name.contains([':', '<', '>']) {
        return Err(LoraError::InvalidName(input.name.clone()));
    }
    Ok(())
}
```

テスト(recipes.rs のテストと同型): 登録して取得 / 一覧順 / 更新 / 削除→NotFound / 空名前 / **禁止文字入り名前→InvalidName**。ルーターでは EmptyName/InvalidName とも 400 invalid-lora。
`services/mod.rs` に `pub mod loras;`。

- [ ] **Step 3: 確認とコミット**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`

```bash
git add backend/src/services/user_db.rs backend/src/services/loras.rs backend/src/services/mod.rs
git commit -m "feat(loras): user.sqlite v2移行とLoRA CRUD [M3b]"
```

---

### Task 5: /api/loras ルーター + レシピの loras 永続化

**Files:**
- Create: `backend/src/routers/loras.rs`
- Modify: `backend/src/routers/mod.rs` / `backend/src/bootstrap.rs`
- Modify: `backend/src/services/recipes.rs` / `backend/src/services/compose.rs`(LoraIn 型)/ `backend/src/routers/recipes.rs`(テスト追記のみ)

**Interfaces:**
- `compose::LoraIn { name: String, model_weight: f64, clip_weight: f64 }`(Serialize+Deserialize — compose リクエスト・レシピ保存で共用。**compose.rs に置く**のは Task 7 の compose v2.2 が主利用者のため)
- API: `POST/GET /api/loras`、`PUT/DELETE /api/loras/{id}`。エラー: 404 `lora-not-found` / 400 `invalid-lora` / 500 `lora-error`(DELETE 成功 204)
- `RecipeInput` に `#[serde(default)] loras: Vec<LoraIn>` / `Recipe` に `loras: serde_json::Value`。create/update が `loras_json` へ保存、get が読む、duplicate が引き継ぐ

- [ ] **Step 1: compose.rs に LoraIn を追加(型のみ)**

```rust
/// compose リクエスト・レシピ保存で共用する LoRA 参照(登録エンティティは services/loras)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoraIn {
    pub name: String,
    pub model_weight: f64,
    pub clip_weight: f64,
}
```

- [ ] **Step 2: recipes.rs の loras 対応(RED→GREEN)**

- `RecipeInput` に `#[serde(default)] pub loras: Vec<LoraIn>,`(use に LoraIn 追加)
- `Recipe` に `pub loras: serde_json::Value,`
- create/update: `let loras_json = serde_json::to_string(&input.loras)?;` を slots_json と同様に INSERT/UPDATE(列リストに loras_json 追加)
- get: SELECT に loras_json を加え `serde_json::from_str` で復元
- duplicate: **INSERT 側と SELECT 側の両方の列リスト**に loras_json を追加(片方だけだと列数不一致エラー/コピー漏れ)
- テスト追加: loras 付き保存→取得で復元 / 省略時は `[]` / duplicate で引き継ぎ

routers/recipes.rs のテストに 1 件: loras 付き POST → GET のレスポンス `json["loras"][0]["name"]` 一致。

- [ ] **Step 3: routers/loras.rs(recipes ルーターの run_blocking パターンを踏襲)**

ルート: `/loras`(post/get)、`/loras/{id}`(put/delete)。エラーマッピング関数 `lora_error`(NotFound→404 lora-not-found / EmptyName→400 invalid-lora / 他→500 lora-error)。DELETE は 204 専用ハンドラ。HTTP テスト(1 app に CRUD 一連+空名前 400+不存在 404 — recipes ルーターテストの send ヘルパと同型)。
`routers/mod.rs` + bootstrap.rs に登録。

- [ ] **Step 4: 確認とコミット**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`

```bash
git add backend/src/routers/loras.rs backend/src/routers/mod.rs backend/src/bootstrap.rs backend/src/services/recipes.rs backend/src/services/compose.rs backend/src/routers/recipes.rs
git commit -m "feat(loras): CRUD APIとレシピへのloras永続化 [M3b]"
```

---

### Task 6: per_tag への axis 追加(バジェットバー基盤)

**Files:**
- Modify: `backend/src/services/tag_text.rs`(PerTag + count_tag_sequence)/ `backend/src/services/compose.rs`(呼び出し)/ `backend/src/services/validate.rs`(テストヘルパ追随)
- スナップショット差分更新(compose 5 + validate 1)

- [ ] **Step 1: RED→GREEN**

tag_text.rs:

```rust
#[derive(Debug, Serialize)]
pub struct PerTag {
    pub tag: String,
    /// 由来スロット軸(quality 注入分は "quality"。バジェットバーの色分けに使う — M3 設計 §8)
    pub axis: String,
    pub count: usize,
}

/// タグ列を実体テキストとして計数する(`per_tag` は prefix 差分コスト。M1c の意味論)。
/// entries は (name, axis) — 順序は直列化順(ordered_entries)と同一が契約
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
    ...(total/chunks は既存のまま)
}
```

compose.rs serialize_board: `count_tag_sequence(ordered.iter().map(|e| (e.name, e.axis)))`。
tag_text/compose のテストで per_tag を触る箇所に axis を追随(値のアサーションは名前・count 不変)。
validate.rs の `synthetic_output` ヘルパ: 実出力から `(tag, axis)` を clone して counts と zip(構造は既存のまま、axis フィールドを追加コピー)。

- [ ] **Step 2: スナップショット差分更新(慎重に)**

Run: `cd backend && cargo test`
Expected: compose_snapshots 5 件 + validate_snapshots 1 件が pending になる。**diff を目視し、変更が per_tag への `"axis": "…"` 追加のみ(tag/count/順序/他フィールド不変)であることを確認してから受理**(`cargo insta accept` が無い環境では .snap.new の内容確認→mv 後、ヘッダの assertion_line 行を削除 — M2b Task 9 の教訓)。

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS

- [ ] **Step 3: コミット**

```bash
git add backend/src/services/ backend/tests/snapshots/
git commit -m "feat(compose): per_tagにaxisを追加(バジェットバー基盤) [M3b]"
```

---

### Task 7: compose v2.2(loras 入力・lora_suffix・lora-overload ルール)

**Files:**
- Create: `seeds/rules/lora-overload.yaml`
- Modify: `backend/src/services/rules.rs`(RULE_FILES 14 + WeightSumRule)/ `backend/src/services/{compose,validate}.rs` + `validate_checks.rs` / `backend/src/routers/compose.rs`

**Interfaces:**
- リクエスト v2.2: `{model, profile?, slots, loras?: [{name, model_weight, clip_weight}]}`
- レスポンス: ComposeResponse に `lora_suffix: String` 追加(ルーター層。`<lora:name:0.7:0.4>` を空白連結、空なら ""。**prompt/tokens には含めない**)
- `compose::lora_suffix(loras: &[LoraIn]) -> String`(純粋関数。重みは常時表示・最大 2 桁末尾 0 除去 — `format_lora_weight`)
- `rules::WeightSumRule { severity, max_total: f64 }` / `RuleSet.lora_overload`
- `ValidateContext` に `loras: &'a [LoraIn]` 追加。`check_lora_overload`: Σmodel_weight > max_total → warning(targets 空・fix なし。message に合計値と上限)

- [ ] **Step 1: lora-overload.yaml(バイト単位転記)**

```yaml
# LoRA の model 側 strength 合計 > 1.5 は Deep Fried の恐れ(知見 §7.1。M3 設計 §7)
rule: lora-overload
severity: warning
params:
  max_total: 1.5
```

- [ ] **Step 2: rules.rs 拡張(RED→GREEN)**

`RULE_FILES` を 14 件に(+モジュール doc 件数更新)。`WeightSumRule { severity, max_total }` + `WeightSumParams { max_total: f64 }` を追加し `lora_overload` フィールドをロード。テスト: 実 seeds ロードのアサーションに `max_total 1.5` 追加。

- [ ] **Step 3: compose.rs の lora_suffix(RED→GREEN)**

```rust
/// LoRA 参照列を A1111 記法へ直列化する(`<lora:name:model:clip>` を空白連結)。
/// プロンプト本文・トークン計数とは独立の別レーン(M3 設計 §7)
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

/// LoRA の重み表示(常時表示。最大 2 桁・末尾 0 除去 — format_weight と同じ整形規則)
fn format_lora_weight(w: f64) -> String {
    let s = format!("{w:.2}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() { "0".to_string() } else { trimmed.to_string() }
}
```

テスト: `lora_suffix(&[{HS-Rhapsodic,0.7,0.4}])` == `"<lora:HS-Rhapsodic:0.7:0.4>"` / 2 件連結 / 空→"" / 1.0 → `"1"` 表示(`<lora:x:1:1>`)。

- [ ] **Step 4: validate の lora-overload(RED→GREEN)**

- `ValidateContext` に `pub loras: &'a [LoraIn],` 追加(validate.rs。use に compose::LoraIn)
- validate_checks.rs に `check_lora_overload`(呼び出しは check_neg_overload の後):

```rust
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
```

- rstest: 正例(0.8+0.8=1.6)/ 負例(0.7+0.8=1.5 ちょうど)/ 負例(loras 空)。vctx ヘルパに loras: &[] 既定+ケース用に構築
- **validate_snapshots.rs の ValidateContext リテラルにも `loras: &[]` を追加**(Task 3 の styles と同様の波及)
- routers/compose.rs: リクエストに `#[serde(default)] loras: Vec<LoraIn>`、ComposeResponse に `lora_suffix`(`compose::lora_suffix(&req.loras)`)、ValidateContext に `loras: &req.loras`。HTTP テスト: loras 付きで lora_suffix が返る+1.6 合計で lora-overload が warnings に載る+loras 省略で lora_suffix==""
- **routers/presets.rs の `GET /api/seeds/styles` に guards を同梱**(expressions と同じ単一ソースパターン。フロントの合計/上限表示用 — ハードコード禁止の決着):
  レスポンスを `{media, year, bands, guards: {lora_max_total: state.rules.lora_overload.max_total}}` へ拡張(serde_json::json!)。テスト期待値に guards 追加

- [ ] **Step 5: 確認とコミット**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS。**スナップショット無変更**(ComposeResponse は flatten 外への追加、代表ボードは loras なし)

```bash
git add seeds/rules/lora-overload.yaml backend/src/services/ backend/src/routers/compose.rs
git commit -m "feat(compose): loras入力とlora_suffix・lora-overload警告 [M3b]"
```

---

### Task 8: フロント基盤(型・hooks・slotStore.loras・compose v2.2・レシピ追随)

**Files:**
- Create: `frontend/src/types/loras.ts` / `frontend/src/types/styles.ts` / `frontend/src/hooks/api/styles.ts` / `frontend/src/hooks/api/loras.ts`
- Modify: `frontend/src/stores/slotStore.ts` / `frontend/src/hooks/api/compose.ts` / **`frontend/src/types/recipes.ts`(`Recipe.loras?: LoraRef[]` / `RecipeInput.loras: LoraRef[]` を追加 — 忘れると typecheck 失敗)** / `frontend/src/components/{PreviewPane,RecipeControls,RecipeListModal,ImportModal}.tsx`(呼び出し追随のみ)+ 対応テスト

**Interfaces:**
- `types/loras.ts`: `LoraRef { name: string; model_weight: number; clip_weight: number }` / `Lora extends LoraRef { id: number; trigger_words: string; memo: string; created_at: string; updated_at: string }` / `LoraInput { name; trigger_words; model_weight; clip_weight; memo }`
- `types/styles.ts`: `StyleSeeds { media: string[]; year: string[]; bands: { strong: number; moderate: number }; guards: { lora_max_total: number } }`(guards は Task 7 で API に追加 — Task 8 のテストスタブは guards 込みで書く)
- `hooks/api/styles.ts`: `styleSeedsOptions()`(staleTime Infinity、expressions.ts と同型)
- `hooks/api/loras.ts`: `lorasListOptions()`(queryKey `["loras"]`)/ `createLora(input)` / `updateLora(id, input)` / `deleteLora(id)`(recipes.ts と同型)
- slotStore: `loras: LoraRef[]` / `setLoras(loras: LoraRef[])`。**recipeSnapshot(modelId, slots, loras)** に拡張(dirty 判定へ loras を含める)。`resetRecipeMeta` はメタのみ(loras は content — ImportModal 側で `setLoras([])`)
- compose hook: `composeOptions(model, payload, profile, loras)`(queryKey に loras)、body `{model, profile, slots, loras}`。`ComposeResult` に `lora_suffix: string`、`per_tag` に `axis: string`

- [ ] **Step 1: 型と hooks(4 ファイル新規 — 各既存同型ファイルのパターンを踏襲)**

- [ ] **Step 2: slotStore の RED→GREEN**

追加:

```ts
  loras: [],
  setLoras: (loras) => set({ loras }),
```

`recipeSnapshot` を 3 引数に変更(**既存呼び出し全部を追随**: markSaved 内・RecipeControls の isDirty・slotStore.test.ts):

```ts
export function recipeSnapshot(
  modelId: string | null,
  slots: Record<SlotAxis, SlotTag[]>,
  loras: LoraRef[],
): string {
  return JSON.stringify({ modelId, slots, loras });
}
```

テスト: setLoras 反映 / markSaved 後に setLoras で dirty になる(snapshot 不一致)/ **store を setState する全テストファイル(slotStore/RecipeControls/RecipeListModal/PreviewPane/StyleDesigner)の beforeEach に `loras: []` を追加**(状態リーク防止)。

- [ ] **Step 3: compose hook v2.2 + PreviewPane 呼び出し追随**

fetchCompose body に loras、composeOptions 第 4 引数、queryKey `["compose", model, profile, payload, loras]`。
**LoRA のみ(スロット空)でも compose を呼ぶ**(§7 別レーン契約 — lora_suffix と lora-overload を出すため):
`enabled: model !== null && (Object.keys(payload).length > 0 || loras.length > 0)`。
PreviewPane: `const loras = useSlotStore((s) => s.loras);` + `composeOptions(modelId, debouncedPayload, profile, loras)`(**UI 表示は Task 9**)。既存テスト(compose.test.ts / PreviewPane.test.tsx の COMPOSE_RESULT)に `lora_suffix: ""` と per_tag の `axis` を追随。テスト追加: loras のみで enabled になる。

- [ ] **Step 4: レシピ・インポート追随(RED→GREEN)**

- RecipeControls: 保存 input に `loras: useSlotStore の loras`、isDirty は新 snapshot。**`hasContent` も `|| loras.length > 0` に拡張**(LoRA のみの新規ボードが未保存表示になるように)
- RecipeListModal 開く: `setLoras((recipe.loras ?? []) as LoraRef[])` を **markSaved より前**に呼ぶ(markSaved は現ストア状態から snapshot を作るため、後だと開いた瞬間 dirty になる)。順序: setModel → setSlots → setLoras → markSaved。古いレシピは loras 欠落あり得るため ?? []
- ImportModal onSuccess: `setLoras([])` を追加(取り込み = 新規扱いの一部)
- テスト: 保存 body に loras / 開くで loras 復元 / 取り込みで loras クリア

- [ ] **Step 5: 確認とコミット**

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS、warning 0

```bash
git add frontend/src/ frontend/tests/
git commit -m "feat(builder): LoRA/styles型とslotStore.loras・compose v2.2 [M3b]"
```

---

### Task 9: BudgetBar + PreviewPane 統合(lora_suffix 表示)

**Files:**
- Create: `frontend/src/components/BudgetBar.tsx`
- Modify: `frontend/src/components/PreviewPane.tsx` + テスト

- [ ] **Step 1: BudgetBar.tsx(全文)**

```tsx
import type { ComposeResult } from "../hooks/api/compose";

interface BudgetBarProps {
  perTag: ComposeResult["tokens"]["per_tag"];
  total: number;
}

// スロット軸 → 軸カラートークン(index.css の --color-ax-*。命名差分に注意:
// nsfw_act→ax-nsfw / time_weather→ax-time。other はトークンが無いため s3)
const AXIS_BAR: Record<string, string> = {
  subject: "bg-ax-subject",
  character: "bg-ax-character",
  rating: "bg-ax-rating",
  appearance: "bg-ax-appearance",
  expression: "bg-ax-expression",
  attire: "bg-ax-attire",
  activity: "bg-ax-activity",
  nsfw_act: "bg-ax-nsfw",
  framing: "bg-ax-framing",
  location: "bg-ax-location",
  time_weather: "bg-ax-time",
  style: "bg-ax-style",
  quality: "bg-ax-quality",
};

const DOMAIN = 150;

// トークンバジェットバー(M3 設計 §8): per_tag(prefix 差分コスト)をスロット別色で
// 0–150 に積み上げ、75/150 のチャンク境界マーカーを重ねる。150 超過分は右端で切れる
export function BudgetBar({ perTag, total }: BudgetBarProps) {
  return (
    <div className="relative h-3 overflow-hidden rounded bg-s2" data-testid="budget-bar">
      <div className="flex h-full">
        {perTag.map((p, i) => (
          <div
            key={`${p.axis}-${p.tag}-${i}`}
            title={`${p.tag}(${p.axis}) ${p.count}`}
            className={AXIS_BAR[p.axis] ?? "bg-s3"}
            // 幅はトークン数由来のランタイム計算値(frontend-react.md の inline 許容例外)
            style={{ width: `${(Math.min(p.count, DOMAIN) / DOMAIN) * 100}%` }}
          />
        ))}
      </div>
      <div className="absolute inset-y-0 left-1/2 w-px bg-fg/40" title="75" />
      {total > DOMAIN && (
        <div className="absolute inset-y-0 right-0 w-1 bg-error" title="150 超過" />
      )}
    </div>
  );
}
```

- [ ] **Step 2: PreviewPane 統合(RED→GREEN)**

- **isEmpty の判定を loras 込みに変更**: `const isEmpty = Object.keys(debouncedPayload).length === 0 && loras.length === 0;`(LoRA のみでもプレビューが生きる — §7 別レーン契約)
- `const perTag = isEmpty ? [] : (compose.data?.tokens.per_tag ?? []);` と
  `const loraSuffix = isEmpty ? "" : (compose.data?.lora_suffix ?? "");` を追加
- LoRA 込みコピーは `[prompt, loraSuffix].filter(Boolean).join(" ")`(prompt 空の LoRA-only でも余計な空白を作らない)
- `token-total` の `<p>` の直後に `<BudgetBar perTag={perTag} total={total} />`
- ネガティブ節の後(推奨パラメータの前)に LoRA 行(loraSuffix !== "" のときのみ):

```tsx
      {loraSuffix !== "" && (
        <div>
          <div className="flex items-center justify-between">
            <h2 className="text-xs font-bold text-muted">LoRA(トークン計数外)</h2>
            <button
              type="button"
              aria-label="LoRA 込みでコピー"
              onClick={() => copy([prompt, loraSuffix].filter(Boolean).join(" "), setPositiveCopy)}
              disabled={isStale}
              className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2 disabled:cursor-default disabled:opacity-30"
            >
              LoRA 込みでコピー
            </button>
          </div>
          <p className="font-mono text-xs break-words text-muted" data-testid="lora-suffix">
            {loraSuffix}
          </p>
        </div>
      )}
```

テスト(PreviewPane.test.tsx): COMPOSE_RESULT の per_tag(axis 付き)でバーのセグメントが描画される(testid budget-bar 内の div 数)/ lora_suffix 付きレスポンスで `lora-suffix` 表示+「LoRA 込みでコピー」が `prompt + " " + suffix` を書き込む / lora_suffix 空なら LoRA 節は出ない。

- [ ] **Step 3: 確認とコミット**

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`

```bash
git add frontend/src/components/BudgetBar.tsx frontend/src/components/PreviewPane.tsx frontend/tests/
git commit -m "feat(builder): バジェットバーとLoRAサフィックス表示 [M3b]"
```

---

### Task 10: StyleDesigner モーダル + 起動導線

**Files:**
- Create: `frontend/src/components/StyleDesigner.tsx`
- Modify: `frontend/src/components/SlotBoard.tsx`(style 軸の headerAction + モーダル)
- Test: `frontend/tests/components/StyleDesigner.test.tsx` / SlotBoard テスト追記

**設計(ExpressionDesigner と同シェル。最初からサブコンポーネント分割 — max-lines-per-function を出さない):**

- ドラフト: `{ blend: { name: string; weight: number }[], years: string[], media: string[], extras: SlotTag[], loras: LoraRef[] }`(モーダルローカル)
- **起動時読み込み**: 現在の style スロットを分類 — `seeds.year` に一致 → years / `seeds.media` に一致 → media / weight 付き → blend 行(アーティストとみなす)/ その他 → extras(適用時にそのまま保持)。`slotStore.loras` → draft.loras
- **アーティスト検索**: 既存の tags 検索 queryOptions(`hooks/api/tags.ts` — TagCatalog が使用しているもの。実装時に export 名を確認して使う)を `axis: "artist"` で呼ぶ。検索行: name / post_count / バッジ / 「+ ブレンドへ」(既定 weight 0.7、既存行はボタン disabled)
- **バッジ**: `post_count >= bands.strong → "◎ 画風把握済み"` / `>= bands.moderate → "○ 機能する"` / それ未満 → `"△ LoRA 推奨"`(閾値は seeds 由来 — ハードコードしない)
- **ブレンド行**: スライダー 0.1〜1.5(step 0.05)+ 数値表示 + 削除。year/media はトグルチップ(複数選択)
- **LoRA ペイン**: `lorasListOptions()` の登録済み一覧(行: name / mw:cw / 「追加」— draft.loras へ。既に選択済みは disabled)。選択済み行: model/clip の number input(0〜2, step 0.05)+ 削除。**合計表示 `Σmw / {guards.lora_max_total}`**(styles API の guards 由来 — ハードコードしない。超過時 text-warn)。登録フォーム(name/trigger_words/model_weight/clip_weight — weight 既定値 0.7/0.4)→ `createLora` → `["loras"]` invalidate。登録済み行に「トリガーを投入」(trigger_words をカンマ分解し **character 軸へ addTag** — キャラ系トリガーは先頭付近という配置規則を slot_order で満たすため。空なら非表示)
- **適用**: `replaceSlot("style", [...blend.map(b => ({name: b.name, weight: b.weight})), ...years.map(name => ({name})), ...media.map(name => ({name})), ...extras])` + `setLoras(draft.loras)` + onClose
- ローディング/エラー時も閉じ手段常設(ExpressionDesigner と同形)
- サブコンポーネント(同一ファイル内 private): `ArtistSearchPane` / `StyleChips`(year・media 共用)/ `BlendList` / `LoraPane`

- [ ] **Step 0: hooks/api/tags.ts を読み、検索 queryOptions の実 export 名・引数を確定してから着手する**(TagCatalog の呼び出しが実例)

- [ ] **Step 1: テストを書く(RED)** — ケース:

1. 検索結果にバッジが出る(post_count 600→◎ / 150→○ / 50→△ — fetch スタブ)
2. 「+ ブレンドへ」で blend 行が増え、適用で style スロットに `{name, weight: 0.7}` が入る
3. year/media チップのトグルと適用結果(weight なしタグ)
4. 既存 style スロット(newest + (wlop:0.7) + sketch + 未知タグ)の分類読み込み(years/blend/media/extras)と適用での保持
5. LoRA 登録フォーム → POST 呼び出し → 一覧 invalidate(fetch スタブで検証)
6. 登録済み LoRA の「追加」→ draft 選択 → 適用で `setLoras` に渡る
7. 「トリガーを投入」で character 軸に addTag される

- [ ] **Step 2: StyleDesigner.tsx 実装(GREEN)** — 上記設計に忠実に。スタイルは ExpressionDesigner のシェル・チップ定数(CHIP/CHIP_ON/CHIP_OFF)と同じものをファイル内に定義

- [ ] **Step 3: SlotBoard に style 軸の headerAction(「🎨 画風デザイナー」)+ モーダル開閉を追加**(expression と並置。SlotBoard テスト: style 軸に出る/他軸に出ない)

- [ ] **Step 4: 確認とコミット**

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS、warning 0(分割済み設計で max-lines-per-function を出さない)

```bash
git add frontend/src/components/ frontend/tests/components/
git commit -m "feat(designer): 画風デザイナーモーダルと起動導線 [M3b]"
```

---

### Task 11: e2e(画風デザイナー+LoRA)

**Files:**
- Create: `e2e/tests/style-designer.test.ts`

- [ ] **Step 1: e2e を書く(コンテナスコープ必須 — Global Constraints #6)**

```ts
import { expect, test } from "@playwright/test";

// M3b DoD: 画風デザイナー経由の適用(ブレンド重み・LoRA別レーン)が反映される
test("画風デザイナーでブレンドとLoRAを適用すると直列化とサフィックスに反映される", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByLabel("モデル")).not.toHaveValue("");

  // 軸チップ「画風」との部分一致衝突を避けるためスロット見出しにスコープする
  await page.getByTestId("slot-style").getByRole("button", { name: "🎨 画風デザイナー" }).click();
  const dialog = page.getByRole("dialog", { name: "画風デザイナー" });
  await expect(dialog).toBeVisible();

  // アーティスト検索 → ブレンドへ(ミニカタログの wlop = category 1)
  await dialog.getByPlaceholder(/作家名/u).fill("wlop");
  await dialog.getByRole("button", { name: /wlop を追加/u }).click();

  // 年代チップ
  await dialog.getByRole("button", { name: "newest", exact: true }).click();

  // LoRA 登録 → 選択
  await dialog.getByLabel("LoRA 名").fill("TestLoRA");
  await dialog.getByRole("button", { name: "LoRA を登録" }).click();
  await dialog.getByRole("button", { name: /TestLoRA を追加/u }).click();

  await dialog.getByRole("button", { name: "画風スロットに適用" }).click();
  await expect(dialog).not.toBeVisible();

  await expect(page.getByTestId("slot-style")).toContainText("wlop");
  await expect(page.getByTestId("prompt-preview")).toContainText("(wlop:0.7)", {
    timeout: 10_000,
  });
  await expect(page.getByTestId("lora-suffix")).toContainText("<lora:TestLoRA:");
  await expect(page.getByRole("button", { name: "LoRA 込みでコピー" })).toBeEnabled();
});
```

補足: ボタンの accessible name(「wlop を追加」「TestLoRA を追加」「LoRA を登録」「LoRA 名」ラベル)は Task 10 の実装がこのクエリで拾えるよう aria-label を付けること(Task 10 のテストでも同じクエリを使い同期を担保)。登録フォームの weight 既定値は 0.7/0.4 とする(e2e で入力を省くため)。

- [ ] **Step 2: 実行とフレーク検査**

Run: `npm run test:e2e` → 既存 8 本 + 新規 1 本 = **9 本 PASS**
Run: `for i in 1 2 3 4 5; do npm run test:e2e -- style-designer || break; done` → 5 回連続 PASS

- [ ] **Step 3: コミット**

```bash
git add e2e/tests/style-designer.test.ts
git commit -m "test(e2e): 画風デザイナー適用のM3bフロー [M3b]"
```

---

### Task 12: 全スイート最終検証 + Docker + docs 更新

- [ ] **Step 1: 全自動スイート**(backend fmt/clippy/test、frontend typecheck/test/build、oxlint(**warning 0**)、pipeline pytest、e2e 9 本)

- [ ] **Step 2: 実カタログ手動確認**(`cargo run` はポート占有時 `--port 8090`)

```bash
curl -s localhost:8090/api/seeds/styles | python3 -m json.tool          # media 16 / year 6 / bands 500,100
curl -s localhost:8090/api/loras -X POST -H 'content-type: application/json' \
  -d '{"name":"手動確認","model_weight":0.7,"clip_weight":0.4}'          # 登録
curl -s localhost:8090/api/compose -X POST -H 'content-type: application/json' \
  -d '{"model":"illustrious-xl-v01","slots":{"style":[{"name":"wlop","weight":0.7}]},"loras":[{"name":"a","model_weight":0.9,"clip_weight":0.4},{"name":"b","model_weight":0.8,"clip_weight":0.4}]}' | python3 -m json.tool
# 期待: lora_suffix に 2 件連結、warnings に lora-overload(合計 1.7)、per_tag に axis
```

確認後プロセス停止、`git status --short` クリーン(data/user.sqlite が対象外のまま)。
**既存 user.sqlite(v1 データ入り)がある場合はマイグレーション後もレシピが残ることを API で確認**。

- [ ] **Step 3: Docker 検証**(`docker compose build && HOST_PORT=8100 docker compose up -d` → health / loras 空一覧 / down。マウント済み data/ の user.sqlite が v2 へ移行されること)

- [ ] **Step 4: docs 更新(2 コミット)**

1. `docs/spec-architecture.md` §2: `GET /api/artists/search` の行を「実装は `/api/tags/search?axis=artist` で代替(M3b 決定)」へ更新。**`GET /api/presets/expressions` の残存記述を実装どおり `/api/seeds/expressions` へ是正**。あわせて API スケッチに `GET /api/seeds/styles` / `/api/loras` を追記
   → `git commit -m "docs: M3bのAPI実装をspec-architectureへ追随 [M3b]"`
2. CLAUDE.md「現在の状態」: **M3 完了**(表情/画風デザイナー・LoRA 最小形・バジェットバー)、次は M4(着手前にドッグフーディングの優先度見直しチェックポイント)
   → `git commit -m "docs: M3完了を反映(画風デザイナー/LoRA/バジェットバー) [M3b]"`

- [ ] **Step 5: UI 目視は人間待ちと report に明記**

---

## Verification(プラン全体)

- **DoD(roadmap M3)**: デザイナー経由の適用が表情/画風スロットに反映され、モック同等 UI(表情は M3a 済み。画風 = 検索+バッジ・ブレンド・年代/メディア・LoRA スロット・適用)→ Task 10-11
- LoRA 別レーン契約(トークン計数外)は Task 7 の構造(lora_suffix はルーター層)+ Task 9 の表示で保証
- user.sqlite v1→v2 のデータ保持は Task 4 テスト+Task 12 実確認の二重検証
- バジェットバー: per_tag.axis(Task 6、スナップショット差分は axis 追加のみ)→ BudgetBar(Task 9)
- M3a 送り Tidy First: Task 1-2 で回収(guardMessages 正準化は理由付き見送り)

## プラン自己レビュー済み事項(実装者への注意)

1. **year.yaml は突合除外**(pipeline)+ **unknown-tag 免除**(backend)の両方が必要 — 片方だけだと起動後 or ビルド時にエラー/誤警告
2. per_tag.axis のスナップショット受理は**差分目視が必須**(axis 追加以外の差分が出たら実装ミス)。手動 mv 受理時は assertion_line 行を削除(M2b の教訓)
3. LoRA の重み表示は `format_lora_weight`(常時表示)— タグの format_weight(1.0 で None)と規則が違う
4. recipeSnapshot の 3 引数化は呼び出し全箇所(markSaved/RecipeControls/テスト)を同時に追随しないと dirty 判定が壊れる
5. e2e・コンポーネントテストの画風ボタンは**必ずスコープ付きクエリ**(「画風」部分一致衝突)
6. 古いレシピ(v1 由来)の loras は欠落し得る — フロントは `?? []` で受ける

## Execution Handoff

Plan complete and saved to `docs/superpowers/plans/2026-07-08-m3b-style-designer.md`.
実行は superpowers:subagent-driven-development。重要度 S のため実行前に plan-reviewer(codex 併用)チェック必須。


