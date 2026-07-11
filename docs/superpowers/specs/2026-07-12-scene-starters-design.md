# シーンの種(starters)— 開始体験の設計

Status: Draft(2026-07-12 brainstorming セッションで設計・5視点セルフレビュー反映済み)
上位: `docs/spec-product.md` §3.1 / `2026-07-08-m4-design.md`(着手前チェックポイントの成果)/
`2026-07-07-roadmap-design.md`

## 経緯と位置づけ

M4 design が定めた「着手前チェックポイント」(ドッグフーディングの実感で優先度を見直す)を
2026-07-11〜12 の brainstorming セッションで実施した。本書はその成果である。

- ドッグフーディングの実感: **「開いたはいいが、最初の 1 タグを置くまでが遠い」**(blank canvas problem)
- codex との相談で問題を構造化: 創作フローを「開始 → 発散 → 収束」と分けると、
  M3.5(ブラウズ・タグ詳細の横歩き)が発散を、検証エンジン+プレビューが収束を既に支援している。
  **「開始」だけがユーザー任せ**のまま残っている
- M4a 共起サジェストは設計上 `tags` 必須・空ボード非表示(m4-design §2〜§3)。
  「1 タグ後」を強くするが**「0 → 1」は埋めない**
- 決定: 開始体験(本書)を **M4 の前に**小さく実装する。M4 design 本体は変更なし
  (本書実装後、種の適用直後から共起サジェストが湧く接続点になる — §7)

### brainstorming セッションでのユーザー決定

| 論点 | 決定 |
|---|---|
| 対象セグメント | 「完全白紙」と「断片が 1〜2 個(断片は主に**キャラ・人物**)」 |
| 実装順 | 開始体験を M4 の前に(小さな独立スペックとして) |
| NSFW の扱い | 種のラインナップに**区別なく混在**(個人利用・表示フィルタなしの仕様どおり) |
| 空ボードのレイアウト | **スタートパネル挿入型**(スロット列上部に挿入、下に空スロットが薄く透ける) |
| 非空ボードの導線 | **縮退バー型**(同一コンポーネントが 1 行バーに縮み、クリックで再展開) |

レイアウト 2 点は視覚モック(`.superpowers/brainstorm/` セッション)で比較・確定した。

## 1. コンセプト

**シーンの種** = 空いているシーン系軸に「途中まで」の部分レシピを 1 クリックで一括投入する開始支援。

- 種が触るのは **subject / expression / activity / framing / location / time_weather** の 6 軸のみ
- **character / appearance / attire / style / rating には決して触れない** — キャラと画風はユーザーの
  領分として空けておく。ユーザーの典型的な断片は「キャラ」なので、キャラを先に置いた後でも
  種と衝突せず合成できる
- quality / negative は従来どおりモデルプリセットの管轄(種は関与しない)
- 完成プロンプトではなく **3〜5 軸・4〜7 タグの「仮説」**を渡す。ユーザーの作業を
  「白紙への創作」から「提示された仮説への賛成/反対(差し替え・追加)」に変える

成功状態の定義(codex の「生成の背骨」): 最初の 1 タグではなく、
**「誰/どこ/どんな瞬間」のうち 2 つ以上が定まり 3 軸以上が埋まった状態**を 0→1 の達成とみなす。
種 1 枚の適用でこの状態に到達する。

## 2. UX 設計

### 2.1 空ボード(スタートパネル)

中央ペイン(スロットボード)の上部にパネルを挿入する。モーダルにしない。

- 見出し: 「何を作るか決まっていなくても大丈夫。」+ 1 行の説明
- **種カード 3 枚**(グリッド): 絵文字アイコン + 日本語の情景名 + 軸ラベル(日本語訳)+
  実タグ(等幅・小さく)。クリック 1 回で即適用(確認ダイアログなし — Undo で守る)
- **初期 3 枚と「🎲 別の 3 案」**: YAML 定義順の先頭 3 件から開始し、定義順に 3 件ずつ巡回
  (一巡したら最初に戻る)。決定的な規則にする(ランダムにしない — `Math.random` 不使用で
  テストも安定)。3 件ずつの各「窓」が意味クラスタ横断になるよう定義順を制約する(§6)
- **「まっさらで始める」**: パネルを縮退バーまで畳む(いつでも再展開できる)
- **補助導線**(いずれも既存機能を開くだけだが、開閉状態の所在の変更が必要 — §5):
  - 「🎭 気分から」→ 表情デザイナーを開く。デザイナーは現状のまま(26 プリセットの絞り込みは
    既存の 13 感情チップで足りると判断。「気分から」が多用されるようなら §8 の体感チェックで
    絞り込み・主導線昇格を再検討)
  - 「🔍 キャラから」→ 左カタログの検索入力へフォーカス
  - 「↥ 取り込む」→ 既存インポートモーダル
  - 「◫ レシピ」→ 既存レシピ一覧モーダル
