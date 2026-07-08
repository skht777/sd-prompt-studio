# テスト戦略

## テスト哲学
- TDD の **Red → Green → Refactor** サイクルを小刻みに回す。失敗するテストを先に書く
- テスト名は日本語で振る舞いを記述(例: `fn 品質タグを末尾に配置する()`)
- テストの可読性は実装コードと同等に重視。モックよりフィクスチャを優先

## バックエンド — Rust
- ユニットテスト: 各モジュール内 `#[cfg(test)]`、統合テスト: `backend/tests/`
- HTTP テスト: `tower::ServiceExt::oneshot` で Router を直接叩く
- パラメータ化: `rstest`、スナップショット: `insta`(直列化結果の JSON 比較に活用)
- テスト用 DB: `tempfile` + 最小の catalog スキーマを組み立てるヘルパを共有する

### 重点領域(このプロジェクトの生命線)
- **文法エンジン(compose)**: モデルプリセット×スロット構造の直列化を insta スナップショットで固定
- **検証エンジン(validate)**: ルールごとに正例・負例をパラメータ化テストで網羅
- **トークンカウント**: 75/150 境界、チャンク跨ぎ、BREAK 挿入の境界値テスト必須

## フロントエンド — Vitest + Testing Library
- テストは `frontend/tests/`(src とミラー構成)、環境 jsdom
- ストア/フックのユニットテスト + コンポーネントレンダリングテスト

## E2E — Playwright
- `e2e/tests/*.test.ts`。webServer が backend/frontend を専用ポートで自動起動
- スモーク(疎通)は常に維持し、主要フロー(タグ選択→直列化→コピー)を機能単位で追加
- 消える要素の否定検証は `expect(locator).not.toBeVisible()` を使う(`not.toContainText` は要素が DOM ごと消えると 0 要素でタイムアウトする)

## 実行
```bash
cd backend && cargo test              # 全テスト / -- --nocapture で出力付き
cd frontend && npm test               # vitest
npm run test:e2e                      # Playwright
```
