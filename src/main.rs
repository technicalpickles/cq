use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use cq::claude_provider::ClaudeProvider;
use cq::codex_provider::CodexProvider;
use cq::commands::{
    bundle, hooks, messages, plugin_hook, projects, schema, search, sessions, sql, tools, trace,
};
use cq::db;
use cq::output::OutputFormat;
use cq::scope::QueryScope;

#[derive(Clone, Debug, ValueEnum)]
enum Harness {
    Claude,
    Codex,
}

impl Harness {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

/// Which renderer `cq trace` should use. See `TraceOutput` in
/// `commands/trace.rs` for what each one actually does.
#[derive(Clone, Copy, Debug, ValueEnum)]
enum TraceFormat {
    Waterfall,
    Perfetto,
    FirefoxProfiler,
}

/// Which hook in `claude-plugin/` is calling `cq plugin-hook`.
#[derive(Clone, Copy, Debug, ValueEnum)]
enum PluginHookEvent {
    SessionStart,
}

#[derive(Parser)]
#[command(
    name = "cq",
    version,
    about = "Query AI agent session transcripts with SQL"
)]
struct Cli {
    /// Scope to a project (substring match, e.g. 'myproject')
    #[arg(short = 'p', long, global = true)]
    project: Option<String>,

    /// Scope to a session by UUID (prefix match supported)
    #[arg(short = 's', long, global = true)]
    session: Option<String>,

    /// Time filter (e.g. 7d, 24h, 30m)
    #[arg(long, global = true)]
    since: Option<String>,

    /// Force full reindex of session files (waits for lock if index is busy)
    #[arg(long, global = true, conflicts_with = "no_reindex")]
    reindex: bool,

    /// Skip sync entirely, use cached data (fastest, no lock contention)
    #[arg(long, global = true, conflicts_with = "reindex")]
    no_reindex: bool,

    /// Output as JSON
    #[arg(long, global = true)]
    json: bool,

    /// Output as aligned table with header
    #[arg(long, global = true)]
    table: bool,

    /// Disable colored output
    #[arg(long, global = true)]
    no_color: bool,

    /// Show full output without truncation (auto-enabled when piped)
    #[arg(long, global = true)]
    wide: bool,

    /// Remove inferred current-context scope (project, source, and harness)
    #[arg(long, global = true)]
    all: bool,

    /// Scope to a named Claude source (e.g. 'main', or a cenv env name)
    #[arg(long, global = true)]
    source: Option<String>,

    /// Scope to a transcript harness (claude or codex)
    #[arg(long, global = true, value_enum, conflicts_with = "source")]
    harness: Option<Harness>,

    /// Maximum number of results (0 for unlimited)
    #[arg(long, global = true, default_value_t = 50)]
    limit: usize,

