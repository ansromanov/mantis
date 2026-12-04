use std::collections::HashSet;
use std::fs;
use std::time::{Duration, Instant};

use super::*;

// -- debounce / tick tests ----------------------------------------------------

#[test]
fn tick_debounce_holds_while_not_quiet() {
    let mut app = create_base_app();
    app.background.tree_dirty = true;
    app.background.tree_dirty_at = Some(Instant::now());
    app.tick();
    // TREE_RELOAD_DEBOUNCE is 60 s in test builds; a freshly set timestamp
    // cannot have elapsed, so the dirty flag must remain.
    assert!(
        app.background.tree_dirty,
        "debounce must keep tree_dirty until quiet period elapses"
    );
}

#[test]
fn tick_debounce_clears_dirty_after_quiet_period() {
    let mut app = create_base_app();
    app.background.tree_dirty = true;
    app.background.tree_dirty_at = Some(Instant::now() - Duration::from_secs(61));
    app.tick();
    // Quiet period has elapsed; tick() should reload and clear the flag.
    assert!(
        !app.background.tree_dirty,
        "tree_dirty must be cleared after reload"
    );
    assert!(
        app.background.tree_dirty_at.is_none(),
        "tree_dirty_at must be cleared after reload"
    );
}

// -- apply_reloaded_config / icons interaction --------------------------------

#[test]
fn config_reload_applies_icons_default_when_no_plugin_owns_icon_map() {
    let mut app = create_base_app();
    app.config.tree.icons = true;
    // No plugin owns the icon map, so the reloaded config's default wins over
    // the value set before the reload.
    let cfg = crate::config::Config::default();
    app.apply_reloaded_config(cfg);

    assert!(
        !app.config.tree.icons,
        "reload must apply cfg.tree.icons default when no plugin owns the icon map"
    );
}

// -- helpers ------------------------------------------------------------------

fn create_base_app() -> App {
    use crate::config::Config;
    use crate::highlight::Highlighter;
    use crate::theme::Theme;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;

    let theme = Theme::default();
    let highlighter = Highlighter::new(&theme.syntax);
    let (diagnostics_tx, diagnostics_rx) = std::sync::mpsc::channel();

    App {
        root: PathBuf::from("/tmp"),
        initial_root: PathBuf::from("/tmp"),
        nodes: Vec::new(),
        expanded: HashSet::new(),
        tree_selected: 0,
        tree_scroll: 0,
        doc: Default::default(),
        content_scroll: 0,
        content_hscroll: 0,
        scroll_wrap_width: 0,
        active_line: 0,
        show_line_blame: false,
        word_wrap: false,
        current_file: None,
        diff_side_by_side: false,
        viewing_revision: None,
        viewing_revision_hash: None,
        viewing_revision_path: None,
        file_at_revision: None,
        focus: crate::app::Focus::Tree,
        last_search_query: String::new(),
        in_file_search: None,
        in_file_search_open: false,
        json_query: None,
        json_query_original: Vec::new(),
        overlays: Default::default(),
        recent_ring: Vec::new(),
        bookmark_paths: Vec::new(),
        jumps: Default::default(),
        geo: Default::default(),
        tree_revision: 0,
        tree_width: 28,
        should_quit: false,
        tab_action_request: None,
        theme,
        git: Default::default(),
        show_blame: false,
        blame_before_commit: false,
        walk_errors: 0,
        deferred: false,
        config_error: None,
        keys: crate::config::Keymap::default(),
        config: Config::default(),
        config_baseline: Config::default(),
        config_path: None,
        tree_visible_indices: None,
        tree_guide_cache: None,
        tree_affordance_cache: None,
        last_click: None,
        last_breadcrumb_click: None,
        content_scrolled_at: std::time::Instant::now() - std::time::Duration::from_secs(10),
        highlighter,
        background: Default::default(),
        display_revision: 0,
        wrap_rows: std::cell::RefCell::new(None),
        project_files: std::cell::RefCell::new(None),
        selection: None,
        drag_start: None,
        scrollbar_drag: false,
        splitter_drag: false,
        needs_clear: false,
        fold_regions: Vec::new(),
        folded: HashSet::new(),
        symbols: HashMap::new(),
        file_diagnostics: HashMap::new(),
        file_diagnostic_lines: HashMap::new(),
        diagnostics_tx,
        diagnostics_rx,
        diagnostic_seq: 0,
        latest_diagnostic_requests: HashMap::new(),
        fold_display_map: Vec::new(),
        loader: crate::app::loader::Loader::new(&Theme::default(), usize::MAX),
        loading: false,
        rendered_content: HashMap::new(),
        rendered_text: HashMap::new(),
        cursor_positions: HashMap::new(),
        rendered_active: false,
        show_raw_markdown: false,
        rendered_active_path: None,
        status_message: None,
        content_highlight_cache: RefCell::new(None),
        clipboard_capture: Vec::new(),
        command_usage: crate::command_usage::UsageStats::default(),
        follow_mode: false,
        follow_pinned: false,
        follow_candidate: None,
        follow_paused_until: None,
        log_highlight_cache: RefCell::new(HashMap::new()),
        content_revision: 0,
        filter_query: None,
        filter_display_map: Vec::new(),
        filter_cache: RefCell::new(HashMap::new()),
        filter_bar: None,
        new_version_available: None,
        update_rx: None,
    }
}

