use std::path::PathBuf;
use tempfile::TempDir;

fn cache_dir() -> TempDir {
    TempDir::new().unwrap()
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Create a fake projects dir with one project containing fixture files.
fn setup_projects(fixtures: &[&str]) -> TempDir {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("-Users-test-myproject");
    std::fs::create_dir_all(&project_dir).unwrap();
    for fixture in fixtures {
        let src = fixture_path(fixture);
        let dest = project_dir.join(fixture);
        std::fs::copy(&src, &dest).unwrap();
    }
    tmp
}

#[test]
fn index_new_files() {
    let cache = cache_dir();
    let projects = setup_projects(&["simple_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();

    let result = cq::indexer::sync_sources(
        &conn,
        &[("main".to_string(), projects.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    assert_eq!(result.stats.added, 1);
    assert_eq!(result.stats.removed, 0);
    assert_eq!(result.stats.changed, 0);

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM raw_records", [], |r| r.get(0))
        .unwrap();
    assert!(count > 0, "raw_records should have rows after indexing");

    let reg_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM file_registry", [], |r| r.get(0))
        .unwrap();
    assert_eq!(reg_count, 1);
}

#[test]
fn no_changes_is_noop() {
    let cache = cache_dir();
    let projects = setup_projects(&["simple_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();

    cq::indexer::sync_sources(
        &conn,
        &[("main".to_string(), projects.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    let result = cq::indexer::sync_sources(
        &conn,
        &[("main".to_string(), projects.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    assert_eq!(result.stats.added, 0);
    assert_eq!(result.stats.removed, 0);
    assert_eq!(result.stats.changed, 0);
}

#[test]
fn detects_deleted_files() {
    let cache = cache_dir();
    let projects = setup_projects(&["simple_session.jsonl", "error_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();

    cq::indexer::sync_sources(
        &conn,
        &[("main".to_string(), projects.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();

    let project_dir = projects.path().join("-Users-test-myproject");
    std::fs::remove_file(project_dir.join("error_session.jsonl")).unwrap();

    let result = cq::indexer::sync_sources(
        &conn,
        &[("main".to_string(), projects.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    assert_eq!(result.stats.removed, 1);

    let reg_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM file_registry", [], |r| r.get(0))
        .unwrap();
    assert_eq!(reg_count, 1, "only simple_session.jsonl should remain");
}

#[test]
fn detects_changed_files() {
    let cache = cache_dir();
    let projects = setup_projects(&["simple_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();

    cq::indexer::sync_sources(
        &conn,
        &[("main".to_string(), projects.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();

    let project_dir = projects.path().join("-Users-test-myproject");
    let file_path = project_dir.join("simple_session.jsonl");
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&file_path)
        .unwrap();
    use std::io::Write;
    writeln!(f, "{{}}").unwrap();

    let result = cq::indexer::sync_sources(
        &conn,
        &[("main".to_string(), projects.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    assert_eq!(result.stats.changed, 1);
}

/// DuckDB's read_json(..., ignore_errors=true) tolerates a line it can't parse
/// (e.g. an unpaired UTF-16 surrogate escape, which lenient JSON parsers accept
/// but DuckDB's stricter parser rejects) by emitting that row with a NULL value
/// rather than dropping it or raising. raw_records.json is NOT NULL, so indexing
/// must filter those rows out instead of crashing on the constraint violation.
#[test]
fn skips_unparseable_record_instead_of_crashing() {
    let cache = cache_dir();
    let projects = setup_projects(&["unparseable_record.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();

    let result = cq::indexer::sync_sources(
        &conn,
        &[("main".to_string(), projects.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    assert_eq!(result.stats.added, 1);

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM raw_records", [], |r| r.get(0))
        .unwrap();
    // The fixture has 3 lines; the middle one has an unpaired surrogate escape
    // and should be skipped, leaving the 2 well-formed records indexed.
    assert_eq!(
        count, 2,
        "the unparseable record should be skipped, not inserted as NULL"
    );

    let null_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM raw_records WHERE json IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        null_count, 0,
        "raw_records.json is NOT NULL; no NULL rows should ever be inserted"
    );
}

#[test]
fn creates_tables_on_first_open() {
    let dir = cache_dir();
    let conn = cq::cache::open(dir.path(), false).unwrap();

    // Verify tables exist
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM information_schema.tables WHERE table_name IN ('cache_meta', 'file_registry', 'raw_records', 'messages_rows')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 4);
}

#[test]
fn version_check_passes_on_current() {
    let dir = cache_dir();
    let conn = cq::cache::open(dir.path(), false).unwrap();
    drop(conn);

    // Second open should succeed without rebuilding
    let conn = cq::cache::open(dir.path(), false).unwrap();
    let version: i32 = conn
        .query_row("SELECT version FROM cache_meta", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, cq::cache::SCHEMA_VERSION);
}

#[test]
fn cache_meta_has_last_sync_at() {
    let dir = cache_dir();
    let conn = cq::cache::open(dir.path(), false).unwrap();

    let last_sync: i64 = conn
        .query_row("SELECT last_sync_at FROM cache_meta", [], |r| r.get(0))
        .unwrap();
    assert_eq!(last_sync, 0);

    let fts_sync: i64 = conn
        .query_row("SELECT fts_sync_at FROM cache_meta", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fts_sync, -1);

    let fts_slot: i32 = conn
        .query_row("SELECT fts_slot FROM cache_meta", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fts_slot, 0);
}

#[test]
fn version_mismatch_triggers_rebuild() {
    let dir = cache_dir();
    let conn = cq::cache::open(dir.path(), false).unwrap();

    // Tamper with version
    conn.execute("UPDATE cache_meta SET version = 0", [])
        .unwrap();

    // Insert a row that should disappear after rebuild
    conn.execute(
        "INSERT INTO file_registry (file_path, mtime_ns, file_size) VALUES ('ghost.jsonl', 0, 0)",
        [],
    )
    .unwrap();
    drop(conn);

    let conn = cq::cache::open(dir.path(), false).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM file_registry", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0, "rebuild should clear all data");
}

#[test]
fn auto_sync_skips_when_nothing_changed() {
    let cache = cache_dir();
    let projects = setup_projects(&["simple_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();

    let sources = vec![("main".to_string(), projects.path().to_path_buf())];
    let result = cq::indexer::sync_sources(
        &conn,
        &sources,
        cq::db::SyncMode::Auto,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    assert_eq!(result.stats.added, 1);
    assert!(!result.skipped);

    let result = cq::indexer::sync_sources(
        &conn,
        &sources,
        cq::db::SyncMode::Auto,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    assert_eq!(result.stats.added, 0);
    assert_eq!(result.stats.changed, 0);
    assert_eq!(result.stats.removed, 0);
}

#[test]
fn force_sync_always_scans() {
    let cache = cache_dir();
    let projects = setup_projects(&["simple_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();

    let sources = vec![("main".to_string(), projects.path().to_path_buf())];
    cq::indexer::sync_sources(
        &conn,
        &sources,
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();

    let result = cq::indexer::sync_sources(
        &conn,
        &sources,
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    assert!(!result.skipped);
}

#[test]
fn skip_sync_returns_immediately() {
    let cache = cache_dir();
    let projects = setup_projects(&["simple_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();

    let sources = vec![("main".to_string(), projects.path().to_path_buf())];
    let result = cq::indexer::sync_sources(
        &conn,
        &sources,
        cq::db::SyncMode::Skip,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    assert!(result.skipped);
    assert_eq!(result.stats.added, 0);
}

#[test]
fn fresh_cache_uses_current_storage_version() {
    let dir = cache_dir();
    let conn = cq::cache::open(dir.path(), false).unwrap();

    assert_eq!(
        cq::cache::storage_version(&conn).unwrap().as_deref(),
        Some(cq::cache::STORAGE_VERSION_TAG),
        "a new cache file should use DuckDB's latest storage format; if a DuckDB \
         upgrade changed the tag, update STORAGE_VERSION_TAG (existing caches \
         will be recreated once on first open)"
    );
}

#[test]
fn large_json_records_are_compressed() {
    let dir = cache_dir();
    let conn = cq::cache::open(dir.path(), false).unwrap();

    // ~11 KB per record, the size range that stayed Uncompressed under the
    // v0.10.2 storage format.
    conn.execute_batch(
        "INSERT INTO raw_records (source_file, json)
         SELECT 'big.jsonl', json_object('i', i, 'pad', repeat('lorem ipsum dolor ', 600))
         FROM range(2000) r(i);
         CHECKPOINT;",
    )
    .unwrap();

    let (uncompressed, compressed): (i64, i64) = conn
        .query_row(
            "SELECT count(*) FILTER (WHERE compression = 'Uncompressed'),
                    count(*) FILTER (WHERE compression <> 'Uncompressed')
             FROM pragma_storage_info('raw_records')
             WHERE column_name = 'json' AND segment_type <> 'VALIDITY'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        uncompressed, 0,
        "raw_records.json should not be stored Uncompressed"
    );
    assert!(
        compressed > 0,
        "expected at least one compressed json segment; none were inspected"
    );
}

/// Write a cache file in the given storage format whose cache_meta otherwise
/// passes the schema-version and messages-SQL checks, plus a marker table that only survives
/// if the file is NOT recreated.
fn write_cache_file(dir: &std::path::Path, storage: &str) {
    let config = duckdb::Config::default()
        .with("storage_compatibility_version", storage)
        .unwrap();
    let conn = duckdb::Connection::open_with_flags(dir.join("index.duckdb"), config).unwrap();
    conn.execute_batch(&format!(
        "CREATE TABLE cache_meta (version INTEGER NOT NULL, materialized_sql_fingerprint TEXT);
         INSERT INTO cache_meta VALUES ({}, '{}');
         CREATE TABLE marker (x INTEGER);",
        cq::cache::SCHEMA_VERSION,
        cq::views::materialized_sql_fingerprint()
    ))
    .unwrap();
}

fn marker_exists(conn: &duckdb::Connection) -> bool {
    conn.query_row(
        "SELECT count(*) > 0 FROM information_schema.tables WHERE table_name = 'marker'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn legacy_storage_file_is_recreated() {
    let dir = cache_dir();
    write_cache_file(dir.path(), "v0.10.2");

    let conn = cq::cache::open(dir.path(), false).unwrap();
    assert!(
        !marker_exists(&conn),
        "legacy-format file should be recreated"
    );
    assert_eq!(
        cq::cache::storage_version(&conn).unwrap().as_deref(),
        Some(cq::cache::STORAGE_VERSION_TAG)
    );
}

#[test]
fn current_storage_file_is_kept() {
    let dir = cache_dir();
    write_cache_file(dir.path(), "latest");

    let conn = cq::cache::open(dir.path(), false).unwrap();
    assert!(
        marker_exists(&conn),
        "a current-format file at the current schema version must not be recreated"
    );
}

#[test]
fn force_rebuild_recreates_file() {
    let dir = cache_dir();
    write_cache_file(dir.path(), "latest");

    let conn = cq::cache::open(dir.path(), true).unwrap();
    assert!(
        !marker_exists(&conn),
        "--reindex should start from a fresh file"
    );
}

fn hold_index_lock(dir: &std::path::Path) -> std::fs::File {
    use fs2::FileExt;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join("index.lock"))
        .unwrap();
    f.lock_exclusive().unwrap();
    f
}

#[test]
fn recreating_legacy_file_waits_on_index_lock() {
    let dir = cache_dir();
    write_cache_file(dir.path(), "v0.10.2");
    let _held = hold_index_lock(dir.path());

    let err = cq::cache::open(dir.path(), false).unwrap_err();
    assert!(err.to_string().contains("locked"), "got: {err}");
}

#[test]
fn current_file_open_ignores_index_lock() {
    let dir = cache_dir();
    write_cache_file(dir.path(), "latest");
    let _held = hold_index_lock(dir.path());

    let conn = cq::cache::open(dir.path(), false).unwrap();
    assert!(marker_exists(&conn));
}

#[test]
fn open_points_duckdb_spill_at_a_per_process_dir_in_the_cache() {
    let cache = cache_dir();
    let conn = cq::cache::open(cache.path(), false).unwrap();

    let temp_dir: String = conn
        .query_row("SELECT current_setting('temp_directory')", [], |r| r.get(0))
        .unwrap();
    let expected = cache
        .path()
        .join("tmp")
        .join(std::process::id().to_string());
    assert_eq!(temp_dir, expected.to_str().unwrap());
}

const MATERIALIZE_FIXTURES: &[&str] = &[
    "simple_session.jsonl",
    "multi_tool_session.jsonl",
    "multi_text_block_session.jsonl",
    "mixed_sidechain_session.jsonl",
    "mixed_types.jsonl",
    "prompt_provenance.jsonl",
    "first_user_message_session.jsonl",
    "context_session.jsonl",
    "subagent_other_cwd.jsonl",
    "advisor_session.jsonl",
    "hook_events_session.jsonl",
    "error_session.jsonl",
];

fn sync_main(conn: &duckdb::Connection, cache: &TempDir, projects: &TempDir) {
    cq::indexer::sync_sources(
        conn,
        &[("main".to_string(), projects.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
}

/// Rows in `messages` that the live (JSON-parsing) Claude body doesn't produce,
/// plus rows it produces that `messages` lacks. Zero means the materialized
/// table is an exact multiset match for the live view.
fn messages_diff_vs_live(conn: &duckdb::Connection) -> i64 {
    let live = cq::views::claude_messages_sql();
    conn.query_row(
        &format!(
            "SELECT
                (SELECT count(*) FROM (SELECT * FROM messages EXCEPT ALL SELECT * FROM ({live})))
              + (SELECT count(*) FROM (SELECT * FROM ({live}) EXCEPT ALL SELECT * FROM messages))"
        ),
        [],
        |r| r.get(0),
    )
    .unwrap()
}

fn compose_claude(conn: &duckdb::Connection) {
    let claude = cq::claude_provider::ClaudeProvider::new_with_base(PathBuf::new());
    cq::views::compose_views(conn, &[&claude]).unwrap();
}

fn materialized_count(conn: &duckdb::Connection) -> i64 {
    conn.query_row("SELECT count(*) FROM messages_rows", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn messages_are_materialized_at_index_time() {
    let cache = cache_dir();
    let projects = setup_projects(MATERIALIZE_FIXTURES);
    let conn = cq::cache::open(cache.path(), false).unwrap();
    sync_main(&conn, &cache, &projects);
    compose_claude(&conn);

    assert!(materialized_count(&conn) > 0);
    assert_eq!(messages_diff_vs_live(&conn), 0);
}

#[test]
fn changed_file_replaces_its_materialized_messages() {
    let cache = cache_dir();
    let projects = setup_projects(&["simple_session.jsonl", "multi_tool_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();
    sync_main(&conn, &cache, &projects);
    let before = materialized_count(&conn);

    // Doubling the file's records doubles its live rows; stale rows left behind
    // by the re-index would show up as a surplus.
    let file = projects
        .path()
        .join("-Users-test-myproject/simple_session.jsonl");
    let original = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{original}{original}")).unwrap();
    sync_main(&conn, &cache, &projects);
    compose_claude(&conn);

    assert!(materialized_count(&conn) > before);
    assert_eq!(messages_diff_vs_live(&conn), 0);
}

#[test]
fn deleted_file_drops_its_materialized_messages() {
    let cache = cache_dir();
    let projects = setup_projects(&["simple_session.jsonl", "multi_tool_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();
    sync_main(&conn, &cache, &projects);

    std::fs::remove_file(
        projects
            .path()
            .join("-Users-test-myproject/simple_session.jsonl"),
    )
    .unwrap();
    sync_main(&conn, &cache, &projects);
    compose_claude(&conn);

    let leftover: i64 = conn
        .query_row(
            "SELECT count(*) FROM messages_rows WHERE source_file LIKE '%simple_session.jsonl'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(leftover, 0);
    assert_eq!(messages_diff_vs_live(&conn), 0);
}

#[test]
fn fresh_cache_records_materialized_sql_fingerprint() {
    let dir = cache_dir();
    let conn = cq::cache::open(dir.path(), false).unwrap();
    let stored: String = conn
        .query_row(
            "SELECT materialized_sql_fingerprint FROM cache_meta",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored, cq::views::materialized_sql_fingerprint());
}

/// Rows already in `messages_rows` were produced by whatever SQL indexed them,
/// so a binary with different messages SQL must rebuild rather than mix rows.
#[test]
fn stale_materialized_fingerprint_triggers_rebuild() {
    let dir = cache_dir();
    let conn = cq::cache::open(dir.path(), false).unwrap();
    conn.execute(
        "UPDATE cache_meta SET materialized_sql_fingerprint = 'from-an-older-build'",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO file_registry (file_path, mtime_ns, file_size) VALUES ('ghost.jsonl', 0, 0)",
        [],
    )
    .unwrap();
    drop(conn);

    let conn = cq::cache::open(dir.path(), false).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM file_registry", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0, "a messages SQL change should rebuild the cache");
}

/// Rows in `view` that the live (JSON-parsing) body doesn't produce, plus rows
/// it produces that `view` lacks, restricted to one harness.
fn view_diff_vs_live(conn: &duckdb::Connection, view: &str, harness: &str, live: &str) -> i64 {
    conn.query_row(
        &format!(
            "SELECT
                (SELECT count(*) FROM (SELECT * FROM {view} WHERE harness = '{harness}' EXCEPT ALL SELECT * FROM ({live})))
              + (SELECT count(*) FROM (SELECT * FROM ({live}) EXCEPT ALL SELECT * FROM {view} WHERE harness = '{harness}'))"
        ),
        [],
        |r| r.get(0),
    )
    .unwrap()
}

fn view_count(conn: &duckdb::Connection, view: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {view}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn tool_and_hook_views_are_materialized_and_match_live_bodies() {
    let cache = cache_dir();
    let projects = setup_projects(MATERIALIZE_FIXTURES);
    let conn = cq::cache::open(cache.path(), false).unwrap();
    sync_main(&conn, &cache, &projects);
    compose_claude(&conn);

    for (view, table, live) in [
        (
            "tool_calls",
            "tool_calls_rows",
            cq::views::claude_tool_calls_sql(),
        ),
        (
            "tool_results",
            "tool_results_rows",
            cq::views::claude_tool_results_sql(),
        ),
        (
            "hook_events",
            "hook_events_rows",
            cq::views::claude_hook_events_sql(),
        ),
    ] {
        let stored: i64 = conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert!(stored > 0, "{table} should have rows from the fixtures");
        assert_eq!(view_diff_vs_live(&conn, view, "claude", &live), 0, "{view}");
    }
}

#[test]
fn codex_tool_views_are_materialized_and_match_live_bodies() {
    let cache = cache_dir();
    let sessions = TempDir::new().unwrap();
    let rollout_dir = sessions.path().join("2026/08/26");
    std::fs::create_dir_all(&rollout_dir).unwrap();
    std::fs::copy(
        fixture_path("codex_session.jsonl"),
        rollout_dir.join("rollout-session.jsonl"),
    )
    .unwrap();
    let conn = cq::cache::open(cache.path(), false).unwrap();
    cq::indexer::sync_sources(
        &conn,
        &[("codex".to_string(), sessions.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    let codex = cq::codex_provider::CodexProvider::with_sessions_dir(sessions.path().to_path_buf());
    cq::views::compose_views(&conn, &[&codex]).unwrap();

    assert!(view_count(&conn, "tool_calls") > 0);
    assert!(view_count(&conn, "tool_results") > 0);
    assert_eq!(
        view_diff_vs_live(
            &conn,
            "tool_calls",
            "codex",
            &cq::views::codex_tool_calls_sql()
        ),
        0
    );
    assert_eq!(
        view_diff_vs_live(
            &conn,
            "tool_results",
            "codex",
            &cq::views::codex_tool_results_sql()
        ),
        0
    );
}

#[test]
fn deleted_file_drops_its_materialized_tool_rows() {
    let cache = cache_dir();
    let projects = setup_projects(&["simple_session.jsonl", "multi_tool_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();
    sync_main(&conn, &cache, &projects);
    for file in ["simple_session.jsonl", "multi_tool_session.jsonl"] {
        std::fs::remove_file(projects.path().join("-Users-test-myproject").join(file)).unwrap();
    }
    sync_main(&conn, &cache, &projects);
    for table in ["tool_calls_rows", "tool_results_rows", "hook_events_rows"] {
        let n: i64 = conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
}

/// `content_size` is a byte count, and non-ASCII content must not break
/// computing it (a BLOB cast rejects it).
#[test]
fn hook_event_content_size_handles_non_ascii() {
    let cache = cache_dir();
    let projects = TempDir::new().unwrap();
    let dir = projects.path().join("-Users-test-myproject");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("s.jsonl"),
        r#"{"type":"attachment","sessionId":"s1","timestamp":"2026-01-01T00:00:00Z","attachment":{"type":"hook_success","hookEvent":"SessionStart","hookName":"x","content":"caf\u00e9"}}
"#,
    )
    .unwrap();
    let conn = cq::cache::open(cache.path(), false).unwrap();
    sync_main(&conn, &cache, &projects);
    compose_claude(&conn);
    let size: i64 = conn
        .query_row("SELECT content_size FROM hook_events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(size, 5);
}

/// The fingerprint is what forces a rebuild when a body changes, so it must
/// move when any materialized body does.
#[test]
fn fingerprint_covers_every_materialized_body() {
    use cq::provider::View;
    let text = cq::views::materialized_sql_text();
    let baseline = cq::views::fingerprint(&text);
    for view in cq::views::MATERIALIZED_VIEWS {
        for body in [
            cq::views::claude_view_over(view, "_index_staging"),
            cq::views::codex_view_over(view, "_index_staging"),
        ]
        .into_iter()
        .flatten()
        {
            assert!(
                text.contains(&body),
                "{} body missing from fingerprint input",
                view.name()
            );
            let changed = text.replacen(&body, &format!("{body} "), 1);
            assert_ne!(
                cq::views::fingerprint(&changed),
                baseline,
                "{}",
                view.name()
            );
        }
    }
    for view in [View::ToolCalls, View::ToolResults, View::HookEvents] {
        assert!(cq::views::MATERIALIZED_VIEWS.contains(&view));
    }
}

/// A file whose materialization fails must not stay registered as indexed:
/// the next sync would skip it and its tool rows would be missing for good.
#[test]
fn failed_materialization_does_not_register_the_file() {
    let cache = cache_dir();
    let projects = setup_projects(&["multi_tool_session.jsonl"]);
    let conn = cq::cache::open(cache.path(), false).unwrap();
    conn.execute_batch("ALTER TABLE tool_results_rows RENAME TO tool_results_rows_away")
        .unwrap();
    let sources = [("main".to_string(), projects.path().to_path_buf())];
    let sync = |mode| {
        cq::indexer::sync_sources(
            &conn,
            &sources,
            mode,
            cq::sync_scope::SyncScope::All,
            cache.path(),
        )
    };
    assert!(sync(cq::db::SyncMode::Auto).is_err());

    conn.execute_batch("ALTER TABLE tool_results_rows_away RENAME TO tool_results_rows")
        .unwrap();
    sync(cq::db::SyncMode::Auto).unwrap();

    assert!(view_count(&conn, "tool_results_rows") > 0);
}

const BIG_RECORDS: usize = 120;

/// A 200KB payload that differs per record. 120 of them make a 24MB file whose
/// records all land in one DuckDB vector, the shape that ran a real sync out of
/// memory.
fn big_payload(i: usize) -> String {
    format!("{i:08}").repeat(25_000)
}

fn write_jsonl(path: &std::path::Path, records: impl IntoIterator<Item = serde_json::Value>) {
    use std::io::Write;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    for record in records {
        writeln!(out, "{record}").unwrap();
    }
    out.flush().unwrap();
}

/// Sync `dir` under `limit`, then lift the limit so the live bodies
/// (which parse the whole file at once) can run for comparison.
fn sync_under(
    limit: &str,
    conn: &duckdb::Connection,
    cache: &TempDir,
    source: &str,
    dir: &TempDir,
) {
    conn.execute_batch(&format!("SET memory_limit = '{limit}'"))
        .unwrap();
    cq::indexer::sync_sources(
        conn,
        &[(source.to_string(), dir.path().to_path_buf())],
        cq::db::SyncMode::Force,
        cq::sync_scope::SyncScope::All,
        cache.path(),
    )
    .unwrap();
    conn.execute_batch("SET memory_limit = '16GB'").unwrap();
}

/// Whether `view` holds the same rows as its live body, by an order-independent
/// hash. Runs the live body once, where [`view_diff_vs_live`] runs it twice,
/// because parsing these files is slow in a debug build of DuckDB.
fn matches_live(conn: &duckdb::Connection, view: &str, live: &str) -> bool {
    conn.query_row(
        &format!(
            "SELECT (SELECT sum(hash(t)::HUGEINT) FROM {view} t)
                  = (SELECT sum(hash(t)::HUGEINT) FROM ({live}) t)"
        ),
        [],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn huge_claude_transcript_syncs_under_the_memory_limit() {
    use serde_json::json;
    let cache = cache_dir();
    let projects = TempDir::new().unwrap();
    write_jsonl(
        &projects.path().join("-Users-test-huge/huge.jsonl"),
        (0..BIG_RECORDS).flat_map(|i| {
            let base = |kind: &str| {
                json!({"type": kind, "sessionId": "huge", "cwd": "/Users/test/huge",
                       "uuid": format!("{kind}-{i}"), "timestamp": format!("t{i:04}")})
            };
            let mut call = base("assistant");
            call["message"] = json!({"model": "m", "content": [
                {"type": "text", "text": format!("reading {i}")},
                {"type": "tool_use", "id": format!("tool-{i}"), "name": "Read", "input": {"n": i}}]});
            let mut result = base("user");
            result["message"] = json!({"content": [
                {"type": "tool_result", "tool_use_id": format!("tool-{i}"), "content": big_payload(i)}]});
            let mut hook = base("attachment");
            hook["attachment"] = json!({"type": "hook_success", "hookEvent": "PostToolUse",
                "hookName": "PostToolUse:Read", "content": format!("hook {i}")});
            [call, result, hook]
        }),
    );
    let conn = cq::cache::open(cache.path(), false).unwrap();
    sync_under("800MB", &conn, &cache, "main", &projects);
    compose_claude(&conn);

    for (view, rows, live) in [
        (
            "messages",
            2 * BIG_RECORDS,
            cq::views::claude_messages_sql(),
        ),
        (
            "tool_calls",
            BIG_RECORDS,
            cq::views::claude_tool_calls_sql(),
        ),
        (
            "tool_results",
            BIG_RECORDS,
            cq::views::claude_tool_results_sql(),
        ),
        (
            "hook_events",
            BIG_RECORDS,
            cq::views::claude_hook_events_sql(),
        ),
    ] {
        assert_eq!(view_count(&conn, view), rows as i64, "{view}");
        assert!(matches_live(&conn, view, &live), "{view}");
    }
}

/// Codex rows take their session from `session_meta` and their model from the
/// last `turn_context`, which can sit megabytes away from the row's own record.
#[test]
fn huge_codex_rollout_syncs_under_the_memory_limit() {
    use serde_json::json;
    let cache = cache_dir();
    let sessions = TempDir::new().unwrap();
    let context = |ordinal: usize, model: &str| json!({"type": "turn_context", "ordinal": ordinal, "payload": {"model": model}});
    let item = |i: usize, payload: serde_json::Value| json!({"type": "response_item", "timestamp": format!("t{i:04}"), "payload": payload});
    let turns = (0..BIG_RECORDS).flat_map(|i| {
        [
            item(
                i,
                json!({"type": "message", "id": format!("m{i}"), "role": "assistant",
                "content": [{"type": "output_text", "text": format!("running {i}")}]}),
            ),
            item(
                i,
                json!({"type": "function_call", "id": format!("f{i}"),
                "call_id": format!("c{i}"), "name": "exec", "arguments": "{}"}),
            ),
            item(
                i,
                json!({"type": "function_call_output",
                "call_id": format!("c{i}"), "output": big_payload(i)}),
            ),
        ]
    });
    write_jsonl(
        &sessions.path().join("2026/12/30/rollout-huge.jsonl"),
        [
            json!({"type": "session_meta", "payload": {"id": "huge", "cwd": "/Users/test/huge"}}),
            context(1, "first-model"),
        ]
        .into_iter()
        .chain(turns)
        .chain([context(2, "last-model")]),
    );
    let conn = cq::cache::open(cache.path(), false).unwrap();
    sync_under("500MB", &conn, &cache, "codex", &sessions);
    let codex = cq::codex_provider::CodexProvider::with_sessions_dir(sessions.path().to_path_buf());
    cq::views::compose_views(&conn, &[&codex]).unwrap();

    for (view, live) in [
        ("messages", cq::views::codex_messages_sql()),
        ("tool_calls", cq::views::codex_tool_calls_sql()),
        ("tool_results", cq::views::codex_tool_results_sql()),
    ] {
        assert_eq!(view_count(&conn, view), BIG_RECORDS as i64, "{view}");
        assert!(matches_live(&conn, view, &live), "{view}");
    }
    let models: String = conn
        .query_row("SELECT string_agg(DISTINCT model) FROM messages", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(models, "last-model");
}

/// Without an `ordinal`, every `turn_context` ties and the first in the file
/// wins, so batches must keep file order. DuckDB only reorders the rows past
/// one 2048-record vector, hence the record count.
#[test]
fn batched_codex_rollout_keeps_the_first_model_when_ordinals_tie() {
    use serde_json::json;
    let cache = cache_dir();
    let sessions = TempDir::new().unwrap();
    let item = |payload: serde_json::Value| json!({"type": "response_item", "payload": payload});
    let turns = (0..30).flat_map(|turn| {
        let model = if turn < 15 {
            "first-model"
        } else {
            "last-model"
        };
        let head = [
            json!({"type": "turn_context", "payload": {"model": model}}),
            item(
                json!({"type": "message", "id": format!("m{turn}"), "role": "user",
                "content": [{"type": "input_text", "text": "go"}]}),
            ),
        ];
        let outputs = (0..150).map(move |i| {
            item(
                json!({"type": "function_call_output", "call_id": format!("c{turn}-{i}"),
                "output": "x".repeat(4_000)}),
            )
        });
        head.into_iter().chain(outputs)
    });
    write_jsonl(
        &sessions.path().join("2026/12/30/rollout-switch.jsonl"),
        std::iter::once(
            json!({"type": "session_meta", "payload": {"id": "switch", "cwd": "/Users/test/x"}}),
        )
        .chain(turns),
    );
    let conn = cq::cache::open(cache.path(), false).unwrap();
    sync_under("4GB", &conn, &cache, "codex", &sessions);

    let models: String = conn
        .query_row(
            "SELECT string_agg(DISTINCT model) || ' x' || count(*) FROM messages_rows",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(models, "first-model x30");
}
