//! Finds agent session files and matches them to worktrees.
//!
//! `detect` runs on the worktree picker's worker thread. Per tool it lists only
//! the directories that can hold sessions for these worktrees (Claude Code
//! keeps one directory per cwd) or the newest few files overall (Codex CLI and
//! opencode store by date or project id), reads the first `HEAD_BYTES` of the
//! newest files (and, for Claude Code, the last `HEAD_BYTES` too, for the
//! latest cwd), and assigns each session to the deepest worktree containing
//! its cwd. Paths are canonicalised before comparing. Errors (a missing
//! directory, an unreadable file, an unknown format) only drop that source.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::parsers::{
    last_cwd, parse_aider, parse_claude, parse_codex, parse_opencode, subagent_description,
    ParsedSession,
};
use super::{
    agent_from_branch, claude_project_dir_name, owning_worktree, Agent, AgentSession, HEAD_BYTES,
};

/// Newest Claude Code transcripts (sessions and subagents) read per project
/// directory.
const CLAUDE_PER_PROJECT: usize = 12;
/// Newest Codex CLI rollouts read in total (they are not grouped by project).
const CODEX_NEWEST: usize = 24;
/// Newest opencode session files read in total.
const OPENCODE_NEWEST: usize = 24;

/// Where each tool keeps its sessions. A `None` source is skipped.
#[derive(Debug, Clone, Default)]
pub struct AgentHomes {
    /// `<claude config>/projects`.
    pub claude_projects: Option<PathBuf>,
    /// `<codex home>/sessions`.
    pub codex_sessions: Option<PathBuf>,
    /// `<opencode data>/storage/session`.
    pub opencode_sessions: Option<PathBuf>,
}

