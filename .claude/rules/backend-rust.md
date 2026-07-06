---
paths:
  - "backend/**/*.rs"
---

# Rust バックエンド固有規約

## アーキテクチャ
```
routers → services → 外部クレート/std
```
- routers は services を呼ぶ。直接ファイルシステムや DB にアクセスしない
- services は他の services に依存してよいが、routers に依存しない
- 文法エンジン(compose)・検証エンジン(validate)は I/O を持たない純粋関数として設計し、
  単体テスト・insta スナップショットを厚くする

## axum パターン
- 1 リソース 1 モジュール。全ルート `/api/` プレフィックス
- axum 0.8 のパス構文: `/{param}`(`/:param` ではない)
- `AppState` は不変を基本とし `Arc<T>` で共有。`axum::extract::State` で注入
- 可変が必要な場合: `await` をまたがないなら `std::sync::Mutex`、またぐなら `tokio::sync::Mutex`
- JSON: `axum::Json<T>`。エラーは `IntoResponse` で統一変換
- 共通エラーモデル: `{"error": str, "code": str, "detail"?: any}`

## 非同期
- イベントループを絶対にブロックしない
- SQLite 操作(rusqlite は同期)は `spawn_blocking` 内で行う。WAL モードで並行読み取り
- CPU バウンドな純粋処理(大量タグの正準化等)は `rayon` + `oneshot` を検討

## エラーハンドリング
- サービス層: `thiserror` で型付きエラー。ルーター層: `IntoResponse` で HTTP に変換
- `anyhow` はテストと main.rs のみ。`?` + `.context("説明")` で伝播
- `unwrap()` / `expect()` はテスト以外で禁止(clippy lint で検出)

## SQLite / rusqlite
- `bundled` feature を使用(FTS5 trigram 同梱)。`bundled-full` は使わない
- クエリは必ずパラメータバインド(`?1` 形式)。文字列連結で SQL を組み立てない
- catalog.sqlite は読み取り専用で開く(`OpenFlags::SQLITE_OPEN_READ_ONLY`)。書き込みは user.sqlite のみ

## Lint / ログ
- lint 設定は `Cargo.toml [lints]` で管理。`unsafe_code = forbid`
- `tracing` で構造化ログ。`println!` / `eprintln!` 禁止(lint で detect)
- ログレベル: ERROR(障害) / WARN(回復可能) / INFO(起動・シャットダウン) / DEBUG(詳細)

## 設定
- `clap` で CLI 引数(`--port`, `--host`)、環境変数(`STATIC_DIR`, `RUST_LOG`)
- 起動時にバリデーション。不正値は panic ではなくエラーメッセージ付き終了
