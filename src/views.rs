use crate::provider::{TranscriptProvider, View};
use anyhow::{Context, Result};
use duckdb::Connection;
use std::path::PathBuf;

/// SQL expression to get the project path. Uses cwd from file_registry if
/// available, falls back to decoding the directory name from source_file.
const PROJECT_EXPR: &str = "COALESCE(
        (SELECT fr.cwd FROM file_registry fr WHERE fr.file_path = source_file),
        '/' || replace(regexp_extract(source_file, '.*/([^/]+)/[^/]+$', 1)[2:], '-', '/')
    )";

/// SQL expression for the subagent identity (NULL for main-loop rows).
const AGENT_ID_EXPR: &str = "json_extract_string(json, '$.agentId')";

/// SQL expression for the sidechain flag (always non-null; false for main loop).
const IS_SIDECHAIN_EXPR: &str =
    "COALESCE(CAST(json_extract(json, '$.isSidechain') AS BOOLEAN), false)";

/// SQL expression for the workflow run id, parsed from the file path.
/// NULL for plain subagents and main-loop rows.
const WORKFLOW_ID_EXPR: &str =
    "NULLIF(regexp_extract(source_file, 'workflows/(wf_[^/]+)/', 1), '')";

/// SQL expression for the subagent type, read from the sidecar meta.json at
/// index time and stored in file_registry. NULL for main-loop rows.
const AGENT_TYPE_EXPR: &str =
    "(SELECT fr.agent_type FROM file_registry fr WHERE fr.file_path = source_file)";

/// SQL expression for the source name, read from file_registry at index time.
const SOURCE_EXPR: &str =
    "(SELECT fr.source FROM file_registry fr WHERE fr.file_path = source_file)";

/// SQL expression for prompt provenance: who/what actually submitted this
/// turn. `"human"` means a real keystroke; other values
/// (`task-notification`, `coordinator`, `peer`, `auto-continuation`) are
/// harness-injected. Absent on older client versions -- NULL, not an error.
const PROMPT_ORIGIN_EXPR: &str = "json_extract_string(json, '$.origin.kind')";

/// SQL expression for how the prompt was submitted: `typed`/`queued` are
/// interactive; `system`/`sdk` are programmatic. Doesn't always agree with
/// `origin.kind` -- real records exist with `origin.kind = 'human'` and
/// `promptSource = 'sdk'`, so don't treat this as the sole human/not-human
/// signal. Absent on older client versions -- NULL, not an error.
const PROMPT_SOURCE_EXPR: &str = "json_extract_string(json, '$.promptSource')";

/// SQL expression flagging ancillary content bolted onto a turn (e.g. a
/// skill-file dump) rather than the turn's own submission. Defaults false
/// when absent, matching IS_SIDECHAIN_EXPR's always-non-null convention.
const IS_META_EXPR: &str = "COALESCE(CAST(json_extract(json, '$.isMeta') AS BOOLEAN), false)";

/// The Codex slice of `raw_records`, as a derived table. The Codex view bodies
/// read this instead of `raw_records` so the `file_registry` match on `source`
/// (set at index time, see the `"codex"` source in `main.rs`) drops every
/// Claude record before any JSON is parsed. Without it, each Codex body
/// JSON-parses the whole table to find its few rows.
const CODEX_RAW_RECORDS: &str = "(SELECT source_file, json FROM raw_records
        WHERE source_file IN (SELECT file_path FROM file_registry WHERE source = 'codex'))";

/// The records in a relation that the materialized Codex bodies look up for rows
/// built from *other* records: `session_meta` (session id, project) and
/// `turn_context` (model). The indexer copies them into every batch of a large
/// file, so a body that starts looking up another record type must add it here.
/// `ordinal` is only read for `turn_context`, as in [`codex_messages_over`].
pub fn codex_context_over(raw: &str) -> String {
    format!(
        "SELECT id, json_extract_string(json, '$.type') AS type,
                CASE WHEN json_extract_string(json, '$.type') = 'turn_context'
                     THEN TRY_CAST(json_extract(json, '$.ordinal') AS BIGINT) END AS ordinal
         FROM {raw}
         WHERE json_extract_string(json, '$.type') IN ('session_meta', 'turn_context')"
    )
}

/// The `turn_context` that [`codex_messages_over`] picks for a whole file, from
/// a table of [`codex_context_over`] rows. Ties go to the earliest record, which
/// is what the body gets from reading the file in order.
pub const CODEX_WINNING_TURN_CONTEXT: &str = "SELECT id FROM _index_context
    WHERE type = 'turn_context' ORDER BY ordinal DESC, id LIMIT 1";

/// Register all queryable views against the given JSONL transcript files.
///
/// Creates six views:
/// - `messages`: one row per user/assistant turn
/// - `tool_calls`: one row per tool_use block (from assistant messages)
/// - `tool_results`: one row per tool_result block (from user messages with array content)
/// - `hook_events`: one row per hook injection (SessionStart context, PreToolUse/PostToolUse output)
/// - `agents`: one row per subagent lane (Claude-only; the spawn tree)
/// - `sessions`: aggregated session-level metrics
///
/// When `files` is empty, creates empty views with the correct schema so queries
/// don't error.
pub fn register_views(conn: &Connection, files: &[PathBuf]) -> Result<()> {
    if files.is_empty() {
        // No raw_records source; compose with no active providers -> empty views.
        return compose_views(conn, &[]);
    }

    let file_list = build_file_list(files);
    register_raw_view(conn, &file_list)?;
    register_derived_views(conn)
}

