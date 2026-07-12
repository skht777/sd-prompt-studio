# spec-product: sd-prompt-studio プロダクト仕様

Status: Draft v0.1 (2026-07-06)

## 1. 目的

Danbooru タグベースのアニメ系画像生成モデル(**Illustrious XL / NoobAI-XL 系統に特化**)向けに、
プロンプトを「画像を構成する要素(軸)の組み合わせ」として設計・分解・再構成できるローカル Web アプリ。

- プロンプトをフラットな文字列ではなく**スロット構造(軸別のタグ集合)**として扱う
- モデル系統ごとの**文法(タグ順・品質タグ・ネガティブ定番)を自動適用**する
- **表情と画風**は専用デザイナーで詳細指定できる
- 個人利用前提。NSFW を含む全タグを扱う(表示フィルタなし)

生成そのもの(ComfyUI/A1111 連携)は対象外。出力はコピペ・ファイルエクスポートで渡す。

### 既存ツールとの差別化(調査済み)

| 既存 | 限界 |
|---|---|
| [danbooru-diffusion-prompt-builder](https://github.com/wfjsw/danbooru-diffusion-prompt-builder) | カート方式 UI は良いが中国語のみ・手動 YAML 辞書・モデル別文法なし |
| [Illustrious-NoobAI-Style-Explorer](https://github.com/ThetaCursed/Illustrious-NoobAI-Style-Explorer) | 画風閲覧に特化。ビルダー機能(組み合わせ・重み)がない |
| [ComfyUI-EasyNoobai](https://github.com/regiellis/ComfyUI-EasyNoobai) | モデル別文法の部分実装。ComfyUI 内限定・シーン分解なし |
| a1111-sd-webui-tagcomplete | フラット補完のみ。カテゴリ分解・再構成の概念がない |

→ 「タググループ体系による要素分解 UI + モデル別文法エンジン + 画風ブラウザ統合」の日本語ツールは空白地帯。

## 2. コア概念

### 2.1 スロット構造(軸)

プロンプトは以下のスロットの集合。軸の定義は既存タグ統計基盤の `axis_map`(9 軸 3,786 タグ分類済み、
出典の詳細は `CLAUDE.local.md`)を継承・拡張する。

| スロット | 内容 | 語彙源(初期規模) |
|---|---|---|
| `subject` | 人数・主体 (1girl, solo, 2boys…) | 静的シード |
| `character` | キャラ名・作品名(括弧エスケープ管理) | tag_exclusions(character 3,622 / copyright 838) |
| `rating` | general/sensitive/questionable/explicit | 静的シード |
| `appearance` | 髪・目・体型 | axis_map appearance(486) |
| `expression` | 表情 → §4 表情デザイナー | axis_map expression(248) + 七情プリセット |
| `attire` | 服装・装飾 | axis_map attire(729) |
| `activity` | 行為・姿勢 | axis_map activity(312) |
| `nsfw_act` | 性的行為 | axis_map nsfw_act(616) |
| `framing` | カメラアングル・構図・距離 | axis_map framing(508) |
| `location` | ロケーション・背景 | axis_map location(440) |
| `time_weather` | 時間帯・天候・ライティング | axis_map time_weather(39)+拡張 |
| `style` | 画風 → §5 画風デザイナー | アーティストタグ・年代タグ・メディアタグ・LoRA |
| `quality` | 品質タグ(モデルプリセットから自動補完) | モデルプリセット辞書 |
| `negative` | ネガティブプロンプト | モデルプリセット辞書 + 手動追加 |
| `other` | 上記に収まらない自由タグ | axis_map other_content(408) |

タグ 1 個のデータ: `{ name, axis, weight(0.5〜1.5), locked, source(manual/preset/suggest) }`

### 2.2 文法エンジン(モデルプリセット)

スロット構造 → モデル系統の学習順に沿ったプロンプト文字列へ直列化する。
「タグは前ほど強い」ではなく「**学習時の並びに合わせる**」が原則(Illustrious/NoobAI 系は品質タグ末尾)。

モデルプリセットのスキーマ(seeds/models/*.yaml):

```yaml
id: noobai-xl-vpred
arch: noobai
name: "NoobAI XL (V-pred)"
slot_order: [subject, character, rating, appearance, expression, attire,
             activity, nsfw_act, framing, location, time_weather, style, quality]
quality_tags: "masterpiece, best quality, amazing quality, very aesthetic, absurdres, newest"
quality_position: tail          # tail / head / both(NTR MIX EXTREAM)
negative_preset: "lowres, (worst quality, bad quality:1.2), bad anatomy, sketch, jpeg artifacts, signature, watermark, old, oldest, censored, bar_censor, chibi, simple background"
year_tags: [newest, recent, mid, early, oldest]
gen_params: { cfg: "4-5", steps: "28-35", sampler: "Euler (Karras不可)", notes: "V-pred: ModelSamplingDiscrete + RescaleCFG(0.2)" }
emphasis_policy: conservative    # 強調記法を控えめに(Illustrious系は敏感)
tag_format: danbooru             # underscore の扱い等
```

初期収録: Illustrious XL v0.1/v1.0、NoobAI ε-pred、NoobAI V-pred、NTR MIX(EXTREAM/RECOMMEND/SOFT)、ChenkinNoob。
プリセットは YAML 追加だけで拡張できること(Pony/Animagine は将来追加)。

### 2.3 直列化ルール

1. モデルプリセットの `slot_order` に従いスロットを並べる(スロット内はユーザーの並び順を保持)
2. エイリアス正準化(tag_aliases 3 万対)で表記ゆれを吸収、重複タグを除去
3. 重み `(tag:1.2)` を付与(1.0 は素通し)。キャラ・作品タグの `\(` `\)` エスケープを自動適用
4. 区切り: `,` 基本。ユーザー指定で `BREAK`(75 トークン境界・色移り対策)/`∙`(詳細束ね)を挿入可能

### 2.4 75 トークンルール(第一級制約)

CLIP テキストエンコーダの実効コンテキストは 77 トークン(BOS/EOS を除くと **75 トークン**)。
75 を超えたときの挙動は実行環境で異なる:

- A1111/Forge・ComfyUI: 75 トークンごとのチャンクに分割して連結(継続はするが、チャンクを跨いだタグは壊れ、後続チャンクは効きが変わる)
- 素の Diffusers・CivitAI ジェネレータ等: **75 で切り捨て**(後続タグは完全に無視)

本ツールはこれを直列化・UI・検証の全層で第一級の制約として扱う:

1. **75 トークン以内が既定目標**。トークンバジェットを常時可視化する
   (合計カウンタに加え、スロット別内訳・チップ別トークンコストを表示し、どこを削れば収まるか一目で分かるように)。
   チャンク連結で「切られない」環境でも、長いプロンプトは**トークンあたりの重みが薄まり中間の情報が落ちる**
   (希釈効果)ため、75 以内という目標自体に価値がある
2. プレビューにチャンク境界(75/150/225)のマーカーを表示。**タグがチャンク境界を跨ぐ場合は警告**し、
   BREAK 挿入で意味ブロックとチャンクを整列させる修正を提案
3. Illustrious/NoobAI 系は品質タグが末尾配置のため、超過時に**品質タグが第 2 チャンクへ落ちる**。
   切り捨て系環境では品質タグが機能しなくなるため、コンテンツタグの削減を優先提案
4. **出力先プロファイル**(A1111/Forge / ComfyUI / 75 切り捨て系)を選択でき、超過警告の重大度を変える
   (切り捨て系では error、チャンク連結系では warning)

補足: Long-CLIP(77→248 拡張)は CLIP-L 版しか存在せず、SDXL で支配的な CLIP-G 側は 77 のままのため
**SDXL 系では実質解にならない**([ComfyUI-Long-CLIP issue #26](https://github.com/SeaArtLab/ComfyUI-Long-CLIP/issues/26)
で末尾情報の欠落が報告されている)。よって Long-CLIP 前提の拡張プロファイルは設けない。
詳細: knowledge/prompt_examples_memo.md §1.4。

## 3. 機能一覧(MVP)

### 3.1 ビルダー(コア画面)

3 ペイン構成:

- **左: タグカタログ** — 軸ツリー + インクリメンタル検索(エイリアス名寄せ込み)。各タグに post 数と軸バッジを表示。クリックでスロットに投入(ポジ/ネガ切替)
  - **日本語対応(MVP)**: タグ横に日本語ラベルを併記し、**日本語でもインクリメンタル検索できる**
    (「せいふく」「制服」→ school uniform)。翻訳品質は 3 層で管理: 手動キュレーション(seeds) >
    booru-japanese-tag 手動分 > 機械翻訳分(検索には使うが、表示では機械翻訳バッジを薄く表示)。
    ユーザー辞書(user.sqlite)で上書き可能
- **中央: スロットボード** — 軸ごとのチップ列。ドラッグで並び替え・軸間移動。チップ選択で重みスライダー(0.5〜1.5、0.05 刻み)
- **右: プレビュー** — 直列化結果(ポジ/ネガ)、トークンバジェットバー(0–75–150、スロット別色分け+チャンク境界マーカー)、警告リスト、生成パラメータ推奨、コピー/エクスポートボタン

モデルセレクタをヘッダに置き、切替で品質タグ・ネガ・並び順が即座に再計算される。

### 3.2 表情デザイナー(MVP)

knowledge の知見(七情ベース 22 プリセット、Danbooru 正準タグ補正済み)を辞書化して搭載:

- **感情プリセット**: 七情(喜/怒/哀/懼/愛/悪/欲)× 強度 3 段の 22+ パターン。
  例: 喜び=`smile, happy, open mouth, sparkling eyes` / 涙をこらえる=`sad, tearing up, closed mouth, trembling` / 色欲=`seductive smile, half-closed eyes, parted lips, heavy breathing`
- **パーツ別調整**: 目(開閉・形状)、眉、頬(blush 段階: blush→full-face blush)、口(closed→parted lips→open mouth)、記号(`:d`, `^_^`, `o_o`)、汗・涙・記号エフェクト
- **強度スライダー**: 重み 0.5〜1.5(0.5〜0.8 帯で「程度」を表現、`(smile:0.5)`=微笑み)する UI
- **連動ルールのガイド**: 「口は笑うが目が無表情」を防ぐため、smile 選択時に `smiling eyes, raised cheeks` 等の連動候補を提示。開目+開口の破綻しやすい組み合わせは警告
- **タグ数ガード**: 表情タグ 5 個超で「平均化して逆効果」警告
- **ハイライト分離**: 目のサイズ系と catchlight 系(`gradient eyes, eye reflection`)を別グループ管理

### 3.3 画風デザイナー(MVP)

- **アーティストタグ検索**: Danbooru post 数付きで検索・閲覧。post 数から効き予測を表示
  (目安: 数百 post 以上=モデルが画風把握済み / 数十以下=「LoRA 推奨」バッジ)
- **重みブレンド**: 複数アーティストを `(artist A:0.7), (artist B:0.4)` としてスライダーで配合
- **年代タグ**: `newest / recent / mid / early / oldest`、`very awa` を選択式で
- **メディア・スタイルタグ**: `watercolor \(medium\), anime screencap, flat color, sketch…` の辞書
- **LoRA スロット**: 登録制(名前・トリガーワード・推奨強度)。`<lora:style:0.7:0.4>` 形式(model/clip 別指定)で出力。
  strength 合計 > 1.5 で Deep Fried 警告。トリガーワードは配置規則(キャラ系=先頭付近)に従い自動配置

### 3.4 検証・警告エンジン(MVP)

ルールは機械可読の辞書(seeds/rules/*.yaml)+ Rust 実装。直列化のたびに評価し、警告 + ワンクリック修正を提示:

| ルール | 検出 | 修正提案 |
|---|---|---|
| dialect-mix | `score_9` 等 Pony 方言 × Illustrious/NoobAI プリセット | 該当タグ削除 |
| negative-form | `without X`, `no Y` 等の否定形 | 肯定形(`sleeveless` 等)へ置換 |
| escape | 未エスケープの `(series)` | `\(series\)` へ置換 |
| unknown-tag | カタログに存在しないタグ(post 数 0) | 近傍候補提示(エイリアス・編集距離)。dismiss 可 |
| conflict | 矛盾ペア(`day`+`night`)・冗長重ね(`smile`+`gentle smile`+`soft smile`) | 選択削除 |
| neg-overload | ネガ 30 語超 | 「画が固く暗くなる」警告 |
| overweight | 重み > 1.5(Deep Fried)/ LoRA 合計 > 1.5 | 減衰提案 |
| quality-position | 品質タグがモデル推奨位置にない | 位置修正 |
| token-overflow | 75 トークン超過(§2.4)。切り捨て系プロファイルでは error | 削減候補提示 / BREAK 整列 |
| chunk-straddle | タグがチャンク境界を跨いで分断 | BREAK 挿入で整列 |
| quality-cut | 末尾の品質タグが第 2 チャンク以降へ落ちる | コンテンツタグ削減を提案 |

### 3.5 共起サジェスト(MVP)

- ローカルコーパス(arch=illustrious/noobai サブセット。対象規模は catalog の meta `cooc_*` を参照)から**事前計算した共起(PMI + 件数)**を利用
- 「選択中のタグ集合と一緒に使われるタグ」を軸別にグルーピングして提示、ワンクリック追加
- 空スロットに対する「このシチュならこの軸はこれが定番」の提案(軸別条件付き頻度)

### 3.6 レシピ(保存・再構成・エクスポート)

- スロット構造のまま JSON で保存(名前・対象モデル・メモ付き)。一覧・複製・検索
- **部分再構成**: レシピを開いて「服装スロットだけ差し替え」のような軸単位の編集・入れ替え
- エクスポート: text / wildcard / json の 3 形式。結果は共通モーダルから個別保存/すべて保存/コピー(text)
  - プレーンテキスト(ポジ+ネガ+推奨パラメータ)
  - **dynamic-prompts 互換ワイルドカード**: 「テンプレ+軸別 1 行」方式。`prompt-template.txt`
    (直列化順で各軸を `__sdps/<axis>__` 参照に置換、品質タグは埋め込み)+ `sdps/<axis>.txt`
    (その軸のタグ列 1 行)。wildcards ディレクトリ直下に置き、行を手で足すと dynamic-prompts の
    選択肢として育つ。ネガティブは含めない(text 形式が担当)
  - レシピ JSON(バックアップ・共有用)
- インポート: 既存プロンプト文字列の**逆分解**(貼り付け → エイリアス正準化 → axis_map で軸に振り分け → スロット構造化)。分類不能タグは `other` へ

### 3.7 MVP 外(将来)

- LLM 連携: 自然文 → タグ変換(knowledge に system prompt 雛形あり)、空欄の確率的補完(TIPO/DART 方式)
- 画風レコメンド: 参照画像 → ArtistEmbeddings(16,006 名の CLIP/DINOv2 セントロイド)cos 類似検索
- タグプレビュー画像
- 日本語訳の拡充(LLM による機械翻訳分の校正パイプライン。基盤の日本語検索・表示は MVP に含む → §3.1)
- Pony/Animagine プリセット、自然言語系モデル(Flux 等)対応
- ComfyUI API 連携(直接生成)

## 4. UI 補足

- ダークテーマ前提(参考実装踏襲)
- 表情・画風デザイナーはビルダーから開くフルハイトのパネル(タブ or モーダル)
- 警告はプレビューペインにインライン表示 + 該当チップにバッジ
- キーボード: 検索フォーカス `/`、直列化結果コピー `ctrl+enter` 等(詳細は実装時に spec-ui へ切り出し)

## 5. データ辞書の出典(seeds に取り込むもの)

| 辞書 | 出典 |
|---|---|
| 軸分類(9 軸) | タグ統計基盤の axis_map(wiki 2,529 + LLM 1,296 + seed) |
| 除外分類(キャラ/作家/品質語) | 同 tag_exclusions(6,621) |
| エイリアス | 同 エイリアス辞書(30,077 対、tagcomplete 由来) |
| タグ日本語訳 | [booru-japanese-tag](https://github.com/boorutan/booru-japanese-tag)(MIT、上位 10 万タグ。手動 427 + 機械翻訳補完) |
| モデルプリセット | ローカル知見メモ(モデル別テンプレ集) |
| 品質タグ・ネガ定番 | ローカル知見メモ + タグ統計基盤のプリセット定義 |
| 表情プリセット(七情 22) | ローカル知見メモ(七情カタログ)+ 感情分類シード |
| 表情共起・連動知見 | タグ統計基盤の表情共起レポート + 実測メモ |
| 画風別品質語(方言) | タグ統計基盤の方言分析レポート |
| 警告ルール | ローカル知見メモ(落とし穴集約) |
| 共起データ | 正規化済みコーパス DB から事前計算 |

具体的な資産パス・メモファイル名は `CLAUDE.local.md`(gitignored)を参照。

注意(ライセンス・運用):

- コーパス派生データ(共起等)は上流コーパスの利用条件により**再配布不可**。生成物 DB は gitignore し、リポジトリには生成パイプラインのみコミットする
- Danbooru エイリアス・タグ CSV は四半期ごとに再同期(パイプラインで自動化)
- 存在しないタグ(例: `eyebrows_visible_through_hair`)を辞書・サジェストに混入させない検証をパイプラインに含める
