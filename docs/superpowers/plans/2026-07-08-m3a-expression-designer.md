# M3a 表情デザイナー 実装プラン

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 七情カタログ 22+4 パターン・FACS AU 基準のパーツ辞書・連動辞書を seeds 化し、モーダル型の表情デザイナー(選択→強度→連動→ガード→expression スロットへ適用)と表情固有の検証ルール 2 本を実装する。M2b 送りの Tidy First 9 項目も冒頭で回収する。

**Architecture:** 辞書は seeds/expressions(4 ファイル→実際は 3 ファイル+rules 2 ファイル)を起動時ロードし `GET /api/seeds/expressions` で配信(ガード閾値は RuleSet から同梱 = 単一ソース)。デザイナーのドラフト合成は純粋関数(utils/expressionDraft.ts)に分離。適用は既存 `replaceSlot` のワンショット。

**Tech Stack:** 既存スタックのみ(新規依存なし)。Rust axum + serde_norway / React 19 + zustand + TanStack Query / rstest / vitest / Playwright

**重要度: A**(新機能・複数ファイル 5+。新規依存・スキーマ変更なし)→ セッション運用どおり codex チェックを実行してから SDD

**ブランチ:** `feat/m3a-expression-designer`(main から作成)

**上位仕様:** `docs/superpowers/specs/2026-07-08-m3-design.md` §1-§5 + 末尾 Tidy First リスト

## Global Constraints

1. **存在しないタグを辞書に混入させない**(07_data_rules)。本プランの辞書データは**全語を実カタログで突合済み(2026-07-08)**。転記時に値を追加・変更しない。突合で判明した代替: `covering own mouth`→`covering mouth` / `averted eyes`→`looking away` / `tears of joy`→`happy tears`。**§7.8 処方の gentle happy smile / smiling eyes / slightly narrowed eyes / raised cheeks / natural asymmetrical smile と bedroom eyes / glossy eyes / translucent iris は非実在のため収録禁止**
2. 閾値・辞書は seeds 側(seeds/expressions + seeds/rules)。Rust/TS へのハードコード禁止
3. compose/validate は純粋関数のまま。デザイナーのドラフト状態はモーダル内ローカル(zustand に置かない)。サーバー状態は TanStack Query
4. Warning 契約は M2b と同一(`targets.tag` は source 表記、severity は YAML、fix 3 アクション)
5. clippy pedantic -D warnings・ソース `#[allow]` 禁止・unwrap はテストのみ・テスト名日本語・1 論理変更 1 コミット(Conventional Commits、scope 例: `feat(designer)` `feat(validate)` `fix(builder)`)
6. 記号タグの YAML 表記: `":d"` `":t"` `":o"` `":3"` `"^_^"` `"^^^"` `"0_0"` `"=_="` `"@_@"` はクオート必須(`o_o` `x_x` は不要)
7. e2e は専用ポート 8801/5874。**既存は 7 本**(smoke 2 / catalog-search 2 / builder-flow / preset-switch / recipe-decompose)を回帰させない
8. 知見メモのファイル名・外部資産の実パスをコミット対象に書かない(出典表記は「知見メモ」で止める)

## File Structure

```
seeds/expressions/presets.yaml            新規: 26 プリセット — Task 3
seeds/expressions/parts.yaml              新規: AU 基準 8 グループ(口は口角/開閉に分割)— Task 3
seeds/expressions/links.yaml              新規: 連動 9 エントリ — Task 3
seeds/rules/expression-overload.yaml      新規 — Task 4
seeds/rules/expression-incoherent.yaml    新規 — Task 4
pipeline/build_catalog.py                 変更: links.yaml の trigger 突合 — Task 3
backend/src/services/expressions.rs       新規: ExpressionSeeds ローダ — Task 5
backend/src/services/rules.rs             変更: 2 ルール追加(NegOverloadRule→TagCountRule 改名含む)— Task 4
backend/src/services/validate.rs          変更: check 2 本 — Task 4
backend/src/routers/presets.rs            変更: GET /api/seeds/expressions — Task 5
backend/src/{state,main,test_support}.rs  変更: 配線 — Task 5
frontend/src/types/expressions.ts         新規 — Task 6
frontend/src/hooks/api/expressions.ts     新規 — Task 6
frontend/src/utils/expressionDraft.ts     新規: ドラフト合成の純粋ロジック — Task 6
frontend/src/components/ExpressionDesigner.tsx  新規 — Task 7
frontend/src/components/{SlotSection,SlotBoard}.tsx  変更: 起動ボタン — Task 7
e2e/tests/expression-designer.test.ts     新規 — Task 8
Task 1-2: Tidy First(backend/frontend の M2b 送り回収)
Task 9: 全スイート検証 + CLAUDE.md 更新
```

---

### Task 1: [Tidy First] backend の M2b 送り回収(テスト 3 件+コメント追随+規約追記)

**Files:**
- Modify: `backend/src/services/presets.rs`(doc コメント)/ `backend/src/services/validate.rs`(テスト 2 件)/ `backend/src/services/decompose.rs`(テスト 1 件)
- Modify: `.claude/rules/04_testing.md`

- [ ] **Step 1: presets.rs のモジュール doc コメントを実態に追随させる**

presets.rs 冒頭の「`slot_order` は 12 コンテンツ軸の完備を検証する(quality エントリは任意で、直列化では無視される)」の段落に続く「other/negative/quality は `slot_order` の必須対象外」という趣旨の記述(REQUIRED_SLOT_AXES の doc コメント)を、M2b の値域検証後の実態に合わせて更新する:

```rust
/// `slot_order` が必ず含むべきコンテンツ軸(spec-product §2.1 の subject〜style)。
/// quality のみ任意で許容(直列化では無視)。other/negative を含む未知の軸は
/// UnknownSlotAxis の起動エラーになる(M2b の値域検証)
```

- [ ] **Step 2: 任意テスト 3 件を追加(いずれも既存実装の GREEN 確認 — RED はコンパイル確認のみ)**

validate.rs のテストに追加:

```rust
    #[test]
    fn quality_cutは品質先頭が75ちょうどでも発火する() {
        let b = board(&[("expression", "smile", None)]);
        // per_tag = [smile, masterpiece, best quality]。品質先頭 = 75 ちょうど
        let out = synthetic_output(&b, &[75, 2, 2]);
        let warnings = validate(&b, &out, &vctx(Profile::A1111));
        assert!(rules_of(&warnings).contains(&"quality-cut"));
    }

    #[test]
    fn unknown_tagは同一未知タグを1回だけ報告する() {
        let b = board(&[
            ("appearance", "nonexistent tag", None),
            ("style", "nonexistent tag", None),
        ]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        let count = warnings.iter().filter(|w| w.rule == "unknown-tag").count();
        assert_eq!(count, 1);
    }
```

decompose.rs のテストに追加:

```rust
    #[test]
    fn 部分エスケープ混在はエスケープ分をリテラル維持し未エスケープ分を判定する() {
        // \( はリテラル、後半の ) は未エスケープ → ambiguous 扱いで強調剥がし側の分岐に入る
        let out = run("foo \\(bar)");
        assert_eq!(slot_names(&out, "other"), ["foo (bar"]);
    }
```

補足: 期待値はストリッパーの実挙動(`\(`→リテラル `(`、未エスケープ `)` は除去)から導出。
実行して異なる場合は実挙動を確認のうえ期待値を実測に合わせ、report に記録すること
(このテストの目的は「パニックせず一貫した分岐を通る」ことの固定)。

- [ ] **Step 3: 04_testing.md の E2E 節に知見を 1 行追記**

「## E2E — Playwright」の箇条書きに追加:

```markdown
- 消える要素の否定検証は `expect(locator).not.toBeVisible()` を使う(`not.toContainText` は要素が DOM ごと消えると 0 要素でタイムアウトする)
```

- [ ] **Step 4: テスト・lint 確認とコミット(2 つ)**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS

