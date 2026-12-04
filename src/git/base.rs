//! Branch-against-base statistics for the worktree / agents view.
//!
//! An agent's work in a worktree is "everything since it branched off the
//! default branch": commits on the branch plus uncommitted edits. This module
//! finds that base (`default_base_ref`: `origin/HEAD`, else `main`, else
//! `master`), the merge-base of a worktree's `HEAD` with it, how far the branch
//! is ahead/behind, and how many files the branch's commits touched
//! (`base_stats`). Like the rest of `git`, every failure degrades to `None`.

use std::path::Path;

use super::core::git_cmd;

/// How a worktree's branch relates to the repository's default branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseStats {
    /// The ref compared against, e.g. `origin/main` or `main`.
    pub base_ref: String,
    /// Full hash of `merge-base HEAD <base_ref>`.
    pub merge_base: String,
    /// Commits on `HEAD` that are not on the base.
    pub ahead: usize,
    /// Commits on the base that are not on `HEAD`.
    pub behind: usize,
    /// Files that differ between the merge-base and `HEAD` (committed work).
    pub committed_files: usize,
}

/// Runs `git -C dir <args>` and returns trimmed stdout on success.
fn git_stdout(dir: &Path, args: &[&str]) -> Option<String> {
    let out = git_cmd().arg("-C").arg(dir).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Returns the repository's default branch as a ref usable in revspecs:
/// the target of `refs/remotes/origin/HEAD` (e.g. `origin/main`), else the
/// first existing of `main`, `master`, `origin/main`, `origin/master`.
pub fn default_base_ref(repo_dir: &Path) -> Option<String> {
    if let Some(target) = git_stdout(
        repo_dir,
        &["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"],
    ) {
        if let Some(short) = target.strip_prefix("refs/remotes/") {
            return Some(short.to_string());
        }
    }
    ["main", "master", "origin/main", "origin/master"]
        .into_iter()
        .find(|candidate| {
            let spec = format!("{candidate}^{{commit}}");
            git_stdout(repo_dir, &["rev-parse", "--verify", "--quiet", &spec]).is_some()
        })
        .map(str::to_string)
}

/// Parses `git rev-list --left-right --count A...B` output into `(left, right)`.
pub(crate) fn parse_left_right(text: &str) -> Option<(usize, usize)> {
    let mut parts = text.split_whitespace();
    let left = parts.next()?.parse().ok()?;
    let right = parts.next()?.parse().ok()?;
    Some((left, right))
}

/// Computes how the worktree at `worktree` relates to `base_ref`. `None` when
/// the worktree has no commits in common with the base or git fails.
pub fn base_stats(worktree: &Path, base_ref: &str) -> Option<BaseStats> {
    let merge_base = git_stdout(
        worktree,
        &["merge-base", "HEAD", "--end-of-options", base_ref],
    )?;
    let range = format!("{base_ref}...HEAD");
    let (behind, ahead) = git_stdout(
        worktree,
        &[
            "rev-list",
            "--left-right",
            "--count",
            "--end-of-options",
            &range,
        ],
    )
    .and_then(|text| parse_left_right(&text))
    .unwrap_or((0, 0));
    let committed_files = git_cmd()
        .arg("-C")
        .arg(worktree)
        .args([
            "diff",
            "--name-only",
            "-z",
            "--end-of-options",
            &merge_base,
            "HEAD",
        ])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map_or(0, |out| {
            out.stdout
                .split(|&b| b == 0)
                .filter(|s| !s.is_empty())
                .count()
        });
    Some(BaseStats {
        base_ref: base_ref.to_string(),
        merge_base,
        ahead,
        behind,
        committed_files,
    })
}

#[cfg(test)]
#[path = "base_test.rs"]
mod tests;
