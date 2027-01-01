# cq

CLI tool for querying Claude Code session transcripts with SQL. Rust + DuckDB.

Reads Claude Code's JSONL session files from `~/.claude/projects/` (and Codex rollout transcripts when present), indexes them into a persistent DuckDB cache, `index.duckdb` in `~/Library/Caches/cq/` on macOS or `~/.cache/cq/` on Linux (or `$CQ_CACHE_DIR` if set), and exposes six SQL views: `sessions`, `messages`, `tool_calls`, `tool_results`, `hook_events`, `agents`. Sync is incremental: files are re-parsed only when their mtime or size changes.

The input format is not ours and is not a documented contract. Before you write anything that reads or reasons about transcripts, read `docs/session-storage.md`: it covers the on-disk layout, which record types actually show up, and the places the format will surprise you.

## Docs

| Doc | What it's for |
|-----|---------------|
| `docs/session-storage.md` | The transcript format on disk: layout, record types, gotchas |
| `docs/cli-ux-conventions.md` | Flags, help text, error messages, output behavior, plus the docs-sync table |
| `docs/design-principles.md` | Why the defaults are what they are |
| `docs/use-cases.md` | Worked queries |
| `CONTEXT.md` | Harness / Provider / Source glossary |
| `docs/adr/` | Decisions with lasting consequences |

## Agent skills

### Issue tracker

Issues and PRDs live in GitHub Issues. See `docs/agents/issue-tracker.md`.

### Triage labels

Use the canonical triage-label vocabulary. See `docs/agents/triage-labels.md`.

### Domain docs

This is a single-context repository. See `docs/agents/domain.md`.

## Architecture

```
main.rs           CLI (clap), arg parsing, dispatches to commands
lib.rs            Library entry point, re-exports modules for integration tests
commands/
  bundle.rs       `cq bundle`: --session required check, default output path, session metadata query, calls bundle::write_bundle, prints summary/warnings
  sessions.rs     List/filter sessions
  tools.rs        Tool call queries + summary mode (no filters = grouped counts)
  hooks.rs        Hook event queries + summary mode (mirrors tools.rs)
  messages.rs     Message queries
  search.rs       BM25-ranked full-text search over the persisted message search index
  projects.rs     `cq projects`: per-project session/message/tool/skill counts
  context.rs      ContextSqlBuilder: grep-style context windows (-C/--after/--before)
  mod.rs          Shared arg validators (count-by, fields, context-window conflicts)
  sql.rs          Raw SQL passthrough (intentionally unparameterized)
  schema.rs       View schema docs + example queries (pure text, no DB needed)
  plugin_hook.rs  Hidden `cq plugin-hook <event>`: the claude-plugin/ hooks (stdin JSON -> stdout text, no DB)
  trace.rs        `cq trace`: flag validation, then --json rows or one of the trace renderers
bundle.rs         Core `cq bundle` logic: file -> zip-path mapping, meta.json sidecar lookup, persistedOutputPath scan, zip writing + manifest (docs/specs/2026-09-15-session-bundle-design.md)
output.rs         Shared rendering: table (comfy-table) or JSON, accepts params
trace/
  mod.rs          Span + gap model for one session: the SQL both trace renderers read from
  waterfall.rs    Terminal waterfall renderer (formatting only, no SQL)
  perfetto.rs     Chrome Trace Event JSON emitter (formatting only, no SQL)
  firefox_profiler.rs  Firefox Profiler processed-profile JSON emitter, for real per-category marker colors (formatting only, no SQL)
  open_browser.rs `cq trace --open`: serves the trace JSON over a local httpd and launches the OS browser at Firefox Profiler or Perfetto
style.rs          Terminal styling helpers (colors, dim/bold, TTY detection)
views.rs          Per-provider view SQL (Claude bodies over raw_records) + the composer that UNION ALLs active providers' contributions into the six views; every row carries a `source` column (within-Claude root name) and a `harness` column (`'claude'` or `'codex'`)
db.rs             Orchestrates cache open + indexer sync, registers views, returns DbSetup
cache.rs          Persistent DuckDB cache, index.duckdb in ~/Library/Caches/cq/ (macOS) or ~/.cache/cq/ (Linux) (per-checkout under dev/ for target/ builds); schema + storage-format versioning, recreate-on-rebuild
full_text.rs      Alternating physical message snapshots + DuckDB FTS index lifecycle, atomic generation swap, staleness reporting
indexer.rs        Incremental sync: file_registry + recursive mtime fast-path, fs2 file lock; recurses into <session>/subagents/** and captures agentType from meta.json
sync_scope.rs     SyncScope: narrows which files the indexer touches (derived from --project etc.)
provider.rs       TranscriptProvider trait
claude_provider.rs  ClaudeProvider: recursively discovers JSONL files (incl. subagents) from ~/.claude/projects/
codex_provider.rs   CodexProvider: Codex rollout JSONL under $CODEX_HOME/sessions (default ~/.codex/sessions, override CQ_CODEX_SESSIONS_DIR); active only when that dir exists
scope.rs          QueryScope: --project, --session, --since parsing; expands a --session prefix to the full id
source.rs         Source: named transcript roots (`main` + discovered cenv envs); backs --source
```