    /// Number of results to skip before returning
    #[arg(long, global = true, default_value_t = 0)]
    offset: usize,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Search message text by relevance (BM25 full-text search)
    Search {
        /// Words to search for (terms are stemmed and ranked by relevance)
        query: String,

        /// Filter by message type [valid: user, assistant]
        #[arg(long = "type", name = "type")]
        msg_type: Option<String>,

        /// Show every matching message (default: best-scoring one per session)
        #[arg(long = "all-matches")]
        all_matches: bool,
    },
    /// List sessions
    Sessions {
        /// Filter sessions by content (repeatable; matches any pattern, e.g. --grep a --grep b)
        #[arg(long)]
        grep: Vec<String>,

        /// Extract specific columns (comma-separated) [valid: session_id, project, started_at, ended_at, message_count, tool_call_count, user_message_count, first_user_message]
        #[arg(long, value_delimiter = ',')]
        fields: Option<Vec<String>>,

        /// Aggregate rows into counts by column [valid: project]
        #[arg(long = "count-by")]
        count_by: Option<String>,

        /// Show chronological tool call timeline (requires --session)
        #[arg(long)]
        timeline: bool,
    },
    /// Query tool calls
    Tools {
        /// Filter to a specific tool name (run 'cq tools' to see available names)
        name: Option<String>,

        /// Filter tool inputs by content (repeatable; matches any pattern, e.g. --grep a --grep b)
        #[arg(long)]
        grep: Vec<String>,

        /// Filter tool results by content (repeatable; matches any pattern). Searches
        /// tool_results.content, unlike --grep which searches the tool_calls input
        #[arg(long = "result-grep")]
        result_grep: Vec<String>,

        /// Show only tool calls that returned errors
        #[arg(long)]
        errors: bool,

        /// Extract specific input fields as columns (comma-separated; fields depend on the tool, see 'cq schema tool_calls')
        #[arg(long, value_delimiter = ',')]
        fields: Option<Vec<String>>,

        /// Aggregate rows into counts by column [valid: name, session, project]
        #[arg(long = "count-by")]
        count_by: Option<String>,

        /// Show N messages after each match (grep -A)
        #[arg(short = 'A', long = "after-context", value_name = "N")]
        after: Option<usize>,

        /// Show N messages before each match (grep -B)
        #[arg(short = 'B', long = "before-context", value_name = "N")]
        before: Option<usize>,

        /// Show N messages before and after each match (grep -C, shorthand for -A N -B N)
        #[arg(short = 'C', long = "context", value_name = "N", conflicts_with_all = ["after", "before"])]
        context: Option<usize>,
    },
    /// Query hook events (SessionStart context injections, PreToolUse/PostToolUse output)
    Hooks {
        /// Filter to a specific hook event (run 'cq hooks' to see available events)
        event: Option<String>,

        /// Filter hook event content by text (repeatable; matches any pattern, e.g. --grep a --grep b)
        #[arg(long)]
        grep: Vec<String>,

        /// Aggregate rows into counts by column [valid: hook_event, hook_name, session, project]
        #[arg(long = "count-by")]
        count_by: Option<String>,
    },
    /// Query messages
    Messages {
        /// Filter by message type [valid: user, assistant]
        #[arg(long = "type", name = "type")]
        msg_type: Option<String>,

        /// Filter messages by content (repeatable; matches any pattern, e.g. --grep a --grep b)
        #[arg(long)]
        grep: Vec<String>,

        /// Extract specific columns (comma-separated) [valid: session_id, project, type, timestamp, text, model, tool_count]
        #[arg(long, value_delimiter = ',')]
        fields: Option<Vec<String>>,

        /// Aggregate rows into counts by column [valid: type, session, project]
        #[arg(long = "count-by")]
        count_by: Option<String>,

        /// Show N messages after each match (grep -A)
        #[arg(short = 'A', long = "after-context", value_name = "N")]
        after: Option<usize>,

        /// Show N messages before each match (grep -B)
        #[arg(short = 'B', long = "before-context", value_name = "N")]
        before: Option<usize>,

        /// Show N messages before and after each match (grep -C, shorthand for -A N -B N)
        #[arg(short = 'C', long = "context", value_name = "N", conflicts_with_all = ["after", "before"])]
        context: Option<usize>,
    },
    /// Summarize projects by session, message, and tool counts
    Projects {
        /// Show skill names used per project
        #[arg(long)]
        skills: bool,
    },
    /// Render a session as a trace: one lane per subagent, duration bars per tool call, gaps between
    Trace {
        /// Which renderer to use [valid: waterfall, perfetto, firefox-profiler]
        #[arg(long = "format", value_enum, conflicts_with = "perfetto")]
        trace_format: Option<TraceFormat>,

        /// Deprecated: use `--format perfetto` instead. Emits Chrome Trace
        /// Event JSON on stdout (loads in Perfetto, Firefox Profiler, Speedscope)
        #[arg(long, hide = true)]
        perfetto: bool,

        /// Open the trace directly in a browser (firefox-profiler or perfetto)
        /// instead of printing/saving its JSON. Implies --format
        /// firefox-profiler when --format is omitted.
        #[arg(long)]
        open: bool,

        /// Port for --open's local server [default: 9001]. Only meaningful
        /// with --open; 9001 matches Perfetto's own trace_processor_shell
        /// convention, which ui.perfetto.dev's Content-Security-Policy
        /// requires unless the port is overridden here.
        #[arg(long)]
        port: Option<u16>,

        /// Window start: offset from session start (e.g. +12m, +90s) or an absolute ISO timestamp
        #[arg(long)]
        from: Option<String>,

        /// Window end: offset from session start (e.g. +17m, +90s) or an absolute ISO timestamp
        #[arg(long)]
        to: Option<String>,
    },
    /// Package one session's raw transcript files (JSONL + subagents +
    /// best-effort persisted-output sidecars) into a zip, for sharing,
    /// archiving, or feeding another tool
    Bundle {
        /// Output zip path (default: ./session-<id>.zip in the current directory)
        #[arg(short = 'o', long)]
        output: Option<PathBuf>,
    },
    /// Run a raw SQL query
    Sql {
        /// SQL query to execute
        query: String,
    },
    /// Show view schema documentation
    Schema {
        /// Show documentation for a specific view [valid: messages, tool_calls, tool_results, hook_events, sessions, agents]
        name: Option<String>,

        /// Show example queries
        #[arg(long)]
        examples: bool,
    },
    /// Run a Claude Code plugin hook: reads the hook's JSON on stdin
    #[command(hide = true)]
    PluginHook {
        /// Hook event to handle
        #[arg(value_enum)]
        event: PluginHookEvent,
    },
}

