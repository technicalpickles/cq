use anyhow::{Context, Result};
use duckdb::{Connection, OptionalExt};
use fs2::FileExt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::cache;
use crate::db::SyncMode;
use crate::sync_scope::SyncScope;

#[derive(Debug, Default)]
pub struct SyncStats {
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub total: usize,
}

/// Result of a sync operation, including whether it was skipped.
#[derive(Debug)]
pub struct SyncResult {
    pub stats: SyncStats,
    /// True if the sync was skipped (Skip mode or lock busy).
    pub skipped: bool,
    /// True if the sync was skipped specifically because the lock was busy.
    pub lock_busy: bool,
}

struct FileInfo {
    mtime_ns: i64,
    file_size: i64,
}

/// Sync the cache against multiple sources. Auto mode checks the max dir mtime
/// across all sources, takes the lock once, syncs each source, and writes
/// last_sync_at a single time so one source's write can't suppress another's scan.
pub fn sync_sources(
    conn: &Connection,
    sources: &[(String, PathBuf)],
    mode: SyncMode,
    scope: SyncScope,
    cache_dir: &Path,
) -> Result<SyncResult> {
    if mode == SyncMode::Skip {
        return Ok(SyncResult {
            stats: SyncStats::default(),
            skipped: true,
            lock_busy: false,
        });
    }

    if mode == SyncMode::Auto {
        let last_sync = cache::last_sync_at(conn)?;
        let mut max_mtime = 0i64;
        for (_, dir) in sources {
            let m = max_dir_mtime(dir, &scope)?;
            if m > max_mtime {
                max_mtime = m;
            }
        }
        if max_mtime <= last_sync {
            let total = count_registry(conn)?;
            return Ok(SyncResult {
                stats: SyncStats {
                    total,
                    ..Default::default()
                },
                skipped: false,
                lock_busy: false,
            });
        }
    }

    let lock_file = cache::open_lock_file(cache_dir)?;

    let lock_acquired = match mode {
        SyncMode::Auto => lock_file.try_lock_exclusive().is_ok(),
        SyncMode::Force => cache::wait_for_lock(&lock_file),
        SyncMode::Skip => unreachable!(),
    };

    if !lock_acquired {
        if mode == SyncMode::Force {
            anyhow::bail!("index locked by another process after 5s, try again shortly");
        }
        let total = count_registry(conn)?;
        return Ok(SyncResult {
            stats: SyncStats {
                total,
                ..Default::default()
            },
            skipped: true,
            lock_busy: true,
        });
    }

    let mut agg = SyncStats::default();
    for (name, dir) in sources {
        // Restrict each source to the project dirs that physically live under it,
        // so a project-scoped sync tags files with their own source (not whichever
        // source's pass ran first). See sync_scope_projects_attributes_per_source.
        let per_source_scope = match &scope {
            SyncScope::All => SyncScope::All,
            SyncScope::Projects(dirs) => SyncScope::Projects(
                dirs.iter()
                    .filter(|d| d.starts_with(dir))
                    .cloned()
                    .collect(),
            ),
            SyncScope::File(f) => {
                if f.starts_with(dir) {
                    SyncScope::File(f.clone())
                } else {
                    // This source owns none of the requested file.
                    SyncScope::Projects(Vec::new())
                }
            }
        };
        let s = do_sync(conn, dir, &per_source_scope, name)?;
        agg.added += s.added;
        agg.removed += s.removed;
        agg.changed += s.changed;
    }
    agg.total = count_registry(conn)?;

    // Known gap: this watermark is global, but a scoped sync only scanned part
    // of the tree. After `cq --project foo ...`, last_sync_at claims coverage of
    // everything, so the Auto-mode check above (max_dir_mtime vs last_sync) can
    // skip a project whose files changed before this write but were never in
    // scope. Those changes stay unindexed until that project is touched again.
    // Only Auto mode is affected; Force ignores the watermark entirely. The
    // single write is deliberate for the multi-source case documented above, so
    // the fix is a per-scope watermark, not moving this back inside the loop.
    let now_ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0);
    cache::set_last_sync_at(conn, now_ns)?;

    let _ = lock_file.unlock();
    Ok(SyncResult {
        stats: agg,
        skipped: false,
        lock_busy: false,
    })
}

