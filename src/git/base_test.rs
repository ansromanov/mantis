use std::fs;
use std::path::Path;
use std::process::Command;

use super::*;

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@e.x", "-c", "user.name=T"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

fn repo_on(dir: &Path, branch: &str) {
    git(dir, &["init", "-q", "-b", branch]);
    fs::write(dir.join("a.txt"), "a\n").unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "base"]);
}

#[test]
fn parse_left_right_reads_two_counts() {
    assert_eq!(parse_left_right("3\t5\n"), Some((3, 5)));
    assert_eq!(parse_left_right("garbage"), None);
}

#[test]
fn default_base_falls_back_to_main_then_master() {
    let dir = tempfile::tempdir().unwrap();
    repo_on(dir.path(), "master");
    assert_eq!(default_base_ref(dir.path()).as_deref(), Some("master"));
    git(dir.path(), &["branch", "main"]);
    assert_eq!(default_base_ref(dir.path()).as_deref(), Some("main"));
}

#[test]
fn default_base_prefers_origin_head() {
    let dir = tempfile::tempdir().unwrap();
    repo_on(dir.path(), "trunk");
    git(
        dir.path(),
        &["update-ref", "refs/remotes/origin/trunk", "HEAD"],
    );
    git(
        dir.path(),
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/trunk",
        ],
    );
    assert_eq!(
        default_base_ref(dir.path()).as_deref(),
        Some("origin/trunk")
    );
}

#[test]
fn default_base_is_none_without_candidates() {
    let dir = tempfile::tempdir().unwrap();
    repo_on(dir.path(), "feature");
    assert_eq!(default_base_ref(dir.path()), None);
}

#[test]
fn base_stats_counts_commits_and_files_since_the_merge_base() {
    let dir = tempfile::tempdir().unwrap();
    repo_on(dir.path(), "main");
    git(dir.path(), &["checkout", "-q", "-b", "agent"]);
    fs::write(dir.path().join("b.txt"), "b\n").unwrap();
    fs::write(dir.path().join("a.txt"), "a2\n").unwrap();
    git(dir.path(), &["commit", "-q", "-am", "one"]);
    git(dir.path(), &["add", "b.txt"]);
    git(dir.path(), &["commit", "-q", "-m", "two"]);
    git(dir.path(), &["checkout", "-q", "main"]);
    fs::write(dir.path().join("c.txt"), "c\n").unwrap();
    git(dir.path(), &["add", "c.txt"]);
    git(dir.path(), &["commit", "-q", "-m", "main moves"]);
    git(dir.path(), &["checkout", "-q", "agent"]);

    let stats = base_stats(dir.path(), "main").expect("stats");
    assert_eq!(stats.base_ref, "main");
    assert_eq!((stats.ahead, stats.behind), (2, 1));
    assert_eq!(stats.committed_files, 2);
    assert_eq!(stats.merge_base.len(), 40);
}

#[test]
fn base_stats_is_none_for_unknown_base() {
    let dir = tempfile::tempdir().unwrap();
    repo_on(dir.path(), "main");
    assert_eq!(base_stats(dir.path(), "no-such-branch"), None);
}