fn main() {
    // Same output as returning the error from main (`Error: {e:?}`), plus a hint
    // when the failure is DuckDB hitting the memory cap cq set.
    if let Err(e) = run() {
        let message = format!("{e:?}");
        eprintln!("Error: {message}");
        if let Some(hint) = cq::cache::out_of_memory_hint(&message) {
            eprintln!("{}", cq::style::hint(&hint));
        }
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();

    // Wide mode: explicit flag or auto-detect when stdout is not a terminal (piped)
    let wide = cli.wide || !std::io::stdout().is_terminal();

    // Disable color if --no-color or NO_COLOR env var
    if cli.no_color || std::env::var("NO_COLOR").is_ok() {
        owo_colors::set_override(false);
    }

    // --json wins over --table
    let format = if cli.json {
        OutputFormat::Json
    } else if cli.table {
        OutputFormat::Table
    } else {
        OutputFormat::Default
    };

    // Validate --session format before doing any work
    if let Some(ref session) = cli.session {
        if let Err(e) = cq::scope::validate_session_prefix(session) {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
    }

    // Plugin hooks run inside a session: no cache, sync or scope notices
    if let Command::PluginHook { event } = &cli.command {
        match event {
            PluginHookEvent::SessionStart => plugin_hook::session_start(),
        }
        return Ok(());
    }

    // Schema command doesn't need a DB connection
    if let Command::Schema { name, examples } = &cli.command {
        schema::run(name.as_deref(), *examples);
        return Ok(());
    }

    let provider = ClaudeProvider::new()?;

    // Auto-scope to current project if no explicit --project and not --all
    let is_projects_cmd = matches!(cli.command, Command::Projects { .. });
    let is_sql_cmd = matches!(cli.command, Command::Sql { .. });

    let (project, auto_scoped) = if cli.project.is_some() {
        (cli.project, false)
    } else if cli.all || is_projects_cmd || is_sql_cmd {
        (None, false)
    } else {
        match std::env::var("PWD").ok() {
            Some(cwd) => match provider.project_for_cwd(&cwd) {
                Some(project_path) => (Some(project_path), true),
                None => (None, false),
            },
            None => (None, false),
        }
    };

    if auto_scoped && !cli.json {
        if let Some(ref p) = project {
            let display = cq::style::abbreviate_home(p);
            eprintln!(
                "{}",
                cq::style::hint(&format!("Scoped to {display} (use --all for everything)"))
            );
        }
    }

    // Harness scope: explicit --harness wins; otherwise infer Codex from its
    // runtime identifiers and Claude everywhere else. --all intentionally spans
    // harnesses, while raw SQL remains fully unscoped.
    let (harness, harness_auto) = if let Some(harness) = cli.harness.as_ref() {
        (Some(harness.as_str().to_string()), false)
    } else if cli.all || is_sql_cmd {
        (None, false)
    } else {
        (Some(cq::scope::active_harness().to_string()), true)
    };
    if harness_auto && !cli.json {
        let harness_name = harness.as_deref().expect("inferred harness is present");
        eprintln!(
            "{}",
            cq::style::hint(&format!(
                "Scoped to harness '{harness_name}' (use --all to span harnesses)"
            ))
        );
    }

    // Source scope: explicit --source wins; else auto-scope to the active source
    // (the one matching CLAUDE_CONFIG_DIR), unless --all/projects.
    let (source, source_auto) = if cli.source.is_some() {
        (cli.source.clone(), false)
    } else if cli.all || is_projects_cmd || is_sql_cmd || harness.as_deref() == Some("codex") {
        (None, false)
    } else {
        let active = std::env::var("CLAUDE_CONFIG_DIR")
            .ok()
            .and_then(|d| provider.source_for_config_dir(std::path::Path::new(&d)))
            .unwrap_or_else(|| "main".to_string());
        (Some(active), true)
    };
    if source_auto && !cli.json {
        if let Some(ref s) = source {
            let others = provider.sources().len().saturating_sub(1);
            eprintln!(
                "{}",
                cq::style::hint(&format!(
                    "Scoped to source '{s}' ({others} other sources; --all to span, --source <name> to target)"
                ))
            );
        }
    }

    let mut scope = QueryScope::new(project, cli.session, cli.since)
        .with_source(source)
        .with_harness(harness);

    let sync_mode = if cli.reindex {
        db::SyncMode::Force
    } else if cli.no_reindex {
        db::SyncMode::Skip
    } else {
        db::SyncMode::Auto
    };

    let options = db::DbOptions { sync_mode };

    let mut sources: Vec<(String, std::path::PathBuf)> = provider
        .sources()
        .iter()
        .map(|s| (s.name.clone(), s.projects_dir.clone()))
        .collect();
    let codex_provider = CodexProvider::new()?;
    sources.push((
        "codex".to_string(),
        codex_provider.sessions_dir().to_path_buf(),
    ));

    let sync_scope =
        if cli.reindex || (scope.project.is_some() && codex_provider.sessions_dir().is_dir()) {
            cq::sync_scope::SyncScope::All
        } else if let Some(ref p) = scope.project {
            let dirs = provider.project_dirs_for_query(p);
            if dirs.is_empty() {
                cq::sync_scope::SyncScope::All
            } else {
                cq::sync_scope::SyncScope::Projects(dirs)
            }
        } else {
            cq::sync_scope::SyncScope::All
        };

    let start = std::time::Instant::now();
    let providers: Vec<Box<dyn cq::provider::TranscriptProvider>> = vec![
        Box::new(cq::claude_provider::ClaudeProvider::new()?),
        Box::new(codex_provider),
    ];
    let db_setup = db::setup_connection(&providers, &sources, &options, sync_scope)?;
    let elapsed = start.elapsed();
    if db_setup.lock_busy {
        eprintln!("index busy, using cached data (re-run with --reindex to force)");
    } else if db_setup.skipped {
        // --no-reindex: silence
    } else if db_setup.file_count > 0 {
        eprintln!(
            "Synced {} new files ({} total, {:.1}s)",
            db_setup.file_count,
            db_setup.total_files,
            elapsed.as_secs_f64()
        );
    } else {
        eprintln!(
            "Loaded {} files ({:.1}s)",
            db_setup.total_files,
            elapsed.as_secs_f64()
        );
    }

    let conn = db_setup.conn;

    // `cq sql` and `cq projects` ignore --session, so there's nothing to resolve
    if !is_sql_cmd && !is_projects_cmd {
        if let Some(session) = scope.session.take() {
            match cq::scope::resolve_session(&conn, &scope, &session) {
                Ok(id) => scope.session = Some(id),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
    }

    match cli.command {
        Command::Search {
            query,
            msg_type,
            all_matches,
        } => {
            search::run(
                &conn,
                &scope,
                &query,
                msg_type.as_deref(),
                all_matches,
                sync_mode,
                &format,
                cli.limit,
                cli.offset,
                wide,
            )?;
        }
        Command::Sessions {
            grep,
            fields,
            count_by,
            timeline,
        } => {
            let field_refs: Option<Vec<&str>> = fields
                .as_ref()
                .map(|f| f.iter().map(|s| s.as_str()).collect());
            sessions::run(
                &conn,
                &scope,
                &grep,
                field_refs.as_deref(),
                count_by.as_deref(),
                &format,
                cli.limit,
                cli.offset,
                wide,
                timeline,
            )?;
        }
        Command::Tools {
            name,
            grep,
            result_grep,
            errors,
            fields,
            count_by,
            after,
            before,
            context,
        } => {
            let field_refs: Option<Vec<&str>> = fields
                .as_ref()
                .map(|f| f.iter().map(|s| s.as_str()).collect());
            let ctx = cq::commands::ContextWindow::from_flags(after, before, context);
            tools::run(
                &conn,
                &scope,
                name.as_deref(),
                &grep,
                &result_grep,
                errors,
                field_refs.as_deref(),
                count_by.as_deref(),
                ctx,
                &format,
                cli.limit,
                cli.offset,
                wide,
            )?;
        }
        Command::Hooks {
            event,
            grep,
            count_by,
        } => {
            hooks::run(
                &conn,
                &scope,
                event.as_deref(),
                &grep,
                count_by.as_deref(),
                &format,
                cli.limit,
                cli.offset,
                wide,
            )?;
        }
        Command::Messages {
            msg_type,
            grep,
            fields,
            count_by,
            after,
            before,
            context,
        } => {
            let field_refs: Option<Vec<&str>> = fields
                .as_ref()
                .map(|f| f.iter().map(|s| s.as_str()).collect());
            let ctx = cq::commands::ContextWindow::from_flags(after, before, context);
            messages::run(
                &conn,
                &scope,
                msg_type.as_deref(),
                &grep,
                field_refs.as_deref(),
                count_by.as_deref(),
                ctx,
                &format,
                cli.limit,
                cli.offset,
                wide,
            )?;
        }
        Command::Projects { skills } => {
            projects::run(&conn, &scope, skills, &format, cli.limit, cli.offset, wide)?;
        }
        Command::Trace {
            trace_format,
            perfetto,
            open,
            port,
            from,
            to,
        } => {
            // clap's `conflicts_with` on `trace_format` already rules out
            // both being set, so only one of these two branches can apply.
            let output = match trace_format {
                Some(TraceFormat::Waterfall) => trace::TraceOutput::Waterfall,
                Some(TraceFormat::Perfetto) => trace::TraceOutput::Perfetto,
                Some(TraceFormat::FirefoxProfiler) => trace::TraceOutput::FirefoxProfiler,
                None if perfetto => trace::TraceOutput::Perfetto,
                // --open with no explicit --format needs a real target; the
                // richer/newer renderer is the implied default. See
                // `docs/specs/2026-09-14-cq-trace-open-design.md`.
                None if open => trace::TraceOutput::FirefoxProfiler,
                None => trace::TraceOutput::Waterfall,
            };
            trace::run(
                &conn,
                &scope,
                &format,
                output,
                from.as_deref(),
                to.as_deref(),
                open,
                port,
            )?;
        }
        Command::Bundle { output } => {
            let session_id = match scope.session.as_deref() {
                Some(id) => id.to_string(),
                None => {
                    eprintln!("Error: cq bundle requires --session");
                    eprintln!("Usage: cq --session <id> bundle [-o <path>]");
                    eprintln!("Hint: Run 'cq sessions' to find session IDs");
                    std::process::exit(1);
                }
            };
            let output_path =
                output.unwrap_or_else(|| PathBuf::from(format!("session-{session_id}.zip")));
            bundle::run(&conn, &provider, &scope, &session_id, &output_path)?;
        }
        Command::Sql { query } => {
            if let Err(e) = sql::run(&conn, &query, &format, wide) {
                // Display ({e}), not Debug ({e:?}): the top-level message is the
                // useful DuckDB error (with the `LINE N: ... ^` pointer). The
                // cause chain only adds "Error code 1: Unknown error code" noise,
                // and nothing in sql::run attaches .context worth surfacing. We
                // catch here only to append the timestamp hint after the error.
                eprintln!("Error: {e}");
                if let Some(hint) = sql::timestamp_error_hint(&e.to_string()) {
                    eprintln!("{}", cq::style::hint(hint));
                }
                if let Some(hint) = cq::cache::out_of_memory_hint(&e.to_string()) {
                    eprintln!("{}", cq::style::hint(&hint));
                }
                std::process::exit(1);
            }
        }
        Command::Schema { .. } | Command::PluginHook { .. } => unreachable!(),
    }

    Ok(())
}
