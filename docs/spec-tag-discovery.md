# spec-tag-discovery: タグディスカバリー(M3.5)

Status: Draft v0.1 (2026-07-10)

## 1. 目的・背景

現状のタグカタログは検索(クエリ入力)が唯一の入口で、空クエリは空結果を返す。
軸フィルタは検索結果の絞り込みにしか機能せず、「何を打てばいいか分からないタグ」に出会う手段がない。
また軸分類は 9 軸 1 階層と粗く(例: appearance 589 件のフラットリスト)、眺めるには広すぎる。

M4 着手前のドッグフーディングで、この「検索によらないディスカバリー」の欠如が最優先の穴と判明した。
本仕様は以下を提供する:

- **眺めて見つける**: 検索なしで軸 → 詳細グループ(髪色/髪型/構図距離…)→ タグと掘れるブラウズ
- **1 タグから歩く**: 手持ちのタグから所属グループへ飛び、兄弟タグを回遊する横歩き(pivot)

網羅性より粒度と品質を優先する(全タグの分類は目的としない)。

## 2. スコープと位置づけ

- **初回リリース**: Danbooru wiki の Tag group 階層が被覆するタグのみ(数千タグ規模)
- **将来(第 2 弾、本仕様の対象外)**: 意味的近傍(共起・単語埋め込み)による未分類タグの拡張割当。
  本スキーマの `source='embedding'` + `confidence` に追記するだけで受け入れられる設計とする
- **マイルストーン**: M3.5 として M4(共起サジェスト等)の前に単独で実施
- **重要度**: S(catalog スキーマ変更)→ 06_planning に従い /code-review 必須

画風は専用デザイナーが既にディスカバリーを担うため対象外とし、本機能の主対象は
appearance / attire / location / framing / activity / nsfw_act / time_weather / expression
(expression は表情デザイナーが主導線だが、カタログブラウズでの被覆のため wiki 階層も持つ)。
other_content は初回対象外(被覆する wiki ページがないため。第 2 弾の拡張割当で補う)。

## 3. データモデル

### 3.1 catalog.sqlite 追加スキーマ

```sql
tag_groups(
  slug TEXT PRIMARY KEY,        -- 例 "hair"(ページ) / "hair--hair-color"(ページslug--見出しslug)。
                                 -- wiki ページ名・見出しから決定的に生成(再ビルドで安定)
  parent_slug TEXT,             -- 階層(2〜3 層)。軸直下のトップグループは NULL
  axis TEXT NOT NULL,           -- 既存 9 軸のどれに属すか(カタログの軸チップと接続)
  label_en TEXT NOT NULL,       -- wiki 由来の見出し
  label_ja TEXT,                -- seeds 由来。NULL なら label_en を表示
  ord INTEGER NOT NULL,         -- 表示順(wiki の出現順、seeds で上書き可)
  source TEXT NOT NULL          -- 'danbooru_wiki' | 'seed'
);
tag_group_members(
  group_slug TEXT NOT NULL,
  tag TEXT NOT NULL,            -- tags.name と突合済みのタグのみ
  ord INTEGER NOT NULL,         -- wiki 上の掲載順
  source TEXT NOT NULL,         -- 'danbooru_wiki' | 'seed'(将来 'embedding')
  confidence REAL NOT NULL DEFAULT 1.0,  -- wiki/seed は 1.0。将来の拡張割当用
  PRIMARY KEY(group_slug, tag)
);
```

- **多対多**: 1 タグが複数グループに属せる(例: `wet` は複数グループに掲載される)
- グループデータは Danbooru wiki 由来であり、コーパス派生の共起データとは独立
  (catalog.sqlite の再配布制約は従来と変わらない。どのみち gitignored)

### 3.2 seeds/groups/*.yaml(コミット対象、手整備の差分のみ)

wiki 構造データ本体(見出し・掲載タグ)は catalog 側に自動抽出して置き、seeds は
「どの wiki ページを対象とするか」の宣言(`pages:`)と、日本語ラベル・並び順・
手直しの差分(`groups:`)だけを持つ(自動生成データをコミットしないという
07_data_rules との整合)。

