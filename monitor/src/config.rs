//! User settings in `%APPDATA%\agents-monitor\config.toml`. The file holds
//! machine-specific values (the SSH host); nothing here is committed.

use serde::Deserialize;
use std::path::PathBuf;

pub const EXAMPLE: &str = r#"# agents-monitor settings.
# SSH host (an alias from your ssh config) where agents-dashboard runs.
host = ""

# How to start ssh: "wsl" runs `wsl.exe -e ssh` and uses the SSH keys and
# config of your default WSL distribution; "ssh" runs the Windows ssh.exe.
launcher = "wsl"

# Command run on the host. Use a full path if agents-dashboard is not on the
# PATH of non-interactive SSH sessions.
remote_command = "agents-dashboard --json-stream"
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Launcher {
    #[default]
    Wsl,
    Ssh,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub host: String,
    pub launcher: Launcher,
    pub remote_command: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: String::new(),
            launcher: Launcher::Wsl,
            remote_command: "agents-dashboard --json-stream".into(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// Program and arguments that stream snapshots to stdout.
    pub fn command(&self) -> Vec<String> {
        let ssh = [
            "ssh",
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=10",
            "-o",
            "ServerAliveInterval=15",
            "-o",
            "ServerAliveCountMax=2",
        ];
        let mut argv: Vec<String> = match self.launcher {
            Launcher::Wsl => ["wsl.exe", "-e"].iter().map(|s| s.to_string()).collect(),
            Launcher::Ssh => Vec::new(),
        };
        argv.extend(ssh.iter().map(|s| s.to_string()));
        argv.push(self.host.clone());
        argv.push(self.remote_command.clone());
        argv
    }
}

pub fn path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|dir| dir.join("agents-monitor").join("config.toml"))
}

/// Load the settings, writing the commented example first if the file does
/// not exist. Errors are messages for the window.
pub fn load() -> Result<Config, String> {
    let path = path().ok_or("cannot find the user settings folder")?;
    if !path.exists() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&path, EXAMPLE).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let cfg = Config::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if cfg.host.trim().is_empty() {
        return Err(format!("set `host` in {}", path.display()));
    }
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_parses_with_an_empty_host() {
        let cfg = Config::parse(EXAMPLE).unwrap();
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn wsl_command_runs_ssh_inside_wsl() {
        let cfg = Config::parse("host = \"devbox\"").unwrap();
        let argv = cfg.command();
        assert_eq!(&argv[..3], ["wsl.exe", "-e", "ssh"]);
        assert!(argv.iter().any(|a| a == "BatchMode=yes"));
        assert_eq!(
            argv[argv.len() - 2..],
            ["devbox", "agents-dashboard --json-stream"]
        );
    }

    #[test]
    fn ssh_launcher_and_remote_command_override() {
        let cfg = Config::parse(
            "host = \"devbox\"\nlauncher = \"ssh\"\nremote_command = \"~/bin/agents-dashboard --json-stream --interval 1000\"",
        )
        .unwrap();
        let argv = cfg.command();
        assert_eq!(argv[0], "ssh");
        assert_eq!(
            argv.last().unwrap(),
            "~/bin/agents-dashboard --json-stream --interval 1000"
        );
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(Config::parse("hots = \"typo\"").is_err());
    }
}