/// Register the derived views over an existing `raw_records`. Composes from the
/// Claude provider (the only provider that reads `raw_records`).
pub fn register_derived_views(conn: &Connection) -> Result<()> {
    let claude = crate::claude_provider::ClaudeProvider::new_with_base(std::path::PathBuf::new());
    let providers: [&dyn TranscriptProvider; 1] = [&claude];
    compose_views(conn, &providers)
}

/// Build a DuckDB list literal from file paths: ['path1', 'path2', ...]
fn build_file_list(files: &[PathBuf]) -> String {
    let paths: Vec<String> = files
        .iter()
        .map(|p| format!("'{}'", p.display().to_string().replace('\'', "''")))
        .collect();
    format!("[{}]", paths.join(", "))
}

/// Create the raw view that reads JSONL files.
///
/// Each record is one `json` column of type JSON, matching what the indexer
/// stores, plus a `filename` column (aliased to `source_file`).
/// The JSON extension must be bundled (via the `json` cargo feature on duckdb).
fn register_raw_view(conn: &Connection, file_list: &str) -> Result<()> {
    let sql = format!(
        "CREATE OR REPLACE VIEW raw_records AS
        SELECT json, filename AS source_file
        FROM read_json({file_list}, format='newline_delimited', records=false, columns={{json: 'JSON'}}, filename=true, union_by_name=true, ignore_errors=true)"
    );
    conn.execute_batch(&sql)
        .context("Failed to create raw_records view")?;
    Ok(())
}

/// The Claude `messages` view body (SELECT only, no CREATE VIEW wrapper).
///
/// `text` and `tool_count` use `list_filter` lambdas, not correlated `UNNEST`
/// subqueries: DuckDB runs those even when the column is never selected, which
/// cost gigabytes per query. `text` is deterministically the first text block.
pub fn claude_messages_sql() -> String {
    claude_messages_over("raw_records")
}

/// [`claude_messages_sql`] over an arbitrary relation with `source_file` and
/// `json` columns. The indexer runs it over one file's staged records to fill
/// `messages_rows`. Already-indexed rows are never recomputed, so changing it
/// (or [`codex_messages_over`]) rebuilds every cache: see
/// [`materialized_sql_fingerprint`].
pub fn claude_messages_over(raw: &str) -> String {
    format!("WITH string_msgs AS (
            SELECT
                json_extract_string(json, '$.sessionId') AS session_id,
                {PROJECT_EXPR} AS project,
                {SOURCE_EXPR} AS source,
                'claude' AS harness,
                json_extract_string(json, '$.uuid') AS uuid,
                json_extract_string(json, '$.parentUuid') AS parent_uuid,
                json_extract_string(json, '$.type') AS type,
                json_extract_string(json, '$.timestamp') AS timestamp,
                json_extract_string(json, '$.message.content') AS text,
                CAST(0 AS BIGINT) AS tool_count,
                json_extract_string(json, '$.message.model') AS model,
                {AGENT_ID_EXPR} AS agent_id,
                {IS_SIDECHAIN_EXPR} AS is_sidechain,
                {AGENT_TYPE_EXPR} AS agent_type,
                {WORKFLOW_ID_EXPR} AS workflow_id,
                {PROMPT_ORIGIN_EXPR} AS prompt_origin,
                {PROMPT_SOURCE_EXPR} AS prompt_source,
                {IS_META_EXPR} AS is_meta
            FROM {raw}
            WHERE json_extract_string(json, '$.type') IN ('user', 'assistant')
            AND json_type(json_extract(json, '$.message.content')) = 'VARCHAR'
        ),
        array_msgs AS (
            SELECT
                json_extract_string(json, '$.sessionId') AS session_id,
                {PROJECT_EXPR} AS project,
                {SOURCE_EXPR} AS source,
                'claude' AS harness,
                json_extract_string(json, '$.uuid') AS uuid,
                json_extract_string(json, '$.parentUuid') AS parent_uuid,
                json_extract_string(json, '$.type') AS type,
                json_extract_string(json, '$.timestamp') AS timestamp,
                json_extract_string(
                    list_filter(TRY_CAST(json_extract(json, '$.message.content') AS JSON[]),
                                item -> json_extract_string(item, '$.type') = 'text')[1],
                    '$.text') AS text,
                CASE WHEN json_extract_string(json, '$.type') = 'assistant' THEN
                    CAST(COALESCE(len(list_filter(TRY_CAST(json_extract(json, '$.message.content') AS JSON[]),
                                                  item -> json_extract_string(item, '$.type') IN ('tool_use', 'server_tool_use'))), 0) AS BIGINT)
                ELSE CAST(0 AS BIGINT)
                END AS tool_count,
                json_extract_string(json, '$.message.model') AS model,
                {AGENT_ID_EXPR} AS agent_id,
                {IS_SIDECHAIN_EXPR} AS is_sidechain,
                {AGENT_TYPE_EXPR} AS agent_type,
                {WORKFLOW_ID_EXPR} AS workflow_id,
                {PROMPT_ORIGIN_EXPR} AS prompt_origin,
                {PROMPT_SOURCE_EXPR} AS prompt_source,
                {IS_META_EXPR} AS is_meta
            FROM {raw}
            WHERE json_extract_string(json, '$.type') IN ('user', 'assistant')
            AND json_type(json_extract(json, '$.message.content')) = 'ARRAY'
        )
        SELECT * FROM string_msgs
        UNION ALL
        SELECT * FROM array_msgs")
}

