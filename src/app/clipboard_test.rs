use super::*;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::app::Focus;
use crate::config::Config;
use crate::selection::TextSelection;

fn temp_tree() -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tv_clipboard_test_{}_{n}", std::process::id()));
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("src").join("main.rs"),
        "fn main() {\n    let a = 1;\n    let b = 2;\n}\n",
    )
    .unwrap();
    dir.canonicalize().unwrap()
}

fn app_with_main(root: &std::path::Path) -> App {
    let mut app = App::new(root.to_path_buf(), Config::default(), None, None).unwrap();
    app.open_and_reveal(&root.join("src").join("main.rs"));
    app.focus = Focus::Content;
    app
}

/// `src/main.rs` with the platform's separator, as references are written.
fn rel() -> String {
    std::path::Path::new("src")
        .join("main.rs")
        .display()
        .to_string()
}

fn copied(app: &App) -> &str {
    app.clipboard_capture
        .last()
        .map(String::as_str)
        .unwrap_or("")
}

fn select(app: &mut App, anchor: (usize, usize), active: (usize, usize)) {
    app.selection = Some(TextSelection { anchor, active });
}

#[test]
fn copy_reference_gives_relative_path_and_cursor_line() {
    let root = temp_tree();
    let mut app = app_with_main(&root);
    app.active_line = 2;
    assert!(app.dispatch_action_id("copy_reference"));
    assert_eq!(copied(&app), format!("{}:3", rel()));
    assert_eq!(
        app.status_message.as_ref().map(|m| m.text.as_str()),
        Some("copied reference")
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn copy_reference_with_a_selection_gives_the_line_range() {
    let root = temp_tree();
    let mut app = app_with_main(&root);
    select(&mut app, (2, 4), (1, 0));
    assert!(app.dispatch_action_id("copy_reference"));
    assert_eq!(copied(&app), format!("{}:2-3", rel()));
    // A drag that ends at column 0 of the next line does not include it.
    select(&mut app, (1, 0), (2, 0));
    assert!(app.dispatch_action_id("copy_reference"));
    assert_eq!(copied(&app), format!("{}:2", rel()));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn markdown_block_of_a_selection_has_a_range_header_and_language() {
    let root = temp_tree();
    let mut app = app_with_main(&root);
    // Whole lines are copied, even when the drag started mid-line.
    select(&mut app, (1, 6), (2, 7));
    assert!(app.dispatch_action_id("copy_markdown_block"));
    assert_eq!(
        copied(&app),
        format!(
            "{}:2-3\n\n```rs\n    let a = 1;\n    let b = 2;\n```",
            rel()
        )
    );
    assert_eq!(
        app.status_message.as_ref().map(|m| m.text.as_str()),
        Some("copied markdown block")
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn markdown_block_without_a_selection_is_the_whole_file() {
    let root = temp_tree();
    let mut app = app_with_main(&root);
    app.active_line = 2;
    assert!(app.dispatch_action_id("copy_markdown_block"));
    assert_eq!(
        copied(&app),
        format!(
            "{}\n\n```rs\nfn main() {{\n    let a = 1;\n    let b = 2;\n}}\n```",
            rel()
        )
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn markdown_block_fence_outgrows_backticks_in_the_text() {
    assert_eq!(markdown_code_fence("no ticks"), "```");
    assert_eq!(markdown_code_fence("a ``` b"), "````");
}

#[test]
fn osc52_sequence_carries_base64_text() {
    let mut out = Vec::new();
    write_osc52(&mut out, "hi").unwrap();
    assert_eq!(out, b"\x1b]52;c;aGk=\x1b\\");
}

#[test]
fn reference_paths_use_forward_slashes() {
    let nested = std::path::Path::new("src").join("app").join("mod.rs");
    assert_eq!(forward_slashes(&nested), "src/app/mod.rs");
}
