---
name: plan-context-injector
description: >
  プラン策定中に関連するプロジェクトルールを分析し、プランの Context セクションに
  制約条件として注入する。「ルールを注入して」「コンテキスト注入」等で発動。
allowed-tools: Read, Grep, Glob
---

# plan-context-injector

プラン策定中のプランファイルに、プロジェクトの重要なルールを選択的に注入するスキル。

## 動作原則

### 1. 共通注意事項の注入（常時）

AGENTS.md の「開発規約」セクションを読み、その内容を必ず注入する。
これにはTDD、Git Workflow、計画書の保管などプロジェクト共通の注意事項が含まれる。

### 2. 変更スコープに応じたルール注入

プランの変更対象（Files セクション等）を分析し、関連するルールファイルを `.claude/rules/` から読む。
各ルールのキーポイントを **3行以内** で要約して注入する。

選定判断の例:
- backend 変更 → `backend-rust.md` の該当部分
- frontend 変更 → `frontend-react.md` の該当部分
- 辞書・カタログ・pipeline を触る → `07_data_rules.md`（再配布不可・参照パス・タグ検証）
- テスト追加を伴う → `04_testing.md`
- UI 変更 → studio-design-system スキル + `frontend-react.md` のトークン規約

常に参照:
- `01_architecture.md` → 依存方向ルール・プリセット駆動
- `02_coding_principles.md` → 命名規則・関数設計

具体的な選定判断はタスクの内容に応じて柔軟に行う。

### 3. 注入形式

プランの Context セクション末尾に以下のサブセクションを追加する:

```markdown
### 適用ルール

**共通注意事項（AGENTS.md）:**
- TDD: Red → Green → Refactor を小刻みに回す
- Git: 1つの論理的変更単位ごとにコミット、Tidy First
- 計画書: docs/plan-*.md に保存

**関連ルール:**
- 01_architecture: routers → services の依存方向。compose/validate は純粋ロジック。プリセット駆動
- 07_data_rules: catalog.sqlite 再配布不可、外部資産パスの非表出、存在しないタグの混入防止
- ...（変更スコープに応じて追加）
```

### 4. コンテキストウィンドウ効率

- ルールファイルの全文をプランに貼り付けない
- 「該当する制約」のみを3行以内の要約で注入する
- セキュリティルールのみ、影響がある場合にやや詳細に記載する

## 対象プランファイル

- ユーザーが指定したファイル、または直近で作成/編集した `docs/plan-*.md` を対象とする
- プランモード中の `~/.claude/plans/` 内のプランファイルも対象
