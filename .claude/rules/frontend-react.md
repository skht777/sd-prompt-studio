---
paths:
  - "frontend/src/**/*.{ts,tsx}"
---

# React 固有規約

## Components
- 関数コンポーネントのみ。1コンポーネント1ファイル(ファイル名 = コンポーネント名)
- Props は interface で定義し、関数シグネチャで分割代入する

## State Management
- サーバーデータ(タグ検索・プリセット・compose 結果・レシピ)はすべて TanStack Query
- queryOptions は `hooks/api/` に集約し、キャッシュキーをページ側と一致させる
- zustand は UI 状態のみ(編集中のスロット構造、パネル開閉、選択中チップ等)
- サーバー状態を zustand に複製しない
- compose/validate はバックエンド API を debounce して呼ぶ(結果をローカルで再計算しない)

## Hooks
- カスタムフックは `use` プレフィックス。ロジックはフックへ、コンポーネントは表示に集中
- タグカタログ(数万件)は `@tanstack/react-virtual` で仮想化する

## Styling
- Tailwind CSS v4 ユーティリティのみ。inline style・CSS modules 禁止
  (例外: 仮想化の座標計算などランタイム計算値のみ inline を許容)
- ダークテーマ固定。色は `src/index.css` の `@theme` トークン
  (`bg-bg` / `bg-s1..s3` / `text-fg` / `text-muted` / 軸カラー `*-ax-<axis>`)を使う。生の hex を書かない
- デザイン変更時は `design/` のモック(claude.ai/design 同期)と整合を保つ

## タグ表示の共通規約
- タグ名は常に等幅フォント(`font-mono`)で表示する
- 軸カラーは spec-product §2.1 の 14 軸に対応。新しい軸を勝手に増やさない
- 日本語ラベルは翻訳品質階層を尊重(機械翻訳分は「機」バッジ付き、07_data_rules.md 参照)