```bash
git add backend/src/services/presets.rs backend/src/services/validate.rs backend/src/services/decompose.rs
git commit -m "test(validate): M2b持ち越しの境界テスト3件とdocコメント追随 [M3a]"
git add .claude/rules/04_testing.md
git commit -m "docs: e2eの消える要素はnot.toBeVisibleで検証する知見を規約化 [M3a]"
```

---

### Task 2: [Tidy First] frontend の M2b 送り回収(4 論理変更 = 4 コミット)

**Files:**
- Modify: `frontend/src/stores/slotStore.ts` / `frontend/src/components/ImportModal.tsx` / `frontend/src/components/RecipeListModal.tsx` / `frontend/tests/`(対応テスト)/ `frontend/tests/hooks/api/compose.test.ts`

- [ ] **Step 1: applyFix replace_tag の同名重複ガード(fix + テスト)**

slotStore.ts の applyFix の replace_tag 分岐を変更: 置換先 `fix.to.name` が同一軸に既存なら、対象タグを**削除のみ**にする(同名チップの重複を作らない):

```ts
      } else {
        const { axis, tag } = fix.target;
        if (isSlotAxis(axis)) {
          const w = normalizeWeight(fix.to.weight);
          // 置換先が同一軸に既存なら対象タグの削除のみ(同名チップの重複を防ぐ)
          const exists = slots[axis].some((t) => t.name === fix.to.name && t.name !== tag);
          slots[axis] = exists
            ? slots[axis].filter((t) => t.name !== tag)
            : slots[axis].map((t) =>
                t.name === tag
                  ? w === undefined
                    ? { name: fix.to.name }
                    : { name: fix.to.name, weight: w }
                  : t,
              );
        }
      }
```

テスト(slotStore.test.ts):

```ts
  it("applyFixのreplace_tagは置換先が既存なら削除のみで重複を作らない", () => {
    useSlotStore.getState().addTag("subject", "no humans");
    useSlotStore.getState().addTag("subject", "without humans");
    useSlotStore.getState().applyFix({
      action: "replace_tag",
      target: { axis: "subject", tag: "without humans" },
      to: { name: "no humans" },
    });
    expect(useSlotStore.getState().slots.subject).toEqual([{ name: "no humans" }]);
  });
```

コミット: `git commit -m "fix(builder): applyFixの置換先が既存タグと重複しないようガード [M3a]"`

- [ ] **Step 2: インポート成功時はレシピメタをリセット(新規扱い — fix + テスト)**

インポートは「別のプロンプトを取り込む」操作のため、開いていたレシピへの上書き事故を防ぐ。
slotStore に `resetRecipeMeta: () => void` を追加:

```ts
  resetRecipeMeta: () =>
    set({ recipeId: null, recipeName: null, recipeMemo: "", savedSnapshot: null }),
```

ImportModal.tsx の onSuccess で `setSlots(...)` の後に `resetRecipeMeta()` を呼ぶ(selector 追加)。
テスト(ImportModal.test.tsx): markSaved(1, "旧レシピ", "") 済みの状態で取り込み → `recipeId` が null に戻る。

コミット: `git commit -m "fix(builder): インポート取り込みはレシピを新規扱いにする [M3a]"`

- [ ] **Step 3: RecipeListModal の mutation フィードバック(fix + テスト)**

open/duplicate/remove は行 id に紐づかない共有 useMutation のため、**行スコープの pending は
`mutation.isPending && mutation.variables === r.id`** で判定し、該当行のボタン 3 つを disabled に
する。いずれかの `isError` で `<p className="text-xs text-error">操作に失敗しました</p>` を
ヘッダ下に表示する(`RecipeControls.tsx` 内 `RecipeSaveModal` と同じ表示パターン)。
テスト: fetch を reject させ「操作に失敗しました」表示を検証、pending 中 disabled は
resolve しない Promise + variables 一致行で検証(いずれか 1 ケースで可)。

コミット: `git commit -m "fix(builder): レシピ一覧モーダルに失敗表示とpending無効化 [M3a]"`

- [ ] **Step 4: テスト債務 2 件(refactor コミット)**

- compose.test.ts の profile テストを `as never` の queryFn 直接呼びから
  `new QueryClient().fetchQuery(options)` パターン(tags.test.ts と同形)へ書き換える
- oxlint `no-zero-fractions` 警告 2 件(slotStore.test.ts の `1.0` リテラル)を `1` に変更
  (テストの意図コメント「1.0 相当」を添える)

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS、oxlint warning 0 件

コミット: `git commit -m "refactor(test): composeテストのfetchQuery化とoxlint警告解消 [M3a]"`

---

### Task 3: seeds/expressions 3 ファイル + pipeline 突合拡張

辞書データは**下記をバイト単位でそのまま転記**する(全語 実カタログ突合済み 2026-07-08。追加・変更禁止)。

**Files:**
- Create: `seeds/expressions/presets.yaml` / `parts.yaml` / `links.yaml`
- Modify: `pipeline/build_catalog.py`(links の trigger 突合)+ `pipeline/tests/test_build_catalog.py`

- [ ] **Step 1: seeds/expressions/presets.yaml を作成**

```yaml
# 表情プリセット(七情カタログ 22 パターン + 強度拡張 4。M3 設計 §1)
# 出典: 知見メモの七情カタログ(Danbooru 正準補正版)。全タグ実カタログ突合済み(2026-07-08)。
# 原典からの追加補正(カタログ非実在のため): covering own mouth→covering mouth /
# averted eyes→looking away。emotion は 12 感情 + 無 の 13 値
presets:
  - { id: neutral,           emotion: 無, label: "無感情",         intensity: 2, tags: [expressionless] }
  - { id: joy-light,         emotion: 喜, label: "ささやかな喜び", intensity: 1, tags: [light smile, happy, parted lips] }
  - { id: joy,               emotion: 喜, label: "喜び",           intensity: 2, tags: [smile, happy, open mouth, sparkling eyes] }
  - { id: anger-cute,        emotion: 怒, label: "可愛らしい怒り", intensity: 1, tags: [angry, furrowed brow, pout, puffy cheeks, ":t"] }
  - { id: anger,             emotion: 怒, label: "怒り",           intensity: 2, tags: [angry] }
  - { id: anger-burst,       emotion: 怒, label: "激発",           intensity: 3, tags: [angry, clenched teeth, anger vein, shouting] }
  - { id: sorrow-holding,    emotion: 哀, label: "涙をこらえる",   intensity: 1, tags: [sad, tearing up, closed mouth, trembling] }
  - { id: sorrow-crying,     emotion: 哀, label: "悲しんで泣く",   intensity: 2, tags: [sad, crying, tears, looking down] }
  - { id: sorrow-wailing,    emotion: 哀, label: "号泣",           intensity: 3, tags: [streaming tears, sobbing, crying with eyes open] }
  - { id: fun,               emotion: 楽, label: "楽しさ",         intensity: 2, tags: [laughing, grin, one eye closed] }
  - { id: fun-beaming,       emotion: 楽, label: "満面の笑み",     intensity: 3, tags: [laughing, open mouth, half-closed eyes, "^_^"] }
  - { id: love-budding,      emotion: 愛, label: "愛が始まる",     intensity: 1, tags: [blush, sparkling eyes, parted lips] }
  - { id: love-falling,      emotion: 愛, label: "恋に落ちる",     intensity: 2, tags: [blush, light smile, half-closed eyes] }
  - { id: love-peak,         emotion: 愛, label: "愛の極致",       intensity: 3, tags: [heart, heart-shaped pupils, full-face blush] }
  - { id: dislike,           emotion: 悪, label: "嫌う",           intensity: 1, tags: [frown, narrowed eyes, scowl] }
  - { id: hatred,            emotion: 悪, label: "憎悪",           intensity: 2, tags: [glaring, furrowed brow, clenched teeth, shaded face] }
  - { id: lust,              emotion: 欲, label: "色欲",           intensity: 2, tags: [seductive smile, half-closed eyes, parted lips, heavy breathing] }
  - { id: greed,             emotion: 欲, label: "物欲",           intensity: 2, tags: [smirk, narrowed eyes, sparkling eyes, drooling] }
  - { id: anxiety,           emotion: 惧, label: "心配や不安",     intensity: 2, tags: [nervous, trembling, closed mouth, furrowed brow, sweatdrop] }
  - { id: musing,            emotion: 思, label: "物思いにふける", intensity: 1, tags: [thinking, looking up, looking afar, hand on own chin] }
  - { id: pondering,         emotion: 思, label: "深く考える",     intensity: 2, tags: [thinking, closed eyes, head tilt, crossed arms] }
  - { id: terror,            emotion: 恐, label: "恐怖",           intensity: 2, tags: [scared, wide-eyed, turn pale, covering mouth, trembling] }
  - { id: surprise,          emotion: 驚, label: "驚き",           intensity: 2, tags: [surprised, open mouth, raised eyebrows, leaning back] }
  - { id: surprise-symbolic, emotion: 驚, label: "驚き(記号)",   intensity: 3, tags: [surprised, o_o] }
  - { id: shy,               emotion: 恥, label: "恥ずかしさ",     intensity: 1, tags: [embarrassed, blush, looking away] }
  - { id: shame,             emotion: 恥, label: "羞恥心",         intensity: 2, tags: [embarrassed, full-face blush, heavy breathing, wavy mouth] }
```