/// The Claude `tool_calls` view body.
///
/// Matches both `tool_use` blocks (regular tools) and `server_tool_use` blocks
/// (server-side tools like `advisor()`) -- both carry the same `id`/`name`/`input`
/// shape inside an assistant-type record.
pub fn claude_tool_calls_sql() -> String {
    claude_tool_calls_over("raw_records")
}

/// [`claude_tool_calls_sql`] over a relation with `source_file` and `json`
/// columns, the way the indexer runs it over one file's staged records.
pub fn claude_tool_calls_over(raw: &str) -> String {
    format!(
        "SELECT
            json_extract_string(json, '$.sessionId') AS session_id,
            {PROJECT_EXPR} AS project,
            {SOURCE_EXPR} AS source,
            'claude' AS harness,
            json_extract_string(json, '$.uuid') AS message_uuid,
            json_extract_string(item, '$.id') AS tool_use_id,
            json_extract_string(item, '$.name') AS name,
            json_extract(item, '$.input') AS input,
            json_extract_string(json, '$.timestamp') AS timestamp,
            {AGENT_ID_EXPR} AS agent_id,
            {IS_SIDECHAIN_EXPR} AS is_sidechain,
            {AGENT_TYPE_EXPR} AS agent_type,
            {WORKFLOW_ID_EXPR} AS workflow_id
        FROM {raw},
        LATERAL (
            SELECT UNNEST(CAST(json_extract(json, '$.message.content') AS JSON[])) AS item
        )
        WHERE json_extract_string(json, '$.type') = 'assistant'
        AND json_type(json_extract(json, '$.message.content')) = 'ARRAY'
        AND json_extract_string(item, '$.type') IN ('tool_use', 'server_tool_use')"
    )
}

/// The Claude `tool_results` view body.
///
/// Matches standard `tool_result` blocks (in user-type records, string `content`)
/// and `advisor_tool_result` blocks (in assistant-type records -- `advisor()`
/// results land back in the same assistant turn as the `server_tool_use` call --
/// with `content` nested as `{type, text}` rather than a plain string).
pub fn claude_tool_results_sql() -> String {
    claude_tool_results_over("raw_records")
}

/// [`claude_tool_results_sql`] over a relation with `source_file` and `json`.
pub fn claude_tool_results_over(raw: &str) -> String {
    format!(
        "SELECT
            json_extract_string(json, '$.sessionId') AS session_id,
            {PROJECT_EXPR} AS project,
            {SOURCE_EXPR} AS source,
            'claude' AS harness,
            json_extract_string(json, '$.timestamp') AS timestamp,
            json_extract_string(item, '$.tool_use_id') AS tool_use_id,
            COALESCE(CAST(json_extract(item, '$.is_error') AS BOOLEAN), false) AS is_error,
            CASE WHEN json_type(json_extract(item, '$.content')) = 'OBJECT'
                THEN json_extract_string(item, '$.content.text')
                ELSE json_extract_string(item, '$.content')
            END AS content,
            {AGENT_ID_EXPR} AS agent_id,
            {IS_SIDECHAIN_EXPR} AS is_sidechain,
            {AGENT_TYPE_EXPR} AS agent_type,
            {WORKFLOW_ID_EXPR} AS workflow_id
        FROM {raw},
        LATERAL (
            SELECT UNNEST(CAST(json_extract(json, '$.message.content') AS JSON[])) AS item
        )
        WHERE json_type(json_extract(json, '$.message.content')) = 'ARRAY'
        AND (
            (json_extract_string(json, '$.type') = 'user' AND json_extract_string(item, '$.type') = 'tool_result')
            OR (json_extract_string(json, '$.type') = 'assistant' AND json_extract_string(item, '$.type') = 'advisor_tool_result')
        )"
    )
}

/// The Claude `hook_events` view body.
///
/// Surfaces `hook_success` / `hook_additional_context` attachment records
/// (`type: "attachment"` in the raw transcript) -- SessionStart context
/// injections, PreToolUse/PostToolUse hook output -- that are otherwise
/// invisible to `messages`.
///
/// `hook_success` rows are one row per record: `content` is resolved via a
/// three-way COALESCE (plain `attachment.content` text, else
/// `additionalContext` pulled out of JSON-structured `attachment.stdout`, else
/// the raw `stdout` text as a last resort). `TRY_CAST(... AS JSON)` returns
/// NULL rather than erroring on non-JSON `stdout` (e.g. the plain-text case,
/// where the first COALESCE branch already matched), so branch 2 falls
/// through to branch 3 cleanly.
///
/// `hook_additional_context` rows fan out via `LATERAL UNNEST`: `content` is a
/// JSON array of strings (one element per plugin's SessionStart
/// contribution), and a single row can't represent a multi-plugin bundle as
/// one coherent text blob, so each array element becomes its own row --
/// following the same fan-out shape `claude_tool_calls_sql`/
/// `claude_tool_results_sql` use for `message.content` arrays, just over
/// `VARCHAR[]` instead of `JSON[]`.
pub fn claude_hook_events_sql() -> String {
    claude_hook_events_over("raw_records")
}

