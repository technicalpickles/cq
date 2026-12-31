#!/usr/bin/env bash
# Smoke driver for cq — builds the release binary, then drives every subcommand
# against the repo's test fixtures and a throwaway cache. It never reads real
# transcripts or touches a real cache. Asserts exit codes and output.
#
# Usage:  .claude/skills/run-cq/smoke.sh
# Exit 0 = all checks passed.
set -uo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../../.." || exit 1
BIN="$PWD/target/release/cq"
SESSION=a1b2c3d4-0000-4000-8000-000000000001

SCRATCH="$(mktemp -d "${TMPDIR:-/tmp}/cq-smoke.XXXXXX")"
trap 'rm -rf "$SCRATCH"' EXIT
OUT="$SCRATCH/out"

# Every transcript source needs an override, or cq indexes the real ones too.
export CQ_CACHE_DIR="$SCRATCH/cache"
export CQ_PROJECTS_DIR="$SCRATCH/projects"
export CQ_CODEX_SESSIONS_DIR="$SCRATCH/codex"
export CENV_BASE="$SCRATCH/no-cenv"
export NO_COLOR=1
mkdir -p "$CQ_PROJECTS_DIR/-Users-test-myproject" "$CQ_CODEX_SESSIONS_DIR/2026/08/26"
cp -R tests/fixtures/simple_session.jsonl tests/fixtures/hook_events_session.jsonl \
  "tests/fixtures/$SESSION.jsonl" "tests/fixtures/$SESSION" "$CQ_PROJECTS_DIR/-Users-test-myproject/"
cp tests/fixtures/codex_session.jsonl "$CQ_CODEX_SESSIONS_DIR/2026/08/26/rollout-2026-08-26T14-00-00-session.jsonl"

fail=0
# check <label> <expected-exit> <expected-text> -- <command...>
check() {
  local label=$1 want=$2 text=$3; shift 4
  "$@" >"$OUT" 2>&1
  local got=$?
  if [ "$got" -eq "$want" ] && grep -qF -- "$text" "$OUT"; then
    printf '  ok   %s (exit %s)\n' "$label" "$got"
  else
    printf '  FAIL %s (want exit %s and "%s", got exit %s)\n' "$label" "$want" "$text" "$got"
    sed 's/^/       | /' "$OUT"; fail=1
  fi
}

echo "== build =="
cargo build --release || { echo "build failed"; exit 1; }

echo "== drive subcommands (fixtures, cache: $CQ_CACHE_DIR) =="
check "version"           0 "cq "           -- "$BIN" --version
check "help"              0 "Usage: cq"     -- "$BIN" --help
check "tools summary"     0 "Read"          -- "$BIN" tools --all --limit 5
check "sessions"          0 "a1b2c3d4"      -- "$BIN" sessions --all
check "messages"          0 "yes, do more"  -- "$BIN" messages --all
check "hooks"             0 "SessionStart"  -- "$BIN" hooks --all
check "projects"          0 "myproject"     -- "$BIN" projects --all
check "codex harness"     0 "codex"         -- "$BIN" sessions --all --harness codex --json
check "raw sql"           0 '"n":'          -- "$BIN" sql "SELECT COUNT(*) AS n FROM messages" --json
check "schema --examples" 0 "SELECT"        -- "$BIN" schema --examples
check "trace"             0 "3 lanes"       -- "$BIN" trace --session "$SESSION"
check "bundle"            0 "Wrote"         -- "$BIN" bundle --session "$SESSION" -o "$SCRATCH/session.zip"
# The first search downloads DuckDB's fts extension, so this one needs network.
check "search"            0 "list the files" -- "$BIN" search "listing files" --all
check "error: bad --count-by" 1 "Unknown count-by column" -- "$BIN" tools --count-by bogus

echo "== result =="
if [ "$fail" -eq 0 ]; then echo "ALL CHECKS PASSED"; else echo "SOME CHECKS FAILED"; fi
exit "$fail"
