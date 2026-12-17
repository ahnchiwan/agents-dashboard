# abtop

AI agent monitor for your terminal. Like btop++, but for AI coding agents.

Supports Claude Code, Codex CLI, and OpenCode sessions.

## Language Policy

English is mandatory for all project-facing work and communication.

- Write all source code, comments, tests, fixtures, documentation, examples, configuration text, scripts, and user-facing strings in English.
- Use English for every GitHub artifact: issue titles and bodies, issue comments, pull request titles and descriptions, review comments, commit messages, branch names, release notes, changelogs, discussions, labels, milestones, and workflow or CI messages.
- Do not use non-English text in repository content or GitHub communication unless it is an exact external identifier, a required protocol value, or a direct quote needed for context.
- When quoting or preserving non-English input, add an English explanation and keep the non-English text as short as possible.
- If a contributor opens an issue, comment, or review in another language, respond in English and continue the thread in English.

## Architecture

```
src/
├── main.rs                 # Binary entry; calls abtop::run()
├── lib.rs                  # CLI flags, terminal setup, event loop, key/mouse handling, --once output
├── app.rs                  # App state, tick logic, summary generation (--once only)
├── workspace.rs            # Session Archive / New Session tab state and model catalogs
├── archive.rs              # Historical Claude/Codex session discovery (background scan)
├── launcher.rs             # tmux new-window launcher for resume/new sessions
├── chat_view.rs            # Chat history layout and scroll anchoring
├── snapshot.rs             # JSON snapshot (--json, library API)
├── setup.rs                # Quota (--setup) and permission Reply (--setup-reply) hooks
├── config.rs / theme.rs / locale.rs / demo.rs / host_info.rs
├── ui/
│   ├── mod.rs              # Layout (desktop / compact Work-Usage), mouse hit targets
│   ├── header.rs           # Top-level tab header
│   ├── quota.rs            # Claude + Codex quota panel
│   ├── sessions.rs         # Sessions table + selected-session detail (chat, timeline, file audit)
│   ├── workspace.rs        # Session Archive / New Session screens
│   └── footer.rs / help.rs / view_menu.rs
├── collector/
│   ├── mod.rs              # MultiCollector orchestration, orphan port detection
│   ├── claude.rs           # Claude Code: session discovery, transcript parsing, Reply markers
│   ├── codex.rs            # Codex CLI: session discovery via ps+lsof, JSONL parsing
│   ├── codex_identity.rs   # Codex daemon clients: session ID / tmux title ownership
│   ├── opencode.rs         # OpenCode: session discovery via ps + SQLite DB parsing
│   ├── chat_tools.rs       # Tool call/result rows for the chat history
│   ├── mcp.rs              # MCP server process detection
│   ├── process.rs          # Child process tree (ps) + open ports (lsof) + git stats
│   └── rate_limit.rs       # Rate limit file reading (~/.claude/abtop-rate-limits.json)
├── jump/                   # Terminal jump adapters (cmux, tmux, iTerm2)
└── model/
    ├── mod.rs              # Re-exports
    └── session.rs          # AgentSession, SessionStatus, RateLimitInfo,
                            # ChildProcess, OrphanPort, SubAgent
```

## Layout

The top-level tabs are **Agents Dashboard**, **Session Archive**, and **New Session** (`src/workspace.rs`, `src/ui/workspace.rs`). The Agents Dashboard tab at 100 columns or wider:

```
| Agents Dashboard | Session Archive | New Session |          <- header (1 row)
┌─ quota ──────────────────────────────────────────────┐
│ CLAUDE  5h ████ 35% 14:00     7d ██ 12% 10/26 10:00  │   <- 5 rows
│ CODEX   5h █    9%  15:00     7d ██ 14% 10/27 10:00  │
│ total 4.7M 18.3k/min                                 │
└──────────────────────────────────────────────────────┘
┌─ sessions ───────────────────────────────────────────┐
│  AI      Status    Session Name     Model   Context Tokens │
│► Claude  ◉ Working Checkout payment opus4.6     72%   1.7M │
│  Codex   ◌ Wait    Data viz         gpt5.4      18%   101k │
│──────────────────────────────────────────────────────│
│ SESSION (►sid · /path)                               │   <- selected-session detail:
│ CHAT · 8 items                                       │      chat history (default),
│ U ... / A ... / ▸ Read src/x.rs / └ 88 lines ...     │      timeline (l), file audit (f),
│ MEM 4 · 12/200 · 200 lines                           │      children / subagents
└──────────────────────────────────────────────────────┘
↑↓ select ↵ jump x kill / filter v view Tab main tabs ...   <- footer (1 row)
```

- The sessions table has one row per session (plus subagent rows in tree view, `T`). Session Name gets one third of the width otherwise available to Model.
- **quota**: Claude + Codex rate limit gauges (5h and 7d windows with reset times) plus total tokens and token rate. Quota is intentionally limited to Claude and Codex; do not add an OpenCode row unless OpenCode exposes a reliable account-level provider rate-limit source.
- `1` / `2` hide or show the quota / sessions panels. Below 100 columns the dashboard switches to a compact layout with **Work** / **Usage** tabs. Below 60x18 it shows a "terminal too small" message.
- The tab header is black on the light themes and uses the theme's title color on dark themes. The Session Archive / New Session screens use fixed accent colors.
- Archive resume uses the recorded cwd when available; otherwise it prompts for an existing absolute replacement path (`~/...` supported). The pending request keeps the original session ID and config root across background scans. `Esc` or a tab switch cancels; replacement paths are never written back to archive metadata.

## Data Sources

All read-only from local filesystem + `ps` + `lsof`. No API calls, no auth.

### 1. Claude Code session discovery: process + config-root mapping

Discovery strategy:
1. Find running `claude` processes via `ps`
2. Map PID → open files/directories via `lsof`
3. Infer Claude config roots from open paths that contain `sessions/` and `projects/`
4. Read `{config-root}/sessions/{PID}.json`, falling back to scanning session files for the matching embedded PID
5. Parse `{config-root}/projects/{encoded-path}/{sessionId}.jsonl`

Fallback config roots are still scanned: `~/.claude`, direct home profile roots matching `~/.claude-*` when they contain both `sessions/` and `projects/`, `claude_config_dirs` from `~/.config/abtop/config.toml`, abtop's own `CLAUDE_CONFIG_DIR`, and on Linux any `CLAUDE_CONFIG_DIR` read from `/proc/{pid}/environ`.