- [ ] **Step 2: seeds/expressions/parts.yaml を作成**

```yaml
# パーツ別調整(FACS AU を背骨にグループ化。M3 設計 §1 / 感情表現分類の知見メモ §6)
# 口は AU12/15/17(口角)と AU23-27(開閉)を別グループにする — パーツ選択の
# グループ内置換で「parted lips を選ぶと open mouth は置換され smile は残る」を実現するため
# 全タグ実カタログ突合済み(2026-07-08)。低頻度(500 post 未満)の語は初期辞書から除外済み。
# catchlight は目のサイズ・形状系と分離管理する(ネガでハイライトまで消える事故の防止)
groups:
  - id: eyebrows
    label: "眉"
    tags: [worried, raised eyebrow, raised eyebrows, furrowed brow, v-shaped eyebrows]
  - id: eyes
    label: "目"
    tags: [wide-eyed, narrowed eyes, closed eyes, half-closed eyes, one eye closed, squinting, tareme, tsurime, jitome, sparkling eyes, empty eyes, constricted pupils, heart-shaped pupils]
  - id: cheeks
    label: "頬"
    tags: [blush, nose blush, full-face blush, blush stickers, puffy cheeks]
  - id: mouth-corner
    label: "口角"
    tags: [smile, light smile, grin, smirk, frown, pout, scowl]
  - id: mouth-open
    label: "口の開閉"
    tags: [closed mouth, parted lips, open mouth, clenched teeth, wavy mouth]
  - id: symbols
    label: "記号"
    tags: [":d", ":o", ":3", ":t", "^_^", o_o, "0_0", "^^^", "=_=", "@_@", x_x, spoken heart, spoken ellipsis]
  - id: effects
    label: "エフェクト"
    tags: [sweat, sweatdrop, flying sweatdrops, tears, tearing up, streaming tears, happy tears, anger vein, trembling, heavy breathing, shaded face, turn pale, licking lips, drooling]
  - id: catchlight
    label: "ハイライト"
    tags: [gradient eyes, eye reflection]
```

- [ ] **Step 3: seeds/expressions/links.yaml を作成**

```yaml
# 連動候補辞書(trigger がドラフトにあるとき tags を提案。M3 設計 §1)
# 出典: 笑顔連動の処方 + EMFACS の prototypical AU 組み合わせ + 表情共起の人手選別分。
# 処方由来の gentle happy smile / smiling eyes / raised cheeks 等はカタログ非実在のため
# 収録せず、実在する近縁タグで表現する(突合 2026-07-08)
links:
  - trigger: smile
    tags: ["^_^", tareme, blush]
    reason: "目・頬の連動(口だけ笑いの防止)"
  - trigger: laughing
    tags: [closed eyes, open mouth, one eye closed]
    reason: "閉じ目笑いが安定"
  - trigger: sad
    tags: [worried, frown, tearing up]
    reason: "悲しみの眉・口・涙(AU1+15)"
  - trigger: crying
    tags: [worried, streaming tears, wavy mouth]
    reason: "泣きの部品連動"
  - trigger: angry
    tags: [furrowed brow, v-shaped eyebrows, clenched teeth, anger vein]
    reason: "怒りの眉・口・記号(AU4+7+23)"
  - trigger: scared
    tags: [wide-eyed, sweat, trembling, turn pale]
    reason: "恐れの目・エフェクト(AU1+2+5+20)"
  - trigger: surprised
    tags: [wide-eyed, open mouth, raised eyebrows]
    reason: "驚きの目・口・眉(AU1+2+5+26)"
  - trigger: seductive smile
    tags: [half-closed eyes, licking lips, heavy breathing]
    reason: "共起実測の高一致(欲の連動)"
  - trigger: embarrassed
    tags: [blush, wavy mouth, looking away]
    reason: "羞恥の頬・口・視線"
```

- [ ] **Step 4: pipeline の trigger 突合を追加(RED→GREEN)**

テスト(test_build_catalog.py — negative-form のテストの近くに追加):

```python
def test_seeds検証はexpressionsのlinksのtriggerも突合する(db_with_tags, tmp_path):
    # links.yaml の tags は _iter_declared_tags が拾うが trigger は別キーのため明示突合する
    _write_seed(
        tmp_path / "expressions",
        "links.yaml",
        "links:\n  - trigger: no_such_trigger_tag\n    tags: [smile]\n    reason: x\n",
    )
    errors = build_catalog.validate_seeds(db_with_tags, tmp_path)
    assert any("no_such_trigger_tag" in e for e in errors)
```

実装(validate_seeds の expressions/styles ループの後に追加):

```python
    # expressions/links.yaml の trigger は tags キーでないため明示的に突合する(M3 設計 §1)
    links_yaml = seeds_dir / "expressions" / "links.yaml"
    if links_yaml.exists():
        data = yaml.safe_load(links_yaml.read_text(encoding="utf-8"))
        for link in data.get("links") or []:
            trigger = link.get("trigger", "")
            if trigger and normalize_tag_name(trigger) not in known:
                errors.append(f"expressions/links.yaml: 存在しないタグ: {trigger}")
```

- [ ] **Step 5: 実カタログで seeds 全体を突合(手動確認 — 必須)**

Run: `cd pipeline && python3 -c "
import sqlite3, pathlib, build_catalog
conn = sqlite3.connect('../data/catalog.sqlite')
print(build_catalog.validate_seeds(conn, pathlib.Path('../seeds')))
"`
Expected: `[]`(1 語でもエラーが出たら転記ミス — プランの辞書に戻って確認)

Run: `cd pipeline && python3 -m pytest tests/ -v`
Expected: 全 PASS

- [ ] **Step 6: コミット**

```bash
git add seeds/expressions/ pipeline/build_catalog.py pipeline/tests/test_build_catalog.py
git commit -m "feat(designer): seeds/expressions 3辞書とlinks trigger突合 [M3a]"
```

---

### Task 4: 検証ルール 2 本(expression-overload / expression-incoherent)

**Files:**
- Create: `seeds/rules/expression-overload.yaml` / `seeds/rules/expression-incoherent.yaml`
- Modify: `backend/src/services/rules.rs` / `backend/src/services/validate.rs`

**Interfaces:**
- Produces: `RuleSet.expression_overload: TagCountRule { severity, max_tags }`(**NegOverloadRule を TagCountRule へ改名して共用** — 別コミットの refactor)/ `RuleSet.expression_incoherent: ConflictRule`(同形のため型共用)。`RULE_FILES` は 13 件に

- [ ] **Step 1: [refactor] NegOverloadRule → TagCountRule 改名**

rules.rs の `NegOverloadRule` 構造体と `NegOverloadParams` の名前を `TagCountRule` / `TagCountParams` に変更(フィールド・値は不変。`neg_overload` フィールド名はそのまま)。validate.rs 等の参照も追随。

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS(挙動不変)

