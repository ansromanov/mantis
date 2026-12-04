use std::fs;
use std::path::PathBuf;

use super::*;
use crate::config::Config;
use crate::diff::{Cell, CellKind, DiffRow};
use ratatui::layout::Rect;

fn temp_tree() -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tv_diff_nav_{}_{n}", std::process::id()));
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("a.txt"), "line1\nline2\n").unwrap();
    fs::write(dir.join("b.txt"), "hello\n").unwrap();
    dir.canonicalize().unwrap()
}

fn app_for(root: &std::path::Path) -> App {
    App::new(root.to_path_buf(), Config::default(), None, None).unwrap()
}

fn set_unified_diff(app: &mut App) {
    app.doc.is_diff = true;
    app.diff_side_by_side = false;
    app.current_file = None;
    app.doc.virtual_file = None;
    app.doc.content = vec![
        "diff --git a/file.rs b/file.rs".to_string(),
        "index abc..def".to_string(),
        "--- a/file.rs".to_string(),
        "+++ b/file.rs".to_string(),
        "@@ -1,3 +1,4 @@".to_string(),
        " line1".to_string(),
        "-old line".to_string(),
        "+new line".to_string(),
        " line2".to_string(),
        "@@ -10,4 +11,5 @@".to_string(),
        " context".to_string(),
        "-gone".to_string(),
        "+added".to_string(),
        " still".to_string(),
        "@@ -20,3 +21,2 @@".to_string(),
        "-removed".to_string(),
        " kept".to_string(),
    ];
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 1,
    };
}