## Design principles

CQ is a query tool, not a monitoring tool. Built-in commands infer current-context scope: Claude outside a Codex runtime, Codex inside one, the current project directory, and the active Claude source. `--all` removes inferred scope; explicit filters still apply. Within Claude, `--source <name>` targets one transcript root, else cq selects the active source (matched via `CLAUDE_CONFIG_DIR`). Stale-but-available beats error. Explicit always wins (`--reindex`/`--no-reindex` override all automatic behavior). See `docs/design-principles.md` for the full reference, and `CONTEXT.md` for the Harness/Provider/Source glossary.

## Key patterns

- **Commands build SQL + params, output renders.** Each command constructs a WHERE clause with `?` placeholders, collects params in a `Vec<Box<dyn ToSql>>`, and passes both to `output::print_results`.
- **Persistent cache + incremental sync.** `cache.rs` opens the cache DB and handles schema versioning. `indexer.rs` walks files, checks mtime + size against `file_registry`, and only re-parses what changed. `fs2` file locking serializes concurrent writers; readers fall back to cached data when the lock is busy. How the scan handles nested subagent files, and why `index_files` stages rows in a temp table before inserting, both follow from the on-disk format: `docs/session-storage.md`. `messages`, `tool_calls`, `tool_results` and `hook_events` are materialized at index time: `index_files` runs each provider's body for them over the file's staged records into `messages_rows`, `tool_calls_rows`, `tool_results_rows` and `hook_events_rows` (kept per `source_file`, deleted with the file's other rows), and cache-backed connections compose the views over those tables, because re-parsing every record's JSON per query cost 15-30s of CPU (`agents` and `sessions` stay live: `sessions` aggregates the materialized `messages`, `agents` is small). Codex bodies are materialized too, but only for files indexed under the `codex` source. Files over 8MB are parsed in batches (`indexer::PARSE_BATCH_BYTES`), because each JSON function call holds its own unspillable parse of a whole DuckDB vector; a Codex body that looks up another record type must add it to `views::codex_context_over`. Rows already indexed never get recomputed, so `cache_meta` stores a fingerprint of the materialized SQL (`views::materialized_sql_fingerprint`, covering every `claude_*_over` / `codex_*_over` body) and a binary with a different one rebuilds the cache on open. That covers the SQL text only: changing which bodies `materialize_views` runs, or how `index_files` stages records, still needs a `SCHEMA_VERSION` bump. Rebuilds delete and recreate the file (under `index.lock`) at DuckDB's latest storage format rather than dropping tables, because storage format is fixed at creation and the old default left `raw_records.json` uncompressed (docs/adr/0002-recreate-cache-file-on-rebuild.md).
- **Full-text search trades freshness for latency, on purpose.** DuckDB's FTS index targets alternating physical `cq_fts_messages_0` / `_1` snapshots because `messages` is a composed view and FTS indexes do not update automatically. A refresh builds the inactive generation completely, then atomically switches `cache_meta.fts_slot`; failed builds leave the active snapshot available. `fts_sync_at` records the transcript sync that snapshot covers, and `fts_built_at` records when it was built; the first answers "did the data move," the second "how old is this." `cq search` rebuilds only when the data moved *and* the index has aged past `CQ_FTS_MAX_AGE` (default 5m), because a rebuild costs several times a normal query while the median gap between cq invocations is ~16s. Serving stale always prints why on stderr, with a sharper warning when the caller's own session is ahead of the index (checked via `CLAUDE_SESSION_ID`, not by inspecting results, so false negatives get caught). `--reindex` forces a corpus-wide cache and FTS rebuild even when query filters are present; `--no-reindex` skips refresh. Other commands never pay the FTS cost. Dated evidence behind the 5m default: `docs/notes/2026-08-27-full-text-search-evaluation.md`.
- **DuckDB is resource-capped by default.** `cache::connect` sets `threads` (half the cores), `memory_limit` (4GB), and `temp_directory` (`<cache>/tmp/<pid>`, so concurrent processes never share spill files; DuckDB creates the pid dir on first spill, `cache::connect` only creates `<cache>/tmp` and ignores failure) because DuckDB's own defaults are every core and 80% of RAM, and concurrent sessions stack. `CQ_DUCKDB_THREADS` / `CQ_DUCKDB_MEMORY_LIMIT` override them; `auto` opts out. The caps are a per-process safety net, not the performance fix: gigabyte-scale peaks for simple queries are a view bug. After a DuckDB out-of-memory error, `main` prints `cache::out_of_memory_hint`, which names the effective limits.
- **SyncMode is explicit over smart.** `Auto` (default) does mtime fast-path + try-lock + skip-if-busy. `Force` (`--reindex`) waits for the lock and re-parses everything. `Skip` (`--no-reindex`) bypasses sync entirely. User flags always beat smart behavior.
- **SyncScope narrows sync work.** A `--project` filter also restricts which files the indexer touches, not just which rows the query returns. Derived in `main.rs` from the CLI flags, passed through `db::setup_connection` into `indexer::sync`.
- **Provider trait** abstracts a transcript *harness*. Beyond file discovery, a provider has `prepare(conn) -> bool` (is it active?) and `contribute_view_sql(view)` (a SELECT body); `views::compose_views` UNION ALLs the active providers' contributions, tagging rows with a `harness` column. `ClaudeProvider` is always active and its bodies read `raw_records`; `CodexProvider` is active only when its sessions dir exists.
- **stderr for progress, stdout for data.** "Scanned N files" and "No results." go to stderr so piped output stays clean.
- **Project paths come from the registry, not the directory name.** `PROJECT_EXPR` in `views.rs` prefers the `cwd` captured at index time and only falls back to decoding the encoded directory name. The encoding is lossy (it eats dots as well as slashes), so the fallback is wrong for any path containing a dot or a hyphen. See `docs/session-storage.md`.
- **ILIKE for project filtering.** `--project` does substring match, not exact.
- **`--session` prefixes resolve once, in `main.rs`.** `scope::resolve_session` expands a prefix to the full ID after sync, so commands filter on `session_id = ?`. Matches in the current scope win over the rest of the index, and several matches is an error.
- **`advisor()` calls use server-side content blocks, not `tool_use`/`tool_result`.** `claude_tool_calls_sql`/`claude_tool_results_sql` in `views.rs` special-case them so they surface as `name = 'advisor'`. The block shapes and why the result isn't where you'd expect are in `docs/session-storage.md`.

## Keeping docs in sync

When you change behavior, the matching docs need to move with it. `docs/cli-ux-conventions.md` has a "Keeping docs in sync" table mapping change types to the docs they affect (flags → README table, modules → CLAUDE.md tree, sync/cache → Key patterns, etc.). Run through the matching row before considering a change done.

## CLI UX conventions

`docs/cli-ux-conventions.md` is the reference, with the examples, rationale, and a checklist to run before calling a flag done. Read it when you touch CLI behavior. The rules it comes down to:

- Fixed-value flags list their values in `--help` as `[valid: a, b, c]`. Dynamic ones name the command that reveals them.
- Validation errors follow `Error:` / `Valid <thing>:` / `Hint:`, and always quote the input the user actually passed.
- Column aliases (`session` for `session_id`) work everywhere that column is accepted, not just where you added them.
- Truncate for terminals, never for pipes: `let wide = cli.wide || !std::io::stdout().is_terminal();`

## Tests

```bash
cargo test              # all tests (unit + integration + view tests)
```

- `tests/views_test.rs`: View SQL correctness against fixture JSONL files
- `tests/integration_test.rs`: End-to-end CLI tests with `assert_cmd`
- `tests/cache_test.rs`: Cache open / schema-version / rebuild behavior
- `src/` unit tests: Scope parsing, path encoding, file discovery, source discovery

Fixtures live in `tests/fixtures/` as handcrafted JSONL files.

A PR can't merge until CI passes `cargo test` and these too, so run them before pushing:

```bash
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
```

CI also checks that the PR title is a [Conventional Commit](https://www.conventionalcommits.org/), like `fix: expand session prefixes`. PRs are squash-merged, and release-please reads that title to decide on a release. `.github/workflows/pr-title.yml` lists the allowed types. That check isn't required, so GitHub will let you merge a bad title. Fix it first, or the change gets no release.

## Developing

```bash
cargo run -- sessions --limit 5                        # basic usage
cargo run -- tools --limit 5                           # tool summary
cargo run -- sessions --project myproject --limit 5    # project filter
cargo run -- sql "SELECT COUNT(*) FROM messages"       # raw SQL
cargo run -- schema --examples                         # see available views + queries
```

A binary under a checkout's `target/` (so `cargo run` and `./target/release/cq`) defaults to its own cache at `<cache>/cq/dev/<checkout>-<hash>/`, not the shared one the installed cq uses. Otherwise a dev build with a different schema or messages SQL and the installed cq would each rebuild the shared cache (minutes on a real history) every time the other ran. Expect a full sync the first time a checkout's build runs; set `CQ_CACHE_DIR` to point a dev build somewhere specific.

## Releasing

Releases are driven by [release-please](https://github.com/googleapis/release-please)
off conventional commits. The flow:

1. Land conventional commits on `main` (`feat:` → minor bump, `fix:` → patch, etc.).
2. `release-please.yml` keeps an open "release PR" that bumps `Cargo.toml` + `Cargo.lock`
   and updates `CHANGELOG.md`. Merge it when you want to ship.
3. Merging that PR cuts the git tag + GitHub release. The `release: published` event
   then fires `release.yml`, which builds `cq` for macOS (arm64 + x86_64) and Linux
   (x86_64 + arm64), attaches the tarballs to the release, and (in a follow-up `dotslash`
   job) publishes a single-file DotSlash pointer (`cq`) generated from
   `.github/workflows/dotslash-config.json` via `facebook/dotslash-publish-release`.

You don't bump versions or push tags by hand. Each target builds on its own native
runner because the bundled DuckDB compiles C++ from source, which makes cross-compiling
more trouble than it's worth. There is no crates.io publish step today.

If assets are missing from an already-published release (a runner label broke, a job
got stuck), re-run `release.yml` manually via `workflow_dispatch` against that tag
(`gh workflow run release.yml -f tag=v0.9.0`) rather than cutting a new version — the
upload steps `--clobber`/overwrite existing assets, so it's safe to re-run.

The bump version lives in `.release-please-manifest.json` (kept in sync with
`Cargo.toml`). `release.yml` only fires when the release is created with a token that
triggers downstream workflows — the `RELEASE_PLEASE_TOKEN` secret (a PAT or GitHub App
token), not the default `GITHUB_TOKEN`.
