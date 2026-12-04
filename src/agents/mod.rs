//! Coding-agent detection for the worktree switcher / agents view.
//!
//! Coding agents (Claude Code, Codex CLI, opencode, Aider, ...) often work on
//! one repository in parallel, each in its own git worktree. This module finds,
//! for each worktree, which agent works or worked there, the session's title
//! (its first prompt), when it last wrote, and whether it still looks active.
//!
//! Detection is read-only, local and best effort: `scan::detect` reads only the
//! newest few session files of each tool and only their first `HEAD_BYTES`,
//! on the picker's worker thread (never at startup). The per-tool record
//! formats live in `parsers`; an unknown or changed format is skipped quietly.
//! A branch named like `claude/...` or `codex/...` names its agent even when no
//! session file is found.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

mod parsers;
mod scan;

pub use scan::{detect, AgentHomes};

/// A session written within this window counts as still active.
pub const ACTIVE_WINDOW: Duration = Duration::from_secs(120);

/// How many bytes of a session file are read. Titles and working directories
/// sit in the first records, so this bounds IO on multi-megabyte transcripts.
pub const HEAD_BYTES: usize = 64 * 1024;

/// Longest session title kept, in characters.
const TITLE_MAX_CHARS: usize = 160;

/// A coding agent mantis can recognise.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Agent {
    Claude,
    Codex,
    Opencode,
    Aider,
    Cursor,
    Copilot,
    Devin,
    Jules,
}

impl Agent {
    /// Short lowercase name shown in the view.
    pub fn label(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Opencode => "opencode",
            Agent::Aider => "aider",
            Agent::Cursor => "cursor",
            Agent::Copilot => "copilot",
            Agent::Devin => "devin",
            Agent::Jules => "jules",
        }
    }
}

/// The agent a branch name points at by convention (`claude/fix-x`,
/// `codex/feature`, ...), if any.
pub fn agent_from_branch(branch: &str) -> Option<Agent> {
    let (prefix, rest) = branch.split_once('/')?;
    if rest.is_empty() {
        return None;
    }
    Some(match prefix {
        "claude" => Agent::Claude,
        "codex" => Agent::Codex,
        "cursor" => Agent::Cursor,
        "copilot" => Agent::Copilot,
        "opencode" => Agent::Opencode,
        "devin" => Agent::Devin,
        "jules" => Agent::Jules,
        _ => return None,
    })
}

/// One agent detected for a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSession {
    pub agent: Agent,
    /// The session's title or first prompt, on one line.
    pub title: Option<String>,
    /// When the session last wrote. `None` for a branch-name hint.
    pub last_activity: Option<SystemTime>,
}

impl AgentSession {
    /// True when the session wrote within `ACTIVE_WINDOW` before `now`.
    pub fn is_active(&self, now: SystemTime) -> bool {
        self.last_activity
            .is_some_and(|at| now.duration_since(at).unwrap_or_default() <= ACTIVE_WINDOW)
    }

    /// "3m ago"-style age of the last activity, relative to `now`.
    pub fn age_label(&self, now: SystemTime) -> Option<String> {
        self.last_activity
            .map(|at| format_age(now.duration_since(at).unwrap_or_default()))
    }
}

/// Compact relative age: `just now`, `42s ago`, `3m ago`, `5h ago`, `2d ago`.
pub fn format_age(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    match secs {
        0..=9 => "just now".to_string(),
        10..=59 => format!("{secs}s ago"),
        60..=3599 => format!("{}m ago", secs / 60),
        3600..=86_399 => format!("{}h ago", secs / 3600),
        _ => format!("{}d ago", secs / 86_400),
    }
}

/// The first non-blank line of `text`, trimmed, with runs of whitespace
/// collapsed and cut to `TITLE_MAX_CHARS` (ending in `…` when cut).
pub fn one_line(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let mut out = String::with_capacity(line.len().min(TITLE_MAX_CHARS * 4));
    let mut chars = 0;
    for word in line.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
            chars += 1;
        }
        for c in word.chars() {
            if chars >= TITLE_MAX_CHARS {
                out.push('…');
                return Some(out);
            }
            out.push(c);
            chars += 1;
        }
    }
    Some(out)
}

/// Claude Code's project directory name for a session cwd: every character
/// that is not an ASCII letter or digit becomes `-` (`/home/u/my.app` →
/// `-home-u-my-app`).
pub fn claude_project_dir_name(cwd: &Path) -> String {
    cwd.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Index of the deepest worktree that contains `cwd` (equal to it or an
/// ancestor of it), comparing whole path components.
pub fn owning_worktree(cwd: &Path, worktrees: &[PathBuf]) -> Option<usize> {
    worktrees
        .iter()
        .enumerate()
        .filter(|(_, wt)| cwd.starts_with(wt))
        .max_by_key(|(_, wt)| wt.components().count())
        .map(|(i, _)| i)
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
