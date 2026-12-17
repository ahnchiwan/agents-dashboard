# agents-monitor

A small Windows window that shows the sessions of an `agents-dashboard` running on another machine (for example a Linux server). It keeps one SSH connection open, so there are no ports to open and no tokens: access is whatever your SSH key already allows.

It shows what the dashboard's session table shows, as cards, and colors a card when a session needs you. It is read-only; the only action is clicking a card to jump to that session's tmux window.

## What you see

- **Top bar**: the connection state, the Claude and Codex quota as remaining percent (5h and week) with the 5h reset time, a light/dark toggle, and an "Always on top" switch.
  Quota values are green above 50% left, orange from 21% to 50%, and bold red at 20% or less.
- **One card per session**, ordered Reply, Working, Wait. Two cards per row when the window is wide enough:
  ```text
  [ Working ] Refactor parser
  Opus 5.5 | high - claude
  CONTEXT 184k / 1.0M  18%
  AGENTS 1 running, 2 done
    └ Find call sites
  ```
  The `└` lines list running subagents (up to five).
- **Card colors**: a Working card is green. A card stays red while its session waits for your reply (`Reply`). When a session goes from Working to Wait, its card turns yellow until you click it (or the session starts working again).
- **Tray icon** whose color follows the most urgent state (red Reply, green Working, yellow Wait, grey when disconnected). Closing the window hides it to the tray; use the tray menu's **Quit** to exit.
- **Click a card** to switch the tmux session that runs that agent to its window and pane. This needs a server with the `jump` command (see below) and a terminal attached to that tmux session. The terminal window itself is not brought to the front.

## Requirements

- Windows 10 or 11.
- On the server: `agents-dashboard` built from this repository with `--json-stream` and the `jump` command (see the main README), reachable by SSH with key authentication (no password prompt).
- On Windows, to build: [Rust](https://rustup.rs) (stable, MSVC toolchain) and the Visual Studio Build Tools with the "Desktop development with C++" workload.
- An SSH client. Either of:
  - your WSL distribution's `ssh`, reusing the keys and `~/.ssh/config` you already use in WSL (the default), or
  - the Windows OpenSSH client (`ssh.exe`).

## Build

From a Windows terminal, in this directory:

```powershell
cargo build --release
```

The program is `target\release\agents-monitor.exe`. It is a standalone crate and is not part of the root workspace build.

## Configure

On first start the app writes an example file to `%APPDATA%\agents-monitor\config.toml` and asks you to fill in `host`:

```toml
# SSH host (an alias from your ssh config) where agents-dashboard runs.
host = "my-server"

# "wsl" runs `wsl.exe -e ssh` (WSL's keys and ssh config); "ssh" runs Windows ssh.exe.
launcher = "wsl"

# Command run on the host. Use a full path if agents-dashboard is not on the
# PATH of non-interactive SSH sessions.
remote_command = "agents-dashboard --json-stream"
```

Check the connection first from the same shell you chose as `launcher`, for example `wsl ssh my-server agents-dashboard --json-stream`: it should print one long JSON line every two seconds. If it asks for a password or a host key, fix that first; the app runs ssh without prompting (`BatchMode`).

The theme and the "Always on top" switch are remembered between runs. The settings file is local to your machine and is never part of the repository.

## Start with Windows

There is no installer. To start the app at sign-in, press `Win+R`, run `shell:startup`, and put a shortcut to `agents-monitor.exe` in the folder that opens. Remove the shortcut to turn it off.

## Notes and limits

- The app only reads the dashboard's data. Status is the dashboard's own heuristic (see the main README), so a long-running tool can look like Wait.
- Reconnection is automatic, with a growing delay up to 30 seconds. The app stops its ssh process on exit.
- There is no single-instance check: starting it twice opens two windows and two connections.
- Attention is shown only by the card colors and the tray icon; the app opens no popups.
- Fonts (CaskaydiaMono Nerd Font, Noto Sans Mono CJK KR subsets) are embedded; see `fonts/README.md` for the sources and licenses.