```bash
git add backend/src/services/rules.rs backend/src/services/validate.rs
git commit -m "refactor(validate): NegOverloadRuleを汎用のTagCountRuleへ改名 [M3a]"
```

- [ ] **Step 2: ルール YAML 2 ファイルを作成(そのまま転記)**

`seeds/rules/expression-overload.yaml`:

```yaml
# 表情タグの過積載は平均化して逆効果(知見: 各行 3〜5 タグ上限。M3 設計 §2)
rule: expression-overload
severity: warning
params:
  max_tags: 5
```

`seeds/rules/expression-incoherent.yaml`:

```yaml
# 開目系 + 開口系の同時指定は最も破綻しやすい組み合わせ(M3 設計 §2)。
# genki 表現で意図的に使う余地を残すため info 止まり
rule: expression-incoherent
severity: info
params:
  pairs:
    - [wide-eyed, open mouth]
    - [wide-eyed, ":d"]
    - [wide-eyed, laughing]
```

- [ ] **Step 3: RuleSet 拡張の RED→GREEN**

rules.rs: `RULE_FILES` を `[&str; 11]` → `[&str; 13]` に(2 ファイル追加)、モジュール doc の
「全 11 ルール」等の件数表記も更新、`RuleSet` にフィールド追加、load に:

```rust
        let (eo_sev, eo): (_, TagCountParams) = load_rule(rules_dir, "expression-overload.yaml")?;
        let (ei_sev, ei): (_, ConflictParams) = load_rule(rules_dir, "expression-incoherent.yaml")?;
```

構築(pairs は既存 conflict と同じく `norm()` を通す):

```rust
            expression_overload: TagCountRule {
                severity: eo_sev,
                max_tags: eo.max_tags,
            },
            expression_incoherent: ConflictRule {
                severity: ei_sev,
                pairs: ei.pairs.into_iter().map(|(a, b)| (norm(&a), norm(&b))).collect(),
            },
```

既存テスト `実seedsの11ルールをロードできる` を「13 ルール」に改名し、追加アサーション:

```rust
        assert_eq!(rules.expression_overload.max_tags, 5);
        assert_eq!(rules.expression_incoherent.severity, Severity::Info);
        assert!(
            rules
                .expression_incoherent
                .pairs
                .contains(&("wide-eyed".to_string(), ":d".to_string()))
        );
```

- [ ] **Step 4: validate に check 2 本(rstest 正例負例)**

validate.rs テスト(RED):

```rust
    #[rstest]
    #[case::正例_6個で発火(6, true)]
    #[case::負例_5個は発火しない(5, false)]
    fn expression_overloadは表情タグの過積載を検出する(#[case] n: usize, #[case] fires: bool) {
        let entries: Vec<(String, String, Option<f64>)> = (0..n)
            .map(|i| ("expression".to_string(), format!("expr tag {i}"), None))
            .collect();
        let refs: Vec<(&str, &str, Option<f64>)> = entries
            .iter()
            .map(|(a, name, w)| (a.as_str(), name.as_str(), *w))
            .collect();
        let b = board(&refs);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert_eq!(rules_of(&warnings).contains(&"expression-overload"), fires);
    }

    #[rstest]
    #[case::正例_開目と開口の同居("wide-eyed", "open mouth", true)]
    #[case::負例_片方のみ("wide-eyed", "smile", false)]
    fn expression_incoherentは破綻ペアを検出する(
        #[case] a: &str,
        #[case] b_tag: &str,
        #[case] fires: bool,
    ) {
        let b = board(&[("expression", a, None), ("expression", b_tag, None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        let hit = warnings
            .iter()
            .find(|w| w.rule == "expression-incoherent");
        assert_eq!(hit.is_some(), fires);
        if fires {
            let w = hit.unwrap();
            assert_eq!(w.severity, Severity::Info);
            assert!(matches!(&w.fix, Some(Fix::ChooseRemove { options }) if options.len() == 2));
        }
    }

    #[test]
    fn expression_incoherentはexpression軸以外では発火しない() {
        let b = board(&[("framing", "wide-eyed", None), ("other", "open mouth", None)]);
        let warnings = validate(&b, &real_output(&b), &vctx(Profile::A1111));
        assert!(!rules_of(&warnings).contains(&"expression-incoherent"));
    }
```

実装(check_quality_position の後・check_overweight の前に呼び出しを追加):

```rust
// expression-overload: expression 軸のタグ過積載(平均化して逆効果 — M3 設計 §2)
fn check_expression_overload(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
    let count = board
        .content
        .iter()
        .filter(|t| t.axis == "expression")
        .count();
    let max = ctx.rules.expression_overload.max_tags;
    if count <= max {
        return;
    }
    out.push(Warning {
        rule: "expression-overload".to_string(),
        severity: ctx.rules.expression_overload.severity,
        message: format!(
            "表情タグが {count} 個あります({max} 個を超えると平均化して逆効果になります)"
        ),
        targets: vec![],
        fix: None,
    });
}

// expression-incoherent: 開目系+開口系の同居(expression 軸内のみ。M3 設計 §2)
fn check_expression_incoherent(
    board: &CanonicalBoard,
    ctx: &ValidateContext<'_>,
    out: &mut Vec<Warning>,
) {
    for (a, b) in &ctx.rules.expression_incoherent.pairs {
        let ta = board
            .content
            .iter()
            .find(|t| t.axis == "expression" && t.name == *a);
        let tb = board
            .content
            .iter()
            .find(|t| t.axis == "expression" && t.name == *b);
        let (Some(ta), Some(tb)) = (ta, tb) else {
            continue;
        };
        out.push(Warning {
            rule: "expression-incoherent".to_string(),
            severity: ctx.rules.expression_incoherent.severity,
            message: format!(
                "「{a}」と「{b}」は破綻しやすい組み合わせです(開目+開口)"
            ),
            targets: vec![target(ta), target(tb)],
            fix: Some(Fix::ChooseRemove {
                options: vec![target(ta), target(tb)],
            }),
        });
    }
}
```

- [ ] **Step 5: 確認とコミット**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings`
Expected: 全 PASS(既存スナップショット無変更 — 代表問題ボードは expression 軸 2 タグのみで新ルール非発火。**万一 validate_snapshots に差分が出たら実装ミス**)

```bash
git add seeds/rules/ backend/src/services/rules.rs backend/src/services/validate.rs
git commit -m "feat(validate): 表情固有ルール2本(overload/incoherent) [M3a]"
```

---

### Task 5: ExpressionSeeds ローダ + GET /api/seeds/expressions

**Files:**
- Create: `backend/src/services/expressions.rs`
- Modify: `backend/src/services/mod.rs` / `backend/src/routers/presets.rs` / `backend/src/{state,main,test_support}.rs`

**Interfaces:**
- Produces: `expressions::{ExpressionSeeds { presets: Vec<ExpressionPreset>, groups: Vec<PartGroup>, links: Vec<ExpressionLink> }, ExpressionPreset { id, emotion, label, intensity: u8, tags: Vec<String> }, PartGroup { id, label, tags }, ExpressionLink { trigger, tags, reason }}`(全て Serialize + Deserialize)。`ExpressionSeeds::load(dir: &Path) -> Result<Self, PresetError>`
- API: `GET /api/seeds/expressions` → `{presets, groups, links, guards: {max_tags, incoherent_pairs}}`(guards は RuleSet から同梱 = 単一ソース)
- `AppState.expressions: Arc<ExpressionSeeds>`

- [ ] **Step 1: ローダの RED→GREEN(expressions.rs 新規)**

検証: presets 非空 / id 重複(presets・groups とも)→ `PresetError::DuplicateId` / emotion が
`["無","喜","怒","哀","楽","愛","悪","欲","惧","思","恐","驚","恥"]` 外 → 新バリアント
`PresetError::InvalidValue { file: String, detail: String }` / intensity 1..=3 も同バリアント。
実装は presets.rs の SlotSeeds::load と同型(read_to_string → serde_norway、Parse エラーに file 名)。

テスト(実 seeds ロード / 空 presets / 不正 emotion / intensity 0 / id 重複の 5 件):

```rust
    #[test]
    fn 実seedsの表情辞書をロードできる() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/expressions");
        let seeds = ExpressionSeeds::load(&dir).unwrap();
        assert_eq!(seeds.presets.len(), 26);
        let joy = seeds.presets.iter().find(|p| p.id == "joy").unwrap();
        assert_eq!(joy.emotion, "喜");
        assert_eq!(joy.intensity, 2);
        assert!(joy.tags.contains(&"sparkling eyes".to_string()));
        assert_eq!(seeds.groups.len(), 8);
        assert!(seeds.groups.iter().any(|g| g.id == "catchlight"));
        assert!(seeds.links.iter().any(|l| l.trigger == "smile"));
    }
