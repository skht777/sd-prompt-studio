#!/usr/bin/env bash
# sd-prompt-studio を Docker で起動するラッパー。既知の環境問題を吸収する:
#   - ポート 8000 が別コンテナに使われていても空きポートへ自動フォールバック
#   - ホスト UID とコンテナユーザー(studio)の不一致で user.sqlite が readonly になる
#     既知問題への権限回避(data/ はローカル生成物・gitignored)
#   - catalog.sqlite 不在時の警告(検索/decompose が縮退する)
#
# 使い方:
#   scripts/docker-up.sh          # ビルドして起動し、ヘルスチェックまで待つ
#   scripts/docker-up.sh down     # 停止
#   scripts/docker-up.sh logs     # ログ追従
# 環境変数:
#   HOST_PORT   公開ポート(省略時: 8000 から 8100/8200/8300 の順で空きを探す)
set -euo pipefail

cd "$(dirname "$0")/.."

cmd="${1:-up}"
case "$cmd" in
  down)
    exec docker compose down
    ;;
  logs)
    exec docker compose logs -f
    ;;
  up) ;;
  *)
    echo "usage: $0 [up|down|logs]" >&2
    exit 2
    ;;
esac

# --- 1) catalog.sqlite の存在確認(無くても起動はするが検索 API は機能しない) ---
if [[ ! -f data/catalog.sqlite ]]; then
  echo "⚠ data/catalog.sqlite がありません — 検索・decompose・サジェストは動きません。" >&2
  echo "   生成手順: CLAUDE.md の「データパイプライン」を参照(pipeline/build_catalog.py)" >&2
fi

# --- 2) data/ の書き込み権限(コンテナ内 studio ユーザーの UID がホストと異なるため、
#         user.sqlite と WAL/SHM の作成・書き込みに other 権限が必要になる既知問題の回避) ---
mkdir -p data
chmod o+rwx data
for f in data/user.sqlite data/user.sqlite-wal data/user.sqlite-shm; do
  [[ -f "$f" ]] && chmod o+rw "$f"
done
[[ -f data/catalog.sqlite ]] && chmod o+r data/catalog.sqlite

# --- 3) ポート選択: HOST_PORT 指定があれば尊重、無ければ空きを自動探索 ---
port_in_use() {
  (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null
}

port="${HOST_PORT:-}"
if [[ -z "$port" ]]; then
  for cand in 8000 8100 8200 8300; do
    if ! port_in_use "$cand"; then
      port="$cand"
      break
    fi
  done
  if [[ -z "$port" ]]; then
    echo "✗ 8000/8100/8200/8300 がすべて使用中です。HOST_PORT で指定してください。" >&2
    exit 1
  fi
elif port_in_use "$port"; then
  echo "✗ HOST_PORT=$port は使用中です。" >&2
  exit 1
fi

echo "→ HOST_PORT=$port で起動します(docker compose up --build -d)"
HOST_PORT="$port" docker compose up --build -d

# --- 4) ヘルスチェック待ち(user.sqlite のマイグレーションも起動時に走る) ---
echo -n "→ ヘルスチェック待ち "
for _ in $(seq 1 30); do
  if curl -fsS "http://localhost:${port}/api/health" >/dev/null 2>&1; then
    echo ""
    echo "✓ 起動完了: http://localhost:${port}"
    exit 0
  fi
  echo -n "."
  sleep 2
done

echo ""
echo "✗ 60 秒以内にヘルスチェックが通りませんでした。直近のログ:" >&2
docker compose logs --tail 20 >&2
exit 1