/// [`claude_hook_events_sql`] over a relation with `source_file` and `json`.
pub fn claude_hook_events_over(raw: &str) -> String {
    format!(
        "WITH hook_success_rows AS (
            SELECT
                json_extract_string(json, '$.sessionId') AS session_id,
                {PROJECT_EXPR} AS project,
                {SOURCE_EXPR} AS source,
                'claude' AS harness,
                json_extract_string(json, '$.timestamp') AS timestamp,
                json_extract_string(json, '$.attachment.hookEvent') AS hook_event,
                json_extract_string(json, '$.attachment.hookName') AS hook_name,
                json_extract_string(json, '$.attachment.type') AS attachment_type,
                COALESCE(
                    NULLIF(json_extract_string(json, '$.attachment.content'), ''),
                    json_extract_string(
                        TRY_CAST(json_extract_string(json, '$.attachment.stdout') AS JSON),
                        '$.hookSpecificOutput.additionalContext'
                    ),
                    NULLIF(json_extract_string(json, '$.attachment.stdout'), '')
                ) AS content
            FROM {raw}
            WHERE json_extract_string(json, '$.type') = 'attachment'
            AND json_extract_string(json, '$.attachment.type') = 'hook_success'
        ),
        hook_additional_context_rows AS (
            SELECT
                json_extract_string(json, '$.sessionId') AS session_id,
                {PROJECT_EXPR} AS project,
                {SOURCE_EXPR} AS source,
                'claude' AS harness,
                json_extract_string(json, '$.timestamp') AS timestamp,
                json_extract_string(json, '$.attachment.hookEvent') AS hook_event,
                json_extract_string(json, '$.attachment.hookName') AS hook_name,
                json_extract_string(json, '$.attachment.type') AS attachment_type,
                item AS content
            FROM {raw},
            LATERAL (
                SELECT UNNEST(CAST(json_extract(json, '$.attachment.content') AS VARCHAR[])) AS item
            )
            WHERE json_extract_string(json, '$.type') = 'attachment'
            AND json_extract_string(json, '$.attachment.type') = 'hook_additional_context'
        )
        SELECT *, strlen(content) AS content_size FROM (
            SELECT * FROM hook_success_rows
            UNION ALL
            SELECT * FROM hook_additional_context_rows
        )"
    )
}

/// The Claude `sessions` view body. Aggregates over the (possibly multi-provider)
/// `messages` view, filtered to Claude rows so it never scoops up another harness's
/// messages once `messages` becomes a UNION.
///
/// `first_user_message` is a filtered `arg_min`, not a correlated subquery back
/// into `messages`: the subquery re-ran the whole JSON-parsing `messages` view
/// and roughly tripled the CPU cost of every `sessions` query.
pub fn claude_sessions_sql() -> String {
    "SELECT
            session_id,
            COALESCE(
                MAX(project) FILTER (WHERE NOT is_sidechain),
                MAX(project)
            ) AS project,
            COALESCE(
                MAX(source) FILTER (WHERE NOT is_sidechain),
                MAX(source)
            ) AS source,
            'claude' AS harness,
            MIN(timestamp) FILTER (WHERE NOT is_sidechain) AS started_at,
            MAX(timestamp) FILTER (WHERE NOT is_sidechain) AS ended_at,
            COUNT(*) FILTER (WHERE NOT is_sidechain) AS message_count,
            CAST(COALESCE(SUM(tool_count) FILTER (WHERE NOT is_sidechain), 0) AS BIGINT) AS tool_call_count,
            COUNT(*) FILTER (WHERE type = 'user' AND NOT is_sidechain) AS user_message_count,
            COUNT(DISTINCT agent_id) AS subagent_count,
            arg_min(text, timestamp) FILTER (
                WHERE type = 'user'
                AND NOT is_sidechain
                AND text IS NOT NULL
                AND text != ''
                AND text NOT LIKE '<%'
                AND text NOT LIKE 'Base directory for this skill%'
                AND text NOT LIKE '#%'
            ) AS first_user_message
        FROM messages
        WHERE harness = 'claude'
        GROUP BY session_id".to_string()
}

