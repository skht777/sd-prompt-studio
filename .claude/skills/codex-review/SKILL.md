---
name: codex-review
description: >
  codex CLI を使ったコードレビュー。「codex でレビューして」「codex review」等の
  指示で発動。git diff ベースのレビュー（codex review）と、
  特定ファイル指定のレビュー（codex exec）を文脈に応じて使い分ける。
allowed-tools: Read, Grep, Glob, Bash
---

# codex-review

codex CLI を使ってコードレビューを実行する。

## モード判定

ユーザーの指示から適切なモードを選択する:

- **review モード**: ファイル指定なし、「変更」「diff」「コミット」等 → `codex review`
- **exec モード**: レビュー対象ファイルが明示されている → `codex exec`

## Mode A: review モード（git diff ベース）

git の変更差分をレビューする。

### 前提チェック + ベースブランチ検出

1回の Bash 呼び出しで前提チェックとベースブランチ検出をまとめて実行する:

```bash
git rev-parse --is-inside-work-tree && git symbolic-ref refs/remotes/origin/HEAD 2>/dev/null | sed 's@^refs/remotes/origin/@@'
```

- `git rev-parse` が失敗した場合は「Git 管理外のため review モードは使用不可。ファイルを指定して exec モードを使用してください」とユーザーに伝える
- `--base` 使用時、ブランチ名は上記で自動検出した値を使う

### コマンド

```bash
# 未コミット変更（デフォルト）
codex review --uncommitted "<レビュー指示>" -o /tmp/codex-review-output.md

# ベースブランチとの差分（ブランチ名は自動検出）
codex review --base <detected-branch> "<レビュー指示>" -o /tmp/codex-review-output.md

# 特定コミットの変更
codex review --commit <SHA> "<レビュー指示>" -o /tmp/codex-review-output.md
```

ユーザーが対象を指定しない場合は `--uncommitted` をデフォルトとする。

## Mode B: exec モード（ファイル指定）

### ファイル配置の判定

指定ファイルの絶対パスを確認し、以下のルールで Case A / Case B を判定する:

- 全ファイルが「プロジェクトルート配下」または「`~/.claude` 配下」→ **Case A**
- それ以外のパスを含む → **Case B**

### 共通実行方針

`codex exec` は数分かかることがあるため、**単発の長時間 Bash として待たない**。必ず非同期起動 + ポーリングで扱う。

```bash
outfile=$(mktemp /tmp/codex-review-output-XXXXXX.md)
logfile=$(mktemp /tmp/codex-review-log-XXXXXX.jsonl)
pidfile=$(mktemp /tmp/codex-review-pid-XXXXXX)
statusfile=$(mktemp /tmp/codex-review-status-XXXXXX)
```

- `--json` を付けてログをファイルに残す
- `--ephemeral` を付けてセッション永続化コストを避ける
- `-c 'model_reasoning_effort="medium"' -c 'model_verbosity="low"'` を付けてレビュー待ち時間を抑える
- Bash 1 回目で `start`、以後は `status` でポーリングする
- 目安として 15〜30 秒おきに `status` を確認し、`STATE=finished` になったら `outfile` を読む

### Case A: プロジェクト内 or `~/.claude` 内（主要ケース）

コピー不要。`--add-dir ~/.claude` でプロジェクトと `~/.claude` 両方にアクセス可能。

```bash
.claude/scripts/codex-review-async.sh start "$pidfile" "$statusfile" "$logfile" 420 -- \
  codex exec -C "$(git rev-parse --show-toplevel)" \
  --add-dir ~/.claude \
  --ephemeral \
  --json \
  -c 'model_reasoning_effort="high"' \
  -c 'model_verbosity="low"' \
  -s read-only \
  "<レビュー指示>" \
  -o "$outfile"
```

```bash
.claude/scripts/codex-review-async.sh status "$pidfile" "$statusfile" "$logfile" 30
```

- `--skip-git-repo-check` 不要（プロジェクトは Git 管理下）
- `STATE=finished` までは `Read` で `outfile` を読まない
- 完了後に `Read` で `outfile` を読み、最後に一時ファイル群を cleanup する

### Case B: 外部ファイルを含む

全ファイルを `/tmp` にコピーし、codex exec でレビューする。

```bash
# 1. 一意な作業ディレクトリを作成
workdir=$(mktemp -d /tmp/codex-review-XXXXXX)

# 2. コピー（ディレクトリ構造保持）
for f in <files>; do
  mkdir -p "$workdir/$(dirname "$f")"
  cp "$f" "$workdir/$f"
done

# 3. 非同期実行（/tmp は Git 管理外のため --skip-git-repo-check 必須）
outfile=$(mktemp /tmp/codex-review-output-XXXXXX.md)
logfile=$(mktemp /tmp/codex-review-log-XXXXXX.jsonl)
pidfile=$(mktemp /tmp/codex-review-pid-XXXXXX)
statusfile=$(mktemp /tmp/codex-review-status-XXXXXX)

.claude/scripts/codex-review-async.sh start "$pidfile" "$statusfile" "$logfile" 420 -- \
  codex exec -C "$workdir" \
  --ephemeral \
  --json \
  -c 'model_reasoning_effort="high"' \
  -c 'model_verbosity="low"' \
  -s read-only \
  --skip-git-repo-check \
  "<レビュー指示>" \
  -o "$outfile"

# 4. 状態確認
.claude/scripts/codex-review-async.sh status "$pidfile" "$statusfile" "$logfile" 30

# 5. 完了後に Read ツールで $outfile を読む
# 6. クリーンアップ（引数で削除対象を指定）
.claude/scripts/codex-review-cleanup.sh \
  "$workdir" \
  "$outfile" \
  "$logfile" \
  "$pidfile" \
  "$statusfile"
```

## レビュー指示のデフォルト

ユーザーが具体的な指示を出さない場合:

```
以下は Claude Code が作成した実装 Plan です。
あなたは実装者ではなく、Plan レビュー担当です。

観点:
1. 要求との整合性
2. スコープ過不足
3. 既存設計・規約との整合性
4. 実行順序と実現可能性
5. テスト計画
6. データ・マイグレーション・互換性
7. セキュリティ・権限・危険操作
8. 依存関係追加の妥当性
9. ロールバック・運用影響
10. Plan の粒度

出力形式:
- 総評: approve / approve with changes / reject
- 致命的な懸念
- 修正すべき点
- 追加で確認すべき質問
- より安全な代替 Plan
- 実行前チェックリスト

実装方法を提案する前に、まず Plan のリスクだけを指摘してください。
根拠が弱い推測は「要確認」と明示してください。
既存コードを確認しないと判断できない点は、確認すべきファイルや質問として列挙してください。
```

## 出力

- `-o "$outfile"` で最終メッセージをキャプチャ
- `status` のログ末尾を見れば、「本当に固まっている」のか「まだ実行中」なのかを判別できる
- `STATE=finished` 後に `Read` ツールで `outfile` を読み、ユーザーに提示する
- 長い場合は要約を先に出し、詳細は求められたら提示
