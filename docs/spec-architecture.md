# spec-architecture: sd-prompt-studio 技術構成

Status: Draft v0.1 (2026-07-06)

ハーネスは検証済みの参考実装の構成を踏襲する(参照先は `CLAUDE.local.md`)。

## 1. リポジトリ構成

```
sd-prompt-studio/
├ backend/            Rust (axum) — API・文法エンジン・検証エンジン
├ frontend/           React + Vite — ビルダー UI
├ e2e/                Playwright(独立 package.json)
├ pipeline/           Python — カタログ DB 生成(オフライン実行、既存タグ統計基盤を流用)
├ seeds/              手整備の辞書 YAML(コミット対象)
│   ├ models/         モデルプリセット(illustrious.yaml, noobai-vpred.yaml, …)
│   ├ expressions/    七情プリセット・連動ルール
│   ├ styles/         年代タグ・メディアタグ・LoRA 登録
│   ├ slots/          スロット語彙の静的シード(subject/rating 等)
│   ├ groups/         wiki タググループ階層の手整備差分(ページ宣言・日本語ラベル・並び順)
│   ├ defaults/       軸別定番辞書(7 軸。ブラウズピン留め・空スロット縮退の出典)
│   ├ templates/      同梱テンプレ(7 本。レシピ一覧の読取専用テンプレレーンの出典)
│   ├ starters/       シーンの種(27 種。空きシーン軸への部分レシピ一括投入の出典)
│   └ rules/          検証・警告ルール
├ data/               生成物(gitignored): catalog.sqlite / user.sqlite
├ docs/               spec-*.md(コミット)/ plan-*.md(gitignored)
├ config/ scripts/ .github/workflows/ .husky/
├ CLAUDE.md(AGENTS.md はシンボリックリンク)
├ Dockerfile / docker-compose.yml / docker-compose.override.yml(gitignored)
└ package.json        ルート: husky + lint-staged + oxlint/oxfmt のみ
```

## 2. バックエンド(Rust)

- edition 2024 / stable 固定(rust-toolchain.toml)、axum 0.8 + tokio、tower-http
- rusqlite(bundled, FTS5)— catalog.sqlite(読み取り専用)+ user.sqlite(レシピ・設定)
- CLIP トークンカウント: `instant-clip-tokenizer` 等の Rust 実装(実装時に選定)
- レイヤー規約: `routers → services → 外部クレート`。文法エンジン・検証エンジンは純粋ロジックとして services 配下に置き、単体テストを厚くする
- lint: `[lints.clippy] pedantic = warn` + deny リスト、`unsafe_code = forbid`(参考実装踏襲)
- テスト: cargo test + rstest(直列化・検証ルールのパラメタライズドテスト)+ insta(直列化結果のスナップショット)

### API スケッチ