```

(他 5 件: 空 presets / 不正 emotion / intensity 0 / id 重複 / **ファイル欠落(presets.yaml なし → PresetError::Io)** — tempdir に破損 YAML を書き matches! で検証。presets.rs の既存テストと同型)

- [ ] **Step 2: 配線(state / main / test_support)**

AppState に `pub expressions: Arc<ExpressionSeeds>,`。main.rs は presets/slot_seeds と同じ起動エラー方針:

```rust
    let expressions =
        sd_prompt_studio_backend::services::expressions::ExpressionSeeds::load(
            &cli.seeds.join("expressions"),
        )
        .map_err(|e| anyhow::anyhow!("表情辞書のロードに失敗: {e}"))?;
```

test_support も `expect("test expressions")` で同型に追加。

- [ ] **Step 3: API の RED→GREEN(routers/presets.rs に追加)**

```rust
        .route("/seeds/expressions", get(expression_seeds))
```

```rust
/// GET /api/seeds/expressions — 表情辞書 + デザイナー用ガード閾値(RuleSet から同梱 = 単一ソース)
async fn expression_seeds(State(state): State<AppState>) -> impl IntoResponse {
    Json(serde_json::json!({
        "presets": state.expressions.presets,
        "groups": state.expressions.groups,
        "links": state.expressions.links,
        "guards": {
            "max_tags": state.rules.expression_overload.max_tags,
            "incoherent_pairs": state.rules.expression_incoherent.pairs,
        },
    }))
}
```

テスト:

```rust
    #[tokio::test]
    async fn 表情辞書をガード閾値込みで返す() {
        let (status, json) = get_json("/api/seeds/expressions").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["presets"].as_array().unwrap().len(), 26);
        assert_eq!(json["guards"]["max_tags"], 5);
        assert!(!json["guards"]["incoherent_pairs"].as_array().unwrap().is_empty());
        assert_eq!(json["groups"][0]["id"], "eyebrows");
    }
```

- [ ] **Step 4: 確認とコミット**

Run: `cd backend && cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check`
Expected: 全 PASS

```bash
git add backend/src/services/expressions.rs backend/src/services/mod.rs backend/src/routers/presets.rs backend/src/state.rs backend/src/main.rs backend/src/test_support.rs
git commit -m "feat(designer): 表情辞書ローダとGET /api/seeds/expressions [M3a]"
```

---

### Task 6: フロント基盤(型・hooks・ドラフト合成ロジック)

**Files:**
- Create: `frontend/src/types/expressions.ts` / `frontend/src/hooks/api/expressions.ts` / `frontend/src/utils/expressionDraft.ts`
- Test: `frontend/tests/utils/expressionDraft.test.ts`(新規)

**Interfaces(Task 7 が依存):**
- `ExpressionDraft { presetId: string | null; parts: Record<string, string | null>; extras: string[]; strength: number }`
  — **parts のセマンティクス(C1)**: キー不在 = そのまま / `null` =「なし」(グループのプリセット由来タグを外す)/ 文字列 = **グループ内置換**(プリセット由来の同グループタグを外して選択タグを入れる)
- `emptyDraft()` / `draftFromSlot(tags: SlotTag[])` / `deriveTags(draft, seeds): string[]` / `toSlotTags(draft, seeds): SlotTag[]` / `linkSuggestions(tags, links): {tag, reason}[]` / `guardMessages(tags, guards): string[]`

- [ ] **Step 1: types/expressions.ts(バックエンドのレスポンス形状と対応)**

```ts
// 表情辞書の型(backend routers/presets.rs の /api/seeds/expressions と対応)

export interface ExpressionPreset {
  id: string;
  emotion: string;
  label: string;
  intensity: number;
  tags: string[];
}

export interface PartGroup {
  id: string;
  label: string;
  tags: string[];
}

export interface ExpressionLink {
  trigger: string;
  tags: string[];
  reason: string;
}

export interface ExpressionGuards {
  max_tags: number;
  incoherent_pairs: [string, string][];
}

export interface ExpressionSeeds {
  presets: ExpressionPreset[];
  groups: PartGroup[];
  links: ExpressionLink[];
  guards: ExpressionGuards;
}
```

- [ ] **Step 2: hooks/api/expressions.ts(presets.ts と同型、staleTime Infinity)**

```ts
import { queryOptions } from "@tanstack/react-query";
import type { ExpressionSeeds } from "../../types/expressions";

export function expressionSeedsOptions() {
  return queryOptions({
    queryKey: ["seeds", "expressions"],
    queryFn: async (): Promise<ExpressionSeeds> => {
      const res = await fetch("/api/seeds/expressions");
      if (!res.ok) {
        throw new Error(`expression seeds failed: ${res.status}`);
      }
      return (await res.json()) as ExpressionSeeds;
    },
    staleTime: Infinity,
  });
}
```

- [ ] **Step 3: utils/expressionDraft.ts の RED→GREEN(純粋ロジック)**

テスト(expressionDraft.test.ts — 最低限このケース群):

```ts
// deriveTags: プリセット→パーツ→追加分の順で合成し重複除去
// toSlotTags: strength 1.0 相当は weight なし、0.8 は全タグに weight
// draftFromSlot: 既存タグは extras として読み込み、全タグ同一 weight なら strength 復元
// linkSuggestions: trigger 一致かつ未収録のみ、重複提案は 1 回
// guardMessages: 上限超過と破綻ペアの両方
import { describe, expect, it } from "vitest";
import {
  deriveTags,
  draftFromSlot,
  emptyDraft,
  guardMessages,
  linkSuggestions,
  toSlotTags,
} from "../../src/utils/expressionDraft";
import type { ExpressionSeeds } from "../../src/types/expressions";

const SEEDS: ExpressionSeeds = {
  presets: [
    {
      id: "joy",
      emotion: "喜",
      label: "喜び",
      intensity: 2,
      tags: ["smile", "happy", "open mouth", "sparkling eyes"],
    },
  ],
  groups: [
    { id: "eyes", label: "目", tags: ["sparkling eyes", "wide-eyed", "closed eyes"] },
    { id: "mouth-corner", label: "口角", tags: ["smile", "frown"] },
    { id: "mouth-open", label: "口の開閉", tags: ["open mouth", "parted lips"] },
    { id: "cheeks", label: "頬", tags: ["blush"] },
  ],
  links: [
    { trigger: "smile", tags: ["tareme", "blush"], reason: "目・頬の連動" },
  ],
  guards: { max_tags: 5, incoherent_pairs: [["wide-eyed", "open mouth"]] },
};