// -- status message TTL tests --------------------------------------------------

// -- git status refresh tests -------------------------------------------------

// -- Supersession (stale worker responses discarded) --------------------------

#[test]
fn test_handle_config_change_reloads_safe_settings() {
    let mut app = create_base_app();

    // Create a temporary mantis.toml config file
    let dir = tempfile::tempdir().expect("tempdir");
    let config_path = dir.path().join("mantis.toml");

    // Write a new config with safe settings changed
    let toml_content = r#"
[tree]
show_hidden = true
width = 42
indent_guides = true
icons = true

[content]
word_wrap = true
line_numbers = false
scrollbar = false
scroll_percentage = true
watch = true
show_file_info = true
"#;
    std::fs::write(&config_path, toml_content).expect("write config");

    app.config_path = Some(config_path);
    app.handle_config_change();

    // Verify that safe settings are hot-reloaded
    assert!(app.config.tree.show_hidden);
    assert_eq!(app.tree_width, 42);
    assert!(app.word_wrap);
    assert!(!app.config.content.line_numbers);
    assert!(!app.config.content.scrollbar);
    assert!(app.config.content.watch);

    // Status message should indicate config is reloaded
    let status = app.status_message.as_ref().expect("status message");
    assert!(
        status.text.contains("reloaded"),
        "got status: {:?}",
        status.text
    );
}

// -- palette sub-picker debounce ------------------------------------------------

