//! Git state of an `App`: whether status is shown, the status map and the
//! staged/unstaged/untracked sets, repository info, worktree count, and the
//! git-mode view (flat layout, compare or commit base). Grouped out of `App`
//! (#921).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::git::GitStatus;

#[derive(Default)]
pub struct GitState {
    pub status_enabled: bool,
    pub info: Option<crate::git::GitRepoInfo>,
    /// Number of worktrees in the containing repository, used for discovery.
    pub worktree_count: usize,
    pub status_map: HashMap<PathBuf, GitStatus>,
    pub staged: HashSet<PathBuf>,
    pub unstaged: HashSet<PathBuf>,
    pub untracked: HashSet<PathBuf>,
    pub mode: bool,
    pub flat: bool,
    /// When `Some(rev)`, the tree and content pane show changes between `rev`
    /// and the working tree (compare mode). Set from the command palette (or
    /// the history overlay). Cleared when exiting git mode.
    pub compare_base: Option<String>,
    /// When set, git mode shows the selected commit's parent-to-commit diff.
    pub commit_base: Option<String>,
}

#[cfg(test)]
#[path = "git_state_test.rs"]
mod tests;