describe("expressionDraft", () => {
  it("deriveTagsはパーツ選択でグループ内のプリセットタグを置換する", () => {
    // mouth-open=parted lips → open mouth が置換され smile(口角)は残る。
    // eyes=null(なし)→ sparkling eyes が外れる。extras は末尾に加算
    const draft = {
      ...emptyDraft(),
      presetId: "joy",
      parts: { "mouth-open": "parted lips", eyes: null },
      extras: ["tears"],
    };
    expect(deriveTags(draft, SEEDS)).toEqual(["smile", "happy", "parted lips", "tears"]);
  });

  it("deriveTagsはパーツ未選択ならプリセットをそのまま使い重複を除く", () => {
    const draft = { ...emptyDraft(), presetId: "joy", extras: ["smile", "blush"] };
    expect(deriveTags(draft, SEEDS)).toEqual([
      "smile",
      "happy",
      "open mouth",
      "sparkling eyes",
      "blush",
    ]);
  });

  it("toSlotTagsはstrengthを全タグへ適用し1.0相当は素通し", () => {
    const draft = { ...emptyDraft(), extras: ["smile", "blush"], strength: 0.8 };
    expect(toSlotTags(draft, SEEDS)).toEqual([
      { name: "smile", weight: 0.8 },
      { name: "blush", weight: 0.8 },
    ]);
    const plain = { ...emptyDraft(), extras: ["smile"], strength: 1 };
    expect(toSlotTags(plain, SEEDS)).toEqual([{ name: "smile" }]);
  });

  it("draftFromSlotは既存タグをextrasに読み込み同一weightならstrengthを復元する", () => {
    const draft = draftFromSlot([
      { name: "smile", weight: 0.7 },
      { name: "blush", weight: 0.7 },
    ]);
    expect(draft.extras).toEqual(["smile", "blush"]);
    expect(draft.strength).toBe(0.7);
    const mixed = draftFromSlot([{ name: "smile", weight: 0.7 }, { name: "blush" }]);
    expect(mixed.strength).toBe(1);
  });

  it("linkSuggestionsはtrigger一致かつ未収録のタグだけを提案する", () => {
    expect(linkSuggestions(["smile", "blush"], SEEDS.links)).toEqual([
      { tag: "tareme", reason: "目・頬の連動" },
    ]);
    expect(linkSuggestions(["frown"], SEEDS.links)).toEqual([]);
  });

  it("guardMessagesは上限超過と破綻ペアを両方返す", () => {
    const tags = ["a", "b", "c", "d", "e", "wide-eyed", "open mouth"];
    const messages = guardMessages(tags, SEEDS.guards);
    expect(messages.some((m) => m.includes("5"))).toBe(true);
    expect(messages.some((m) => m.includes("wide-eyed"))).toBe(true);
    expect(guardMessages(["smile"], SEEDS.guards)).toEqual([]);
  });
});
```

実装:

```ts
// 表情デザイナーのドラフト合成(純粋ロジック。M3 設計 §4)
// - デザイナー内の状態はモーダルローカル(zustand に置かない)
// - 適用時に toSlotTags で SlotTag[] へ変換し replaceSlot でワンショット反映する
import type { SlotTag } from "../types/slots";
import type { ExpressionGuards, ExpressionLink, ExpressionSeeds } from "../types/expressions";

export interface ExpressionDraft {
  presetId: string | null;
  /** グループ id → 選択タグ(null = 未選択) */
  parts: Record<string, string | null>;
  /** 連動サジェスト採用分・既存スロットからの読み込み分 */
  extras: string[];
  /** 全体強度(全タグに同一 weight。1.0 は素通し) */
  strength: number;
}

export function emptyDraft(): ExpressionDraft {
  return { presetId: null, parts: {}, extras: [], strength: 1 };
}

// 既存の expression スロットを編集継続用に読み込む(プリセット逆引きはしない —
// タグ集合からの復元は多義的なため extras として保持する)。
// weight は全タグ一様(0.5〜1.5 = スライダー範囲)のときだけ strength に復元し、
// 非一様の場合は strength=1 とする(適用時に全体強度へ統一される仕様 — レビュー I3 の決定)
export function draftFromSlot(tags: SlotTag[]): ExpressionDraft {
  const weights = tags.map((t) => t.weight);
  const first = weights[0];
  const uniform =
    tags.length > 0 && first !== undefined && weights.every((w) => w === first);
  return {
    presetId: null,
    parts: {},
    extras: tags.map((t) => t.name),
    strength: uniform && first !== undefined ? first : 1,
  };
}

// プリセット → パーツ選択 → 追加分の順で合成する(先勝ちで重複除去)。
// パーツはグループ内置換: 選択(タグ or なし=null)があるグループのプリセット由来タグを外す
// (モックの「parted lips 選択で open mouth が消える」挙動。M3a レビュー C1)
export function deriveTags(draft: ExpressionDraft, seeds: ExpressionSeeds): string[] {
  const preset = seeds.presets.find((p) => p.id === draft.presetId);
  const touched = new Set(Object.keys(draft.parts));
  const groupOf = new Map<string, string>();
  for (const g of seeds.groups) {
    for (const t of g.tags) {
      groupOf.set(t, g.id);
    }
  }
  const base = (preset?.tags ?? []).filter((t) => {
    const gid = groupOf.get(t);
    return gid === undefined || !touched.has(gid);
  });
  const selected = seeds.groups
    .map((g) => draft.parts[g.id])
    .filter((t): t is string => typeof t === "string");
  return [...new Set([...base, ...selected, ...draft.extras])];
}

export function toSlotTags(draft: ExpressionDraft, seeds: ExpressionSeeds): SlotTag[] {
  const isPlain = Math.abs(draft.strength - 1) < 1e-9;
  return deriveTags(draft, seeds).map((name) =>
    isPlain ? { name } : { name, weight: draft.strength },
  );
}

export function linkSuggestions(
  tags: string[],
  links: ExpressionLink[],
): { tag: string; reason: string }[] {
  const current = new Set(tags);
  const seen = new Set<string>();
  const out: { tag: string; reason: string }[] = [];
  for (const link of links) {
    if (!current.has(link.trigger)) {
      continue;
    }
    for (const tag of link.tags) {
      if (!current.has(tag) && !seen.has(tag)) {
        seen.add(tag);
        out.push({ tag, reason: link.reason });
      }
    }
  }
  return out;
}

// デザイナー内のガードカード(検証エンジンと同じ辞書を API 経由で受ける = 単一ソース)
export function guardMessages(tags: string[], guards: ExpressionGuards): string[] {
  const messages: string[] = [];
  if (tags.length > guards.max_tags) {
    messages.push(
      `表情タグが ${tags.length} 個あります(${guards.max_tags} 個を超えると平均化して逆効果になります)`,
    );
  }
  const current = new Set(tags);
  for (const [a, b] of guards.incoherent_pairs) {
    if (current.has(a) && current.has(b)) {
      messages.push(`「${a}」と「${b}」は破綻しやすい組み合わせです(開目+開口)`);
    }
  }
  return messages;
}
```

- [ ] **Step 4: 確認とコミット**

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS

```bash
git add frontend/src/types/expressions.ts frontend/src/hooks/api/expressions.ts frontend/src/utils/expressionDraft.ts frontend/tests/utils/expressionDraft.test.ts
git commit -m "feat(designer): 表情辞書の型とドラフト合成ロジック [M3a]"
```

---

### Task 7: ExpressionDesigner モーダル + 起動導線

**Files:**
- Create: `frontend/src/components/ExpressionDesigner.tsx`
- Modify: `frontend/src/components/SlotSection.tsx`(`headerAction` 汎用 prop 追加 — M3b の画風デザイナーも同じ口で載る)/ `frontend/src/components/SlotBoard.tsx`(expression 軸にボタン+モーダル開閉)
- Test: `frontend/tests/components/ExpressionDesigner.test.tsx`(新規)

- [ ] **Step 1: SlotSection に headerAction prop を追加**

`SlotSectionProps` に `headerAction?: ReactNode;` を追加し(import を
`import { useState, type ReactNode } from "react";` に変更)、`<h3>` を flex 行にして右端に描画:

```tsx
      <div className="mb-1.5 flex items-center justify-between">
        <h3 className="text-xs font-bold text-muted">{SLOT_LABELS[axis]}</h3>
        {headerAction}
      </div>
