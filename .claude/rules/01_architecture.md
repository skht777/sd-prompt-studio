# アーキテクチャ

詳細は `docs/spec-architecture.md` を正とする。ここでは依存方向の不変条件のみ定める。

## モノレポ構成
```
backend/   Rust axum — API・文法エンジン・検証エンジン
frontend/  React 19 + Vite 8 — ビルダー UI
e2e/       Playwright(専用ポート 8801/5874)
pipeline/  Python — catalog.sqlite のオフライン生成(アプリ実行時は不要)
seeds/     手整備の辞書 YAML(コミット対象。プリセット・表情・ルール)
data/      生成物(gitignored): catalog.sqlite / user.sqlite
design/    UI モック(claude.ai/design と同期)
```

## 依存方向(必ず維持)
- backend: `routers → services → 外部クレート/std`。routers は services 経由でのみ DB/FS にアクセス
- 文法エンジン(compose)・検証エンジン(validate)は **純粋ロジック**として services に置き、HTTP から分離する
- frontend: サーバー状態は TanStack Query(`hooks/api/` に queryOptions 集約)、UI 状態のみ zustand
- pipeline はアプリから import されない(成果物 SQLite だけがインターフェース)

## 中核ドメイン概念
- **スロット構造**: プロンプト = 軸別タグ集合(spec-product §2.1 の15スロット)
- **モデルプリセット**: seeds/models/*.yaml。タグ順・品質タグ・ネガはプリセット駆動(ハードコード禁止)
- **75トークンルール**: 直列化・UI・検証の全層で第一級制約(spec-product §2.4)
