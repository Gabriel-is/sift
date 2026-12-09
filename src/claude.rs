//! "Ask Claude about this": opens a Claude session already told what you're
//! looking at. With Claude Code installed (`claude` on PATH) it starts in a
//! terminal in that folder, where Claude can look at the files itself;
//! otherwise claude.ai opens with the question filled in.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;

use crate::entries::{self, Entry};

/// The question, in one line (it travels through a command line or a URL).
pub fn prompt(paths: &[PathBuf], context: Option<&str>) -> String {
    let mut parts = Vec::new();
    match paths {
        [] => {}
        [p] => {
            let what = match Entry::from_path(p) {
                Ok(e) if e.is_dir => format!("a folder with {} items", std::fs::read_dir(p).map(|r| r.count()).unwrap_or(0)),
                Ok(e) => format!("a {} of {}, modified {}", entries::type_label(&e), entries::human_size(e.size), entries::human_time(e.modified)),
                Err(_) => "something I can't open".into(),
            };
            parts.push(format!("I'm looking at {} in my file explorer: {what}.", p.display()));
        }
        many => {
            let list: Vec<String> = many.iter().take(12).map(|p| p.display().to_string()).collect();
            parts.push(format!("I'm looking at these {} items in my file explorer: {}{}.", many.len(), list.join("; "), if many.len() > 12 { "; ..." } else { "" }));
        }
    }
    if let Some(c) = context {
        parts.push(c.to_string());
    }
    parts.push(if paths.len() == 1 { "What is it, what uses it, and is it safe to delete or move?".into() } else { "What are they, and is it safe to delete or move them?".to_string() });
    parts.join(" ").replace(['"', '\n', '\r'], " ")
}

/// Claude Code's command, if it's installed.
pub fn claude_cli() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(h) = dirs::home_dir() {
        dirs.push(h.join(".local").join("bin"));
        dirs.push(h.join(".claude").join("local"));
    }
    dirs.iter().flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

pub fn web_url(prompt: &str) -> String {
    format!("https://claude.ai/new?q={}", crate::feedback::urlencode(prompt))
}

/// Open a Claude session about `paths`. Returns what was opened, for a toast.
pub fn ask(paths: &[PathBuf], context: Option<&str>) -> Result<&'static str> {
    let q = prompt(paths, context);
    let dir: PathBuf = match paths.first() {
        Some(p) if p.is_dir() && paths.len() == 1 => p.clone(),
        Some(p) => p.parent().map(Path::to_path_buf).unwrap_or_else(|| p.clone()),
        None => dirs::home_dir().unwrap_or_default(),
    };
    if let Some(cli) = claude_cli() {
        if run_in_terminal(&cli, &dir, &q).is_ok() {
            return Ok("Claude Code");
        }
    }
    crate::shell::open(Path::new(&web_url(&q)))?;
    Ok("claude.ai")
}

fn run_in_terminal(cli: &Path, dir: &Path, prompt: &str) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x10;
        let cmdline = format!("\"{}\" \"{}\"", cli.display(), prompt);
        if Command::new("wt.exe").arg("-d").arg(dir).arg("cmd").arg("/k").raw_arg(&cmdline).spawn().is_ok() {
            return Ok(());
        }
        Command::new("cmd.exe").arg("/k").raw_arg(&cmdline).current_dir(dir).creation_flags(CREATE_NEW_CONSOLE).spawn()?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let script = format!("'{}' '{}'; exec $SHELL", cli.display(), prompt.replace('\'', " "));
        for (prog, args) in [
            ("x-terminal-emulator", vec!["-e".to_string(), "sh".into(), "-c".into(), script.clone()]),
            ("gnome-terminal", vec!["--".to_string(), "sh".into(), "-c".into(), script.clone()]),
            ("konsole", vec!["-e".to_string(), "sh".into(), "-c".into(), script.clone()]),
            ("xterm", vec!["-e".to_string(), "sh".into(), "-c".into(), script.clone()]),
        ] {
            if Command::new(prog).args(&args).current_dir(dir).spawn().is_ok() {
                return Ok(());
            }
        }
        anyhow::bail!("no terminal found")
    }
}

/// The command that adds trees' MCP server to Claude Code.
pub fn mcp_add_command() -> String {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "trees".into());
    format!("claude mcp add trees -- \"{exe}\" --mcp")
}

/// The same server for any other MCP client (Claude Desktop's
/// claude_desktop_config.json and most others read this shape).
pub fn mcp_config_json() -> String {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "trees".into());
    serde_json::to_string_pretty(&serde_json::json!({"mcpServers": {"trees": {"command": exe, "args": ["--mcp"]}}})).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_is_one_line_and_says_what_it_is() {
        let d = std::env::temp_dir().join(format!("trees-ask-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // Windows forbids `"` in file names; there the prompt still has to survive quotes in the note.
        let f = d.join(if cfg!(windows) { "weird 'thing'.bin" } else { "weird \"thing\".bin" });
        std::fs::write(&f, vec![0u8; 3000]).unwrap();
        let q = prompt(std::slice::from_ref(&f), Some("trees lists it as a \"likely\" duplicate."));
        assert!(!q.contains('"') && !q.contains('\n'));
        assert!(q.contains("weird") && q.contains("duplicate") && q.contains("safe to delete"));
        assert!(web_url(&q).starts_with("https://claude.ai/new?q=I%27m%20looking"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn mcp_config_names_the_exe() {
        let j: serde_json::Value = serde_json::from_str(&mcp_config_json()).unwrap();
        assert_eq!(j["mcpServers"]["trees"]["args"][0], "--mcp");
        assert!(!j["mcpServers"]["trees"]["command"].as_str().unwrap().is_empty());
        assert!(mcp_add_command().ends_with("--mcp"));
    }
}
