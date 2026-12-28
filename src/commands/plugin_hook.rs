//! `cq plugin-hook <event>`: the logic behind the hooks in `claude-plugin/`.
//! A hook never fails the session, so input it doesn't handle prints nothing.

use std::io::Write;

use crate::scope::validate_session_id;

#[derive(serde::Deserialize)]
struct SessionStart {
    source: Source,
    session_id: String,
    agent_id: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Source {
    Compact,
    #[serde(other)]
    Other,
}

/// After a compaction, print the cq commands that search what the summary
/// dropped. Never opens the cache or reads a transcript.
pub fn session_start() {
    let Ok(input) = serde_json::from_reader::<_, SessionStart>(std::io::stdin().lock()) else {
        return;
    };
    if let Some(text) = compaction_pointer(&input) {
        // A closed pipe is not worth reporting from a hook.
        let _ = std::io::stdout().write_all(text.as_bytes());
    }
}

fn compaction_pointer(input: &SessionStart) -> Option<String> {
    if !matches!(input.source, Source::Compact) {
        return None;
    }
    let session = input.session_id.as_str();
    validate_session_id(session).ok()?;
    // agent_id goes into SQL, so anything unexpected counts as no agent_id.
    let agent = input.agent_id.as_deref().filter(|id| {
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    });

    let mut lane = format!("session_id = '{session}'");
    if let Some(agent) = agent {
        lane.push_str(&format!(" AND agent_id = '{agent}'"));
    }
    let sql = |columns: &str, view: &str, searched: &str, limit: u32| {
        format!(
            "  cq sql \"SELECT {columns} FROM {view} WHERE {lane} AND {searched} ILIKE '%<word>%' ORDER BY timestamp DESC LIMIT {limit}\"\n"
        )
    };

    let mut out = String::from(
        "This conversation was just compacted. What the summary dropped is still in the transcript; search it with cq instead of guessing or asking the user:\n",
    );
    if agent.is_none() {
        for command in ["messages", "tools"] {
            out.push_str(&format!(
                "  cq {command} --session {session} --all --grep \"<word>\"\n"
            ));
        }
    } else {
        out.push_str(&sql("timestamp, type, text", "messages", "text", 20));
        out.push_str(&sql(
            "timestamp, name, input",
            "tool_calls",
            "CAST(input AS VARCHAR)",
            20,
        ));
    }
    // tool_results holds command output. A row there can be a whole file, so
    // its limit is small.
    out.push_str(&sql("timestamp, content", "tool_results", "content", 5));
    out.push_str("Run cq in the background: indexing new transcripts first can take minutes.\n");
    Some(out)
}
