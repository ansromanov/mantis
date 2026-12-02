//! A bound action behaves the same whether it is run by its key or from the
//! command palette / menu bar (`dispatch_action_id`).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::{App, Focus};
use crate::config::Config;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_tree() -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tv_parity_{}_{n}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
    let json: String = (0..40).map(|i| format!("{{\"k{i}\": [1, 2]}}\n")).collect();
    fs::write(
        dir.join("big.json"),
        format!("[{}]", json.trim_end().replace('\n', ",")),
    )
    .unwrap();
    dir.canonicalize().unwrap()
}

fn app_for(root: &std::path::Path) -> App {
    App::new(root.to_path_buf(), Config::default(), None, None).unwrap()
}

fn key(c: char) -> KeyEvent {
    let modifiers = if c.is_ascii_uppercase() {
        KeyModifiers::SHIFT
    } else {
        KeyModifiers::empty()
    };
    KeyEvent::new(KeyCode::Char(c), modifiers)
}

/// Runs `check` on two fresh apps prepared by `setup`: one gets `key`, the
/// other runs `action` through the palette path.
fn both_paths(setup: impl Fn(&mut App), press: KeyEvent, action: &str, check: impl Fn(&App, &str)) {
    let root = temp_tree();
    let mut by_key = app_for(&root);
    setup(&mut by_key);
    by_key.handle_key(press);
    check(&by_key, "key");

    let mut by_palette = app_for(&root);
    setup(&mut by_palette);
    assert!(
        by_palette.dispatch_action_id(action),
        "{action} is dispatched"
    );
    check(&by_palette, "palette");
    fs::remove_dir_all(root).ok();
}

#[test]
fn reload_leaves_a_revision_view_on_both_paths() {
    both_paths(
        |app| {
            app.focus = Focus::Tree;
            app.viewing_revision = Some("abc1234".into());
        },
        key('r'),
        "reload",
        |app, path| assert!(app.viewing_revision.is_none(), "{path}"),
    );
}

#[test]
fn file_search_opens_the_tree_filter_from_the_tree_on_both_paths() {
    both_paths(
        |app| app.focus = Focus::Tree,
        key('/'),
        "search_files",
        |app, path| {
            assert!(
                app.overlays.tree_filter.is_some(),
                "{path}: tree filter opens"
            );
            assert!(app.overlays.command_palette.is_none(), "{path}");
        },
    );
}

#[test]
fn pretty_json_keeps_the_viewport_on_both_paths() {
    both_paths(
        |app| {
            let path = app.root.join("big.json");
            app.open_file(&path);
            app.focus = Focus::Content;
            app.doc.show_pretty_json = true;
            app.set_content_scroll(3);
            app.active_line = 3;
        },
        key('i'),
        "toggle_pretty_json",
        |app, path| {
            assert!(!app.doc.show_pretty_json, "{path}: toggled to raw");
            // The raw view is shorter; both paths clamp the same way.
            assert_eq!(
                app.active_line,
                3.min(app.display_line_count().saturating_sub(1)),
                "{path}"
            );
        },
    );
}

#[test]
fn pretty_json_explains_why_it_does_nothing_on_both_paths() {
    both_paths(
        |app| {
            let path = app.root.join("a.txt");
            app.open_file(&path);
            app.focus = Focus::Content;
        },
        key('i'),
        "toggle_pretty_json",
        |app, path| {
            let status = app.status_message.as_ref().map(|s| s.text.clone());
            assert!(
                status.as_deref().is_some_and(|s| s.contains("JSON")),
                "{path}: {status:?}"
            );
        },
    );
}

#[test]
fn fold_toggle_expands_a_jsonl_row_on_both_paths() {
    both_paths(
        |app| {
            app.doc.virtual_file = None;
            app.current_file = Some(app.root.join("events.jsonl"));
            app.doc.is_jsonl = true;
            app.doc.jsonl_source = vec![r#"{"nested":{"ok":true}}"#.into()];
            app.doc.content = vec!["{ nested={ok=true} }".into()];
            app.active_line = 0;
            app.focus = Focus::Content;
        },
        KeyEvent::new(KeyCode::Char(' '), KeyModifiers::empty()),
        "fold_toggle",
        |app, path| assert!(app.line_count() > 1, "{path}: the row expanded"),
    );
}

#[test]
fn toggling_a_setting_changes_and_saves_the_config_itself() {
    let root = temp_tree();
    let config_path = root.join("mantis.toml");
    fs::write(&config_path, "").unwrap();
    let mut app = App::new(
        root.clone(),
        Config::default(),
        Some(config_path.clone()),
        None,
    )
    .unwrap();
    let before = app.config.content.line_numbers;
    assert!(app.run_action("toggle_line_numbers"));
    assert_eq!(
        app.config.content.line_numbers, !before,
        "the config is the setting"
    );
    let saved = fs::read_to_string(&config_path).unwrap();
    assert!(
        saved.contains("line_numbers"),
        "the change is saved: {saved}"
    );
    fs::remove_dir_all(root).ok();
}