impl AgentHomes {
    /// Resolves the session stores from the environment: `CLAUDE_CONFIG_DIR`
    /// (else `~/.claude`), `CODEX_HOME` (else `~/.codex`) and
    /// `XDG_DATA_HOME/opencode` (else `~/.local/share/opencode`). Under a test
    /// harness nothing is resolved, so tests never read a developer's sessions.
    pub fn from_env() -> Self {
        if crate::user_dirs::running_under_test_harness() {
            return Self::default();
        }
        let home = crate::user_dirs::home_dir();
        let env_dir = |var: &str| {
            std::env::var_os(var)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let claude =
            env_dir("CLAUDE_CONFIG_DIR").or_else(|| home.as_ref().map(|h| h.join(".claude")));
        let codex = env_dir("CODEX_HOME").or_else(|| home.as_ref().map(|h| h.join(".codex")));
        let data =
            env_dir("XDG_DATA_HOME").or_else(|| home.as_ref().map(|h| h.join(".local/share")));
        Self {
            claude_projects: claude.map(|d| d.join("projects")),
            codex_sessions: codex.map(|d| d.join("sessions")),
            opencode_sessions: data.map(|d| d.join("opencode/storage/session")),
        }
    }
}

/// Detects agents for each worktree `(path, branch)`. The result has one entry
/// per worktree: at most one session per agent (the newest), newest first,
/// followed by branch-name hints for agents without a session.
pub fn detect(
    worktrees: &[(PathBuf, Option<String>)],
    homes: &AgentHomes,
) -> Vec<Vec<AgentSession>> {
    let paths: Vec<PathBuf> = worktrees.iter().map(|(p, _)| canonical(p)).collect();
    let mut found: Vec<Vec<AgentSession>> = vec![Vec::new(); paths.len()];
    let mut add = |cwd: &Path, agent: Agent, parsed: ParsedSession, mtime: SystemTime| {
        let Some(index) = owning_worktree(&canonical(cwd), &paths) else {
            return;
        };
        let last_activity = parsed
            .updated_ms
            .map(|ms| UNIX_EPOCH + Duration::from_millis(ms))
            .unwrap_or(mtime);
        found[index].push(AgentSession {
            agent,
            title: parsed.title,
            last_activity: Some(last_activity),
        });
    };

    if let Some(dir) = &homes.claude_projects {
        scan_claude(dir, &paths, &mut add);
    }
    if let Some(dir) = &homes.codex_sessions {
        for (file, mtime) in newest_codex_rollouts(dir, CODEX_NEWEST) {
            if let Some(parsed) = read_head(&file).as_deref().and_then(parse_codex) {
                if let Some(cwd) = parsed.cwd.clone() {
                    add(Path::new(&cwd), Agent::Codex, parsed, mtime);
                }
            }
        }
    }
    if let Some(dir) = &homes.opencode_sessions {
        let mut files = Vec::new();
        collect_files(dir, "json", 2, &mut files);
        for (file, mtime) in newest(files, OPENCODE_NEWEST) {
            if let Some(parsed) = read_head(&file).as_deref().and_then(parse_opencode) {
                if let Some(cwd) = parsed.cwd.clone() {
                    add(Path::new(&cwd), Agent::Opencode, parsed, mtime);
                }
            }
        }
    }
    for path in &paths {
        let history = path.join(".aider.chat.history.md");
        if let Some(mtime) = modified(&history) {
            let title = read_head(&history).as_deref().and_then(parse_aider);
            let parsed = ParsedSession {
                title,
                ..ParsedSession::default()
            };
            add(path, Agent::Aider, parsed, mtime);
        }
    }

    found
        .into_iter()
        .zip(worktrees)
        .map(|(sessions, (_, branch))| merge(sessions, branch.as_deref()))
        .collect()
}

/// Keeps the newest session per agent, newest first, then appends the branch
/// hint when its agent has no session.
fn merge(mut sessions: Vec<AgentSession>, branch: Option<&str>) -> Vec<AgentSession> {
    sessions.sort_by_key(|s| std::cmp::Reverse(s.last_activity));
    let mut out: Vec<AgentSession> = Vec::with_capacity(sessions.len() + 1);
    for session in sessions {
        if !out.iter().any(|s| s.agent == session.agent) {
            out.push(session);
        }
    }
    if let Some(agent) = branch.and_then(agent_from_branch) {
        if !out.iter().any(|s| s.agent == agent) {
            out.push(AgentSession {
                agent,
                title: None,
                last_activity: None,
            });
        }
    }
    out
}

/// Claude Code keeps sessions in `projects/<encoded cwd>/<uuid>.jsonl`. Only
/// directories whose name is a worktree's encoded path (or starts with it,
/// for sessions started in a subdirectory) are read. Names are compared after
/// re-encoding, so the comparison holds whichever characters the tool maps.
fn scan_claude(
    projects: &Path,
    worktrees: &[PathBuf],
    add: &mut impl FnMut(&Path, Agent, ParsedSession, SystemTime),
) {
    let Ok(entries) = fs::read_dir(projects) else {
        return;
    };
    let encoded: Vec<String> = worktrees
        .iter()
        .map(|p| claude_project_dir_name(p))
        .collect();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = claude_project_dir_name(Path::new(&name));
        let exact = encoded.iter().position(|e| *e == name);
        let related = exact.is_some()
            || encoded.iter().any(|e| {
                name.strip_prefix(e.as_str())
                    .is_some_and(|rest| rest.starts_with('-'))
            });
        if !related {
            continue;
        }
        for (file, mtime) in newest(claude_transcripts(&entry.path()), CLAUDE_PER_PROJECT) {
            let Some(head) = read_head(&file) else {
                continue;
            };
            let mut parsed = parse_claude(&head);
            if let Some(cwd) = read_tail(&file).as_deref().and_then(last_cwd) {
                parsed.cwd = Some(cwd);
            }
            if let Some(title) = subagent_title(&file) {
                parsed.title = Some(title);
            }
            let cwd = match (&parsed.cwd, exact) {
                (Some(cwd), _) => PathBuf::from(cwd),
                (None, Some(index)) => worktrees[index].clone(),
                (None, None) => continue,
            };
            add(&cwd, Agent::Claude, parsed, mtime);
        }
    }
}