```
GET  /api/health, /api/ready
GET  /api/tags/search?q=&axis=&limit=       # FTS + エイリアス名寄せ、post数付き
GET  /api/tags/:name                        # 詳細(軸、エイリアス、共起上位、所属タググループ)
GET  /api/groups?axis=                      # タググループツリー(ブラウズモード)
GET  /api/groups/{slug}/tags                # グループメンバー(TagHit 形)
GET  /api/suggest?tags=a,b&axis=&limit=     # 共起サジェスト(一致数→PMI→count順、limit 既定10)
GET  /api/presets/models                    # モデルプリセット一覧(seeds 由来)
GET  /api/seeds/expressions                 # 表情プリセット
GET  /api/seeds/styles                      # 画風辞書(media/year/artist_bands)+ guards(lora_max_total 等)
GET  /api/defaults                          # 軸別定番辞書(7 軸。seeds 由来 + catalog 照会で ja/post_count 付与)
GET  /api/templates                         # 同梱テンプレ一覧(7 本。target_preset・スロット構造付き)
GET  /api/starters                          # シーンの種一覧(27 種。空きシーン軸への部分レシピ)
POST /api/compose                           # スロット構造 → {prompt, negative, warnings[],
                                            #   tokens: {total, per_tag[], chunks[]}, lora_suffix}  (75トークンルール §2.4)
CRUD /api/recipes                           # レシピ保存・一覧・複製(loras 同梱)
POST /api/export                            # ボード直接エクスポート。リクエスト `{model, slots, loras?,
                                            #   format: "text"|"wildcard"|"json", name?, exported_at?}` →
                                            #   レスポンス `{files: {<filename>: <content>}, notes: [string]}`(zip 依存なし。
                                            #   複数ファイルはフロントで個別保存)。不明 model は 400 unknown-model
POST /api/decompose                         # プロンプト文字列 → スロット構造(逆分解)
CRUD /api/loras                             # LoRA 登録(user.sqlite v2。compose の loras[] 入力元)
```

`GET /api/artists/search` は個別エンドポイントとして新設せず、`GET /api/tags/search?axis=artist` で代替する(M3b 決定。アーティストタグも tags 語彙の一部であり検索実装を共通化するため)。

compose/decompose と検証はバックエンド実装(テスト容易性優先)。フロントは編集のたびに
debounce して呼ぶ(ローカル通信なので十分高速)。

## 3. フロントエンド(React)

- React 19 + Vite 8 + TypeScript(tsconfig 3 分割: app/node/test、`build: tsc -b && vite build`)
- Tailwind CSS v4(`@tailwindcss/vite`、config レス、`@theme` トークンでダークテーマ)
- 状態: TanStack Query(サーバー状態、`hooks/api/` に queryOptions 集約)+ zustand(編集中のスロット構造・UI 状態)
- ディレクトリ: `components / pages / hooks(+api) / stores / types / utils / lib`、tests は src ミラー
- D&D: 実装時に選定(dnd-kit 想定)。仮想スクロール: `@tanstack/react-virtual`(タグカタログが数万件)
- テスト: Vitest 4 + Testing Library。テスト名は日本語で振る舞いを記述

## 4. データパイプライン(Python, オフライン実行)

既存タグ統計基盤(ローカル資産)の実装を流用し、`pipeline/` で catalog.sqlite を生成する。
アプリ実行時には Python 不要。流用元の実パスは `CLAUDE.local.md` を参照。

| ステップ | 流用元 | 出力 |
|---|---|---|
| Danbooru エイリアス同期 | タグ統計基盤の同期スクリプト(tagcomplete CSV 経由) | aliases(30k 対) |
| タググループ→軸分類 | 同・タググループ同期 + LLM 分類スクリプト(API キー不要) | axis_map 相当 |
| wiki タググループ同期 | Danbooru wiki_pages API(キャッシュ + `--offline`) | tag_groups / tag_group_members |
| タグ post 数・カテゴリ | tagcomplete CSV(category: artist/character/copyright/meta) | tags テーブル |
| タグ日本語訳 | [booru-japanese-tag](https://github.com/boorutan/booru-japanese-tag)(MIT)の danbooru-machine-jp.csv + danbooru-jp.csv | translations(source 階層付き) |
| 共起事前計算 | 正規化済みコーパス DB(ローカル資産)から PMI・件数を集計(min_count 閾値、軸別 top-K) | cooccurrence |
| seeds 取り込み | seeds/*.yaml を検証(存在しないタグの混入チェック)して同梱 | presets 群 |

### catalog.sqlite スキーマ(初期案)

```sql
tags(name PK, axis, category, post_count, deprecated)
aliases(antecedent PK, consequent)
translations(tag PK, ja, source)                  -- source: seed > manual > machine の品質階層
artists(name PK, post_count)
cooccurrence(tag_a, tag_b, count, pmi, axis_b)   -- 軸別サジェスト用
tag_groups(slug PK, parent_slug, axis, label_en, label_ja, ord, source)         -- wiki タググループ階層(M3.5)
tag_group_members(group_slug, tag, ord, source, confidence, PK(group_slug, tag)) -- 詳細は spec-tag-discovery §3.1
meta(key, value)                                  -- 生成日時・出典・config ハッシュ
```

日本語検索は FTS5 で `tags.name` と `translations.ja` の両方を索引(かな/漢字どちらでもヒット。
trigram tokenizer で部分一致)。ユーザー上書きは user.sqlite 側の `user_translations` を優先マージ。

注意:

- コーパス DB は ext4 上のコピーを照会する(drvfs マウント越しの直接照会や、クロール実行中の
  上流 DB の参照は禁止)。実パスは `CLAUDE.local.md`
- 共起データはコーパス由来のため catalog.sqlite は**再配布しない**(gitignore)。seeds のみコミット

## 5. 開発・運用

- lint/format: oxlint 1.x + oxfmt(TS)、cargo fmt + clippy -D warnings(Rust)。husky pre-commit で lint-staged
- CI(GitHub Actions): backend lint+test / frontend lint / frontend test / e2e / docker build のジョブ分割、`node-version-file: .node-version`(24)、Swatinem/rust-cache
- e2e: Playwright の `webServer` で backend(専用ポート)+ frontend を自動起動。フィクスチャ用の小さな catalog.sqlite を `e2e/fixtures/` に生成して使う
- Docker: マルチステージ(frontend build → cargo build → debian-slim)。volumes: `./data:/app/data`。`.env.example` を用意
- ドキュメント: 仕様は `docs/spec-*.md`(コミット)、作業計画は `docs/plan-*.md`(gitignored)
- 開発規約: TDD(Red→Green→Refactor)、1 論理変更 = 1 コミット、リファクタと機能追加は別コミット(Tidy First)

## 6. マイルストーン

1. **M1 基盤**: ハーネス一式(lint/test/CI/docker)+ pipeline で catalog.sqlite 生成 + タグ検索 API + 最小ビルダー(スロット投入→直列化→トークンカウンタ)
2. **M2 文法**: モデルプリセット(Illustrious/NoobAI)+ 品質/ネガ自動補完 + 検証・警告エンジン + 逆分解(decompose)
3. **M3 デザイナー**: 表情デザイナー + 画風デザイナー(アーティスト検索・重みブレンド・LoRA スロット)
4. **M4 仕上げ**: 共起サジェスト + レシピ保存/エクスポート(wildcard 含む)+ e2e 整備
5. **M5 知識拡充**: 軸別定番辞書(defaults 7 軸)+ 同梱テンプレ(templates 7 本)+ スターター 27 種 + pipeline validate_seeds 拡張(defaults/templates 突合)