/// The actual sync logic, extracted so the lock wraps it cleanly.
fn do_sync(
    conn: &Connection,
    projects_dir: &Path,
    scope: &SyncScope,
    source_name: &str,
) -> Result<SyncStats> {
    let disk_files = scan_filesystem(projects_dir, scope)?;
    let registry = load_registry(conn)?;

    let mut stats = SyncStats::default();
    let mut to_add: Vec<PathBuf> = Vec::new();
    let mut to_remove: Vec<String> = Vec::new();

    for (path, info) in &disk_files {
        let path_str = path.to_string_lossy().to_string();
        match registry.get(&path_str) {
            None => {
                to_add.push(path.clone());
                stats.added += 1;
            }
            Some(reg) => {
                if reg.mtime_ns != info.mtime_ns || reg.file_size != info.file_size {
                    to_remove.push(path_str);
                    to_add.push(path.clone());
                    stats.changed += 1;
                }
            }
        }
    }

    for path_str in registry.keys() {
        let path = PathBuf::from(path_str);
        if in_scope(&path, projects_dir, scope) && !disk_files.contains_key(&path) {
            to_remove.push(path_str.clone());
            stats.removed += 1;
        }
    }

    for path_str in &to_remove {
        conn.execute("DELETE FROM raw_records WHERE source_file = ?", [path_str])?;
        for view in crate::views::MATERIALIZED_VIEWS {
            let table = crate::views::materialized_table(view).expect("materialized view");
            conn.execute(
                &format!("DELETE FROM {table} WHERE source_file = ?"),
                [path_str],
            )?;
        }
        conn.execute("DELETE FROM file_registry WHERE file_path = ?", [path_str])?;
    }

    if !to_add.is_empty() {
        index_files(conn, &to_add, source_name)?;
    }

    stats.total = if matches!(scope, SyncScope::All) {
        count_registry(conn)?
    } else {
        disk_files.len()
    };

    Ok(stats)
}

fn in_scope(path: &Path, projects_dir: &Path, scope: &SyncScope) -> bool {
    match scope {
        SyncScope::All => path.starts_with(projects_dir),
        SyncScope::Projects(dirs) => dirs.iter().any(|d| path.starts_with(d)),
        SyncScope::File(f) => path == f,
    }
}

fn max_dir_mtime(projects_dir: &Path, scope: &SyncScope) -> Result<i64> {
    let dirs_to_check: Vec<PathBuf> = match scope {
        SyncScope::All => {
            if !projects_dir.exists() {
                return Ok(0);
            }
            std::fs::read_dir(projects_dir)?
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .map(|e| e.path())
                .collect()
        }
        SyncScope::Projects(dirs) => dirs.clone(),
        SyncScope::File(f) => {
            return Ok(dir_mtime(f));
        }
    };

    let mut max_mtime: i64 = 0;
    for dir in &dirs_to_check {
        let m = max_mtime_recursive(dir);
        if m > max_mtime {
            max_mtime = m;
        }
    }

    Ok(max_mtime)
}

fn count_registry(conn: &Connection) -> Result<usize> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM file_registry", [], |r| r.get(0))?;
    Ok(count as usize)
}

fn scan_filesystem(projects_dir: &Path, scope: &SyncScope) -> Result<HashMap<PathBuf, FileInfo>> {
    match scope {
        SyncScope::All => scan_all(projects_dir),
        SyncScope::Projects(dirs) => {
            let mut files = HashMap::new();
            for dir in dirs {
                let dir_files = scan_directory(dir)?;
                files.extend(dir_files);
            }
            Ok(files)
        }
        SyncScope::File(path) => {
            let mut files = HashMap::new();
            if path.is_file() {
                if let Ok(metadata) = std::fs::metadata(path) {
                    let mtime_ns = metadata
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_nanos() as i64)
                        .unwrap_or(0);
                    files.insert(
                        path.clone(),
                        FileInfo {
                            mtime_ns,
                            file_size: metadata.len() as i64,
                        },
                    );
                }
            }
            Ok(files)
        }
    }
}

fn scan_all(projects_dir: &Path) -> Result<HashMap<PathBuf, FileInfo>> {
    let mut files = HashMap::new();
    if !projects_dir.exists() {
        return Ok(files);
    }
    for project_entry in std::fs::read_dir(projects_dir)?.filter_map(|e| e.ok()) {
        if !project_entry
            .file_type()
            .map(|t| t.is_dir())
            .unwrap_or(false)
        {
            continue;
        }
        let dir_files = scan_directory(&project_entry.path())?;
        files.extend(dir_files);
    }
    Ok(files)
}