#[test]
fn tick_flushes_palette_content_search_debounce() {
    let dir = std::env::temp_dir().join(format!("tv_refresh_palette_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.txt"), "needle in here\n").unwrap();
    let dir = dir.canonicalize().unwrap();

    let mut app = create_base_app();
    let mut s = crate::search::SearchState::new(&dir, false, false, 0, None);
    s.toggle_mode(); // content mode
    for c in "needle".chars() {
        s.push(c); // only schedules a debounced refresh
    }
    let mut p = crate::command_palette::CommandPalette::default();
    p.push('#');
    p.enter_route(crate::command_palette::RoutePicker::Search(s));
    app.overlays.command_palette = Some(p);

    let results = |app: &App| {
        app.overlays
            .command_palette
            .as_ref()
            .and_then(|p| p.route_search())
            .map(|s| s.content_results.len())
            .unwrap_or(0)
    };
    assert_eq!(results(&app), 0, "push only schedules the refresh");
    std::thread::sleep(Duration::from_millis(120));
    app.tick();
    // The tick starts the scan on a worker; later ticks pick up its result.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while results(&app) == 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        app.tick();
    }
    assert!(
        results(&app) > 0,
        "tick must flush the palette sub-picker's debounced content refresh"
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn reload_uses_range_status_when_compare_base_is_set() {
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["-c", "user.email=t@e.x", "-c", "user.name=T"])
            .args(args)
            .status()
            .unwrap();
    };
    git(&["init", "-q"]);
    fs::write(root.join("a.txt"), "hello\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "init"]);
    git(&["tag", "v0.1"]);

    // Modify a tracked file after the tag.
    fs::write(root.join("a.txt"), "modified\n").unwrap();

    let mut app = create_base_app();
    app.root = root.canonicalize().unwrap();
    app.git.status_enabled = true;
    app.git.mode = true;
    app.git.compare_base = Some("v0.1".to_string());

    assert!(app.git.status_map.is_empty());

    // Directly read the response to verify range_status is used.
    app.request_range_status("v0.1".to_string());
    let resp = app
        .loader
        .rx
        .recv_timeout(Duration::from_secs(5))
        .expect("worker should respond");
    if let LoadResponse::RangeStatus { load, error, .. } = resp {
        assert!(error.is_none(), "range_status should succeed: {error:?}");
        assert!(
            !load.status_map.is_empty(),
            "range_status must return modified files"
        );
    } else {
        panic!("expected RangeStatus response");
    }

    // Now verify that reload() dispatches range_status when compare_base is set.
    app.reload();
    // The reload dispatches range_status, not git_status_refresh, because
    // compare_base is Some. Pump to apply the response.
    app.pump_loads();

    let a = app.root.join("a.txt");
    assert!(
        app.git.status_map.contains_key(&a),
        "reload with compare_base must use range_status so changed files appear"
    );
}

#[test]
fn reload_uses_git_status_refresh_when_compare_base_is_none() {
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["-c", "user.email=t@e.x", "-c", "user.name=T"])
            .args(args)
            .status()
            .unwrap();
    };
    git(&["init", "-q"]);
    fs::write(root.join("a.txt"), "hello\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "init"]);

    // Uncommitted modification.
    fs::write(root.join("a.txt"), "modified\n").unwrap();

    let mut app = create_base_app();
    app.root = root.canonicalize().unwrap();
    app.git.status_enabled = true;
    app.git.mode = true;
    // compare_base is None — plain git mode, not compare mode.
    assert!(app.git.compare_base.is_none());

    app.reload();
    app.pump_loads();

    // The regular git status should show the uncommitted modification.
    let a = app.root.join("a.txt");
    assert!(
        app.git.status_map.contains_key(&a),
        "reload without compare_base must use git_status_refresh"
    );
}

#[test]
fn log_auto_follow_scrolls_to_bottom_on_grow() {
    let dir = tempfile::tempdir().unwrap();
    let file_path = dir.path().join("test.log");
    fs::write(&file_path, "line 1\n").unwrap();

    let mut app = create_base_app();
    app.current_file = Some(file_path.clone());
    app.doc.is_log = true;
    app.follow_mode = true;
    app.follow_pinned = true;

    // Load file
    app.open_file(&file_path);
    assert_eq!(app.line_count(), 1);

    // Setup channel for watch events
    let (tx, rx) = std::sync::mpsc::channel();
    app.background.file_watch_rx = Some(rx);
    app.background.file_watch_path = Some(file_path.clone());

    // Append to file
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(&file_path)
        .unwrap();
    use std::io::Write;
    writeln!(file, "line 2").unwrap();
    writeln!(file, "line 3").unwrap();
    drop(file);

    // Send notify event
    let mut event = notify::Event::new(notify::EventKind::Modify(notify::event::ModifyKind::Data(
        notify::event::DataChange::Any,
    )));
    event.paths = vec![file_path.clone()];
    tx.send(Ok(event)).unwrap();

    // Trigger tick/update
    app.tick();

    // The file should have grown, and follow pinning should scroll it to the bottom
    assert_eq!(app.line_count(), 3);
    assert_eq!(app.active_line, 2);
}

// -- redraw signalling ----------------------------------------------------------