#[test]
fn diff_next_hunk_moves_to_next_at_marker() {
    let root = temp_tree();
    let mut app = app_for(&root);
    set_unified_diff(&mut app);
    app.content_scroll = 0;

    app.diff_next_hunk();
    // Past scroll=0, first @@ is at index 4
    assert_eq!(app.content_scroll, 4);

    app.diff_next_hunk();
    // Next @@ is at index 9
    assert_eq!(app.content_scroll, 9);

    app.diff_next_hunk();
    // Next @@ is at index 14
    assert_eq!(app.content_scroll, 14);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn diff_next_hunk_noop_when_at_last_hunk() {
    let root = temp_tree();
    let mut app = app_for(&root);
    set_unified_diff(&mut app);
    // Start past the last hunk
    app.content_scroll = 15;
    let before = app.content_scroll;
    app.diff_next_hunk();
    assert_eq!(app.content_scroll, before);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn diff_prev_hunk_moves_to_previous_at_marker() {
    let root = temp_tree();
    let mut app = app_for(&root);
    set_unified_diff(&mut app);
    // Start past all hunks
    app.content_scroll = 20;

    app.diff_prev_hunk();
    // Going back from 20, last @@ is at 14
    assert_eq!(app.content_scroll, 14);

    app.diff_prev_hunk();
    // Previous @@ is at 9
    assert_eq!(app.content_scroll, 9);

    app.diff_prev_hunk();
    // Previous @@ is at 4
    assert_eq!(app.content_scroll, 4);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn diff_prev_hunk_noop_when_at_first_hunk() {
    let root = temp_tree();
    let mut app = app_for(&root);
    set_unified_diff(&mut app);
    // At or above the first hunk
    app.content_scroll = 4;
    app.diff_prev_hunk();
    assert_eq!(app.content_scroll, 4);

    app.content_scroll = 0;
    app.diff_prev_hunk();
    assert_eq!(app.content_scroll, 0);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn diff_next_hunk_noop_when_no_hunks() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.doc.is_diff = true;
    app.doc.content = vec![
        "diff --git a/file.rs b/file.rs".to_string(),
        "index abc..def".to_string(),
    ];
    app.content_scroll = 0;
    let before = app.content_scroll;
    app.diff_next_hunk();
    assert_eq!(app.content_scroll, before);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn diff_prev_hunk_noop_when_no_hunks() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.doc.is_diff = true;
    app.doc.content = vec![
        "diff --git a/file.rs b/file.rs".to_string(),
        "index abc..def".to_string(),
    ];
    app.content_scroll = 5;
    let before = app.content_scroll;
    app.diff_prev_hunk();
    assert_eq!(app.content_scroll, before);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn diff_next_hunk_uses_diff_rows_in_sbs_mode() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.doc.is_diff = true;
    app.diff_side_by_side = true;
    app.current_file = None;
    app.doc.virtual_file = None;
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 1,
    };
    app.doc.diff_rows = vec![
        DiffRow::Header("@@ -1,3 +1,4 @@".to_string()),
        DiffRow::Split {
            left: Cell {
                kind: CellKind::Context,
                line_no: Some(1),
                text: " line1".to_string(),
                emphasis: Vec::new(),
            },
            right: Cell {
                kind: CellKind::Context,
                line_no: Some(1),
                text: " line1".to_string(),
                emphasis: Vec::new(),
            },
        },
        DiffRow::Header("@@ -10,4 +11,5 @@".to_string()),
        DiffRow::Split {
            left: Cell {
                kind: CellKind::Context,
                line_no: Some(10),
                text: " context".to_string(),
                emphasis: Vec::new(),
            },
            right: Cell {
                kind: CellKind::Context,
                line_no: Some(11),
                text: " context".to_string(),
                emphasis: Vec::new(),
            },
        },
    ];

    assert!(app.diff_sbs_active());

    app.content_scroll = 0;
    app.diff_next_hunk();
    // First header at index 0, but scroll >= 0 means "past this hunk",
    // so next is at index 2.
    assert_eq!(app.content_scroll, 2);

    app.diff_next_hunk();
    // No more headers after index 2
    assert_eq!(app.content_scroll, 2);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn diff_prev_hunk_uses_diff_rows_in_sbs_mode() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.doc.is_diff = true;
    app.diff_side_by_side = true;
    app.current_file = None;
    app.doc.virtual_file = None;
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 1,
    };
    app.doc.diff_rows = vec![
        DiffRow::Header("@@ -1,3 +1,4 @@".to_string()),
        DiffRow::Split {
            left: Cell {
                kind: CellKind::Context,
                line_no: Some(1),
                text: " line1".to_string(),
                emphasis: Vec::new(),
            },
            right: Cell {
                kind: CellKind::Context,
                line_no: Some(1),
                text: " line1".to_string(),
                emphasis: Vec::new(),
            },
        },
        DiffRow::Header("@@ -10,4 +11,5 @@".to_string()),
        DiffRow::Split {
            left: Cell {
                kind: CellKind::Context,
                line_no: Some(10),
                text: " context".to_string(),
                emphasis: Vec::new(),
            },
            right: Cell {
                kind: CellKind::Context,
                line_no: Some(11),
                text: " context".to_string(),
                emphasis: Vec::new(),
            },
        },
    ];

    assert!(app.diff_sbs_active());

    app.content_scroll = 3;
    app.diff_prev_hunk();
    // Previous header before index 3 is at index 2
    assert_eq!(app.content_scroll, 2);

    app.diff_prev_hunk();
    // Previous header before index 2 is at index 0
    assert_eq!(app.content_scroll, 0);

    app.diff_prev_hunk();
    // No more headers before index 0
    assert_eq!(app.content_scroll, 0);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn diff_nav_noop_when_not_a_diff() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.doc.is_diff = false;
    app.content_scroll = 5;
    let before = app.content_scroll;

    app.diff_next_hunk();
    assert_eq!(app.content_scroll, before);

    app.diff_prev_hunk();
    assert_eq!(app.content_scroll, before);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn diff_hunk_rows_finds_all_hunks_in_unified_diff() {
    let root = temp_tree();
    let mut app = app_for(&root);
    set_unified_diff(&mut app);
    let rows = app.diff_hunk_rows();
    assert_eq!(rows, vec![4, 9, 14]);
    fs::remove_dir_all(&root).ok();
}

// -- crossing file boundaries in git mode -------------------------------------

fn git(dir: &std::path::Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@e.x", "-c", "user.name=T"])
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?} failed");
}

/// A repo with `a.txt` and `b.txt` each changed in two far-apart places (two
/// hunks each), `c.txt` unchanged and `d.txt` deleted, opened in git mode on
/// `a.txt`.
fn git_mode_app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    git(d, &["init", "-q"]);
    let body: String = (1..=40).map(|i| format!("line {i}\n")).collect();
    for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        fs::write(d.join(name), &body).unwrap();
    }
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "init"]);
    let changed = body
        .replace("line 2\n", "line 2 changed\n")
        .replace("line 38\n", "line 38 changed\n");
    fs::write(d.join("a.txt"), &changed).unwrap();
    fs::write(d.join("b.txt"), &changed).unwrap();
    fs::remove_file(d.join("d.txt")).unwrap();
    let root = d.canonicalize().unwrap();
    let mut app = app_for(&root);
    app.toggle_git_mode();
    app.pump_loads();
    let a = root.join("a.txt");
    if let Some(i) = app.nodes.iter().position(|n| n.path == a) {
        app.tree_selected = i;
    }
    app.show_working_tree_diff(&a);
    app.geo.content_area = Rect::new(0, 0, 80, 5);
    (dir, app)
}