```yaml
axis: appearance
pages:                          # 対象 wiki ページ(トップグループ + 階層)
  - page: "tag group:hair"      # Danbooru wiki ページ名
    slug: hair                  # tag_groups.slug 兼キャッシュファイル名
    ja: 髪
    ord: 1                      # parent 省略 = 軸直下のトップグループ
  - page: "tag group:hair color"
    slug: hair-color
    ja: 髪色
    ord: 2
    parent: hair                 # 階層は parent: で表現する(§4-2)
groups:                          # ページ本文から自動抽出した見出しグループへの上書き(任意)
  - slug: hair--twintails         # 見出しグループの slug は "{page.slug}--{見出しslug}"
    ja: ツインテール
    ord: 3
    add: []       # 手動追加タグ
    remove: []    # wiki の誤混入を除外
    hide: false   # グループごと非表示(ノイズグループ対策。page 単位の hide は配下ページも除外)
```

## 4. pipeline 追加ステップ

1. **取得**(fetch_sources.py と同型のキャッシュ + `--offline` 方式):
   Danbooru `/wiki_pages.json` から `tag_group:*` ページを取得し JSON でキャッシュ。
   bot 型 UA 等の Cloudflare 対策は上流タグ統計基盤の同期スクリプトの知見を踏襲
   (参照先は `CLAUDE.local.md`。fork せず要点のみ)。
   軸に単独の Tag group ページが存在しない場合は近い実在ページで代用する
   (例: time_weather 軸は天候単独の wiki ページが存在しないため `Tag group:Lighting`
   を充てる。seeds/groups でキュレーション)
2. **パース**: dtext 本文の見出し(h4〜h6)・箇条書きから `[[タグリンク]]` を抽出し
   「見出し = グループ、リンク = メンバー」に変換。階層は seeds の `parent:` 指定で
   表現する(ページ本文中の `tag group:` リンクは無視)
3. **検証・マージ**: tags テーブルと突合して存在しないタグ・deprecated を排除(07_data_rules)。
   seeds/groups の上書き(ja / ord / add / remove / hide)を適用
4. **mini フィクスチャ**: `--mini` ビルド用に fixtures へ groups データを追加(axis_map.csv と同型)。
   e2e フィクスチャ catalog にも同梱

再同期は既存方針どおり四半期ごとを目安に pipeline で行う。

## 5. ナビゲーションモデル(データの歩き方)

動線は「眺める」と「たどる」の 2 系統。

### 5.1 トップダウン: 軸 → グループ → タグ

「服装って何があるんだっけ」と全体を眺める入口。軸チップ → グループアコーディオン → タグ行。

### 5.2 横歩き(pivot): タグ → 所属グループ → 兄弟タグ

「`twin braids` は知ってる。この仲間をもっと見たい」という、手持ちの 1 タグから周辺を歩く動線。
実際のプロンプト作成ではこちらが主役になる想定。

- タグが表示されるあらゆる場所(カタログ検索結果の行・スロットボードのチップ)に
  タグ詳細ポップオーバーへの入口を置く(クリック = 投入という既存挙動は温存)
- ポップオーバーから所属グループをクリック → カタログペインが該当グループを展開した
  ブラウズ状態へジャンプ(祖先グループを自動展開し、ツリーのインデントで文脈を示す。
  パンくず文字列は持たない)

### 5.3 検索とブラウズの接続

検索は「入口を 1 個見つける」、ブラウズは「そこから歩く」という役割分担。
検索結果の行からも同じポップオーバー → グループジャンプが効くため、
検索で当てた 1 件から検索なしの回遊へ乗り換えられる。

## 6. API

```
GET /api/groups?axis=appearance            # グループツリー
GET /api/groups/{slug}/tags                # メンバータグ(TagHit 形)
GET /api/tags/{name}                       # (既存拡張)groups: [{slug, label, axis}] を追加
```

- `/api/groups`: `[{ slug, parent_slug, axis, label, tag_count, children: [...] }]`。
  `label` は ja 優先・なければ en。`axis` 省略時は全軸分を返す(§7.1 の全体マップ用。
  全軸でも数十〜百グループ程度の見込みのため 1 レスポンスで返す)
- `/api/groups/{slug}/tags`: 既存検索と同じ `TagHit` 形。並びは post_count 降順を既定とし、
  wiki 掲載順は `ord` として保持(将来の並び替え用)
- 実装: `routers/groups.rs`(新規・薄いハンドラ)→ `services/catalog.rs` に読み取りメソッド追加
  (`list_groups(axis)` / `group_members(slug)`)。所属グループの取得(`groups_of_tag` 相当)は
  独立メソッドにせず既存の `tag_detail` 内に統合する(`GET /api/tags/{name}` の groups: 拡張と
  実装を一致させるため)。rusqlite は既存どおり `spawn_blocking` + パラメータバインド + 読み取り専用フラグ