- パネルの下に空スロット列が薄く(低透明度で)見える — 種がどこに入るかを最初から示す

### 2.2 適用ポリシー

- **「空いている軸のみ埋める」**: 既にタグがある軸はスキップ。空ボードなら種の全軸が入り、
  キャラを置いた後なら残りの軸だけ入る。2 枚目の種を重ねると 1 枚目が埋めなかった軸だけ入る
  (自然な合成)
- 適用直後: トースト「『静かな放課後』から 6 タグを追加 — 元に戻す」。
  **「元に戻す」で追加分だけを一括削除**(1 クリック)。追加分の記録は `applyStarter` の
  戻り値(§5)で持ち、`SlotTag` 型にフィールドは追加しない
- プレビュー・トークンバーは既存の compose フロー(debounce)で即更新

### 2.3 非空ボード(縮退バー)

- タグが 1 つでも入るとパネルは**細い 1 行バー**に縮む:
  「🌱 シーンの種 — 空いている軸(場所・時間・構図…)をまとめて埋める ▾」
- クリックで種 3 枚を再展開(空ボード時と同じカード UI)
- **対象 6 軸がすべて埋まったらバーごと消える**(もう種の出番がない)
- 表示モードの決定則: 基本はボード状態から導出(空 = 大パネル / 一部 = 縮退バー /
  対象 6 軸全埋まり = 非表示)。**手動操作は導出より優先**する —
  「まっさらで始める」「▴ 畳む」による手動畳みは、種の適用または全タグ削除(空ボードへの回帰)で
  リセットされる。手動展開(バーのクリック)は種の適用で自動的に縮退へ戻る。
  手動フラグは zustand のセッション内状態のみ(localStorage 永続化しない —
  復帰ユーザーに毎回畳ませる負担が出たら §8 の体感チェックで永続化を再検討)

### 2.4 避けた設計(codex 相談で確認したアンチパターン)

- 15 軸を順に埋めるウィザード(白紙が長いフォームになるだけ)
- 完成プロンプトの自動投入(「他人の完成品を削る作業」になり作者感が消える)
- 完全ランダム投入(意味不明な組み合わせが信頼を毀損)
- 大量テンプレートギャラリー(白紙恐怖が選択恐怖に変わる。常に 3 枚+ローテーション)
- 初回モーダル・チュートリアル(復帰ユーザーの邪魔。ボード内挿入にする)
- 空状態からの警告・採点表示 — 右ペイン(プレビュー)の空ボード時表示も本スペックで変更する(§5)

## 3. データ — `seeds/starters/presets.yaml`(新規)

既存の seeds サブディレクトリ構成(expressions/ groups/ models/ …)に揃える。
9 件なら 1 ファイルで足りる。

```yaml
# シーンの種(開始体験)。全タグ実カタログ突合(pipeline validate_seeds — §8)
starters:
  - id: quiet-afterschool
    label: "静かな放課後"
    icon: "🌇"
    cluster: indoor-calm
    slots:
      subject: [1girl, solo]
      location: [classroom]
      time_weather: [sunset]
      expression: [looking away]
      framing: [upper body]
```

制約(すべてテストで強制 — §8 と 1:1 対応):

- `slots` のキーは 6 軸(subject/expression/activity/framing/location/time_weather)のみ
- 軸数 3〜5、合計 4〜7 タグ、**種の slots 内タグの合計で 25 トークン以下**
  (モデルプリセットが付与する品質タグ・ネガは含めない)
- 全タグが catalog の tags に存在すること(存在しないタグを辞書に混入させない規約)
- expression は 1〜2 タグの実タグ直書き(七情プリセットの preset_id 参照はしない)。
  種の表情は「方向付け」で、プリセット(3〜5 タグ)とは粒度が違う。深掘りは適用後に
  表情デザイナーで行う分担
- `cluster` は意味クラスタの識別子(自由語彙)。定義順で 3 件ずつ区切った各「窓」の中に
  同一 cluster が現れないこと(§2.1 の 3 枚組が常にクラスタ横断になる保証)

## 4. API — `GET /api/starters`

- 全件(初期 9 件)をそのまま返す。3 枚の選定・ローテーションはフロントの仕事
- パスは `/api/seeds/*`(静的 seeds 配信)に置かない: translations 付与のため catalog 照会を
  伴う動的レスポンスであり性質が異なる(M4a の `/api/suggest` と同じ扱い)
- レスポンス: `[{id, label, icon, cluster, slots: {axis: [{name, ja?, ja_source?}]}}]`。
  `ja`/`ja_source` は catalog の translations から付与し、フロントは既存の翻訳品質階層表示
  (`ja_source === "machine"` に「機」バッジ)をそのまま適用する