fn scan_directory(dir: &Path) -> Result<HashMap<PathBuf, FileInfo>> {
    let mut files = HashMap::new();
    collect_jsonl(dir, &mut files)?;
    Ok(files)
}

/// Recursively collect indexable JSONL transcripts under `dir`.
fn collect_jsonl(dir: &Path, files: &mut HashMap<PathBuf, FileInfo>) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)?.filter_map(|e| e.ok()) {
        let path = entry.path();
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            collect_jsonl(&path, files)?;
        } else if is_indexable_jsonl(&path) {
            if let Ok(metadata) = std::fs::metadata(&path) {
                let mtime_ns = metadata
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos() as i64)
                    .unwrap_or(0);
                files.insert(
                    path,
                    FileInfo {
                        mtime_ns,
                        file_size: metadata.len() as i64,
                    },
                );
            }
        }
    }
    Ok(())
}

/// Fields read from a subagent's sibling `agent-<id>.meta.json`.
///
/// Plain subagents carry all four. Workflow subagents (under
/// `subagents/workflows/wf_<id>/`) carry only `agentType` and `spawnDepth`,
/// so `parent_tool_use_id` and `description` are None for them and their
/// parentage has to come from the path-derived `workflow_id` instead.
#[derive(Debug, Default, Clone)]
pub struct AgentMeta {
    pub agent_type: Option<String>,
    pub description: Option<String>,
    pub parent_tool_use_id: Option<String>,
    pub spawn_depth: Option<i64>,
}

/// Read the sidecar `agent-<id>.meta.json` next to a subagent transcript.
/// Returns None when this isn't a subagent transcript or the sidecar is
/// missing or unparseable.
pub fn read_agent_meta(file: &Path) -> Option<AgentMeta> {
    let name = file.file_name()?.to_str()?;
    if !name.starts_with("agent-") {
        return None;
    }
    let stem = file.file_stem()?.to_str()?;
    let meta = file.with_file_name(format!("{stem}.meta.json"));
    let data = std::fs::read_to_string(&meta).ok()?;
    let value: serde_json::Value = serde_json::from_str(&data).ok()?;
    Some(AgentMeta {
        agent_type: value
            .get("agentType")
            .and_then(|v| v.as_str())
            .map(String::from),
        description: value
            .get("description")
            .and_then(|v| v.as_str())
            .map(String::from),
        parent_tool_use_id: value
            .get("toolUseId")
            .and_then(|v| v.as_str())
            .map(String::from),
        spawn_depth: value.get("spawnDepth").and_then(|v| v.as_i64()),
    })
}

/// A `.jsonl` transcript we should index. Excludes workflow `journal.jsonl`
/// ledgers, which are resume bookkeeping, not transcripts.
fn is_indexable_jsonl(path: &Path) -> bool {
    path.extension().map(|e| e == "jsonl").unwrap_or(false)
        && path
            .file_name()
            .map(|n| n != "journal.jsonl")
            .unwrap_or(false)
}

/// Load the current file registry from the database.
fn load_registry(conn: &Connection) -> Result<HashMap<String, FileInfo>> {
    let mut stmt = conn.prepare("SELECT file_path, mtime_ns, file_size FROM file_registry")?;
    let mut registry = HashMap::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let path: String = row.get(0)?;
        let mtime_ns: i64 = row.get(1)?;
        let file_size: i64 = row.get(2)?;
        registry.insert(
            path,
            FileInfo {
                mtime_ns,
                file_size,
            },
        );
    }
    Ok(registry)
}

fn dir_mtime(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

/// Max mtime of `dir` and all of its subdirectories (recursively). Creating any
/// new file bumps its immediate parent dir's mtime, so this catches new sessions,
/// subagents, and workflow agents. It does not catch pure appends (no directory
/// mtime changes on append); `--reindex` covers that case.
fn max_mtime_recursive(dir: &Path) -> i64 {
    let mut max = dir_mtime(dir);
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                let m = max_mtime_recursive(&entry.path());
                if m > max {
                    max = m;
                }
            }
        }
    }
    max
}

