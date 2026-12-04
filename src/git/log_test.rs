use std::fs;
use std::path::Path;
use std::process::Command;

use super::*;
use crate::git::{file_at_rev, file_commit_diff};

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.com", "-c", "user.name=Tess"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

/// A repo where `old.txt` is committed, edited, then renamed to `new.txt`
/// and edited again: four commits touch the file under two names.
fn renamed_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    git(d, &["init", "-q"]);
    fs::write(d.join("old.txt"), "a\nb\nc\nd\ne\n").unwrap();
    git(d, &["add", "old.txt"]);
    git(d, &["commit", "-q", "-m", "create"]);
    fs::write(d.join("old.txt"), "a\nb\nc\nd\ne\nf\n").unwrap();
    git(d, &["commit", "-q", "-am", "edit before rename"]);
    git(d, &["mv", "old.txt", "new.txt"]);
    git(d, &["commit", "-q", "-m", "rename"]);
    fs::write(d.join("new.txt"), "a\nb\nc\nd\ne\nf\ng\n").unwrap();
    git(d, &["commit", "-q", "-am", "edit after rename"]);
    dir
}

#[test]
fn parse_log_reads_fields_and_name_status() {
    let root = Path::new("/repo");
    let out = "\u{1e}h1\u{1f}s1\u{1f}2026-01-02\u{1f}Ann\u{1f}rename it\n\n\
               R087\tsrc/a.rs\tsrc/b.rs\n\
               \u{1e}h2\u{1f}s2\u{1f}2026-01-01\u{1f}Bob\u{1f}create\n\nA\tsrc/a.rs\n";
    let commits = parse_log(out, Some(root));
    assert_eq!(commits.len(), 2);
    assert_eq!(commits[0].author, "Ann");
    assert_eq!(commits[0].date, "2026-01-02");
    assert_eq!(commits[0].subject, "rename it");
    assert_eq!(
        commits[0].path.as_deref(),
        Some(Path::new("/repo/src/b.rs"))
    );
    assert_eq!(
        commits[0].old_path.as_deref(),
        Some(Path::new("/repo/src/a.rs"))
    );
    assert_eq!(
        commits[1].path.as_deref(),
        Some(Path::new("/repo/src/a.rs"))
    );
    assert!(commits[1].old_path.is_none());
}

#[test]
fn parse_log_without_name_status_leaves_paths_empty() {
    let out = "\u{1e}h1\u{1f}s1\u{1f}2026-01-02\u{1f}Ann\u{1f}subject with \u{1f} sep\n";
    let commits = parse_log(out, None);
    assert_eq!(commits.len(), 1);
    assert!(commits[0].path.is_none());
    assert_eq!(commits[0].subject, "subject with \u{1f} sep");
}

#[test]
fn file_log_follows_renames() {
    let dir = renamed_repo();
    let root = dir.path().canonicalize().unwrap();
    let log = file_log(&root, &root.join("new.txt"));
    let subjects: Vec<&str> = log.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(
        subjects,
        [
            "edit after rename",
            "rename",
            "edit before rename",
            "create"
        ]
    );
    assert_eq!(log[0].path.as_deref(), Some(root.join("new.txt").as_path()));
    assert_eq!(
        log[1].old_path.as_deref(),
        Some(root.join("old.txt").as_path())
    );
    assert_eq!(log[2].path.as_deref(), Some(root.join("old.txt").as_path()));
    assert_eq!(log[0].author, "Tess");
}

#[test]
fn rename_commit_diff_shows_the_rename_not_a_new_file() {
    let dir = renamed_repo();
    let root = dir.path().canonicalize().unwrap();
    let log = file_log(&root, &root.join("new.txt"));
    let rename = &log[1];
    let diff = file_commit_diff(&root, &rename.hash, &rename.diff_paths()).join("\n");
    assert!(diff.contains("rename from old.txt"), "diff was: {diff}");
    assert!(!diff.contains("new file mode"), "diff was: {diff}");
}

#[test]
fn pre_rename_commit_diff_and_snapshot_use_the_old_path() {
    let dir = renamed_repo();
    let root = dir.path().canonicalize().unwrap();
    let log = file_log(&root, &root.join("new.txt"));
    let before = &log[2];
    let diff = file_commit_diff(&root, &before.hash, &before.diff_paths()).join("\n");
    assert!(diff.contains("+f"), "diff was: {diff}");
    let old = before.path.clone().unwrap();
    let bytes = file_at_rev(&root, &before.hash, &old).expect("old path at revision");
    assert_eq!(String::from_utf8_lossy(&bytes), "a\nb\nc\nd\ne\nf\n");
}

#[test]
fn repo_log_uses_short_dates() {
    let dir = renamed_repo();
    let log = repo_log(dir.path(), 0, 10);
    assert_eq!(log.len(), 4);
    assert_eq!(log[0].date.len(), 10, "date was {:?}", log[0].date);
}