- 実装: `services/starters.rs`(YAML 読込 + translations 付与)+ `routers/starters.rs`。
  routers → services のレイヤー規約どおり
- 縮退・エラー方針: catalog 不在時は ja なしで返す(縮退)。
  **starters YAML 自体の不正(パース失敗・空・6 軸外キー)は起動エラー**
  (expressions/presets の既存 seeds ロード方針と同じ)

## 5. フロントエンド

- `components/starter/` 配下に 1 コンポーネント 1 ファイルで分割(規約どおり):
  - `StarterPanel.tsx` — 表示モード(大パネル/縮退バー/非表示)の導出と切替(§2.3)
  - `StarterCard.tsx` — 種カード 1 枚(情景名・軸ラベル・実タグ・機バッジ)
  - `StarterUndoToast.tsx` — 適用トースト(既存にトースト機構がないため最小実装。starter 専用)
- `hooks/api/starters.ts`(新規): queryOptions 集約(サーバー状態は TanStack Query の規約)
- `stores/slotStore.ts` に `applyStarter` アクション追加: 空軸のみ埋め、
  **追加した (axis, name) の配列を返す**。トーストの「元に戻す」はこの配列を removeTag で逆再生。
  汎用 Undo スタックは作らず、`SlotTag` 型も変更しない(YAGNI)
- パネルの手動開閉状態(§2.3)は zustand の UI 状態
- **補助導線の前提リファクタ**(Tidy First — 種実装より前に別コミット):
  ImportModal(現状 PreviewPane のローカル state)・RecipeListModal(RecipeControls の
  ローカル state)・ExpressionDesigner(SlotBoard のローカル state)の開閉状態を
  zustand の UI ストアへリフトする。StarterPanel はペインを跨いでこれらを開くため必須。
  カタログ検索フォーカスは catalogStore にフォーカス要求フラグ(または ref 経由)を追加する小改修
- **PreviewPane の空ボード時表示**(§2.4 の実現): 0/75 バー・空の警告欄・無効化コピーの
  「まだ何もしていないのに採点される」見た目をやめ、
  「種やタグを選ぶと、ここでトークン数とモデル向け文法を自動確認します」の案内 1 行に差し替える

## 6. 種のラインナップ(初期 9 件)

単純な人気順にしない。**多様性マトリクス**(静/動 × 屋内/屋外 × 寄り/引き × 明/暗 ×
日常/非日常)で意味クラスタを分散させ、NSFW は決定どおり自然に混在(9 件中 2 件)。

確定ラインナップ(タグは catalog 突合済み 2026-07-12。post 数は当時の値。
定義順 = 表示順で、3 件ずつの窓がクラスタ横断になるよう並べてある):

| # | id | 情景名 | cluster | slots(軸: タグ) |
|---|---|---|---|---|
| 1 | quiet-afterschool | 静かな放課後 | indoor-calm | subject: 1girl, solo / location: classroom / time_weather: sunset / expression: looking away / framing: upper body |
| 2 | rainy-street | 雨の街を急ぐ | outdoor-motion | subject: 1girl, solo / location: street / time_weather: rain / activity: walking / framing: from side |
| 3 | after-bath | 湯上がりの気配 | intimate | subject: 1girl, solo / location: bathroom / time_weather: steam / expression: embarrassed / framing: from above |
| 4 | straight-portrait | まっすぐなポートレート | portrait | subject: 1girl, solo / expression: light smile / framing: portrait / activity: looking at viewer / location: outdoors |
| 5 | festival-night | 祭りの夜 | outdoor-night | subject: 1girl, solo / location: lantern / time_weather: night / framing: looking back |
| 6 | bedroom-invite | ベッドの誘い | intimate | subject: 1girl, solo / location: on bed, lamp / time_weather: night / expression: seductive smile / activity: lying |
| 7 | night-room | 夜の自室でくつろぐ | indoor-night | subject: 1girl, solo / location: bedroom / time_weather: night / activity: sitting |
| 8 | summer-beach | 海辺の夏 | outdoor-bright | subject: 1girl, solo / location: beach / time_weather: blue sky, day / activity: standing / framing: full body |
| 9 | ruins-standoff | 廃墟の対峙 | action | subject: 1girl, solo / location: ruins / activity: fighting stance / framing: wide shot |

窓(1-2-3 / 4-5-6 / 7-8-9)ごとに cluster 重複なし。

選定時に catalog 突合で棄却した候補(再発防止のため記録):

- `pensive`(post 78)・`after bathing`(402)・`dim lighting`(34)・`city street`(存在しない)・
  `dynamic angle`(存在しない)→ post 数不足・非実在
