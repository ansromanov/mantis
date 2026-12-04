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

#[test]
fn file_diff_against_a_revision_shows_an_untracked_file_as_added() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    git(&root, &["init", "-q"]);
    fs::write(root.join("a.txt"), "a\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    fs::write(root.join("new.txt"), "one\ntwo\n").unwrap();

    let lines = file_diff(&root, "HEAD", &root.join("new.txt"));
    assert!(lines.iter().any(|l| l == "+++ b/new.txt"), "{lines:?}");
    assert!(lines.iter().any(|l| l == "+two"), "{lines:?}");
}

#[test]
fn file_diff_of_an_unchanged_tracked_file_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    git(&root, &["init", "-q"]);
    fs::write(root.join("a.txt"), "a\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "init"]);

    let lines = file_diff(&root, "HEAD", &root.join("a.txt"));
    assert_eq!(
        lines,
        vec!["(no changes between this revision and the working tree)".to_string()]
    );
}
