//! Commit history (per-file and repo-wide), branches and tags.

use std::path::Path;
use std::process::Command;

use super::core::{git_cmd, git_toplevel};
use super::types::*;

/// `git log --format` for [`parse_log`]: a record separator, then hash, short
/// hash, short date, author and subject separated by unit separators.
const LOG_FORMAT: &str = "--format=%x1e%H%x1f%h%x1f%ad%x1f%an%x1f%s";

/// Returns the commit history for a single file, newest first, following it
/// across renames. Each commit records the file's path at that commit (and
/// the source path on the rename commit), so its patch and its snapshot can be
/// shown even under an old name. Empty if the file is untracked, not in a git
/// repository, or git is unavailable.
pub fn file_log(repo_dir: &Path, file: &Path) -> Vec<Commit> {
    let Some(root) = git_toplevel(repo_dir) else {
        return Vec::new();
    };
    let output = git_cmd()
        .arg("-C")
        .arg(repo_dir)
        .args([
            "log",
            "--follow",
            "--no-color",
            "--date=short",
            "--name-status",
            LOG_FORMAT,
            "--",
        ])
        .arg(file)
        .output();
    match output {
        Ok(o) if o.status.success() => parse_log(&String::from_utf8_lossy(&o.stdout), Some(&root)),
        _ => Vec::new(),
    }
}

/// Lists recent commits from all branches, newest first.
/// Returns up to `count` commits. Empty when not in a git repo.
pub fn recent_commits(dir: &Path, count: usize) -> Vec<Commit> {
    repo_log(dir, 0, count)
}

/// Returns the repository-wide commit log, newest first, with paged loading.
///
/// Fetches `limit` commits starting after `skip` already-loaded ones. Use
/// `skip = 0, limit = 200` for the initial load, then increment `skip` by
/// `limit` when the user scrolls past the end. Returns an empty vec when
/// not in a git repo or git is unavailable.
pub fn repo_log(dir: &Path, skip: usize, limit: usize) -> Vec<Commit> {
    let Some(root) = git_toplevel(dir) else {
        return Vec::new();
    };
    let output = git_cmd()
        .arg("-C")
        .arg(&root)
        .args([
            "log",
            "--all",
            "--no-color",
            "--date=short",
            &format!("--skip={skip}"),
            &format!("--max-count={limit}"),
            LOG_FORMAT,
        ])
        .output();
    match output {
        Ok(o) if o.status.success() => parse_log(&String::from_utf8_lossy(&o.stdout), None),
        _ => Vec::new(),
    }
}

/// Parses `git log` output written with [`LOG_FORMAT`]. With `root` (a
/// `--name-status` log), each commit's last status line gives the file's path
/// at that commit, resolved against `root`, and a rename line also its source.
pub(super) fn parse_log(out: &str, root: Option<&Path>) -> Vec<Commit> {
    out.split('\u{1e}')
        .filter_map(|record| {
            let mut lines = record.lines();
            let mut fields = lines.next()?.splitn(5, '\u{1f}');
            let mut commit = Commit {
                hash: fields.next().filter(|h| !h.is_empty())?.to_string(),
                short: fields.next()?.to_string(),
                date: fields.next().unwrap_or("").to_string(),
                author: fields.next().unwrap_or("").to_string(),
                subject: fields.next().unwrap_or("").to_string(),
                ..Commit::default()
            };
            if let Some(root) = root {
                if let Some(status) = lines.rfind(|l| !l.trim().is_empty()) {
                    let parts: Vec<&str> = status.split('\t').collect();
                    commit.path = parts.last().map(|p| root.join(p));
                    if parts.len() == 3 && parts[0].starts_with('R') {
                        commit.old_path = Some(root.join(parts[1]));
                    }
                }
            }
            Some(commit)
        })
        .collect()
}

/// Lists all local branch names. Empty when not in a git repo.
pub fn branches(dir: &Path) -> Vec<String> {
    let Some(root) = git_toplevel(dir) else {
        return Vec::new();
    };
    let output = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["branch", "--format=%(refname:short)"])
        .output();
    match output {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// Lists all tag names, newest first (by creation date). Empty when not in a
/// git repo.
pub fn tags(dir: &Path) -> Vec<String> {
    let Some(root) = git_toplevel(dir) else {
        return Vec::new();
    };
    let output = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["tag", "--sort=-creatordate"])
        .output();
    match output {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "log_test.rs"]
mod tests;
