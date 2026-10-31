# sd-prompt-studio

Danbooru タグベースのアニメ系画像生成モデル(Illustrious XL / NoobAI-XL 系統)向けプロンプト作成支援ツール。

- 仕様: [docs/spec-product.md](docs/spec-product.md) / [docs/spec-architecture.md](docs/spec-architecture.md)

## 開発

セットアップとコマンドは [AGENTS.md](AGENTS.md) を参照。
catalog.sqlite は pipeline で生成し(コーパス派生データのため再配布しない)、
backend には `cargo run -- --catalog <path>` または環境変数 `CATALOG_PATH` で渡す。