/// The Claude `agents` view body: one row per subagent lane (main-loop rows
/// excluded).
///
/// A lane is identified by `source_file` -- each subagent's transcript is its
/// own JSONL file, one file per lane, whether it's a plain subagent
/// (`subagents/agent-<id>.jsonl`) or a workflow subagent
/// (`subagents/workflows/wf_<id>/agent-<id>.jsonl`). `{AGENT_ID_EXPR}` reads
/// `agentId` off each record within that file; it's constant per lane, so
/// grouping by it alongside `source_file` is redundant but harmless, and
/// filtering on it `IS NOT NULL` is what excludes the main loop (whose
/// records carry no `agentId`).
///
/// `agent_type`, `description`, `parent_tool_use_id`, and `spawn_depth` all
/// come from the sidecar `agent-<id>.meta.json`, read at index time into
/// `file_registry` and joined back in here the same way `{AGENT_TYPE_EXPR}`
/// already does -- a correlated subquery keyed on `source_file`. For workflow
/// subagents the sidecar carries no `toolUseId`/`description`, so those two
/// columns come out NULL and `workflow_id` (parsed from the file path via
/// `{WORKFLOW_ID_EXPR}`) is what a caller groups workflow lanes by instead.
///
/// `started_at`/`ended_at` are the lane's first and last record timestamps.
/// `tool_call_count` counts `tool_use`/`server_tool_use` blocks across the
/// lane's assistant records -- the same block shapes `claude_tool_calls_sql`
/// counts, just aggregated per lane instead of exploded per block. A record
/// can in principle carry more than one such block; the per-lane count sums
/// across all of them via `GROUP BY source_file` in the `tool_counts` CTE.
///
/// The count is computed in its own CTE, joined back by `source_file`,
/// rather than inline as a `CASE`-guarded scalar subquery. DuckDB evaluates a
/// `CASE`'s subquery branches eagerly regardless of which branch the row's
/// condition selects, so `CAST(json_extract(...) AS JSON[])` still runs (and
/// errors, `Expected ARRAY, but got VARCHAR`) on string-content rows even
/// when the `CASE` condition would have skipped them. A `LATERAL` join, by
/// contrast, only ever runs for rows the surrounding `WHERE` lets through --
/// the same reason `claude_tool_calls_sql`'s `LATERAL UNNEST` is safe over
/// mixed string/array content.
pub fn claude_agents_sql() -> String {
    format!(
        "WITH tool_counts AS (
            SELECT source_file, COUNT(*) AS n
            FROM raw_records,
            LATERAL (
                SELECT UNNEST(CAST(json_extract(json, '$.message.content') AS JSON[])) AS item
            )
            WHERE json_extract_string(json, '$.type') = 'assistant'
            AND json_type(json_extract(json, '$.message.content')) = 'ARRAY'
            AND json_extract_string(item, '$.type') IN ('tool_use', 'server_tool_use')
            GROUP BY source_file
        )
        SELECT
            MAX(json_extract_string(json, '$.sessionId')) AS session_id,
            MAX({PROJECT_EXPR}) AS project,
            MAX({SOURCE_EXPR}) AS source,
            'claude' AS harness,
            {AGENT_ID_EXPR} AS agent_id,
            MAX({AGENT_TYPE_EXPR}) AS agent_type,
            MAX((SELECT fr.agent_description FROM file_registry fr WHERE fr.file_path = raw_records.source_file)) AS description,
            MAX((SELECT fr.parent_tool_use_id FROM file_registry fr WHERE fr.file_path = raw_records.source_file)) AS parent_tool_use_id,
            MAX((SELECT fr.spawn_depth FROM file_registry fr WHERE fr.file_path = raw_records.source_file)) AS spawn_depth,
            MAX({WORKFLOW_ID_EXPR}) AS workflow_id,
            MIN(json_extract_string(json, '$.timestamp')) AS started_at,
            MAX(json_extract_string(json, '$.timestamp')) AS ended_at,
            CAST(COALESCE(MAX(tool_counts.n), 0) AS BIGINT) AS tool_call_count
        FROM raw_records
        LEFT JOIN tool_counts USING (source_file)
        WHERE {AGENT_ID_EXPR} IS NOT NULL
        GROUP BY raw_records.source_file, {AGENT_ID_EXPR}"
    )
}

/// Codex has no subagents, so it contributes nothing to the `agents` view.
pub fn codex_agents_sql() -> Option<String> {
    None
}

/// The Codex `messages` view body. Codex keeps session metadata and response
/// items in one JSONL file. Message content is an array of input/output text
/// items, so each response item becomes one cq message row.
pub fn codex_messages_sql() -> String {
    codex_messages_over(CODEX_RAW_RECORDS)
}

/// [`codex_messages_sql`] over an arbitrary relation with `source_file` and
/// `json` columns. The indexer runs it over one Codex file's staged records;
/// changing it rebuilds every cache, see [`materialized_sql_fingerprint`].
pub fn codex_messages_over(raw: &str) -> String {
    format!("WITH codex_records AS (
        SELECT source_file, json
        FROM {raw} raw_records
        WHERE json_extract_string(json, '$.type') = 'response_item'
    ),
    session_meta AS (
        SELECT source_file,
               COALESCE(
                   json_extract_string(json, '$.payload.id'),
                   json_extract_string(json, '$.payload.session_id')
               ) AS session_id,
               json_extract_string(json, '$.payload.cwd') AS project
        FROM {raw} raw_records
        WHERE json_extract_string(json, '$.type') = 'session_meta'
    )
    SELECT
        meta.session_id,
        meta.project,
        NULL::VARCHAR AS source,
        'codex' AS harness,
        json_extract_string(record.json, '$.payload.id') AS uuid,
        NULL::VARCHAR AS parent_uuid,
        json_extract_string(record.json, '$.payload.role') AS type,
        json_extract_string(record.json, '$.timestamp') AS timestamp,
        (SELECT string_agg(json_extract_string(item, '$.text'), '')
         FROM (
             SELECT UNNEST(CAST(json_extract(record.json, '$.payload.content') AS JSON[])) AS item
         )
         WHERE json_extract_string(item, '$.type') IN ('input_text', 'output_text', 'text')) AS text,
        CAST(0 AS BIGINT) AS tool_count,
        (SELECT json_extract_string(context.json, '$.payload.model')
         FROM {raw} context
         WHERE context.source_file = record.source_file
           AND json_extract_string(context.json, '$.type') = 'turn_context'
         ORDER BY CAST(json_extract(context.json, '$.ordinal') AS BIGINT) DESC
         LIMIT 1) AS model,
        NULL::VARCHAR AS agent_id,
        false AS is_sidechain,
        NULL::VARCHAR AS agent_type,
        NULL::VARCHAR AS workflow_id,
        NULL::VARCHAR AS prompt_origin,
        NULL::VARCHAR AS prompt_source,
        false AS is_meta
    FROM codex_records record
    JOIN session_meta meta USING (source_file)
    WHERE json_extract_string(record.json, '$.payload.type') = 'message'
      AND json_extract_string(record.json, '$.payload.role') IN ('user', 'assistant')")
}

/// The Codex `tool_calls` view body. Both built-in function calls and Codex
/// custom-tool calls have stable call IDs and JSON-string inputs.
pub fn codex_tool_calls_sql() -> String {
    codex_tool_calls_over(CODEX_RAW_RECORDS)
}