```

SlotBoard.tsx: `const [designerOpen, setDesignerOpen] = useState(false);` を追加し、
`EDITABLE_SLOTS.map` 内で expression 軸のみ:

```tsx
          headerAction={
            axis === "expression" ? (
              <button
                type="button"
                onClick={() => setDesignerOpen(true)}
                className="cursor-pointer text-xs text-accent hover:underline"
              >
                🎭 表情デザイナー
              </button>
            ) : undefined
          }
```

を渡し、末尾に `{designerOpen && <ExpressionDesigner onClose={() => setDesignerOpen(false)} />}`。

- [ ] **Step 2: ExpressionDesigner.tsx を実装**

```tsx
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { expressionSeedsOptions } from "../hooks/api/expressions";
import { useSlotStore } from "../stores/slotStore";
import {
  deriveTags,
  draftFromSlot,
  guardMessages,
  linkSuggestions,
  toSlotTags,
} from "../utils/expressionDraft";
import type { ExpressionDraft } from "../utils/expressionDraft";

interface ExpressionDesignerProps {
  onClose: () => void;
}

const CHIP =
  "cursor-pointer rounded-full border px-2 py-0.5 font-mono text-[11px] transition-colors";
const CHIP_OFF = "border-line text-muted hover:bg-s2";
const CHIP_ON = "border-accent bg-s3 text-fg";

// 表情デザイナー(M3 設計 §4): プリセット・パーツ・強度からドラフトを合成し、
// expression スロットへワンショット適用する(状態はモーダルローカル)
export function ExpressionDesigner({ onClose }: ExpressionDesignerProps) {
  const seedsQuery = useQuery(expressionSeedsOptions());
  const slots = useSlotStore((s) => s.slots);
  const replaceSlot = useSlotStore((s) => s.replaceSlot);
  const [draft, setDraft] = useState<ExpressionDraft>(() => draftFromSlot(slots.expression));
  const [emotion, setEmotion] = useState<string | null>(null);

  const seeds = seedsQuery.data;
  // ローディング/エラー中も共通シェル(ヘッダ+✕)を出し、閉じる手段を常に確保する(レビュー I2)
  if (seeds === undefined) {
    return (
      <div
        className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
        role="dialog"
        aria-label="表情デザイナー"
      >
        <div className="w-[420px] rounded-lg border border-line bg-s1">
          <header className="flex items-center justify-between border-b border-line px-4 py-2">
            <h2 className="text-sm font-bold">🎭 表情デザイナー</h2>
            <button
              type="button"
              aria-label="閉じる"
              onClick={onClose}
              className="cursor-pointer text-muted hover:text-fg"
            >
              ✕
            </button>
          </header>
          <p className="p-6 text-xs text-muted">
            {seedsQuery.isError ? "表情辞書を読み込めませんでした" : "読み込み中…"}
          </p>
        </div>
      </div>
    );
  }

  // 感情チップは辞書の全分類(12 感情 + 無 = 13)。設計の「12分類」は 12 感情+無の意
  const emotions = [...new Set(seeds.presets.map((p) => p.emotion))];
  const variants = seeds.presets.filter((p) => emotion === null || p.emotion === emotion);
  const tags = deriveTags(draft, seeds);
  const suggestions = linkSuggestions(tags, seeds.links);
  const guards = guardMessages(tags, seeds.guards);

  // パーツ選択: 同値の再クリックで「そのまま」(キー削除)へ戻す。null =「なし」
  const togglePart = (groupId: string, tag: string | null) =>
    setDraft((d) => {
      const parts = { ...d.parts };
      if (groupId in parts && parts[groupId] === tag) {
        delete parts[groupId];
      } else {
        parts[groupId] = tag;
      }
      return { ...d, parts };
    });

  return (
    <div
      className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
      role="dialog"
      aria-label="表情デザイナー"
    >
      <div className="grid h-[640px] w-[900px] max-w-[95vw] grid-rows-[auto_1fr_auto] rounded-lg border border-line bg-s1">
        <header className="flex items-center justify-between border-b border-line px-4 py-2">
          <h2 className="text-sm font-bold">🎭 表情デザイナー</h2>
          <button
            type="button"
            aria-label="閉じる"
            onClick={onClose}
            className="cursor-pointer text-muted hover:text-fg"
          >
            ✕
          </button>
        </header>
        <div className="grid min-h-0 grid-cols-[1fr_340px]">
          <div className="min-h-0 overflow-y-auto border-r border-line p-4">
            <h3 className="mb-1.5 text-xs font-bold text-muted">感情</h3>
            <div className="mb-3 flex flex-wrap gap-1">
              {emotions.map((e) => (
                <button
                  key={e}
                  type="button"
                  onClick={() => setEmotion(emotion === e ? null : e)}
                  className={`${CHIP} ${emotion === e ? CHIP_ON : CHIP_OFF}`}
                >
                  {e}
                </button>
              ))}
            </div>
            <h3 className="mb-1.5 text-xs font-bold text-muted">プリセット</h3>
            <div className="mb-3 flex flex-col gap-1">
              {variants.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  onClick={() =>
                    setDraft((d) => ({ ...d, presetId: d.presetId === p.id ? null : p.id }))
                  }
                  className={`cursor-pointer rounded border px-2 py-1.5 text-left text-xs ${
                    draft.presetId === p.id ? CHIP_ON : CHIP_OFF
                  }`}
                >
                  <span className="font-bold">
                    {p.label} <span className="text-muted">({p.emotion}・強度{p.intensity})</span>
                  </span>
                  <span className="block truncate font-mono text-[11px] text-muted">
                    {p.tags.join(", ")}
                  </span>
                </button>
              ))}
            </div>
            <h3 className="mb-1.5 text-xs font-bold text-muted">パーツ別調整</h3>
            {seeds.groups.map((g) => (
              <div key={g.id} className="mb-2" data-testid={`part-group-${g.id}`}>
                <p className="mb-1 text-[11px] text-muted">{g.label}</p>
                <div className="flex flex-wrap gap-1">
                  <button
                    type="button"
                    onClick={() => togglePart(g.id, null)}
                    className={`${CHIP} ${
                      g.id in draft.parts && draft.parts[g.id] === null ? CHIP_ON : CHIP_OFF
                    }`}
                  >
                    なし
                  </button>
                  {g.tags.map((tag) => (
                    <button
                      key={tag}
                      type="button"
                      onClick={() => togglePart(g.id, tag)}
                      className={`${CHIP} ${draft.parts[g.id] === tag ? CHIP_ON : CHIP_OFF}`}
                    >
                      {tag}
                    </button>
                  ))}
                </div>
              </div>
            ))}
          </div>
          <div className="min-h-0 overflow-y-auto p-4">
            <h3 className="mb-1.5 text-xs font-bold text-muted">
              構成中のタグ({tags.length} 個 / 上限目安 {seeds.guards.max_tags})
            </h3>
            <div className="mb-3 flex flex-wrap gap-1" data-testid="designer-tags">
              {tags.map((tag) => (
                <span key={tag} className="rounded-lg border border-line bg-s2 px-2 py-1 font-mono text-xs">
                  {tag}
                </span>
              ))}
            </div>
            <label className="mb-3 block text-xs text-muted">
              全体強度 {draft.strength.toFixed(2)}(1.0 = 素通し。適用時に全タグへ統一)
              <input
                type="range"
                min="0.5"
                max="1.5"
                step="0.05"
                value={draft.strength}
                onChange={(e) => setDraft((d) => ({ ...d, strength: Number(e.target.value) }))}
                className="w-full"
              />
            </label>
            {suggestions.length > 0 && (
              <div className="mb-3">
                <h3 className="mb-1.5 text-xs font-bold text-muted">連動サジェスト</h3>
                <div className="flex flex-wrap gap-1">
                  {suggestions.map((s) => (
                    <button
                      key={s.tag}
                      type="button"
                      title={s.reason}
                      onClick={() =>
                        setDraft((d) => ({ ...d, extras: [...d.extras, s.tag] }))
                      }
                      className={`${CHIP} border-dashed ${CHIP_OFF}`}
                    >
                      + {s.tag}
                    </button>
                  ))}
                </div>
              </div>
            )}
            {guards.length > 0 && (
              <div className="mb-3 flex flex-col gap-1" data-testid="designer-guards">
                {guards.map((m) => (
                  <p key={m} className="rounded border border-warn/50 px-2 py-1 text-xs text-warn">
                    {m}
                  </p>
                ))}
              </div>
            )}
          </div>
        </div>
        <footer className="flex justify-end gap-2 border-t border-line px-4 py-2">
          <button
            type="button"
            onClick={() => setDraft(draftFromSlot([]))}
            className="cursor-pointer rounded border border-line px-3 py-1 text-xs text-muted hover:bg-s2"
          >
            リセット
          </button>
          <button
            type="button"
            disabled={tags.length === 0}
            onClick={() => {
              replaceSlot("expression", toSlotTags(draft, seeds));
              onClose();
            }}
            className="cursor-pointer rounded border border-accent/60 bg-s2 px-3 py-1 text-xs text-fg hover:bg-s3 disabled:cursor-default disabled:opacity-30"
          >
            表情スロットに適用
          </button>
        </footer>
      </div>
    </div>
  );
}
```

- [ ] **Step 3: コンポーネントテスト(RED→GREEN)**

ExpressionDesigner.test.tsx(fetch を SEEDS 相当でスタブ、QueryClientProvider で包む —
ImportModal.test.tsx と同型)。ケース:

1. プリセット選択で構成中タグに反映される(`designer-tags` に smile 等)
2. パーツ選択のトグル(同グループ択一・再クリックで解除)
3. 連動サジェストの採用で extras に追加され、チップが提案から消える
4. ガード表示(6 個超のプリセット+パーツ構成で `designer-guards` に上限メッセージ)
5. 適用で `slots.expression` が `toSlotTags` の結果に置換され onClose が呼ばれる(強度 0.8 で weight 付き)
6. 既存スロット(タグ 2 個・weight 0.7)を開くと構成中タグに読み込まれる

SlotBoard.test.tsx に追加: expression 軸に「🎭 表情デザイナー」ボタンが出る/他軸には出ない。

- [ ] **Step 4: 確認とコミット**

Run: `cd frontend && npm test && npm run typecheck && cd .. && npx oxlint frontend/ e2e/`
Expected: 全 PASS

```bash
git add frontend/src/components/ frontend/tests/components/
git commit -m "feat(designer): 表情デザイナーモーダルと起動導線 [M3a]"
```

---

### Task 8: e2e(デザイナー起動 → プリセット → 適用 → 直列化)

**Files:**
- Create: `e2e/tests/expression-designer.test.ts`

- [ ] **Step 1: e2e を書く**

```ts
import { expect, test } from "@playwright/test";