- **縮退**: tag_groups テーブルを持たない旧 catalog.sqlite でも落とさず空配列で応答
  (unknown-tag ルールの縮退と同じ方針)

## 7. UI

### 7.1 カタログペイン(左)— クエリの有無でモード切替

- **クエリ空 = ブラウズモード**: 軸チップ選択でその軸のグループアコーディオン。
  軸未選択なら全軸のトップグループを軸見出し付きで一覧(全体マップ)
- **クエリ非空 = 検索モード**(従来どおり)。クリアするとブラウズへ戻る
- グループ行は `ja ラベル + タグ数`、展開でタグ行(既存の行 UI・クリック投入を流用)。
  サブグループはインデントでネスト
- 展開状態をフラット化した行リスト(グループ見出し行 + タグ行)を既存の
  `useVirtualizer` に流す(行高 40px 維持)

### 7.2 タグ詳細ポップオーバー

- カタログ行・スロットチップのホバーで情報アイコン表示 → クリックでポップオーバー
  (WeightPopover の既存パターン踏襲)
- 中身: タグ名 / 日本語 / post 数 / 軸バッジ / 所属グループのチップ列
- グループチップクリック → カタログペインをブラウズモードへ切替 + 該当グループ展開 + スクロール

### 7.3 スロットヘッダ導線

- `SlotSection` ヘッダに「探す」アイコンボタン → カタログペインをその軸のブラウズモードへ切替
  (新しいサーフェスは作らず、既存ペインの状態を書くだけ)

### 7.4 状態管理

- zustand にカタログ UI 状態を追加: `{ query, axis, expandedGroups, scrollTarget }`。
  `query` もストアで保持する(モードはクエリが空かどうかから導出するため、専用フラグを
  持たずストア側で判定できるようにする)。ジャンプ対象は `jumpTarget` でなく `scrollTarget`
  (実体がスクロール操作の対象であることに合わせた命名)
- サーバー状態は TanStack Query(`hooks/api/groups.ts` に queryOptions 集約、
  カタログは静的のため `staleTime: Infinity`)

## 8. テスト・検証

TDD(Red → Green → Refactor)、テスト名は日本語。

- **pipeline(pytest)**: dtext パースの正例・負例 / 存在しないタグ・deprecated の排除 /
  seeds 上書きの適用 / `--mini` に groups フィクスチャが含まれること
- **backend(cargo test)**: tempfile + 最小スキーマヘルパを tag_groups 対応に拡張。
  ツリー組み立て(parent_slug → children、ord 順)・`tag_detail` の所属グループ結合の
  ユニットテスト、`tower oneshot` での API テスト、旧 catalog への縮退テスト
- **frontend(vitest)**: ブラウズモードの表示・展開・投入 / 検索⇔ブラウズのモード遷移 /
  ポップオーバーからのジャンプ(store の状態遷移)
- **e2e(Playwright)**: スモーク 1 本(ブラウズ → タグ投入 → 直列化結果に反映)
- **手動確認(ドッグフーディング)**: 本番 catalog で wiki 由来グループの実データ品質を確認し、
  ノイズは seeds の hide/remove で手直しするフローを一周回す

## 9. 実装分割

各段階でテストが通る状態でコミット(1 論理変更 = 1 コミット、リファクタは別コミット)。

1. **M3.5a**: pipeline(wiki 取得 + パース + tag_groups スキーマ)+ seeds/groups 雛形 + catalog 再生成
2. **M3.5b**: backend API(groups 2 本 + tags/{name} 拡張、縮退込み)
3. **M3.5c**: frontend(ブラウズモード・ポップオーバー・スロット導線)+ e2e

## 10. 決定の記録

- **入口はカタログ + スロット両方**(データ層・UI 状態を共通化して段階的に実装)
- **データ源は wiki 階層を骨格**とし、意味的近傍による補完は第 2 弾(スキーマは受け入れ可能に設計)
- **格納は catalog.sqlite の正規化テーブル + seeds 差分上書き**(案 A)。
  sub_axis 列追加(案 B)は多対多・階層・将来拡張で詰まるため不採用。
  seeds YAML 完結(案 C)は自動生成データのコミットが seeds の性格に反するため不採用
