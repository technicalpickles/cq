//! The `SessionStart:compact` hook in `claude-plugin/` prints `cq` commands for
//! Claude to run, so the tests run the hook the way hooks.json declares it and
//! then run what it printed against the built binary.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

const SESSION: &str = "1f8bb6ae-7bad-4acf-89ff-e53574d95617";
const OTHER_SESSION: &str = "2a9cc7bf-8cbe-4bd0-9a00-f64685ea6728";
const CWD_SESSION: &str = "3b0dd8c0-9dcf-4ce1-ab11-07576796f839";
const AGENT: &str = "af2a4ef6ce4c1d27b";
const OTHER_AGENT: &str = "bbbbbbbbbbbbbbbbb";

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn hooks_json() -> serde_json::Value {
    let path = repo().join("claude-plugin/hooks/hooks.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A PATH dir holding only what the hook may use: bash, and optionally cq.
fn bin_dir(with_cq: bool) -> TempDir {
    let dir = TempDir::new().unwrap();
    symlink("/bin/bash", dir.path().join("bash")).unwrap();
    if with_cq {
        symlink(env!("CARGO_BIN_EXE_cq"), dir.path().join("cq")).unwrap();
    }
    dir
}

fn stdin_json(session_id: Option<&str>, agent_id: Option<&str>, source: &str) -> String {
    let mut input = serde_json::json!({
        "transcript_path": "/x.jsonl",
        "cwd": "/x",
        "hook_event_name": "SessionStart",
        "source": source,
    });
    if let Some(id) = session_id {
        input["session_id"] = id.into();
    }
    if let Some(id) = agent_id {
        input["agent_id"] = id.into();
        input["agent_type"] = "general-purpose".into();
    }
    input.to_string()
}

/// Run the command from hooks.json with the plugin copied under a path that
/// has a space in it, so an unquoted `${CLAUDE_PLUGIN_ROOT}` fails.
fn run_hook(stdin: &str, with_cq: bool) -> Output {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("plugin root");
    std::fs::create_dir_all(root.join("hooks")).unwrap();
    std::fs::copy(
        repo().join("claude-plugin/hooks/compact-pointer.sh"),
        root.join("hooks/compact-pointer.sh"),
    )
    .unwrap();

    let command = hooks_json()["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .to_string();
    let bin = bin_dir(with_cq);
    let mut child = Command::new("/bin/sh")
        .args(["-c", &command])
        .env("PATH", bin.path())
        .env("CLAUDE_PLUGIN_ROOT", &root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), stdin.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

fn hook_stdout(stdin: &str, with_cq: bool) -> String {
    let out = run_hook(stdin, with_cq);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "hook failed: {stderr}");
    assert!(stderr.is_empty(), "hook wrote to stderr: {stderr}");
    String::from_utf8(out.stdout).unwrap()
}

fn printed_commands(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("cq "))
        .map(str::to_string)
        .collect()
}

struct Transcripts {
    projects: TempDir,
    codex_sessions: TempDir,
    cache: TempDir,
    cwd: TempDir,
}

/// One user text, one Bash call and its output, all carrying `Quokka` and `tag`.
fn lane(session: &str, agent: Option<&str>, tag: &str) -> String {
    let record = |uuid: &str, kind: &str, message: serde_json::Value| {
        let mut record = serde_json::json!({
            "type": kind,
            "uuid": format!("{tag}-{uuid}"),
            "parentUuid": null,
            "timestamp": "2026-09-10T12:00:00.000Z",
            "sessionId": session,
            "cwd": "/Users/test/myproject",
            "message": message,
        });
        if let Some(agent) = agent {
            record["isSidechain"] = true.into();
            record["agentId"] = agent.into();
        }
        format!("{record}\n")
    };
    let text = record(
        "u",
        "user",
        serde_json::json!({"role": "user", "content": format!("Quokka {tag}-text")}),
    );
    let call = record(
        "a",
        "assistant",
        serde_json::json!({"role": "assistant", "content": [{
            "type": "tool_use",
            "id": format!("toolu_{tag}"),
            "name": "Bash",
            "input": {"command": format!("echo Quokka {tag}-tool")},
        }]}),
    );
    let result = record(
        "r",
        "user",
        serde_json::json!({"role": "user", "content": [{
            "type": "tool_result",
            "tool_use_id": format!("toolu_{tag}"),
            "content": format!("Quokka {tag}-output"),
        }]}),
    );
    text + &call + &result
}

/// The session under test (a main lane and two subagent lanes) plus two
/// unrelated sessions, all matching the same word. One of those belongs to the
/// project the commands run from, so cq would scope to it without `--all`.
fn transcripts() -> Transcripts {
    let projects = TempDir::new().unwrap();
    let project = projects.path().join("-Users-test-myproject");
    let subagents = project.join(SESSION).join("subagents");
    std::fs::create_dir_all(&subagents).unwrap();
    let write = |path: PathBuf, body: String| std::fs::write(path, body).unwrap();
    write(
        project.join(format!("{SESSION}.jsonl")),
        lane(SESSION, None, "mainlane"),
    );
    write(
        project.join(format!("{OTHER_SESSION}.jsonl")),
        lane(OTHER_SESSION, None, "elsewhere"),
    );
    let cwd = TempDir::new().unwrap();
    let cwd_project = projects
        .path()
        .join(cwd.path().to_str().unwrap().replace(['/', '.'], "-"));
    std::fs::create_dir_all(&cwd_project).unwrap();
    write(
        cwd_project.join(format!("{CWD_SESSION}.jsonl")),
        lane(CWD_SESSION, None, "elsewhere-cwd"),
    );
    for (agent, tag) in [(AGENT, "sublane"), (OTHER_AGENT, "sibling")] {
        write(
            subagents.join(format!("agent-{agent}.jsonl")),
            lane(SESSION, Some(agent), tag),
        );
    }
    Transcripts {
        projects,
        codex_sessions: TempDir::new().unwrap(),
        cache: TempDir::new().unwrap(),
        cwd,
    }
}

/// Run one printed line through the shell, as the agent would.
fn run_printed(line: &str, env: &Transcripts) -> String {
    let bin = Path::new(env!("CARGO_BIN_EXE_cq")).parent().unwrap();
    let path = std::env::join_paths(
        std::iter::once(bin.to_path_buf())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let out = Command::new("/bin/sh")
        .args(["-c", line])
        // Another project's directory: the commands must not depend on cwd.
        .current_dir(env.cwd.path())
        .env("PWD", env.cwd.path())
        .env("PATH", path)
        .env("CQ_PROJECTS_DIR", env.projects.path())
        .env("CQ_CACHE_DIR", env.cache.path())
        .env("CQ_CODEX_SESSIONS_DIR", env.codex_sessions.path())
        .env(
            "CQ_DUCKDB_EXTENSION_DIR",
            repo().join("target/test-duckdb-extensions"),
        )
        .env("CENV_BASE", env.cache.path().join("no-such-cenv-base"))
        .env("NO_COLOR", "1")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .env_remove("CQ_DUCKDB_THREADS")
        .env_remove("CQ_DUCKDB_MEMORY_LIMIT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "`{line}` failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn hook_is_registered_for_compaction_only() {
    let hooks = hooks_json();
    let entries = hooks["hooks"]["SessionStart"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["matcher"], "compact");
}

#[test]
fn main_commands_find_what_the_session_said_ran_and_got_back() {
    let out = hook_stdout(&stdin_json(Some(SESSION), None, "compact"), true);
    let commands = printed_commands(&out);
    assert_eq!(commands.len(), 3, "{out}");

    let env = transcripts();
    for (command, kind) in commands.iter().zip(["text", "tool", "output"]) {
        let found = run_printed(&command.replace("<word>", "quokka"), &env);
        assert!(
            found.contains(&format!("mainlane-{kind}")),
            "{command}\n{found}"
        );
        assert!(!found.contains("elsewhere"), "{command}\n{found}");
        // As printed, placeholder and all: it has to parse.
        run_printed(command, &env);
    }
}

#[test]
fn subagent_commands_return_only_that_subagent() {
    let out = hook_stdout(&stdin_json(Some(SESSION), Some(AGENT), "compact"), true);
    let commands = printed_commands(&out);
    assert_eq!(commands.len(), 3, "{out}");

    let env = transcripts();
    for (command, kind) in commands.iter().zip(["text", "tool", "output"]) {
        let found = run_printed(&command.replace("<word>", "quokka"), &env);
        assert!(
            found.contains(&format!("sublane-{kind}")),
            "{command}\n{found}"
        );
        for other in ["mainlane", "sibling", "elsewhere"] {
            assert!(!found.contains(other), "{command}\n{found}");
        }
        run_printed(command, &env);
    }
}

#[test]
fn an_agent_id_unsafe_for_sql_is_ignored() {
    let out = hook_stdout(
        &stdin_json(Some(SESSION), Some("x' OR '1'='1"), "compact"),
        true,
    );
    assert_eq!(
        out,
        hook_stdout(&stdin_json(Some(SESSION), None, "compact"), true)
    );
}

#[test]
fn silent_without_cq_on_path() {
    assert_eq!(
        hook_stdout(&stdin_json(Some(SESSION), None, "compact"), false),
        ""
    );
}

#[test]
fn silent_without_a_usable_session_id() {
    for session_id in [None, Some(""), Some("not-a-uuid; rm -rf x")] {
        let out = hook_stdout(&stdin_json(session_id, None, "compact"), true);
        assert_eq!(out, "", "{session_id:?}");
    }
}

#[test]
fn silent_for_other_session_start_sources() {
    for source in ["startup", "resume", "clear"] {
        let out = hook_stdout(&stdin_json(Some(SESSION), None, source), true);
        assert_eq!(out, "", "{source}");
    }
}