// M3a DoD: デザイナー経由の適用が表情スロットに反映され、直列化に出る
test("表情デザイナーでプリセットを適用すると表情スロットと直列化に反映される", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByLabel("モデル")).not.toHaveValue("");

  await page.getByRole("button", { name: "🎭 表情デザイナー" }).click();
  const dialog = page.getByRole("dialog", { name: "表情デザイナー" });
  await expect(dialog).toBeVisible();

  // 感情で絞り込み → プリセット選択 → 構成中タグに反映
  await dialog.getByRole("button", { name: "喜", exact: true }).click();
  await dialog.getByRole("button", { name: /^喜び/ }).click();
  await expect(dialog.getByTestId("designer-tags")).toContainText("smile");

  await dialog.getByRole("button", { name: "表情スロットに適用" }).click();
  await expect(dialog).not.toBeVisible();
  await expect(page.getByTestId("slot-expression")).toContainText("smile");
  await expect(page.getByTestId("prompt-preview")).toContainText("smile", { timeout: 10_000 });
});
```

補足: ミニカタログに happy / sparkling eyes は無いため unknown-tag 警告が出るが、
フローの検証には影響しない(アサーション対象にしない)。

- [ ] **Step 2: 実行とフレーク検査**

Run: `npm run test:e2e`
Expected: 既存 7 本 + 新規 1 本 = 8 本 PASS

Run: `for i in 1 2 3 4 5; do npm run test:e2e -- expression-designer || break; done`
Expected: 5 回連続 PASS

- [ ] **Step 3: コミット**

```bash
git add e2e/tests/expression-designer.test.ts
git commit -m "test(e2e): 表情デザイナー適用のM3aフロー [M3a]"
```

---

### Task 9: 全スイート最終検証 + CLAUDE.md 更新

- [ ] **Step 1: 全自動スイート**(各 Expected: 全 PASS / warning なし)

```bash
cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd frontend && npm run typecheck && npm test && npm run build
npx oxlint frontend/ e2e/
cd pipeline && python3 -m pytest tests/ -v
npm run test:e2e
```

- [ ] **Step 2: 実カタログでの手動確認**

`cd backend && cargo run` で起動し:

```bash
curl -s localhost:8000/api/seeds/expressions | python3 -m json.tool | head -40
# 期待: presets 26 件・groups 7 件・guards.max_tags=5
curl -s localhost:8000/api/compose -X POST -H 'content-type: application/json' \
  -d '{"model":"illustrious-xl-v01","slots":{"expression":[{"name":"wide-eyed"},{"name":"open mouth"},{"name":"a"},{"name":"b"},{"name":"c"},{"name":"d"}]}}' | python3 -m json.tool
# 期待: expression-overload(warning)と expression-incoherent(info)が warnings に載る
```

UI 目視(デザイナー起動→選択→強度→適用→警告連動)は人間の確認待ちと report に明記。

- [ ] **Step 3: 旧情報の docs 是正(レビュー M3/M7)**

- `docs/superpowers/specs/2026-07-08-m3-design.md` §1: 「bedroom eyes は実在」の記述を削除
  (実カタログで非実在を再確認済み)。links の例の `suggest:` キーを実装どおり `tags:` に修正
- `docs/spec-product.md` §3.2 ハイライト分離の例示タグを実在タグ(`gradient eyes, eye reflection`)へ修正

```bash
git add docs/
git commit -m "docs: 表情辞書の実在確認結果をspecへ追随 [M3a]"
```

- [ ] **Step 4: CLAUDE.md の「現在の状態」を M3a 完了(M3b これから)に更新しコミット**

```bash
git add CLAUDE.md
git commit -m "docs: M3a完了を反映(表情デザイナー) [M3a]"
```

---

## Verification(プラン全体)

- **DoD(roadmap M3 の表情分)**: デザイナー経由の適用が表情スロットに反映され、モックと同等の
  2 カラム UI(感情グリッド・バリアント・パーツ・強度・連動・ガード・適用)→ Task 7 + Task 8 e2e
- 新検証ルール 2 本は正例・負例 rstest(Task 4)。ガード表示は同一辞書の API 配信(Task 5-7)
- 辞書は全語突合済み+pipeline validate_seeds で恒常検証(Task 3)
- Tidy First 9 項目の回収: Task 1(4 件)+ Task 2(5 件)。Docker UID(任意)は M3b/M4 送りのまま

## プラン自己レビュー済み事項(実装者への注意)

1. 辞書データの転記はバイト単位。**非実在タグ(gentle happy smile 等)を「知見にあるから」と
   足さないこと** — 突合済みリストが正
2. ExpressionSeeds のガード配信は RuleSet から詰める(seeds/rules が単一ソース。
   expressions 側に閾値を複製しない)
3. SlotSection の headerAction は M3b(画風)でも使う汎用口 — expression 固有の名前にしない
4. デザイナーの適用は replaceSlot(置換)。既存タグは draftFromSlot が extras に読み込むため
   編集継続でき、意図しないマージは起きない
5. e2e の絵文字入りボタン名(`🎭 表情デザイナー`)は getByRole の name 完全一致で拾えることを
   Task 7 のコンポーネントテストでも同じクエリで担保する

## Execution Handoff

Plan complete and saved to `docs/superpowers/plans/2026-07-08-m3a-expression-designer.md`.
実行は superpowers:subagent-driven-development。実行前に plan-reviewer(codex 併用)でチェックする。