/// Parse JSONL files with DuckDB's read_json and insert into raw_records.
/// Also extracts cwd and registers files in file_registry.
///
/// `columns={json: 'JSON'}` keeps each record as written. Without it DuckDB
/// guesses a STRUCT per file, and 1.5.6 guesses `timestamp` is a TIMESTAMP,
/// which rewrites `2026-04-13T10:00:00.000Z` as `2026-04-13 10:00:00`.
///
/// `read_json(..., ignore_errors=true)` tolerates a line it can't parse (e.g.
/// invalid JSON that a more lenient tool would accept, such as an unpaired
/// UTF-16 surrogate escape) by emitting that row with a NULL value instead of
/// raising or dropping the row. `raw_records.json` is NOT NULL, so those rows
/// are staged and filtered out here rather than inserted; a warning reports
/// how many were skipped and from which file, since silently dropping them
/// would be its own kind of surprise.
fn index_files(conn: &Connection, files: &[PathBuf], source_name: &str) -> Result<()> {
    for file in files {
        // One transaction per file: if any step fails (staging, a materialized
        // view body) nothing of this file is kept, so it is not registered as
        // indexed with rows missing and the next sync retries it.
        conn.execute_batch("BEGIN TRANSACTION")?;
        match index_file(conn, file, source_name) {
            Ok(()) => conn.execute_batch("COMMIT")?,
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(e);
            }
        }
    }
    Ok(())
}

fn index_file(conn: &Connection, file: &Path, source_name: &str) -> Result<()> {
    let path_str = file.to_string_lossy().to_string();
    let escaped = path_str.replace('\'', "''");

    conn.execute_batch(&format!(
            "CREATE OR REPLACE TEMP TABLE _index_staging AS
             SELECT '{escaped}' AS source_file, CAST(json AS JSON) AS json
             FROM read_json('{escaped}', format='newline_delimited', records=false, columns={{json: 'JSON'}}, ignore_errors=true)"
        ))
        .with_context(|| format!("Failed to index {path_str}"))?;

    let skipped: i64 = conn
        .query_row(
            "SELECT count(*) FROM _index_staging WHERE json IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if skipped > 0 {
        eprintln!(
                "Warning: skipped {skipped} unparseable record(s) in {path_str} (DuckDB's JSON reader could not parse them; ignore_errors=true tolerates that as NULL rather than failing the whole file)"
            );
    }
    conn.execute_batch("DELETE FROM _index_staging WHERE json IS NULL")
        .with_context(|| format!("Failed to index {path_str}"))?;

    conn.execute_batch(
        "INSERT INTO raw_records (source_file, json)
             SELECT source_file, json FROM _index_staging",
    )
    .with_context(|| format!("Failed to index {path_str}"))?;

    let metadata = std::fs::metadata(file)?;
    let batches = if metadata.len() <= PARSE_BATCH_BYTES as u64 {
        vec![WHOLE_FILE]
    } else {
        staging_batches(conn)?
    };
    let cwd = find_cwd(conn, &batches).with_context(|| format!("Failed to index {path_str}"))?;

    let meta = read_agent_meta(file).unwrap_or_default();

    let mtime_ns = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0);
    let file_size = metadata.len() as i64;

    conn.execute(
        "INSERT INTO file_registry
                (file_path, mtime_ns, file_size, cwd, agent_type, source,
                 agent_description, parent_tool_use_id, spawn_depth)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        duckdb::params![
            path_str,
            mtime_ns,
            file_size,
            cwd,
            meta.agent_type,
            source_name,
            meta.description,
            meta.parent_tool_use_id,
            meta.spawn_depth
        ],
    )?;

    materialize_views(conn, &batches, &escaped, source_name)
        .with_context(|| format!("Failed to materialize views for {path_str}"))?;

    conn.execute_batch("DROP TABLE _index_staging; DROP TABLE IF EXISTS _index_batch")
        .with_context(|| format!("Failed to index {path_str}"))?;
    Ok(())
}

/// Most JSON bytes any indexing step parses at once.
///
/// Every JSON function call in a query keeps its own parse of each record in
/// the DuckDB vector (up to 2048 records) until the vector is done, and that
/// memory cannot spill to disk. The materialized view bodies make dozens of
/// calls, so they need many times the vector's bytes.
const PARSE_BATCH_BYTES: i64 = 8 * 1024 * 1024;

