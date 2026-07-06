# Git 規約

## Conventional Commits
```
<type>(<scope>): <summary>
```

| Type | 用途 |
|------|------|
| `feat` | 新機能追加 |
| `fix` | バグ修正 |
| `refactor` | リファクタリング(振る舞い変更なし) |
| `chore` | ビルド・設定・依存関係 |
| `test` | テスト追加・修正 |
| `docs` | ドキュメント |
| `perf` | パフォーマンス改善 |

Scope 例: `feat(builder)`, `feat(compose)`, `fix(validate)`, `chore(pipeline)`, `feat(catalog)`, `feat(designer)`

## 原則
- summary は50文字以内、日本語可
- 1つの論理的な変更単位ごとにコミット。テストが通る状態でコミットする
- リファクタリング完了後、機能追加の前にコミットする(Tidy First)
- マイルストーン参照があれば付記: `feat(compose): 直列化エンジン実装 [M2]`

## Pre-commit
- Husky + lint-staged が自動実行
- Frontend/e2e: oxlint + oxfmt --write
- Backend: cargo fmt --check + cargo clippy --all-targets -- -D warnings

## ブランチ戦略
- `main` — 安定版
- `feat/<description>` — 機能開発