/// [`codex_tool_calls_sql`] over a relation with `source_file` and `json`.
pub fn codex_tool_calls_over(raw: &str) -> String {
    format!(
        "WITH session_meta AS (
        SELECT source_file,
               COALESCE(
                   json_extract_string(json, '$.payload.id'),
                   json_extract_string(json, '$.payload.session_id')
               ) AS session_id,
               json_extract_string(json, '$.payload.cwd') AS project
        FROM {raw} raw_records
        WHERE json_extract_string(json, '$.type') = 'session_meta'
    )
    SELECT
        meta.session_id,
        meta.project,
        NULL::VARCHAR AS source,
        'codex' AS harness,
        json_extract_string(record.json, '$.payload.id') AS message_uuid,
        json_extract_string(record.json, '$.payload.call_id') AS tool_use_id,
        json_extract_string(record.json, '$.payload.name') AS name,
        TRY_CAST(json_extract_string(record.json, '$.payload.arguments') AS JSON) AS input,
        json_extract_string(record.json, '$.timestamp') AS timestamp,
        NULL::VARCHAR AS agent_id,
        false AS is_sidechain,
        NULL::VARCHAR AS agent_type,
        NULL::VARCHAR AS workflow_id
    FROM {raw} record
    JOIN session_meta meta USING (source_file)
    WHERE json_extract_string(record.json, '$.type') = 'response_item'
      AND json_extract_string(record.json, '$.payload.type') = 'function_call'
    UNION ALL
    SELECT
        meta.session_id,
        meta.project,
        NULL::VARCHAR AS source,
        'codex' AS harness,
        json_extract_string(record.json, '$.payload.id') AS message_uuid,
        json_extract_string(record.json, '$.payload.call_id') AS tool_use_id,
        json_extract_string(record.json, '$.payload.name') AS name,
        TRY_CAST(json_extract_string(record.json, '$.payload.input') AS JSON) AS input,
        json_extract_string(record.json, '$.timestamp') AS timestamp,
        NULL::VARCHAR AS agent_id,
        false AS is_sidechain,
        NULL::VARCHAR AS agent_type,
        NULL::VARCHAR AS workflow_id
    FROM {raw} record
    JOIN session_meta meta USING (source_file)
    WHERE json_extract_string(record.json, '$.type') = 'response_item'
      AND json_extract_string(record.json, '$.payload.type') = 'custom_tool_call'"
    )
}

/// The Codex `tool_results` view body. Codex records outputs separately from
/// calls but uses the same `call_id` join key. Output may be a string or JSON
/// array; keeping the latter as JSON text preserves all returned blocks.
pub fn codex_tool_results_sql() -> String {
    codex_tool_results_over(CODEX_RAW_RECORDS)
}

/// [`codex_tool_results_sql`] over a relation with `source_file` and `json`.
pub fn codex_tool_results_over(raw: &str) -> String {
    format!(
        "WITH session_meta AS (
        SELECT source_file,
               COALESCE(
                   json_extract_string(json, '$.payload.id'),
                   json_extract_string(json, '$.payload.session_id')
               ) AS session_id,
               json_extract_string(json, '$.payload.cwd') AS project
        FROM {raw} raw_records
        WHERE json_extract_string(json, '$.type') = 'session_meta'
    )
    SELECT
        meta.session_id,
        meta.project,
        NULL::VARCHAR AS source,
        'codex' AS harness,
        json_extract_string(record.json, '$.timestamp') AS timestamp,
        json_extract_string(record.json, '$.payload.call_id') AS tool_use_id,
        false AS is_error,
        json_extract_string(record.json, '$.payload.output') AS content,
        NULL::VARCHAR AS agent_id,
        false AS is_sidechain,
        NULL::VARCHAR AS agent_type,
        NULL::VARCHAR AS workflow_id
    FROM {raw} record
    JOIN session_meta meta USING (source_file)
    WHERE json_extract_string(record.json, '$.type') = 'response_item'
      AND json_extract_string(record.json, '$.payload.type') = 'function_call_output'
    UNION ALL
    SELECT
        meta.session_id,
        meta.project,
        NULL::VARCHAR AS source,
        'codex' AS harness,
        json_extract_string(record.json, '$.timestamp') AS timestamp,
        json_extract_string(record.json, '$.payload.call_id') AS tool_use_id,
        false AS is_error,
        CAST(json_extract(record.json, '$.payload.output') AS VARCHAR) AS content,
        NULL::VARCHAR AS agent_id,
        false AS is_sidechain,
        NULL::VARCHAR AS agent_type,
        NULL::VARCHAR AS workflow_id
    FROM {raw} record
    JOIN session_meta meta USING (source_file)
    WHERE json_extract_string(record.json, '$.type') = 'response_item'
      AND json_extract_string(record.json, '$.payload.type') = 'custom_tool_call_output'"
    )
}

/// Codex currently does not record Claude-compatible hook events.
pub fn codex_hook_events_sql() -> Option<String> {
    None
}

