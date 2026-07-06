#!/usr/bin/env bash
# codex exec を非同期で起動し、Claude からポーリング可能な状態ファイルを管理する
set -euo pipefail

usage() {
  cat <<'EOF' >&2
Usage:
  .claude/scripts/codex-review-async.sh start <pidfile> <statusfile> <logfile> <timeout-seconds> -- <command...>
  .claude/scripts/codex-review-async.sh status <pidfile> <statusfile> <logfile> [tail-lines]
EOF
  exit 1
}

safe_tmp_path() {
  case "$1" in
    /tmp/codex-review-*) ;;
    *)
      echo "Error: 許可されていないパス: $1" >&2
      exit 1
      ;;
  esac
}

command_start() {
  if [ "$#" -lt 6 ] || [ "$5" != "--" ]; then
    usage
  fi

  local pidfile="$1"
  local statusfile="$2"
  local logfile="$3"
  local timeout_seconds="$4"
  shift 5

  safe_tmp_path "$pidfile"
  safe_tmp_path "$statusfile"
  safe_tmp_path "$logfile"

  rm -f "$pidfile" "$statusfile" "$logfile"
  : >"$logfile"

  (
    set +e
    timeout --foreground "$timeout_seconds" "$@" >>"$logfile" 2>&1
    printf '%s\n' "$?" >"$statusfile"
  ) &

  local pid="$!"
  printf '%s\n' "$pid" >"$pidfile"
  printf 'STATE=started\nPID=%s\nPIDFILE=%s\nSTATUSFILE=%s\nLOGFILE=%s\n' \
    "$pid" "$pidfile" "$statusfile" "$logfile"
}

command_status() {
  if [ "$#" -lt 3 ] || [ "$#" -gt 4 ]; then
    usage
  fi

  local pidfile="$1"
  local statusfile="$2"
  local logfile="$3"
  local tail_lines="${4:-20}"
  local pid=""

  safe_tmp_path "$pidfile"
  safe_tmp_path "$statusfile"
  safe_tmp_path "$logfile"

  if [ -f "$pidfile" ]; then
    pid="$(tr -d '\n' <"$pidfile")"
  fi

  if [ -f "$statusfile" ]; then
    printf 'STATE=finished\n'
    printf 'EXIT_CODE=%s\n' "$(tr -d '\n' <"$statusfile")"
  elif [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
    printf 'STATE=running\n'
    printf 'PID=%s\n' "$pid"
  else
    printf 'STATE=unknown\n'
    if [ -n "$pid" ]; then
      printf 'PID=%s\n' "$pid"
    fi
  fi

  printf 'LOGFILE=%s\n' "$logfile"
  printf '%s\n' '--- LOG TAIL ---'
  if [ -f "$logfile" ]; then
    tail -n "$tail_lines" "$logfile"
  else
    printf '(missing log file)\n'
  fi
}

main() {
  if [ "$#" -lt 1 ]; then
    usage
  fi

  case "$1" in
    start)
      shift
      command_start "$@"
      ;;
    status)
      shift
      command_status "$@"
      ;;
    *)
      usage
      ;;
  esac
}

main "$@"