- `wet hair`(appearance)・`towel`(attire)→ **§1 の不変条件に抵触する軸**。
  「湯上がり」は 6 軸内の `steam`(time_weather)で表現する
- `festival`(2,096・axis 未分類)・`summer festival`(1,026)→ post 数・軸分類が弱く
  `lantern`(17,491・location)で代替
- `looking at viewer` は framing 想定だったが catalog の axis は activity → activity スロットへ移動(2026-07-12 実カタログ突合)

品質基準(全種共通。§3 の制約と §8 のテストで強制):

- 3〜5 軸・4〜7 タグ・種のタグ合計 25 トークン以下
- post 数がおおむね 5,000 以上(モデルが学習済みで効きが安定する語)
- compose + validate に通して警告(conflict / unknown-tag 等)ゼロ

## 7. M4a(共起サジェスト)との接続

本機能は M4a の前提を壊さず、導入後に相互強化する:

- 種の適用直後、ボードに 4〜7 タグがあるため **suggest の `tags` 必須条件を最初から満たす**。
  空いた軸にサジェスト行が湧き、「種 → 共起で展開 → グループで横歩き → 検証で収束」が一本につながる
- M4a 側の変更は不要。m4-design の「ボード空ならサジェスト行を出さない」もそのまま
  (種があるので空ボード滞在時間が短くなるだけ)

## 8. 検証

### テスト(§3 の制約と 1:1 対応)

- pipeline(`validate_seeds`): 現行の汎用突合は seeds/expressions・seeds/styles の
  `tags:` キーのみ走査するため、**starters 用の明示ハンドラを追加する**
  (links.yaml の trigger と同様の扱い)。検証内容: 軸名キー配下のタグ収集 → catalog 突合、
  6 軸外キーの検出、軸数 3〜5・タグ数 4〜7、cluster 窓の重複なし。
  軸分類の突合は: subject のタグは catalog の axis ではなく**静的シード
  (seeds/slots/subject.yaml)の許可リストで検証**(1girl 等は catalog 上 appearance 分類のため)。
  他 5 軸は catalog の axis と突合し、axis 未分類(NULL)のタグは存在チェックのみとする
- backend: API 形状(ja/ja_source 付与・cluster)・catalog 不在時の縮退・
  不正 YAML の起動エラー。**全 starter を compose + validate に通し警告ゼロを確認**
  (トークン上限 25 の検証もトークナイザ経由でここで行う)
- frontend: `applyStarter` の空軸のみポリシー・戻り値・Undo 逆再生、
  表示モード導出と手動フラグの優先・リセット規則(§2.3)のユニットテスト
- e2e 1 本: 空ボード → 種クリック → スロット反映 → 直列化に反映 → 「元に戻す」で消える

### ドッグフーディングの観点(計測実装はしない — 個人利用に過剰)

体感チェックリストとして記録し、当てはまったらラインナップ・UI を見直す:

- 適用後すぐ**全 Undo** が多い → 種が的外れ(ラインナップ見直し)
- 種のタグをほぼ残したまま**コピー直行**が多い → 完成品すぎる(タグを減らす)
- **「別の 3 案」連打** → 多様性不足(意味クラスタを見直す)
- 種を無視して**「気分から」ばかり**使う → 表情起点を主導線に昇格・プリセット絞り込みを検討(§2.1)
- 復帰のたびに**パネルを手で畳んでいる** → 畳み状態の localStorage 永続化を検討(§2.3)
- 1〜3 タグ残して他を差し替える → **種として機能している**(健全)

## スコープ外(明示)

- **軸単位リロール**(「場所だけ別案」): M4a の共起サジェストが実質この役割を果たす見込み。
  静的な種だけで作り込むのは二重投資のため見送り
- **気分ミニウィザード**: 補助導線「気分から」(表情デザイナー)で代替。効果不足なら将来
- **ユーザー定義の種**(「私のスターター」): 将来。当面はレシピ機構で代替可能
- **レシピとの相互作用の拡張**: 種の適用は単なるボードへのタグ追加であり、レシピの保存・上書き
  動線は既存挙動のまま変更しない。「無題 — 静かな放課後から開始」のような由来表示は将来
- **種のプレビュー画像**: 将来構想(spec-product §3.7 タグプレビュー画像)と合流
- **採用率などの計測実装**: しない(§8 の体感チェックで代替)
- **キャラ・画風を含む種**: 作らない(§1 の不変条件)
- **`SlotTag` への source フィールド追加**: spec-product §2.1 に定義はあるが現状未実装であり、
  本機能は必要としない(Undo は applyStarter の戻り値で完結)。導入するなら
  レシピ保存形式・decompose への波及を伴う独立した変更として扱う
