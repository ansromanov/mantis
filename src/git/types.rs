//! Git-related types used throughout `mantis`.
//!
//! These types are always compiled and populated by the built-in git
//! implementation in `core.rs`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Detailed repository status distinguishing index (staged), worktree
/// (unstaged), and untracked changes alongside per-file `GitStatus`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitStatusDetails {
    pub status_map: HashMap<PathBuf, GitStatus>,
    pub staged: HashSet<PathBuf>,
    pub unstaged: HashSet<PathBuf>,
    pub untracked: HashSet<PathBuf>,
}

/// Per-file git working-tree status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitStatus {
    New,
    Modified,
    Deleted,
    Ignored,
    /// File was renamed (only produced by `range_status`, never by `repo_status`).
    Renamed,
}

/// The current HEAD state of the repository.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GitHead {
    Branch(String),
    #[default]
    Detached,
    Rebase,
    Merge,
}

impl GitHead {
    pub fn display(&self) -> String {
        match self {
            GitHead::Branch(name) => name.clone(),
            GitHead::Detached => "HEAD (detached)".to_string(),
            GitHead::Rebase => "REBASE".to_string(),
            GitHead::Merge => "MERGE".to_string(),
        }
    }
}

/// Rich git repository info: branch/HEAD state, ahead/behind counts, and
/// dirty file counts.
#[derive(Debug, Clone)]
pub struct GitRepoInfo {
    pub head: GitHead,
    pub ahead: usize,
    pub behind: usize,
    /// Total non-ignored changed files.
    pub total_changed: usize,
    /// Files with staged changes.
    pub staged: usize,
    /// Untracked files.
    pub untracked: usize,
}

impl GitRepoInfo {
    pub fn is_dirty(&self) -> bool {
        self.total_changed > 0
    }
}

/// A commit that touched a particular file or the repository.
#[derive(Debug, Clone, Default)]
pub struct Commit {
    pub hash: String,
    pub short: String,
    pub date: String,
    pub author: String,
    pub subject: String,
    /// File logs only: the file's absolute path at this commit, which differs
    /// from the current path for commits before a rename.
    pub path: Option<std::path::PathBuf>,
    /// File logs only: on the commit that renamed the file, its previous path.
    pub old_path: Option<std::path::PathBuf>,
}

impl Commit {
    /// The pathspecs that show this commit's patch for the logged file: its
    /// path at the commit, plus the rename source on a rename commit so git
    /// pairs the two into a rename instead of an added file.
    pub fn diff_paths(&self) -> Vec<&std::path::Path> {
        self.old_path
            .iter()
            .chain(&self.path)
            .map(|p| p.as_path())
            .collect()
    }
}

/// Per-line git blame annotation.
#[derive(Clone, Debug)]
pub struct BlameLine {
    pub commit_hash: String,
    pub short_hash: String,
    pub author: String,
    pub date_relative: String,
    pub line_no: u32,
    /// Subject line of the commit (commit message summary).
    pub subject: String,
}

/// A checked-out git worktree and its lightweight dashboard metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    pub head: String,
    pub branch: Option<String>,
    pub locked: bool,
    pub prunable: bool,
}

/// Worktree metadata prepared for the worktree switcher / agents view.
#[derive(Debug, Clone)]
pub struct WorktreeItem {
    pub worktree: Worktree,
    /// Uncommitted changed files (staged, unstaged and untracked).
    pub changed: usize,
    /// How the branch relates to the default branch; filled in by the
    /// background scan.
    pub base: Option<super::BaseStats>,
    /// Coding agents detected for this worktree, newest first.
    pub agents: Vec<crate::agents::AgentSession>,
}

impl WorktreeItem {
    /// An item with no counts or agents yet (the background scan adds them).
    pub fn new(worktree: Worktree) -> Self {
        Self {
            worktree,
            changed: 0,
            base: None,
            agents: Vec::new(),
        }
    }

    /// The worktree directory's name.
    pub fn name(&self) -> &str {
        self.worktree
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("/")
    }

    /// The text the fuzzy filter matches: name, branch, flags, agents and
    /// session titles.
    pub fn display(&self) -> String {
        let branch = self.worktree.branch.as_deref().unwrap_or("detached");
        let mut text = format!("{}  {branch}  {} changed", self.name(), self.changed);
        if self.worktree.locked {
            text.push_str(" locked");
        }
        if self.worktree.prunable {
            text.push_str(" prunable");
        }
        for session in &self.agents {
            text.push_str("  ");
            text.push_str(session.agent.label());
            if let Some(title) = &session.title {
                text.push(' ');
                text.push_str(title);
            }
        }
        text
    }
}

pub(crate) fn status_priority(s: GitStatus) -> u8 {
    match s {
        GitStatus::Renamed => 4,
        GitStatus::Modified => 3,
        GitStatus::New => 2,
        GitStatus::Deleted => 1,
        GitStatus::Ignored => 0,
    }
}

pub(crate) fn set_if_higher(map: &mut HashMap<PathBuf, GitStatus>, key: PathBuf, val: GitStatus) {
    let cur = map.entry(key).or_insert(val);
    if status_priority(val) > status_priority(*cur) {
        *cur = val;
    }
}

#[cfg(test)]
#[path = "types_test.rs"]
mod tests;