/// The Codex `sessions` view body is anchored on `session_meta`, so even a
/// freshly-created session with no messages remains queryable.
pub fn codex_sessions_sql() -> String {
    format!(
        "WITH session_meta AS (
        SELECT source_file,
               COALESCE(
                   json_extract_string(json, '$.payload.id'),
                   json_extract_string(json, '$.payload.session_id')
               ) AS session_id,
               json_extract_string(json, '$.payload.cwd') AS project,
               json_extract_string(json, '$.timestamp') AS started_at
        FROM {CODEX_RAW_RECORDS} raw_records
        WHERE json_extract_string(json, '$.type') = 'session_meta'
    ),
    tool_counts AS (
        SELECT session_id, COUNT(*) AS tool_call_count
        FROM tool_calls
        WHERE harness = 'codex'
        GROUP BY session_id
    )
    SELECT
        meta.session_id,
        meta.project,
        NULL::VARCHAR AS source,
        'codex' AS harness,
        meta.started_at,
        COALESCE(MAX(message.timestamp), meta.started_at) AS ended_at,
        COUNT(message.uuid) AS message_count,
        CAST(COALESCE(MAX(tool_counts.tool_call_count), 0) AS BIGINT) AS tool_call_count,
        COUNT(message.uuid) FILTER (WHERE message.type = 'user') AS user_message_count,
        CAST(0 AS BIGINT) AS subagent_count,
        arg_min(message.text, message.timestamp) FILTER (
            WHERE message.type = 'user'
            AND message.text IS NOT NULL
            AND message.text != ''
            AND message.text NOT LIKE '<environment_context>%'
        ) AS first_user_message
    FROM session_meta meta
    LEFT JOIN messages message
      ON message.session_id = meta.session_id
     AND message.harness = 'codex'
    LEFT JOIN tool_counts
      ON tool_counts.session_id = meta.session_id
    GROUP BY meta.session_id, meta.project, meta.started_at"
    )
}

/// The empty-view body (correct schema, zero rows) for one view. Used when no
/// active provider contributes to that view.
pub fn empty_view_sql(view: View) -> &'static str {
    match view {
        View::Messages => {
            "SELECT
            NULL::VARCHAR AS session_id,
            NULL::VARCHAR AS project,
            NULL::VARCHAR AS source,
            NULL::VARCHAR AS harness,
            NULL::VARCHAR AS uuid,
            NULL::VARCHAR AS parent_uuid,
            NULL::VARCHAR AS type,
            NULL::VARCHAR AS timestamp,
            NULL::VARCHAR AS text,
            CAST(0 AS BIGINT) AS tool_count,
            NULL::VARCHAR AS model,
            NULL::VARCHAR AS agent_id,
            false AS is_sidechain,
            NULL::VARCHAR AS agent_type,
            NULL::VARCHAR AS workflow_id,
            NULL::VARCHAR AS prompt_origin,
            NULL::VARCHAR AS prompt_source,
            false AS is_meta
        WHERE 1=0"
        }
        View::ToolCalls => {
            "SELECT
            NULL::VARCHAR AS session_id,
            NULL::VARCHAR AS project,
            NULL::VARCHAR AS source,
            NULL::VARCHAR AS harness,
            NULL::VARCHAR AS message_uuid,
            NULL::VARCHAR AS tool_use_id,
            NULL::VARCHAR AS name,
            NULL::JSON AS input,
            NULL::VARCHAR AS timestamp,
            NULL::VARCHAR AS agent_id,
            false AS is_sidechain,
            NULL::VARCHAR AS agent_type,
            NULL::VARCHAR AS workflow_id
        WHERE 1=0"
        }
        View::ToolResults => {
            "SELECT
            NULL::VARCHAR AS session_id,
            NULL::VARCHAR AS project,
            NULL::VARCHAR AS source,
            NULL::VARCHAR AS harness,
            NULL::VARCHAR AS timestamp,
            NULL::VARCHAR AS tool_use_id,
            false AS is_error,
            NULL::VARCHAR AS content,
            NULL::VARCHAR AS agent_id,
            false AS is_sidechain,
            NULL::VARCHAR AS agent_type,
            NULL::VARCHAR AS workflow_id
        WHERE 1=0"
        }
        View::HookEvents => {
            "SELECT
            NULL::VARCHAR AS session_id,
            NULL::VARCHAR AS project,
            NULL::VARCHAR AS source,
            NULL::VARCHAR AS harness,
            NULL::VARCHAR AS timestamp,
            NULL::VARCHAR AS hook_event,
            NULL::VARCHAR AS hook_name,
            NULL::VARCHAR AS attachment_type,
            NULL::VARCHAR AS content,
            NULL::BIGINT AS content_size
        WHERE 1=0"
        }
        View::Agents => {
            "SELECT
            NULL::VARCHAR AS session_id,
            NULL::VARCHAR AS project,
            NULL::VARCHAR AS source,
            NULL::VARCHAR AS harness,
            NULL::VARCHAR AS agent_id,
            NULL::VARCHAR AS agent_type,
            NULL::VARCHAR AS description,
            NULL::VARCHAR AS parent_tool_use_id,
            NULL::BIGINT AS spawn_depth,
            NULL::VARCHAR AS workflow_id,
            NULL::VARCHAR AS started_at,
            NULL::VARCHAR AS ended_at,
            CAST(0 AS BIGINT) AS tool_call_count
        WHERE 1=0"
        }
        View::Sessions => {
            "SELECT
            NULL::VARCHAR AS session_id,
            NULL::VARCHAR AS project,
            NULL::VARCHAR AS source,
            NULL::VARCHAR AS harness,
            NULL::VARCHAR AS started_at,
            NULL::VARCHAR AS ended_at,
            CAST(0 AS BIGINT) AS message_count,
            CAST(0 AS BIGINT) AS tool_call_count,
            CAST(0 AS BIGINT) AS user_message_count,
            CAST(0 AS BIGINT) AS subagent_count,
            NULL::VARCHAR AS first_user_message
        WHERE 1=0"
        }
    }
}

