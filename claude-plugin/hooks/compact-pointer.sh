#!/usr/bin/env bash
# SessionStart:compact hook. Whatever it prints is added to the compacted
# conversation: the cq commands that search this session's transcript. It never
# runs cq itself. Bash builtins only, and bash 3.2 compatible.

command -v cq >/dev/null 2>&1 || exit 0

input=''
IFS= read -r -d '' input

# Sets $value to the string field $1 of the hook's stdin JSON, or ''.
field() {
  local pattern="\"$1\"[[:space:]]*:[[:space:]]*\"([^\"]*)\""
  value=''
  if [[ $input =~ $pattern ]]; then
    value=${BASH_REMATCH[1]}
  fi
}

field source
[[ $value == compact ]] || exit 0

field session_id
uuid='^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
[[ $value =~ $uuid ]] || exit 0
session=$value

# agent_id goes into SQL, so anything unexpected counts as no agent_id.
field agent_id
safe='^[A-Za-z0-9_-]+$'
agent=''
if [[ $value =~ $safe ]]; then
  agent=$value
fi

printf '%s\n' \
  "This conversation was just compacted. What the summary dropped is still in the transcript; search it with cq instead of guessing or asking the user:"

# tool_results holds command output. A row there can be a whole file, so its
# limit is small.
lane="session_id = '$session'"
[[ -z $agent ]] || lane="$lane AND agent_id = '$agent'"
results="cq sql \"SELECT timestamp, content FROM tool_results WHERE $lane AND content ILIKE '%<word>%' ORDER BY timestamp DESC LIMIT 5\""

if [[ -z $agent ]]; then
  printf '  cq %s --session %s --all --grep "<word>"\n' \
    messages "$session" \
    tools "$session"
else
  order="ORDER BY timestamp DESC LIMIT 20"
  printf '  cq sql "SELECT timestamp, type, text FROM messages WHERE %s AND text ILIKE '\''%%<word>%%'\'' %s"\n' \
    "$lane" "$order"
  printf '  cq sql "SELECT timestamp, name, input FROM tool_calls WHERE %s AND CAST(input AS VARCHAR) ILIKE '\''%%<word>%%'\'' %s"\n' \
    "$lane" "$order"
fi
printf '  %s\n' "$results"

printf '%s\n' "Run cq in the background: indexing new transcripts first can take minutes."