/// A project directory's transcripts: `<uuid>.jsonl` sessions and the
/// `<uuid>/subagents/agent-<id>.jsonl` subagents they launched (which is where
/// agents running in their own worktree are recorded).
fn claude_transcripts(project: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut files = Vec::new();
    collect_files(project, "jsonl", 0, &mut files);
    if let Ok(entries) = fs::read_dir(project) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                collect_files(&entry.path().join("subagents"), "jsonl", 0, &mut files);
            }
        }
    }
    files
}

/// A subagent's launch description, read from the `agent-<id>.meta.json` next
/// to its transcript. `None` for a top-level session.
fn subagent_title(transcript: &Path) -> Option<String> {
    let parent = transcript.parent()?;
    if parent.file_name()? != "subagents" {
        return None;
    }
    let meta = transcript.with_extension("meta.json");
    subagent_description(&read_head(&meta)?)
}

/// Codex CLI stores `sessions/YYYY/MM/DD/rollout-*.jsonl`. Walks the date
/// directories newest first and stops after `limit` rollouts.
fn newest_codex_rollouts(sessions: &Path, limit: usize) -> Vec<(PathBuf, SystemTime)> {
    let mut out = Vec::new();
    for year in sorted_dirs_desc(sessions) {
        for month in sorted_dirs_desc(&year) {
            for day in sorted_dirs_desc(&month) {
                let mut files = Vec::new();
                collect_files(&day, "jsonl", 0, &mut files);
                files.retain(|(p, _)| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("rollout-"))
                });
                out.extend(newest(files, limit - out.len()));
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

fn sorted_dirs_desc(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    dirs.sort_unstable_by(|a, b| b.cmp(a));
    dirs
}

/// Collects files with extension `ext` under `dir`, descending at most `depth`
/// directory levels, with their modification times.
fn collect_files(dir: &Path, ext: &str, depth: usize, out: &mut Vec<(PathBuf, SystemTime)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if depth > 0 {
                collect_files(&path, ext, depth - 1, out);
            }
        } else if kind.is_file() && path.extension().is_some_and(|e| e == ext) {
            if let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) {
                out.push((path, mtime));
            }
        }
    }
}

/// The `limit` most recently modified of `files`, newest first.
fn newest(mut files: Vec<(PathBuf, SystemTime)>, limit: usize) -> Vec<(PathBuf, SystemTime)> {
    files.sort_unstable_by_key(|f| std::cmp::Reverse(f.1));
    files.truncate(limit);
    files
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The first `HEAD_BYTES` of `path` as UTF-8 (a character cut at the end is
/// dropped).
pub(super) fn read_head(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    let mut buf = Vec::with_capacity(8 * 1024);
    file.take(HEAD_BYTES as u64).read_to_end(&mut buf).ok()?;
    valid_utf8_prefix(buf)
}

/// `buf` up to its last whole UTF-8 character.
fn valid_utf8_prefix(buf: Vec<u8>) -> Option<String> {
    match String::from_utf8(buf) {
        Ok(text) => Some(text),
        Err(error) => {
            let valid = error.utf8_error().valid_up_to();
            let mut bytes = error.into_bytes();
            bytes.truncate(valid);
            String::from_utf8(bytes).ok()
        }
    }
}

/// The last `HEAD_BYTES` of `path`, starting at a line boundary when the
/// window has one (a window inside a single long line is kept whole).
fn read_tail(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(HEAD_BYTES as u64);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::with_capacity((len - start) as usize);
    file.read_to_end(&mut buf).ok()?;
    if start > 0 {
        let cut = buf.iter().position(|&b| b == b'\n').map_or(0, |i| i + 1);
        buf.drain(..cut);
    }
    valid_utf8_prefix(buf)
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
#[path = "scan_test.rs"]
mod tests;
