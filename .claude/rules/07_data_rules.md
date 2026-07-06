# データ資産の取り扱い

## 再配布禁止(最重要)
- `data/catalog.sqlite` は外部コーパス派生の共起データを含むため**再配布不可**
- data/ は gitignore を維持。リポジトリにコミットしてよいのは pipeline(生成手順)と seeds(手整備辞書)のみ
- `knowledge/` は個人メモ。gitignore を維持し、公開リポジトリに含めない
- **外部資産の実パス・出典をコミット対象ファイル(docs/ 含む)に書かない**。`CLAUDE.local.md`(gitignored)に置く

## 参照パスの規約
- 外部資産(コーパス DB・タグ統計基盤・参考実装)の実パスと詳細は `CLAUDE.local.md` を参照
- コーパス DB は必ず ext4 上のコピーを照会する(drvfs マウント越しの直接照会・クロール中 DB の参照は禁止)
- 上流のスクリプトは import/参照で流用し、fork してコピーしない

## 辞書の品質規約
- **存在しないタグを辞書・サジェストに混入させない**(例: `eyebrows_visible_through_hair` は存在しない)。
  seeds 取り込み時に catalog の tags と突合して検証する
- 日本語訳は品質階層を保持: seed(手動) > booru-japanese-tag 手動分 > 機械翻訳分。機械翻訳を無印で表示しない
- モデル固有の品質タグ・タグ順・ネガは seeds/models/*.yaml に置く。Rust/TS コードにハードコードしない
- Danbooru 由来データ(エイリアス・タググループ)の再同期は四半期ごとを目安に pipeline で行う