/// Fill the materialized tables (`messages_rows`, `tool_calls_rows`, ...) for
/// the file in `_index_staging`, so queries read those views from tables
/// instead of re-parsing JSON. Runs after the file_registry insert, which the
/// project/source/agent_type expressions read. Mirrors what each live body
/// sees: the Claude bodies read every file, the Codex bodies only files
/// indexed under the `codex` source. Changes to the bodies rebuild caches
/// automatically (`views::materialized_sql_fingerprint`); changes to which
/// bodies run here do not, so they need a `cache::SCHEMA_VERSION` bump.
///
/// A file over [`PARSE_BATCH_BYTES`] goes through in batches, which produce the
/// same rows as one pass: a body's row depends only on its own record plus, for
/// Codex, the context records copied into every batch.
fn materialize_views(
    conn: &Connection,
    batches: &[RowidRange],
    escaped_path: &str,
    source_name: &str,
) -> Result<()> {
    if let [WHOLE_FILE] = batches {
        return materialize_from(conn, "_index_staging", escaped_path, source_name);
    }

    conn.execute_batch(
        "CREATE OR REPLACE TEMP TABLE _index_context (id BIGINT, type VARCHAR, ordinal BIGINT)",
    )?;
    if source_name == "codex" {
        for range in batches {
            let batch = load_batch(conn, range, "")?;
            conn.execute_batch(&format!(
                "INSERT INTO _index_context {}",
                crate::views::codex_context_over(batch)
            ))?;
        }
        // Long sessions have thousands of these, and only one is ever read.
        conn.execute_batch(&format!(
            "DELETE FROM _index_context WHERE type = 'turn_context' AND id <> ({})",
            crate::views::CODEX_WINNING_TURN_CONTEXT
        ))?;
    }
    for range in batches {
        let batch = load_batch(conn, range, "OR rowid IN (SELECT id FROM _index_context)")?;
        materialize_from(conn, batch, escaped_path, source_name)?;
    }
    conn.execute_batch("DROP TABLE _index_context")?;
    Ok(())
}

/// Inclusive `_index_staging` rowids.
type RowidRange = (i64, i64);

/// The range for a file small enough to parse in one pass.
const WHOLE_FILE: RowidRange = (0, i64::MAX);

/// Split `_index_staging` into ranges of at most [`PARSE_BATCH_BYTES`] each. A
/// larger record gets a range to itself.
fn staging_batches(conn: &Connection) -> Result<Vec<RowidRange>> {
    let mut stmt = conn.prepare("SELECT rowid, strlen(json) FROM _index_staging ORDER BY rowid")?;
    let mut rows = stmt.query([])?;
    let mut batches: Vec<RowidRange> = Vec::new();
    let mut batch_bytes = 0;
    while let Some(row) = rows.next()? {
        let (id, bytes): (i64, i64) = (row.get(0)?, row.get(1)?);
        match batches.last_mut() {
            Some((_, last)) if batch_bytes + bytes <= PARSE_BATCH_BYTES => {
                *last = id;
                batch_bytes += bytes;
            }
            _ => {
                batches.push((id, id));
                batch_bytes = bytes;
            }
        }
    }
    Ok(batches)
}

/// Copy one range of `_index_staging`, plus any rows `or_clause` adds, into
/// `_index_batch` in file order, and return the table to read. A table rather than a filter in
/// the parsing query, so DuckDB cannot evaluate the JSON functions on rows
/// outside the range. [`WHOLE_FILE`] skips the copy: it would cost every small
/// transcript several milliseconds.
fn load_batch(conn: &Connection, range: &RowidRange, or_clause: &str) -> Result<&'static str> {
    if *range == WHOLE_FILE {
        return Ok("_index_staging");
    }
    let (first, last) = range;
    conn.execute_batch(&format!(
        "CREATE OR REPLACE TEMP TABLE _index_batch AS
         SELECT rowid AS id, source_file, json FROM _index_staging
         WHERE rowid BETWEEN {first} AND {last} {or_clause}
         ORDER BY rowid"
    ))
    .context("Failed to load an indexing batch")?;
    Ok("_index_batch")
}

/// The first `cwd` recorded in the staged file.
fn find_cwd(conn: &Connection, batches: &[RowidRange]) -> Result<Option<String>> {
    for range in batches {
        let batch = load_batch(conn, range, "")?;
        let cwd = conn
            .query_row(
                &format!(
                    "SELECT json_extract_string(json, '$.cwd')
                     FROM {batch}
                     WHERE json_extract_string(json, '$.cwd') IS NOT NULL
                     LIMIT 1"
                ),
                [],
                |r| r.get(0),
            )
            .optional()?;
        if cwd.is_some() {
            return Ok(cwd);
        }
    }
    Ok(None)
}

