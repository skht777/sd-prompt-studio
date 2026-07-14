# sd-prompt-studio

Danbooru タグベースのアニメ系画像生成モデル(Illustrious XL / NoobAI-XL 系統)向けプロンプト作成支援ツール。
プロンプトを「軸(ロケーション/カメラ/表情/服装…)別のスロット構造」として分解・再構成し、
モデル別文法(タグ順・品質タグ・ネガティブ)を自動適用する。

## 現在の状態

M1 完了(catalog pipeline / タグ検索 / 最小ビルダー)、M2a 完了(プリセット駆動文法エンジン:
seeds/models 5プリセット・エイリアス正準化・重み・ネガ出力・モデルセレクタ)、M2b 完了(検証エンジン
11ルール・decompose・レシピ保存。UI でワンクリック修正/インポート/保存が一通り動く)、**M3 完了**
(M3a: 表情デザイナー — seeds/expressions 26プリセット・8グループ、連動ガイド・タグ数ガード、検証ルール
expression-overload/expression-incoherent の2本追加。M3b: 画風デザイナー — アーティスト検索+効き予測
バッジ・年代/メディアタグ・重みブレンド、LoRA 最小形(user.sqlite v2 移行・別レーン lora_suffix・
lora-overload 警告)、バジェットバー(per_tag.axis によるスロット別色分け))、**M3.5 完了**(タグ
ディスカバリー: wiki タググループ階層の catalog 取り込み・ブラウズモード・タグ詳細ポップオーバーの
横歩き・スロット導線)、**開始体験(シーンの種)完了**(M4 前チェックポイントの成果。blank canvas
対策: 空きシーン6軸への部分レシピ 9 種を 1 クリック投入するスタートパネル(挿入型/縮退バー/Undo
トースト)+補助導線+空状態案内。seeds/starters + GET /api/starters + validate_seeds 突合。
spec: `docs/superpowers/specs/2026-07-12-scene-starters-design.md`)、**M4a 完了**(共起サジェスト:
pipeline 第2段 — stats DB からの共起事前計算(count/PMI・axis_b 別 top-K・両方向格納・meta 記録・
上流アクセスの read-only 統一)+ mini fixture 経路。GET /api/suggest(一致数→PMI→count、
SUGGEST_AXES 9 軸、エイリアス正準化、縮退)。スロット直下のサジェスト行(点線チップ+PMI/連動ラベル・
✨で 10 件展開・300ms debounce 一元化)。spec: `docs/superpowers/specs/2026-07-08-m4-design.md`
§1〜§4(2026-07-13 見直し確定版))、**M4b 完了**(エクスポート 3 形式: POST /api/export が
text(A1111 風 — ネガ行+推奨パラメータ # 注記+LoRA行)/wildcard(prompt-template.txt+軸別 sdps/*.txt、
ネガ非収録)/json(recipe.json、schema `sd-prompt-studio/recipe@1`)を返却。フロントは
ExportModal(結果プレビュー+保存+text コピー)+ utils/download.ts、PreviewPane にエクスポート
導線。e2e 新規2本(export-flow / recipe-export)で「レシピ保存→開く→エクスポート」まで主要フロー
全区間を網羅。spec: `docs/superpowers/specs/2026-07-08-m4-design.md` §5〜§7)、**M5 完了**(軸別
定番辞書: seeds/defaults 7 軸・GET /api/defaults(post_count 付き)、ブラウズ各軸の定番ピン留め+空
スロットの定番縮退(タグ投入で共起サジェストへ切替)。同梱テンプレ: seeds/templates 7 本・GET
/api/templates、レシピ一覧の読取専用テンプレレーン(開くとモデル切替+ボード展開、保存で通常
レシピ化)。スターター 9→27 種、pipeline validate_seeds 拡張(defaults/templates 突合・エイリアス
表記はエラー化・低頻度警告)。e2e template-flow 追加(全 20 本)。
spec: `docs/superpowers/specs/2026-07-14-m5-design.md`)。
**M1〜M5 完走**。次は **M6(レシピ運用強化。着手前チェックポイントあり)**。工程は
`docs/superpowers/specs/2026-07-14-roadmap-m5-m6-design.md` を参照。
まず docs/ の仕様書を読むこと:

