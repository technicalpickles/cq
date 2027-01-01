---
name: run-cq
description: Build, run, test, and smoke-drive cq — the SQL-over-Claude-Code-transcripts CLI (Rust + DuckDB). Use when asked to build cq, run it, try a subcommand, verify a change works end-to-end, or run its tests.
---

`cq` is a Rust CLI that indexes Claude Code and Codex JSONL transcripts into a
DuckDB cache and queries them with SQL. You drive it by running subcommands and
checking output and exit codes. All paths below are relative to the repo root.

## Prerequisites

- **Rust toolchain** (`cargo`, `rustc`).
- **A C++ compiler.** The `duckdb` crate compiles DuckDB from source. macOS:
  `xcode-select --install`. Ubuntu: `sudo apt-get install -y build-essential`.

## Build

```bash
cargo build --release
./target/release/cq --version
```

The first build takes about 4 minutes because of DuckDB; later ones take
seconds. If it sits on `libduckdb-sys`, it's compiling, not stuck. Debug builds
(`cargo run`, `cargo test`) compile their own copy.

## Run (agent path)

```bash
.claude/skills/run-cq/smoke.sh
```

It builds, then runs every subcommand against `tests/fixtures/` with a
throwaway cache, checking exit codes and output. It ends with
`ALL CHECKS PASSED` and exits 0, or prints the output of whatever failed. Your
real transcripts and cache aren't involved. The `search` check downloads
DuckDB's `fts` extension, so it needs network.

To try something by hand against fixtures, set the same overrides:

```bash
SCRATCH=$(mktemp -d)
export CQ_CACHE_DIR="$SCRATCH/cache" CQ_PROJECTS_DIR="$SCRATCH/projects"
export CQ_CODEX_SESSIONS_DIR="$SCRATCH/codex" CENV_BASE="$SCRATCH/no-cenv"
mkdir -p "$CQ_PROJECTS_DIR/-Users-test-myproject"
cp -R tests/fixtures/a1b2c3d4* "$CQ_PROJECTS_DIR/-Users-test-myproject/"
./target/release/cq tools --all
./target/release/cq sql "SELECT COUNT(*) AS n FROM messages"
./target/release/cq trace --session a1b2c3d4-0000-4000-8000-000000000001
```

Exports don't carry over between separate shell calls. Run the block as one
script, or later commands will index your real transcripts.

## Run (real transcripts)

```bash
cargo run --release -- tools --all --limit 5
```

A binary under `target/` keeps its own cache for each checkout, under `dev/` in
cq's cache directory, so it won't rebuild the one your installed `cq` uses. The
first run indexes your whole history into it, which can take minutes and
gigabytes. Delete that directory when you're done with the checkout.

The output is real session content, so keep it out of commits and PRs.

## Test

```bash
cargo test
```

Tests use fixtures, not your real transcripts.

## Gotchas

- **Results are scoped by default** to the current directory's project when it
  has sessions, the active harness and the active Claude source. Use `--all` to
  see everything. A query that matches nothing prints `No results.` and exits 0.
- **`--session` takes a full UUID or the start of one**, such as the eight
  characters the table shows. If that fits several sessions, cq exits 1 and
  lists them.
- **`cq search` can lag up to five minutes** behind new transcripts, and says so
  on stderr. Pass `--reindex` when you're testing a change to indexing.
- **`cq trace --open` blocks until Ctrl-C** and opens a browser. Use
  `--format perfetto > trace.json` from an agent.
- **`--no-reindex` skips sync**, and `--reindex` waits for the index lock. The
  default skips sync if another `cq` holds the lock, so data can be slightly
  stale.