/// A fully initialised app (loader worker, watchers) on a temp dir.
fn real_app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "a\n").unwrap();
    let app = App::new(
        dir.path().to_path_buf(),
        crate::config::Config::default(),
        None,
        None,
    )
    .unwrap();
    (dir, app)
}

/// Ticks until the startup work (initial git status, loads) has settled.
fn settle(app: &mut App) {
    app.content_scrolled_at = Instant::now() - Duration::from_secs(60);
    for _ in 0..200 {
        if !app.tick() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("tick() kept reporting changes on an idle app");
}

#[test]
fn tick_reports_no_change_when_nothing_happened() {
    let (_dir, mut app) = real_app();
    settle(&mut app);
    assert!(!app.tick(), "an idle tick needs no redraw");
}

#[test]
fn tick_reports_a_change_when_the_status_message_expires() {
    let (_dir, mut app) = real_app();
    settle(&mut app);
    app.status_message = Some(crate::app::types::StatusMessage::new(
        "done",
        Instant::now() - Duration::from_secs(60),
    ));
    assert!(
        app.tick(),
        "the expired message must be erased from the screen"
    );
    assert!(app.status_message.is_none());
}

#[test]
fn tick_reports_a_change_while_the_scrollbar_is_fading() {
    let (_dir, mut app) = real_app();
    settle(&mut app);
    app.content_scrolled_at = Instant::now();
    assert!(app.tick(), "the scrollbar must disappear on time");
}

#[test]
fn tick_reports_a_change_when_a_file_load_arrives() {
    let (_dir, mut app) = real_app();
    settle(&mut app);
    let file = app.root.join("loaded.txt");
    fs::write(&file, "x\n").unwrap();
    app.request_open_file(&file);
    let mut changed = false;
    for _ in 0..200 {
        if app.tick() {
            changed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(changed, "an applied load needs a redraw");
}

#[test]
fn reloading_the_config_applies_a_changed_diff_mode() {
    // The diff mode used to be copied into App at startup and was never
    // refreshed on hot-reload; it is read from the config now.
    let mut app = create_base_app();
    let mut cfg = crate::config::Config::default();
    cfg.git.diff.mode = crate::app::DiffMode::Staged;
    app.apply_reloaded_config(cfg);
    assert_eq!(app.config.git.diff.mode, crate::app::DiffMode::Staged);
}

// -- config notices on live reload ----------------------------------------------

/// Writes `text` as the app's config file and reloads it the way the watcher does.
fn reload_from(app: &mut App, text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("mantis.toml");
    std::fs::write(&path, text).expect("write config");
    app.config_path = Some(path);
    app.handle_config_change();
    dir
}

#[test]
fn a_live_reload_keeps_the_iconize_migration() {
    // Startup applied it, so a reload must too, or icons vanish the moment
    // the config file is saved.
    let mut app = create_base_app();
    let _dir = reload_from(
        &mut app,
        "[tree]\nicons = false\n\n[plugins.iconize]\nenabled = true\n",
    );
    assert!(app.config.tree.icons);
}

#[test]
fn a_live_reload_reports_deprecated_settings_and_clashes() {
    let mut app = create_base_app();
    let _dir = reload_from(
        &mut app,
        "show_hidden = true\n\n[keys]\ntoggle_wrap = [\"content:b\"]\n",
    );
    assert_eq!(app.config.notices.len(), 2, "{:?}", app.config.notices);
    let status = app.status_message.as_ref().expect("status").text.clone();
    assert!(status.starts_with("mantis.toml reloaded: "), "{status}");
    assert!(status.contains("+1 more"), "{status}");
    assert!(
        status.chars().count() < 120,
        "short enough to show: {status}"
    );
}

#[test]
fn a_clean_live_reload_still_just_says_reloaded() {
    let mut app = create_base_app();
    let _dir = reload_from(&mut app, "[tree]\nwidth = 30\n");
    assert_eq!(app.config.notices, Vec::<crate::config::Notice>::new());
    assert_eq!(
        app.status_message.as_ref().unwrap().text,
        "mantis.toml reloaded"
    );
}