/// The views the indexer materializes at index time, in the order it fills
/// them. Each has a table (see [`materialized_table`]) kept per source file.
pub const MATERIALIZED_VIEWS: [View; 4] = [
    View::Messages,
    View::ToolCalls,
    View::ToolResults,
    View::HookEvents,
];

/// The table the indexer fills with `view`'s rows, one batch per source file
/// (see `indexer::index_files`). Cache-backed connections compose the view over
/// it instead of re-parsing `raw_records` JSON on every query. `None` for views
/// that stay live (`agents`, `sessions`).
pub fn materialized_table(view: View) -> Option<&'static str> {
    match view {
        View::Messages => Some("messages_rows"),
        View::ToolCalls => Some("tool_calls_rows"),
        View::ToolResults => Some("tool_results_rows"),
        View::HookEvents => Some("hook_events_rows"),
        View::Agents | View::Sessions => None,
    }
}

/// The Claude body for `view` over a staged relation. `None` for views that
/// are not materialized.
pub fn claude_view_over(view: View, raw: &str) -> Option<String> {
    match view {
        View::Messages => Some(claude_messages_over(raw)),
        View::ToolCalls => Some(claude_tool_calls_over(raw)),
        View::ToolResults => Some(claude_tool_results_over(raw)),
        View::HookEvents => Some(claude_hook_events_over(raw)),
        View::Agents | View::Sessions => None,
    }
}

/// The Codex body for `view` over a staged relation. `None` when Codex
/// contributes nothing to that view or the view is not materialized.
pub fn codex_view_over(view: View, raw: &str) -> Option<String> {
    match view {
        View::Messages => Some(codex_messages_over(raw)),
        View::ToolCalls => Some(codex_tool_calls_over(raw)),
        View::ToolResults => Some(codex_tool_results_over(raw)),
        View::HookEvents | View::Agents | View::Sessions => None,
    }
}

/// Create the materialized tables: each view's columns plus the `source_file`
/// each row was indexed from, which re-indexing deletes by.
pub fn create_materialized_tables(conn: &Connection) -> Result<()> {
    for view in MATERIALIZED_VIEWS {
        let table = materialized_table(view).expect("materialized view has a table");
        conn.execute_batch(&format!(
            "CREATE TABLE {table} AS
             SELECT NULL::VARCHAR AS source_file, * FROM ({})",
            empty_view_sql(view)
        ))
        .with_context(|| format!("Failed to create materialized {} table", view.name()))?;
    }
    Ok(())
}

/// Fingerprint of the SQL that fills the materialized tables. The cache stores
/// it at creation and rebuilds when it differs from this binary's, because rows
/// already indexed are never recomputed: without the check, a changed body
/// would leave old files with old rows. FNV-1a, so it is stable across Rust
/// versions (std's `DefaultHasher` is not).
pub fn materialized_sql_fingerprint() -> String {
    fingerprint(&materialized_sql_text())
}

/// Every SQL body the indexer runs to fill the materialized tables, joined.
/// [`materialized_sql_fingerprint`] hashes this.
pub fn materialized_sql_text() -> String {
    MATERIALIZED_VIEWS
        .iter()
        .flat_map(|&view| {
            [
                claude_view_over(view, "_index_staging"),
                codex_view_over(view, "_index_staging"),
                Some(empty_view_sql(view).to_string()),
            ]
        })
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
}

/// FNV-1a hash of `sql` as 16 hex digits.
pub fn fingerprint(sql: &str) -> String {
    let hash = sql.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

fn has_table(conn: &Connection, table: &str) -> Result<bool> {
    conn.query_row(
        "SELECT count(*) > 0 FROM duckdb_tables() WHERE table_name = ?",
        [table],
        |r| r.get(0),
    )
    .with_context(|| format!("Failed to check for materialized table {table}"))
}

/// A provider's contribution to `view` read back from its materialized table.
fn materialized_sql(table: &str, harness: &str) -> String {
    format!("SELECT * EXCLUDE (source_file) FROM {table} WHERE harness = '{harness}'")
}

/// Compose the views from the active providers' contributions. Each
/// contribution is wrapped in parens and `UNION ALL`ed. A view with no
/// contributors falls back to the empty-view schema. Views are created in
/// `View::ALL` order so `sessions` (which reads `messages` and `tool_calls`)
/// comes last.
///
/// When the connection has a view's materialized table (any cache-backed
/// connection), the view reads from it; otherwise it runs its live body over
/// `raw_records`.
pub fn compose_views(conn: &Connection, providers: &[&dyn TranscriptProvider]) -> Result<()> {
    for view in View::ALL {
        let table = match materialized_table(view) {
            Some(t) if has_table(conn, t)? => Some(t),
            _ => None,
        };
        let parts: Vec<String> = providers
            .iter()
            .filter_map(|p| match table {
                Some(t) => (view != View::HookEvents || p.harness() == "claude")
                    .then(|| materialized_sql(t, p.harness())),
                None => p.contribute_view_sql(view),
            })
            .map(|body| format!("({body})"))
            .collect();
        let body = if parts.is_empty() {
            empty_view_sql(view).to_string()
        } else {
            parts.join("\nUNION ALL\n")
        };
        let sql = format!("CREATE OR REPLACE VIEW {} AS {body}", view.name());
        conn.execute_batch(&sql)
            .with_context(|| format!("Failed to create {} view", view.name()))?;
    }
    Ok(())
}