fn current_name(app: &App) -> String {
    app.current_file
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn hunk_index(app: &App) -> Option<usize> {
    app.diff_hunk_rows()
        .iter()
        .position(|&r| r == app.content_scroll)
}

#[test]
fn next_hunk_past_the_last_one_opens_the_next_changed_file() {
    let (_dir, mut app) = git_mode_app();
    app.diff_next_hunk();
    app.diff_next_hunk();
    assert_eq!(
        (current_name(&app), hunk_index(&app)),
        ("a.txt".into(), Some(1))
    );

    app.diff_next_hunk();
    assert_eq!(current_name(&app), "b.txt");
    assert_eq!(hunk_index(&app), Some(0), "lands on the first hunk");
    let selected = app.nodes.get(app.tree_selected).map(|n| n.path.clone());
    assert_eq!(selected, app.current_file, "tree selection follows");
}

#[test]
fn prev_hunk_before_the_first_one_opens_the_previous_file_at_its_last_hunk() {
    let (_dir, mut app) = git_mode_app();
    app.diff_next_hunk();
    app.diff_next_hunk();
    app.diff_next_hunk(); // b.txt, first hunk
    app.diff_prev_hunk();
    assert_eq!(current_name(&app), "a.txt");
    assert_eq!(hunk_index(&app), Some(1), "lands on the last hunk");
}

#[test]
fn next_hunk_walks_into_a_deleted_file_and_shows_its_removal() {
    let (_dir, mut app) = git_mode_app();
    for _ in 0..5 {
        app.diff_next_hunk();
    }
    assert_eq!(current_name(&app), "d.txt");
    assert!(app.doc.is_diff, "a deleted file shows its removal diff");
    assert!(app.doc.content.iter().any(|l| l == "-line 1"));
}

#[test]
fn next_hunk_at_the_end_of_the_last_file_stays_and_says_so() {
    let (_dir, mut app) = git_mode_app();
    for _ in 0..12 {
        app.diff_next_hunk();
    }
    assert_eq!(current_name(&app), "d.txt");
    let msg = app.status_message.as_ref().map(|m| m.text.clone());
    assert!(
        msg.as_deref().unwrap_or("").contains("last change"),
        "status was {msg:?}"
    );
}

#[test]
fn hunk_nav_stays_within_the_file_outside_git_mode() {
    let (_dir, mut app) = git_mode_app();
    app.git.mode = false;
    for _ in 0..4 {
        app.diff_next_hunk();
    }
    assert_eq!(current_name(&app), "a.txt");
}

#[test]
fn next_hunk_crosses_once_the_view_cannot_scroll_further() {
    // The whole diff fits: the remaining hunks are already on screen, so the
    // next press must move on instead of trying to scroll past the end.
    let (_dir, mut app) = git_mode_app();
    app.geo.content_area = Rect::new(0, 0, 80, 40);
    app.diff_next_hunk();
    assert_eq!(current_name(&app), "b.txt");
}