- `docs/spec-product.md` — プロダクト仕様(スロット構造、文法エンジン、表情/画風デザイナー、検証ルール、データ辞書の出典)
- `docs/spec-architecture.md` — 技術構成(Rust axum + React、pipeline、スキーマ、マイルストーン)
- デザインモック: `design/`(claude.ai/design の「sd-prompt-studio」プロジェクトと同期)

## 技術スタック

- backend/: Rust edition 2024 + axum 0.8 + rusqlite(bundled, FTS5)。レイヤー規約 `routers → services`
- frontend/: React 19 + Vite 8 + TypeScript + Tailwind v4 + TanStack Query + zustand
- pipeline/: Python(オフラインで data/catalog.sqlite を生成。アプリ実行時は Python 不要)
- lint: oxlint/oxfmt(TS)、clippy pedantic + fmt(Rust)。e2e: Playwright
- ハーネスの参考実装: ローカルの稼働プロジェクト(参照先は `CLAUDE.local.md`)

## Commands

```bash
# 開発サーバー (別ターミナルで並走)
cd backend && cargo run                 # API: http://localhost:8000 (--catalog / 環境変数 CATALOG_PATH で catalog.sqlite を指定。既定 ../data/catalog.sqlite)
cd frontend && npm run dev              # UI:  http://localhost:5173 (/api は 8000 へ proxy)

# バックエンド
cd backend && cargo fmt --check         # 整形チェック
cd backend && cargo clippy --all-targets -- -D warnings
cd backend && cargo test

# フロントエンド
npx oxlint frontend/ e2e/               # ルートから (設定は .oxlintrc.json)
cd frontend && npm run typecheck
cd frontend && npm test                 # vitest
cd frontend && npm run build            # tsc -b && vite build

# データパイプライン (catalog.sqlite 生成)
cd pipeline && python3 -m pytest tests/ -v
cd pipeline && python3 build_catalog.py --mini --out /tmp/catalog-mini.sqlite

# E2E (backend/frontend を専用ポート 8801/5874 で自動起動)
npm run test:e2e

# Docker
scripts/docker-up.sh                    # 推奨: ポート自動選択(8000→8100…)+data/権限回避+ヘルス待ち。down/logs サブコマンドあり
docker compose up --build               # 素の起動 (http://localhost:8000)
```

## 外部資産(参照のみ・コピー元)

具体的なパス・出典・取り扱い注意は `CLAUDE.local.md`(gitignored)を参照。
外部資産の実パスや出典をコミット対象ファイルに書かないこと。
コーパス派生データ(catalog.sqlite)は再配布不可。data/ は gitignore を維持する。

## 開発規約

詳細は `.claude/rules/` を参照(自動ロードされる)。要点:

- TDD: Red → Green → Refactor を小刻みに。テスト名は日本語で振る舞いを記述(`04_testing.md`)
- 1 論理変更 = 1 コミット(Conventional Commits、`03_git_rules.md`)。リファクタと機能追加は別コミット
- 仕様は `docs/spec-*.md`(コミット)、作業計画は `docs/plan-*.md`(gitignored、`06_planning.md`)
- モデル固有値はハードコードせず seeds/ に置く。データ資産の再配布禁止・参照パス規約は `07_data_rules.md`

## 実装時に特に気を付けたいこと

### TDD
- Red → Green → Refactor を小刻みに回す
- 失敗するテストを先に書いてから最小限の実装
- テスト名は日本語で振る舞いを記述

### Git Workflow
- 1つの論理的な変更単位ごとにコミットする（テストが通る状態で）
- リファクタリングと機能追加は別コミット（Tidy First）
- 作業完了時にコミットを忘れずに行う

### ドキュメント
- 仕様書: `docs/spec-*.md`（アーキテクチャ、UI、パフォーマンス）
- 実装計画: `docs/plan-*.md` に保存（gitignored、ローカル保全のみ）
