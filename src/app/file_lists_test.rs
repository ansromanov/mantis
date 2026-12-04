use std::fs;
use std::path::Path;
use std::process::Command;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::{App, Focus};
use crate::config::Config;

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@e.x", "-c", "user.name=T"])
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?} failed");
}

/// `old.txt` is created, edited, renamed to `new.txt` and edited again.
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
    fs::write(d.join("untracked.txt"), "x\n").unwrap();
    dir
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn open_in_tree_focus(root: &Path, name: &str) -> App {
    let mut app = App::new(root.to_path_buf(), Config::default(), None, None).unwrap();
    app.open_file(&root.join(name));
    app.focus = Focus::Tree;
    app
}

#[test]
fn history_of_an_untracked_file_says_so() {
    let dir = renamed_repo();
    let root = dir.path().canonicalize().unwrap();
    let mut app = open_in_tree_focus(&root, "untracked.txt");
    app.handle_key(key(KeyCode::Char('c')));
    assert!(app.overlays.history.is_none());
    let msg = app.status_message.as_ref().map(|m| m.text.clone());
    assert!(
        msg.as_deref().unwrap_or("").contains("no commits"),
        "status was {msg:?}"
    );
}

#[test]
fn history_reaches_revisions_from_before_a_rename() {
    let dir = renamed_repo();
    let root = dir.path().canonicalize().unwrap();
    let mut app = open_in_tree_focus(&root, "new.txt");
    app.handle_key(key(KeyCode::Char('c')));
    let len = app.overlays.history.as_ref().map(|h| h.commits.len());
    assert_eq!(len, Some(4), "history must follow the rename");

    // Third entry: "edit before rename", made while the file was old.txt.
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Enter));
    let diff = app.doc.content.join("\n");
    assert!(diff.contains("+f"), "diff was: {diff}");

    // The file-at-revision toggle must ask git for the old name.
    app.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    assert!(app.file_at_revision.is_some(), "snapshot must load");
    assert_eq!(app.doc.content, ["a", "b", "c", "d", "e", "f"]);
}

#[test]
fn rename_commit_shows_as_a_rename() {
    let dir = renamed_repo();
    let root = dir.path().canonicalize().unwrap();
    let mut app = open_in_tree_focus(&root, "new.txt");
    app.handle_key(key(KeyCode::Char('c')));
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Enter));
    let diff = app.doc.content.join("\n");
    assert!(diff.contains("rename from old.txt"), "diff was: {diff}");
}

#[test]
fn reopening_history_preselects_the_revision_on_screen() {
    let dir = renamed_repo();
    let root = dir.path().canonicalize().unwrap();
    let mut app = open_in_tree_focus(&root, "new.txt");
    app.handle_key(key(KeyCode::Char('c')));
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Enter));
    app.focus = Focus::Tree;
    app.handle_key(key(KeyCode::Char('c')));
    let selected = app.overlays.history.as_ref().map(|h| h.selected);
    assert_eq!(selected, Some(2));
}

#[test]
fn diff_mode_key_leaves_a_history_diff_alone() {
    let dir = renamed_repo();
    let root = dir.path().canonicalize().unwrap();
    let mut app = open_in_tree_focus(&root, "new.txt");
    app.handle_key(key(KeyCode::Char('c')));
    app.handle_key(key(KeyCode::Enter));
    let before = app.doc.content.clone();
    let mode = app.config.git.diff.mode;
    app.handle_key(key(KeyCode::Char('s')));
    assert_eq!(app.doc.content, before, "the commit diff must stay");
    assert!(app.viewing_revision.is_some());
    assert_eq!(app.config.git.diff.mode, mode, "the diff mode is unchanged");
}