Session file format:
```json
{ "pid": 7336, "sessionId": "2f029acc-...", "cwd": "/Users/graykode/abtop", "startedAt": 1774715116826, "kind": "interactive", "entrypoint": "cli" }
```
- ~170 bytes. Created on start, deleted on exit.
- Verify PID alive with shared `ps` data containing a `claude` binary.
- Skip sessions whose PID descends from abtop's own `claude --print` summary children without hiding user-spawned non-interactive sessions.
- Skip ephemeral workers whose command line contains `--no-session-persistence` (proxy/SDK-host workers with no transcript; their subagents are counted from the parent session's transcript). They are excluded from PID discovery, `pids_per_cwd`, and session loading.

### 2. Claude Code transcript: `{config-root}/projects/{encoded-path}/{sessionId}.jsonl`
Path encoding: `/Users/foo/bar` → `-Users-foo-bar`

Key line types:

**`assistant`** (tokens, model, tools):
```json
{
  "type": "assistant",
  "timestamp": "2026-03-28T15:25:55.123Z",
  "message": {
    "model": "claude-opus-4-6",
    "stop_reason": "end_turn",
    "usage": {
      "input_tokens": 2,
      "output_tokens": 5,
      "cache_read_input_tokens": 11313,
      "cache_creation_input_tokens": 4350
    },
    "content": [
      { "type": "text", "text": "..." },
      { "type": "tool_use", "name": "Edit", "input": { "file_path": "src/main.rs", ... } }
    ]
  }
}
```

**`user`** (prompts, version):
```json
{ "type": "user", "timestamp": "...", "version": "2.1.86", "gitBranch": "main", "message": { "role": "user", "content": "..." } }
```

**`last-prompt`** (session tail marker):
```json
{ "type": "last-prompt", "lastPrompt": "...", "sessionId": "..." }
```

- **Size: 1KB–18MB**. Append-only, new line per message.
- **Reading strategy**: On first discovery, scan full file to build cumulative token totals. Then watch file size — on growth, read only new bytes appended since last read (track file offset). This gives both lifetime totals and real-time updates without re-reading.
- **Partial line handling**: new bytes may end mid-JSON-line. Buffer incomplete lines until next read.
- **File rotation**: if file shrinks (session restart), reset offset to 0 and re-scan.

### 3. Codex CLI sessions: `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`

Discovery strategy:
1. Find running `codex` processes via `ps`
2. Map PID → open `rollout-*.jsonl` file via `lsof` (or `/proc/{pid}/fd` on Linux). For shared app-server clients, match the current tmux pane title to `session_index.jsonl`, or read an explicit `codex resume <session-id>` argument when no pane title is available. On Linux, unnamed new threads can also match a unique process/thread creation interval of at most 5 seconds with equal cwd. This supports multiple sessions sharing one cwd; do not infer ownership from cwd alone.
3. Parse JSONL for `session_meta`, `token_count` (includes rate_limits), `agent_message` events
4. Detect finished sessions: scan today's directory for JSONL < 5 min old not owned by running process

Identified clients remain live regardless of transcript age, including across midnight. A shared app-server holding an old TUI rollout open does not prove its terminal client is alive. Do not resurrect closed TUI sessions from daemon file descriptors. Duplicate or truncated thread names must remain unresolved unless a unique session ID is available.

Rate limits extracted from `token_count` events:
```json
{
  "rate_limits": {
    "limit_id": "codex",
    "primary": { "used_percent": 9.0, "window_minutes": 300, "resets_at": 1774686045 },
    "secondary": { "used_percent": 14.0, "window_minutes": 10080, "resets_at": 1775186466 },
    "plan_type": "plus"
  }
}
```

### 4. OpenCode sessions: `~/.local/share/opencode/opencode.db`
- Discover running `opencode` processes via shared `ps` data.
- Read recent sessions from OpenCode's SQLite DB through `sqlite3 -readonly -json`.
- Match live PIDs to DB sessions by process cwd. OpenCode does not expose a PID/session mapping, so when multiple DB rows share one cwd, only live PIDs should be assigned and older rows should not be shown as live duplicates.
- OpenCode contributes session/token/project/port data, but not quota data. Quota remains Claude + Codex only.

### 5. Subagents: `~/.claude/projects/{path}/{sessionId}/subagents/`
- `agent-{hash}.jsonl` — same JSONL format as main transcript
- `agent-{hash}.meta.json` — `{ "agentType": "general-purpose", "description": "..." }`
- Running vs done comes from the parent transcript first (read incrementally, with the evidence sets carried across ticks and reset on rescan): a `<task-notification>` (`queue-operation` `content` or `queued_command` attachment `prompt`, `<task-id>` = subagent id) or a finished sync `tool_result` naming `agentId:` means `done`; an "Async agent launched" `tool_result` (`agentId:`) without a notification means `working`; a pending `Agent`/`Task` call keeps a recently written subagent `working`. Evidence-based `working` expires after 30 minutes without writes to the subagent transcript (`SUBAGENT_STALE_SECS`). With no evidence, a subagent transcript modified within 30 seconds (`SUBAGENT_FRESH_SECS`) is `working`.

### 6. Process tree: `ps` + `lsof`
```bash
ps -eo pid,ppid,rss,%cpu,command    # All processes
lsof -i -P -n -sTCP:LISTEN         # Open ports
```
- Build parent→children map from ppid
- Map listening PID → parent agent PID → session

### 7. Git status per project
```bash
git -C {cwd} status --porcelain     # added/modified file counts
```

### 8. Memory status
- Path: `~/.claude/projects/{encoded-path}/memory/`
- Count files in directory + lines in `MEMORY.md`

### 9. Rate limit (Claude Code)

NOT in transcript JSONL. Collected via StatusLine mechanism.

`abtop --setup` automates this: creates a script at `~/.claude/abtop-statusline.sh` that writes rate limit JSON to `~/.claude/abtop-rate-limits.json`, and registers it in `~/.claude/settings.json`.

File format read by abtop:
```json
{
  "source": "claude",
  "five_hour": { "used_percentage": 35.0, "resets_at": 1774715000 },
  "seven_day": { "used_percentage": 12.0, "resets_at": 1775320000 },
  "updated_at": 1774714400
}
```
- Rejects stale data (> 10 minutes old).
- `rate_limits` only present for Pro/Max subscribers.
- Account-level metric, shared across all sessions.
- Show "—" when not configured or data unavailable.

### 10. Other files
- `~/.claude/stats-cache.json` — daily aggregates. Only updated on `/stats`, NOT real-time.
- `~/.claude/history.jsonl` — prompt history with sessionId.

## Session Status Detection

```
● Working  = PID alive + transcript mtime < 30s ago
◌ Waiting  = PID alive + transcript mtime > 30s ago
✗ Error    = PID alive + last assistant has error content
✓ Done     = PID dead (detected via kill(pid, 0) failure)
```

**Done detection**: session files are deleted on normal exit, but may linger briefly or survive crashes. When PID is dead but file exists, show as Done and clean up on next tick.

**PID reuse risk**: verify PID is still the expected agent process (Claude, Codex, or OpenCode) by checking `ps -p {pid} -o command=`. Don't trust PID alone.

The TUI shows these as `Working` (thinking or executing), `Reply` (a question or permission prompt is waiting; see the Reply hook in the README), `Wait`, `Unknown`, and `Done`. High quota usage does not change the status; the legacy `RateLimited` variant is kept only for the JSON contract and renders as `Wait`. The current task is not shown in the table; the selected session's chat history shows what it is doing.

`--setup-reply` installs Claude's observation-only permission hooks, merges existing hook arrays, and backs up changed settings without altering StatusLine or permission rules. Codex explicit `request_permissions` calls use the same `Reply` state as questions. Codex command/file approval dialogs in tmux use the owning client's current `Action Required` title (both blink phases); clear this signal as soon as the title changes, even while an approved tool is still running. Never infer permission waits merely from a pending tool or an escalation argument. Terminal contents must not be captured for this detection.

**Known limitations** (all heuristic):
- Cannot distinguish model-thinking vs tool-executing vs rate-limit-waiting; Claude permission prompts are only detected with the optional Reply hook
- "Waiting" may be wrong if a long-running tool (cargo build, npm test) is running
- Status is best-effort, not authoritative

## Session Summary Generation

Only `--once` generates one-line session summaries via `claude --print`; the TUI and `--json` never spawn it (they call `App::tick_no_summaries`) and use cached summaries or the sanitized first prompt:
- Spawned as background process with 10s timeout
- Rejects generic/empty output; falls back to the sanitized first prompt
- Cached to `~/.cache/abtop/summaries.json` (persists across runs)
- Max 3 concurrent summary jobs, max 2 retries per session

## Context Window Calculation

Not provided in data files. Derive:
- **Window size**: hardcode by model name
  - `claude-opus-4-6` → 200,000 (default)
  - `claude-opus-4-6[1m]` → 1,000,000
  - `claude-sonnet-4-6` → 200,000
  - `claude-haiku-4-5` → 200,000
- **Current usage**: last `assistant` line's `input_tokens + cache_read_input_tokens`. `cache_creation_input_tokens` is intentionally excluded — on compaction turns the same tokens can be reported as both `cache_creation` *and* `cache_read`, and summing all three double-counts (#54). Matches Claude Code's own statusline and the Codex collector.
- **Percentage**: current_usage / window_size * 100
- **Warning**: yellow at 80%, red at 90%, ⚠ icon at 90%+

## Orphan Port Detection

Tracks child processes that have open ports. When a parent session dies but the child process remains alive and listening:
- Added to `orphan_ports` list automatically
- Exposed only in the JSON snapshot; the TUI has no ports panel and no key to kill orphan ports

## Key Bindings

The full key table is in the README (Key bindings). Key handling lives in `handle_key_press` in `src/lib.rs`; the Session Archive / New Session tabs are handled by `Workspace::handle_key` in `src/workspace.rs`. The most used keys:

| Key | Action |
|-----|--------|
| `Tab` / `Shift+Tab` | Next / previous top-level tab |
| `↑`/`↓` or `k`/`j` | Select session in list |
| `Enter` | Jump to session terminal (cmux / tmux / iTerm2); resume / create in the other tabs |
| `PgUp` / `PgDn` / `End` | Scroll the chat history |
| `x` | Kill selected session (SIGKILL) |
| `q` | Quit |
| `r` | Force refresh |

## Tech Stack

- **Rust** (2021 edition)
- **ratatui** + **crossterm** for TUI
- **serde** + **serde_json** for JSON/JSONL parsing
- **chrono** for timestamp formatting
- **dirs** for home directory resolution
- **Polling intervals** (staggered to avoid freezes):
  - Session scan + transcript tail: every 2s
  - Process tree (ps): every 2s
  - Port scan (lsof) + rate limits: every 10s (5 ticks)
  - Git status is not collected (the projects panel was removed)

## Commit Convention

```
<type>: <description>
```
Types: `feat`, `fix`, `refactor`, `docs`, `chore`

## Commands

```bash
cargo build                    # Build
cargo run                      # Run TUI
cargo run -- --once            # Print snapshot and exit
cargo run -- --setup           # Install StatusLine hook for rate limit collection
cargo run -- --setup-reply     # Install Claude permission Reply hooks without replacing StatusLine
cargo run -- --exit-on-jump    # Quit after Enter-jumping to a session terminal (for popup overlays)
cargo test                     # Tests
cargo test --test codex_tmux -- --ignored  # Local tmux integration; uses fake agents, no API
cargo clippy                   # Lint
```

## Release Process

This fork publishes no binary releases, crates, or Homebrew formulae; install it from source with `cargo install --path .`. The only workflow is `ci.yml`, which runs on pushes and pull requests to `main`. Before pushing, run the same checks locally:

```bash
cargo clippy -- -D warnings
cargo test
cargo build --release
```

**Do NOT run `cargo publish`** — the crate is not published from this fork.

## Non-Goals (v0.1)

- Gemini/Cursor support
- Cost estimation
- Remote/SSH monitoring
- Notifications/alerts

## Terminal Jump (`Enter`)

`Enter` focuses the terminal running the selected session's agent process.
The logic lives in `src/jump/` as a registry of `TerminalJumper` adapters
(one file per backend). `jumpers()` is the single ordered source of truth;
`resolve()` walks it and the first applicable adapter wins.

Each adapter returns a three-way `JumpAttempt`:
- `NotApplicable` — not this backend's terminal; try the next adapter.
- `Jumped` — focused successfully; stop.
- `Failed(msg)` — this backend owns the process but the focus command errored;
  stop and surface `"<backend>: <msg>"` in the status line.

Order (most specific first), mutually exclusive by controlling tty:

1. **cmux** (`jump/cmux.rs`) — reads `CMUX_WORKSPACE_ID` (a UUID cmux exports
   into every surface, inherited by the agent) from the process environment via
   `ps eww`, then `cmux select-workspace --workspace <uuid>`.
2. **tmux** (`jump/tmux.rs`) — only when abtop itself runs inside tmux (`$TMUX`).
   Maps PID → pane via `tmux list-panes -a -F '#{pane_pid} #{session_name}:#{window_index}.#{pane_index}'`
   + process-tree descent, then `switch-client` / `select-window` / `select-pane`.
   PID in no pane → `NotApplicable` (lets another backend try).
3. **iTerm2** (`jump/iterm2.rs`) — resolves the PID's controlling tty (`ps -o tty=`),
   then AppleScript selects the session whose `tty` matches and brings its
   window/app to the front. First call triggers a one-time macOS Automation
   permission prompt; until granted, `osascript` exits non-zero → `Failed`.

`--json-stream` also accepts `jump <pid>` lines on stdin (parsed by `parse_stream_command` in `lib.rs`).
The pid must be a session pid of the stream's own `App`; the stream loop then calls
`jump::select_pane_for_pid` (`jump/tmux.rs`), which works without `$TMUX` and only runs
`select-window` / `select-pane` (no `switch-client`). Nothing is written to stdout and
failures are silent; stdin EOF does not stop the stream.

Parsing/registry logic is unit-tested in `jump/mod.rs`; the thin `ps`/`osascript`/
`tmux` I/O wrappers are verified manually.

## Privacy

abtop reads transcripts, prompts, tool inputs, and memory files. These may contain secrets.
- **`--once` output**: redact file contents from tool_use inputs. Show tool name + file path only, not content.
- **TUI mode**: show tool name + first arg (file path), never show file contents or prompt text in session list.
- **No network**: abtop never sends data anywhere. All local reads.
- **Exception**: `--once` summary generation calls `claude --print` locally (no network by abtop itself, but claude may use its API).

## Gotchas

- **Transcript size**: 1KB–18MB. On first load, full scan for totals. After that, track file offset and read only new bytes. Buffer partial lines.
- **Session file deletion**: files disappear when Claude exits. Handle `NotFound` between scan and read.
- **stats-cache.json is stale**: only updated on `/stats` command. Don't use for live data.
- **Context window not in data**: must hardcode per model. Will break if Anthropic/OpenAI add new models.
- **Rate limit is account-level**: shared across all sessions. Don't show per-session.
- **Path encoding**: `/Users/foo/bar` → `-Users-foo-bar`. Used for transcript directory names.
- **Path encoding collision**: `-Users-foo-bar-baz` could be `/Users/foo/bar-baz` or `/Users/foo-bar/baz`. Use session JSON's `cwd` as source of truth.
- **lsof can be slow**: on macOS with many open files. Cache results, poll every 10s.
- **Child process tree**: `pgrep -P` only gets direct children. Build full tree from `ps -eo ppid`.
- **Port detection race**: a port can close between lsof and display. Show stale data gracefully.
- **Subagent directory may not exist**: only created when Agent tool is used. Check existence before scanning.
- **Undocumented internals**: all data sources are Claude Code/Codex implementation details, not stable APIs. Schema may change without notice. Defensive parsing with `serde(default)` everywhere.
- **Terminal size**: minimum 60x18. Below 100 columns the compact Work / Usage layout is used.
- **PID reuse in port cache**: invalidate cached ports when the set of tracked PIDs changes.
- **Rate limit staleness**: reject rate limit data older than 10 minutes.
- **`/clear` + multi-PID same cwd**: after `/clear`, Claude Code mints a new `sessionId` + `.jsonl` without rewriting `sessions/{PID}.json`. abtop overrides the stale sid by picking the newest transcript in the project dir, but this heuristic can't disambiguate ownership when two live `claude` PIDs share a cwd — so the override is disabled in that case and both sessions keep their original sid until exit. Use separate worktrees if live tracking is needed on both simultaneously.
