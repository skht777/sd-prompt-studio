# pipeline

catalog.sqlite をオフライン生成するデータパイプライン(spec-architecture §4)。
アプリ実行時には不要。生成物は `data/catalog.sqlite`(gitignored、再配布不可)。

## 取り込み元

| ステップ | 流用元 / ソース |
|---|---|
| Danbooru エイリアス | タグ統計基盤の同期スクリプト(tagcomplete CSV) |
| タググループ→軸分類 | 同・タググループ同期 + LLM 分類スクリプト |
| タグ post 数・カテゴリ | tagcomplete CSV |
| タグ日本語訳 | booru-japanese-tag(MIT) |
| 共起事前計算 | 正規化済みコーパス DB(ローカル資産、実パスは ../CLAUDE.local.md) |
| seeds 検証・同梱 | ../seeds/*.yaml |

## 実行

```bash
pip install -r requirements.txt

# 本番ビルド(初回はネットワークから公開ソースを取得し cache/ に保存)
python3 build_catalog.py --out ../data/catalog.sqlite --stats-db "$STATS_DB"

# ミニカタログ(fixtures から決定論生成。e2e/CI 用)
python3 build_catalog.py --mini --out ../e2e/fixtures/catalog-mini.sqlite

# テスト
python3 -m pytest tests/ -v
```

`$STATS_DB` は axis_map を持つローカル DB のパス(CLAUDE.local.md 参照)。
省略時は axis なしの縮退ビルドになる。
