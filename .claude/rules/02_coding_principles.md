# コーディング規約

## 命名規則

### Rust (backend)
- モジュール / ファイル: `snake_case.rs`、構造体 / 列挙型 / トレイト: `PascalCase`
- 関数 / 変数 / フィールド: `snake_case`、定数: `UPPER_SNAKE_CASE`
- Boolean 変数: `is_`, `has_`, `should_`, `can_` プレフィックス

### TypeScript (frontend)
- コンポーネント / ページ: `PascalCase.tsx`
- フック: `use` + `camelCase.ts`、ストア / ユーティリティ: `camelCase.ts`
- 定数: `UPPER_SNAKE_CASE`、Boolean: `is`, `has`, `should`, `can` プレフィックス
- Props 型: `interface XxxProps`(type alias ではなく interface)

## 関数設計
- 単一責任原則。Early Return とガード節でネストを浅く保つ
- 引数は3つ以下を目安。多い場合はオブジェクトにまとめる

## ファイル設計
- 1ファイル最大500行(空行・コメント除外)を目安に分割
- 1コンポーネント1ファイル。名前付きエクスポート基本(default export はページのみ)

## フォーマット

### Rust
- rustfmt(edition 2024, max_width 100)。`use` 順序は rustfmt 自動
- `clippy::pedantic` 基本、許容 lint は `Cargo.toml [lints]` で管理(ソース内 `#![allow]` は使わない)
- エラー型は `thiserror`。`anyhow` はテストと main.rs のみ
- `unwrap()` / `expect()` はテスト以外禁止。`?` で伝播
- `clone()` の安易な使用を避け、借用で解決できないか検討

### TypeScript
- double quotes, semicolons, 2-space indent(oxfmt)
- lint は ルートの `.oxlintrc.json`(oxlint)。`any` 禁止