/// Run every materialized view body over the records in `records`.
fn materialize_from(
    conn: &Connection,
    records: &str,
    escaped_path: &str,
    source_name: &str,
) -> Result<()> {
    for view in crate::views::MATERIALIZED_VIEWS {
        let table = crate::views::materialized_table(view).expect("materialized view");
        let mut bodies = vec![crate::views::claude_view_over(view, records)];
        if source_name == "codex" {
            bodies.push(crate::views::codex_view_over(view, records));
        }
        for body in bodies.into_iter().flatten() {
            conn.execute_batch(&format!(
                "INSERT INTO {table}
                 SELECT '{escaped_path}', * FROM ({body})"
            ))
            .with_context(|| format!("Failed to materialize {}", view.name()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync_scope::SyncScope;
    use std::time::Duration;
    use tempfile::TempDir;

    #[test]
    fn sync_sources_records_source_name() {
        use crate::cache;
        let cache_tmp = TempDir::new().unwrap();
        let conn = cache::open(cache_tmp.path(), true).unwrap();

        let main_tmp = TempDir::new().unwrap();
        let env_tmp = TempDir::new().unwrap();
        let main_proj = main_tmp.path().join("-Users-josh-a");
        let env_proj = env_tmp.path().join("-Users-josh-b");
        std::fs::create_dir_all(&main_proj).unwrap();
        std::fs::create_dir_all(&env_proj).unwrap();
        std::fs::write(main_proj.join("s1.jsonl"), "{\"cwd\":\"/x\"}\n").unwrap();
        std::fs::write(env_proj.join("s2.jsonl"), "{\"cwd\":\"/y\"}\n").unwrap();

        let sources = vec![
            ("main".to_string(), main_tmp.path().to_path_buf()),
            ("pinwheel".to_string(), env_tmp.path().to_path_buf()),
        ];
        sync_sources(
            &conn,
            &sources,
            SyncMode::Force,
            SyncScope::All,
            cache_tmp.path(),
        )
        .unwrap();

        let n_pinwheel: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_registry WHERE source = 'pinwheel'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let n_main: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_registry WHERE source = 'main'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n_pinwheel, 1);
        assert_eq!(n_main, 1);
    }

    #[test]
    fn sync_scope_projects_attributes_per_source() {
        // Two sources each have a project dir of the SAME encoded name. Under a
        // Projects scope that unions both dirs (as project_dirs_for_query would),
        // each file must be tagged with its OWN source, not whichever ran first.
        use crate::cache;
        let cache_tmp = TempDir::new().unwrap();
        let conn = cache::open(cache_tmp.path(), true).unwrap();

        let main_tmp = TempDir::new().unwrap();
        let env_tmp = TempDir::new().unwrap();
        let main_proj = main_tmp.path().join("-Users-josh-shared");
        let env_proj = env_tmp.path().join("-Users-josh-shared");
        std::fs::create_dir_all(&main_proj).unwrap();
        std::fs::create_dir_all(&env_proj).unwrap();
        std::fs::write(main_proj.join("s1.jsonl"), "{\"cwd\":\"/x\"}\n").unwrap();
        std::fs::write(env_proj.join("s2.jsonl"), "{\"cwd\":\"/x\"}\n").unwrap();

        let sources = vec![
            ("main".to_string(), main_tmp.path().to_path_buf()),
            ("pinwheel".to_string(), env_tmp.path().to_path_buf()),
        ];
        // Union of both project dirs, the shape project_dirs_for_query produces.
        let scope = SyncScope::Projects(vec![main_proj.clone(), env_proj.clone()]);
        sync_sources(&conn, &sources, SyncMode::Force, scope, cache_tmp.path()).unwrap();

        let n_main: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_registry WHERE source = 'main'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let n_pinwheel: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_registry WHERE source = 'pinwheel'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            n_main, 1,
            "main's file must be tagged 'main', not the other source"
        );
        assert_eq!(
            n_pinwheel, 1,
            "pinwheel's file must be tagged 'pinwheel', not 'main'"
        );
    }

    #[test]
    fn max_dir_mtime_detects_deep_new_file() {
        let tmp = TempDir::new().unwrap();
        let proj = tmp.path().join("-Users-test-myproject");
        let sub = proj.join("sess-1").join("subagents");
        std::fs::create_dir_all(&sub).unwrap();

        let scope = SyncScope::All;
        let before = max_dir_mtime(tmp.path(), &scope).unwrap();

        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(sub.join("agent-new.jsonl"), "{}\n").unwrap();

        let after = max_dir_mtime(tmp.path(), &scope).unwrap();
        assert!(
            after > before,
            "a new deep subagent file must advance max_dir_mtime (before={before}, after={after})"
        );
    }
}
