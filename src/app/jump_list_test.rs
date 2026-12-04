use super::*;

use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::Focus;
use crate::config::Config;

fn temp_tree() -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tv_jump_test_{}_{n}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let long: String = (1..=60).map(|i| format!("line {i}\n")).collect();
    fs::write(dir.join("a.txt"), &long).unwrap();
    fs::write(dir.join("b.txt"), &long).unwrap();
    fs::write(dir.join("c.txt"), &long).unwrap();
    dir.canonicalize().unwrap()
}

fn app_for(root: &std::path::Path) -> App {
    App::new(root.to_path_buf(), Config::default(), None, None).unwrap()
}

fn press(app: &mut App, c: char) {
    app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::empty()));
}

/// The open file's name and 1-based cursor line.
fn here(app: &App) -> (String, usize) {
    let name = app
        .current_file
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    (name, app.display_to_physical(app.active_line) + 1)
}

fn at(name: &str, line: usize) -> (String, usize) {
    (name.to_string(), line)
}

#[test]
fn record_skips_a_repeat_and_clears_forward() {
    let mut jumps = JumpList::default();
    let a = JumpPos {
        path: PathBuf::from("/a"),
        line: 0,
    };
    let b = JumpPos {
        path: PathBuf::from("/b"),
        line: 3,
    };
    jumps.record(a.clone());
    jumps.record(a.clone());
    assert_eq!(jumps.back.len(), 1, "a repeated position is one entry");
    assert_eq!(jumps.back(Some(b.clone()), |_| true), Some(a.clone()));
    assert_eq!(jumps.forward, vec![b.clone()]);
    jumps.record(b);
    assert!(
        jumps.forward.is_empty(),
        "a new jump drops the forward list"
    );
}

#[test]
fn back_skips_entries_equal_to_the_current_position() {
    let mut jumps = JumpList::default();
    let a = JumpPos {
        path: PathBuf::from("/a"),
        line: 0,
    };
    let b = JumpPos {
        path: PathBuf::from("/b"),
        line: 0,
    };
    jumps.record(a.clone());
    jumps.record(b.clone());
    assert_eq!(
        jumps.back(Some(b), |_| true),
        Some(a),
        "standing on b, back goes to a"
    );
}

#[test]
fn the_list_is_capped() {
    let mut jumps = JumpList::default();
    for line in 0..(JumpList::CAP + 20) {
        jumps.record(JumpPos {
            path: PathBuf::from("/a"),
            line,
        });
    }
    assert_eq!(jumps.back.len(), JumpList::CAP);
    assert_eq!(
        jumps.back.first().map(|p| p.line),
        Some(20),
        "oldest dropped"
    );
}

#[test]
fn back_and_forward_walk_goto_line_and_file_jumps() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_and_reveal(&root.join("a.txt"));
    app.goto_line_from_query("40");
    app.open_and_reveal(&root.join("b.txt"));
    app.goto_line_from_query("10");
    assert_eq!(here(&app), at("b.txt", 10));

    press(&mut app, '[');
    assert_eq!(here(&app), at("b.txt", 1), "back undoes the go-to-line");
    press(&mut app, '[');
    assert_eq!(here(&app), at("a.txt", 40), "back returns to the line left");
    press(&mut app, '[');
    assert_eq!(here(&app), at("a.txt", 1));
    press(&mut app, ']');
    assert_eq!(here(&app), at("a.txt", 40));
    press(&mut app, ']');
    assert_eq!(here(&app), at("b.txt", 1));
    press(&mut app, ']');
    assert_eq!(
        here(&app),
        at("b.txt", 10),
        "forward reaches the newest spot"
    );
    assert_eq!(app.focus, Focus::Content);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn moving_the_cursor_after_a_jump_is_remembered_on_the_way_back() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_and_reveal(&root.join("a.txt"));
    app.goto_line_from_query("20");
    app.active_line = 24; // moved by hand to line 25
    app.open_and_reveal(&root.join("b.txt"));
    assert!(app.dispatch_action_id("jump_back"));
    assert_eq!(here(&app), at("a.txt", 25));
    assert!(app.dispatch_action_id("jump_forward"));
    assert_eq!(here(&app), at("b.txt", 1));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn symbol_and_diagnostic_jumps_are_recorded() {
    let root = temp_tree();
    let mut app = app_for(&root);
    let path = root.join("a.txt");
    app.open_and_reveal(&path);
    app.active_line = 4;
    app.symbols.insert(
        path.clone(),
        vec![crate::code_intel::Symbol {
            name: "thing".into(),
            kind: "function".into(),
            line: 30,
            end_line: None,
            parent: None,
        }],
    );
    app.open_symbol_outline();
    app.dispatch_palette_symbol();
    assert_eq!(here(&app), at("a.txt", 31));

    app.file_diagnostics.insert(
        path,
        vec![crate::code_intel::Diagnostic {
            line: 50,
            column: 0,
            end_line: None,
            end_column: None,
            severity: crate::code_intel::DiagnosticSeverity::Warning,
            message: "unused".into(),
            source: "lint".into(),
        }],
    );
    app.open_diagnostics_picker();
    app.dispatch_palette_diagnostic();
    assert_eq!(here(&app), at("a.txt", 51));

    press(&mut app, '[');
    assert_eq!(here(&app), at("a.txt", 31), "back from the diagnostic");
    press(&mut app, '[');
    assert_eq!(here(&app), at("a.txt", 5), "back from the symbol");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn back_with_an_empty_list_says_so() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_and_reveal(&root.join("a.txt"));
    assert!(app.dispatch_action_id("jump_back"));
    assert_eq!(here(&app), at("a.txt", 1));
    assert!(app
        .status_message
        .as_ref()
        .is_some_and(|m| m.text == "no earlier location"));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_deleted_file_is_skipped() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_and_reveal(&root.join("a.txt"));
    app.goto_line_from_query("7");
    app.open_and_reveal(&root.join("b.txt"));
    app.open_and_reveal(&root.join("c.txt"));
    fs::remove_file(root.join("b.txt")).unwrap();
    press(&mut app, '[');
    assert_eq!(here(&app), at("a.txt", 7), "the missing b.txt is skipped");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn reopening_the_same_spot_is_not_a_new_jump() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_and_reveal(&root.join("a.txt"));
    app.open_and_reveal(&root.join("b.txt"));
    app.open_and_reveal(&root.join("b.txt"));
    press(&mut app, '[');
    assert_eq!(here(&app), at("a.txt", 1));
    fs::remove_dir_all(&root).ok();
}
