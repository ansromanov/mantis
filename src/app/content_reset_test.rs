//! Switching what the content pane shows must not inherit the previous view's
//! mode state (JSONL rows, rendered markdown, pretty JSON, ...).

use std::fs;
use std::path::{Path, PathBuf};

use crate::app::loader::DiffLoad;
use crate::app::App;
use crate::config::Config;

fn setup() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::write(root.join("a.jsonl"), "{\"a\":{\"b\":1}}\n{\"c\":2}\n").unwrap();
    fs::write(root.join("b.jsonl"), "{\"x\":{\"y\":1}}\n").unwrap();
    fs::write(
        root.join("doc.md"),
        "# Title\n\nSome text.\n\n- one\n- two\n",
    )
    .unwrap();
    let app = App::new(root, Config::default(), None, None).unwrap();
    (dir, app)
}

fn path(app: &App, name: &str) -> PathBuf {
    app.root.join(name)
}

fn diff_of(lines: usize) -> DiffLoad {
    DiffLoad {
        content: (0..lines).map(|i| format!("+line {i}")).collect(),
        highlighted: (0..lines).map(|_| Vec::new()).collect(),
        diff_rows: Vec::new(),
        content_title: " diff ".into(),
    }
}

fn assert_no_jsonl_state(app: &App, what: &str) {
    assert!(!app.doc.is_jsonl, "{what}: is_jsonl leaked");
    assert!(
        app.doc.jsonl_source.is_empty(),
        "{what}: jsonl_source leaked"
    );
    assert!(
        app.doc.jsonl_display_map.is_empty(),
        "{what}: jsonl_display_map leaked"
    );
}

fn open_jsonl(app: &mut App) {
    let file = path(app, "a.jsonl");
    app.open_file(&file);
    assert!(app.doc.is_jsonl, "test setup: a.jsonl opens as JSONL");
}

#[test]
fn a_deleted_file_placeholder_does_not_inherit_jsonl_state() {
    let (_dir, mut app) = setup();
    open_jsonl(&mut app);
    let gone = path(&app, "gone.txt");
    app.show_deleted(&gone);
    assert_no_jsonl_state(&app, "show_deleted");
    assert_eq!(app.line_count(), app.doc.content.len());
}

#[test]
fn a_working_tree_diff_does_not_inherit_jsonl_state() {
    let (_dir, mut app) = setup();
    open_jsonl(&mut app);
    let file = path(&app, "a.jsonl");
    app.apply_diff_load(&file, diff_of(3));
    assert_no_jsonl_state(&app, "apply_diff_load");
    assert_eq!(app.line_count(), 3);
}

#[test]
fn a_history_diff_does_not_inherit_jsonl_state() {
    let (_dir, mut app) = setup();
    open_jsonl(&mut app);
    let file = path(&app, "a.jsonl");
    let lines = vec!["+x".to_string(), "-y".to_string()];
    app.show_diff(&file, "abc1234", &lines, Some("abc1234ffff"));
    assert_no_jsonl_state(&app, "show_diff");
}

#[test]
fn a_diff_of_a_rendered_markdown_file_counts_the_diff_lines() {
    let (_dir, mut app) = setup();
    let doc = path(&app, "doc.md");
    app.open_file(&doc);
    app.install_native_markdown(&doc);
    assert!(app.rendered_active, "test setup: markdown is rendered");
    app.apply_diff_load(&doc, diff_of(2));
    assert_eq!(
        app.line_count(),
        2,
        "scroll bounds must come from the diff, not the stale rendered buffer"
    );
    assert_eq!(app.line_text(0), Some("+line 0"));
}

#[test]
fn opening_another_jsonl_file_starts_with_every_row_collapsed() {
    let (_dir, mut app) = setup();
    open_jsonl(&mut app);
    app.doc.jsonl_expanded.insert(0);
    let other = path(&app, "b.jsonl");
    app.open_file(&other);
    assert!(
        app.doc.jsonl_expanded.is_empty(),
        "expanded rows of a.jsonl must not carry over"
    );
}

#[test]
fn reopening_the_same_jsonl_file_keeps_its_expanded_rows() {
    let (_dir, mut app) = setup();
    open_jsonl(&mut app);
    app.doc.jsonl_expanded.insert(0);
    let same: &Path = &path(&app, "a.jsonl");
    app.open_file(same);
    assert!(
        app.doc.jsonl_expanded.contains(&0),
        "a reload keeps view state"
    );
}

#[test]
fn line_width_measures_the_pretty_json_view_over_an_mmapped_file() {
    let (_dir, mut app) = setup();
    let file = path(&app, "wide.json");
    fs::write(&file, "{\"key\":\"a long single line of raw json text\"}\n").unwrap();
    app.doc.virtual_file = crate::virtual_file::VirtualFile::open(&file);
    assert!(
        app.doc.virtual_file.is_some(),
        "test setup: file is mmapped"
    );
    app.current_file = Some(file);
    app.doc.is_json = true;
    app.doc.show_pretty_json = true;
    app.doc.json_pretty_text = vec!["{".into(), "  \"key\": 1".into(), "}".into()];
    assert_eq!(
        app.line_width(1),
        Some(10),
        "width of the shown pretty line"
    );
}
