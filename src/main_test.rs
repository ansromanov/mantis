use super::*;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;

use mantis::app::App;
use mantis::config::Config;
use mantis::workspace::Tabs;

fn temp_dir() -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mantis_main_{}_{n}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn app_for(root: &Path) -> App {
    App::new(root.to_path_buf(), Config::default(), None, None).unwrap()
}

/// Scripted event source that yields a fixed queue of events, then `None`.
/// Lets tests drive `run_event_loop`/`run_app` without a real terminal.
struct ScriptedEvents {
    queue: std::collections::VecDeque<Event>,
}

impl ScriptedEvents {
    fn new(events: Vec<Event>) -> Self {
        Self {
            queue: events.into(),
        }
    }
}

impl EventSource for ScriptedEvents {
    fn next_event(&mut self, _wait: Duration) -> anyhow::Result<Option<Event>> {
        // Fail fast instead of spinning forever if a test forgets to quit.
        match self.queue.pop_front() {
            Some(event) => Ok(Some(event)),
            None => anyhow::bail!("scripted events exhausted without quitting"),
        }
    }

    fn try_next_event(&mut self) -> anyhow::Result<Option<Event>> {
        // Pop the next event without blocking; None when the queue is empty.
        Ok(self.queue.pop_front())
    }
}

/// Points `MANTIS_STATE_DIR` at an isolated dir under `root` so `run_app`
/// tests never read or write the user's real state dir (welcome flag,
/// session files). Holds the crate-wide env lock until dropped so parallel
/// tests in the same process cannot race on the env var.
/// Serialises the binary's tests that set the process-global `MANTIS_STATE_DIR`.
static STATE_DIR_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct IsolatedState {
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl IsolatedState {
    /// Fresh state dir: `run_app` sees a first run (welcome overlay shows).
    fn fresh(root: &Path) -> Self {
        let lock = STATE_DIR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let state = root.join("state");
        fs::create_dir_all(&state).unwrap();
        std::env::set_var("MANTIS_STATE_DIR", &state);
        Self { _lock: lock }
    }

    /// State dir with the welcome flag pre-set, so `run_app` skips the
    /// first-run overlay and scripted keys reach the app directly.
    fn welcome_shown(root: &Path) -> Self {
        let env = Self::fresh(root);
        mantis::session::mark_welcome_shown();
        env
    }
}

impl Drop for IsolatedState {
    fn drop(&mut self) {
        std::env::remove_var("MANTIS_STATE_DIR");
    }
}

fn key_event(c: char) -> Event {
    Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::empty()))
}

fn esc_event() -> Event {
    Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()))
}

/// Event source that reports one idle frame (`None`) before yielding a quit key,
/// exercising the loop's no-event `tick()` branch.
struct IdleThenQuit {
    yielded_idle: bool,
    quit: bool,
}

impl IdleThenQuit {
    fn new() -> Self {
        Self {
            yielded_idle: false,
            quit: false,
        }
    }
}

impl EventSource for IdleThenQuit {
    fn next_event(&mut self, _wait: Duration) -> anyhow::Result<Option<Event>> {
        if !self.yielded_idle {
            self.yielded_idle = true;
            return Ok(None);
        }
        if !self.quit {
            self.quit = true;
            return Ok(Some(key_event('q')));
        }
        anyhow::bail!("idle source exhausted without quitting")
    }

    fn try_next_event(&mut self) -> anyhow::Result<Option<Event>> {
        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// clap CLI parsing tests
// ---------------------------------------------------------------------------

#[test]
fn cli_defaults() {
    let cli = Cli::try_parse_from(["mantis"]).unwrap();
    assert!(cli.paths.is_empty());
    assert!(cli.language.is_none());
    assert!(cli.completions.is_none());
    assert!(!cli.print_man_page);
    assert!(!cli.update);
}

#[test]
fn cli_parses_path() {
    let cli = Cli::try_parse_from(["mantis", "/some/path"]).unwrap();
    assert_eq!(cli.paths, vec![PathBuf::from("/some/path")]);
}

#[test]
fn cli_parses_multiple_paths() {
    let cli = Cli::try_parse_from(["mantis", "/a", "/b", "/c"]).unwrap();
    assert_eq!(
        cli.paths,
        vec![
            PathBuf::from("/a"),
            PathBuf::from("/b"),
            PathBuf::from("/c")
        ]
    );
}

#[test]
fn cli_parses_language() {
    let cli = Cli::try_parse_from(["mantis", "--language", "rust"]).unwrap();
    assert_eq!(cli.language.as_deref(), Some("rust"));
}

#[test]
fn cli_parses_language_equals() {
    let cli = Cli::try_parse_from(["mantis", "--language=python"]).unwrap();
    assert_eq!(cli.language.as_deref(), Some("python"));
}

#[test]
fn cli_parses_language_short() {
    let cli = Cli::try_parse_from(["mantis", "-l", "go"]).unwrap();
    assert_eq!(cli.language.as_deref(), Some("go"));
}

#[test]
fn cli_parses_completions() {
    let cli = Cli::try_parse_from(["mantis", "--completions", "bash"]).unwrap();
    assert_eq!(cli.completions.as_deref(), Some("bash"));
}

#[test]
fn cli_parses_print_man_page() {
    let cli = Cli::try_parse_from(["mantis", "--print-man-page"]).unwrap();
    assert!(cli.print_man_page);
}

#[test]
fn cli_parses_update() {
    let cli = Cli::try_parse_from(["mantis", "--update"]).unwrap();
    assert!(cli.update);
}

#[test]
fn cli_parses_path_and_language() {
    let cli = Cli::try_parse_from(["mantis", "--language", "rust", "/some/path"]).unwrap();
    assert_eq!(cli.language.as_deref(), Some("rust"));
    assert_eq!(cli.paths, vec![PathBuf::from("/some/path")]);
}

#[test]
fn cli_rejects_unknown_flag() {
    let result = Cli::try_parse_from(["mantis", "--bogus"]);
    assert!(result.is_err());
}

#[test]
fn cli_allows_any_completions_value() {
    // clap stores the value as a string — validation happens in print_completions.
    let cli = Cli::try_parse_from(["mantis", "--completions", "csh"]).unwrap();
    assert_eq!(cli.completions.as_deref(), Some("csh"));
}

// ---------------------------------------------------------------------------
// print_completions / print_man_page
// ---------------------------------------------------------------------------

#[test]
fn print_completions_bash_produces_output() {
    let mut buf = Vec::new();
    let shell = clap_complete::Shell::Bash;
    let mut cmd = Cli::command();
    let name = cmd.get_name().to_string();
    clap_complete::generate(shell, &mut cmd, name, &mut buf);
    let output = String::from_utf8(buf).unwrap();
    assert!(output.contains("mantis"));
    assert!(output.contains("--language") || output.contains("--completions"));
}

#[test]
fn print_completions_zsh_produces_output() {
    let mut buf = Vec::new();
    let shell = clap_complete::Shell::Zsh;
    let mut cmd = Cli::command();
    let name = cmd.get_name().to_string();
    clap_complete::generate(shell, &mut cmd, name, &mut buf);
    let output = String::from_utf8(buf).unwrap();
    assert!(!output.is_empty());
}

#[test]
fn print_completions_errors_on_unsupported_shell() {
    let err = print_completions("csh").unwrap_err();
    let msg = format!("{err:#}");
    assert!(msg.contains("csh"));
}

#[test]
fn print_man_page_produces_output() {
    // Render the man page to a buffer and verify it has expected sections.
    let cmd = Cli::command();
    let mut buf = Vec::new();
    let man = clap_mangen::Man::new(cmd);
    man.render(&mut buf).unwrap();
    let output = String::from_utf8(buf).unwrap();
    assert!(output.contains("mantis"));
    assert!(output.contains(".TH") || output.contains(".SH"));
}

// ---------------------------------------------------------------------------
// resolve_root_and_file
// ---------------------------------------------------------------------------

#[test]
fn resolve_root_and_file_with_directory() {
    let dir = temp_dir();
    let (root, file) = resolve_root_and_file(&dir);
    assert_eq!(root, dir);
    assert!(file.is_none());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn resolve_root_and_file_with_file() {
    let dir = temp_dir();
    let file_path = dir.join("test.txt");
    fs::write(&file_path, "content").unwrap();
    let canonical = file_path.canonicalize().unwrap();
    let (root, file) = resolve_root_and_file(&canonical);
    assert_eq!(root, dir);
    assert_eq!(file, Some(canonical));
    fs::remove_dir_all(&dir).ok();
}

// ---------------------------------------------------------------------------
// resolve_input_path
// ---------------------------------------------------------------------------

#[test]
fn resolve_input_path_defaults_to_current_dir() {
    let resolved = resolve_input_path(None).unwrap();
    assert_eq!(resolved, PathBuf::from(".").canonicalize().unwrap());
}

#[test]
fn resolve_input_path_ignores_flag_like_args() {
    let resolved = resolve_input_path(Some(PathBuf::from("--bogus"))).unwrap();
    assert_eq!(resolved, PathBuf::from(".").canonicalize().unwrap());
}

#[test]
fn resolve_input_path_canonicalizes_existing_path() {
    let dir = temp_dir();
    let resolved = resolve_input_path(Some(dir.clone())).unwrap();
    assert_eq!(resolved, dir);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn resolve_input_path_errors_on_missing_path() {
    let missing = std::env::temp_dir().join("tv_definitely_missing_xyz_12345");
    assert!(resolve_input_path(Some(missing)).is_err());
}

// ---------------------------------------------------------------------------
// plan_startup
// ---------------------------------------------------------------------------

#[test]
fn plan_startup_directory_returns_launch() {
    let dir = temp_dir();
    let startup = plan_startup(vec![dir.clone()], None, false, None).unwrap();
    match startup {
        Startup::Launch { roots, file, .. } => {
            assert_eq!(roots, vec![dir.clone()]);
            assert!(file.is_none());
        }
        _ => panic!("expected Launch for a directory"),
    }
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn plan_startup_file_returns_launch_with_file() {
    let dir = temp_dir();
    let file_path = dir.join("a.txt");
    fs::write(&file_path, "hello\n").unwrap();
    let canonical = file_path.canonicalize().unwrap();
    let startup = plan_startup(vec![canonical.clone()], None, false, None).unwrap();
    match startup {
        Startup::Launch { roots, file, .. } => {
            assert_eq!(roots, vec![dir.clone()]);
            assert_eq!(file, Some(canonical));
        }
        _ => panic!("expected Launch for a file"),
    }
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn plan_startup_missing_path_errors() {
    let missing = std::env::temp_dir().join("tv_plan_missing_xyz_98765");
    assert!(plan_startup(vec![missing], None, false, None).is_err());
}

#[test]
fn plan_startup_multiple_paths_returns_one_tab_per_root() {
    let a = temp_dir();
    let b = temp_dir();
    let startup = plan_startup(vec![a.clone(), b.clone()], None, false, None).unwrap();
    match startup {
        Startup::Launch {
            roots,
            file,
            active,
        } => {
            assert_eq!(roots, vec![a.clone(), b.clone()]);
            assert!(file.is_none());
            assert_eq!(active, 0);
        }
        _ => panic!("expected Launch for multiple directories"),
    }
    fs::remove_dir_all(&a).ok();
    fs::remove_dir_all(&b).ok();
}

#[test]
fn plan_startup_piped_stdin_with_no_path_returns_pager() {
    let startup = plan_startup(vec![], Some("rust".to_string()), true, None).unwrap();
    match startup {
        Startup::Pager { root, language } => {
            assert_eq!(root, PathBuf::from(".").canonicalize().unwrap());
            assert_eq!(language.as_deref(), Some("rust"));
        }
        _ => panic!("expected Pager when stdin is piped and no path is given"),
    }
}

#[test]
fn plan_startup_piped_stdin_with_flag_arg_returns_pager() {
    // A flag-like first arg (e.g. `mantis --language rust < file`) must not be
    // mistaken for a path argument.
    let startup = plan_startup(vec![PathBuf::from("--language")], None, true, None).unwrap();
    assert!(matches!(startup, Startup::Pager { .. }));
}

#[test]
fn plan_startup_piped_stdin_with_real_path_returns_launch() {
    // An explicit path argument takes precedence over piped stdin.
    let dir = temp_dir();
    let startup = plan_startup(vec![dir.clone()], None, true, None).unwrap();
    assert!(matches!(startup, Startup::Launch { .. }));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn plan_startup_no_path_without_piped_stdin_returns_launch() {
    let startup = plan_startup(vec![], None, false, None).unwrap();
    match startup {
        Startup::Launch { roots, file, .. } => {
            assert_eq!(roots, vec![PathBuf::from(".").canonicalize().unwrap()]);
            assert!(file.is_none());
        }
        _ => panic!("expected Launch when stdin is a tty"),
    }
}

#[test]
fn plan_startup_restore_used_when_no_paths_given() {
    let a = temp_dir();
    let b = temp_dir();
    let restore = mantis::session::WorkspaceState {
        roots: vec![a.clone(), b.clone()],
        active: 1,
    };
    let startup = plan_startup(vec![], None, false, Some(restore)).unwrap();
    match startup {
        Startup::Launch {
            roots,
            file,
            active,
        } => {
            assert_eq!(roots, vec![a.clone(), b.clone()]);
            assert!(file.is_none());
            assert_eq!(active, 1);
        }
        _ => panic!("expected Launch from a restored workspace"),
    }
    fs::remove_dir_all(&a).ok();
    fs::remove_dir_all(&b).ok();
}

#[test]
fn plan_startup_explicit_paths_override_restore() {
    let explicit = temp_dir();
    let restored = temp_dir();
    let restore = mantis::session::WorkspaceState {
        roots: vec![restored.clone()],
        active: 0,
    };
    let startup = plan_startup(vec![explicit.clone()], None, false, Some(restore)).unwrap();
    match startup {
        Startup::Launch { roots, .. } => assert_eq!(roots, vec![explicit.clone()]),
        _ => panic!("expected Launch for the explicit path"),
    }
    fs::remove_dir_all(&explicit).ok();
    fs::remove_dir_all(&restored).ok();
}

// ---------------------------------------------------------------------------
// dispatch_event
// ---------------------------------------------------------------------------

#[test]
fn dispatch_event_routes_key_to_handler() {
    let dir = temp_dir();
    let mut tabs = Tabs::new(vec![app_for(&dir)], 0);
    dispatch_event(&mut tabs, key_event('q'));
    assert!(tabs.active_app().should_quit);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn dispatch_event_ignores_non_key_mouse_events() {
    let dir = temp_dir();
    let mut tabs = Tabs::new(vec![app_for(&dir)], 0);
    dispatch_event(&mut tabs, Event::FocusGained);
    assert!(!tabs.active_app().should_quit);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn dispatch_event_routes_mouse_event() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut tabs = Tabs::new(vec![app_for(&dir)], 0);
    let mouse = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 0,
        row: 0,
        modifiers: KeyModifiers::empty(),
    });
    // Just needs to route to handle_mouse without panicking.
    dispatch_event(&mut tabs, mouse);
    assert!(!tabs.active_app().should_quit);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn dispatch_event_switches_tab_on_strip_click() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let a = temp_dir();
    let b = temp_dir();
    let mut tabs = Tabs::new(vec![app_for(&a), app_for(&b)], 0);
    tabs.strip_area = ratatui::layout::Rect::new(0, 0, 30, 4);
    // Row 1 is the first workspace row inside the list's top border.
    let mouse = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 3,
        row: 1,
        modifiers: KeyModifiers::empty(),
    });
    // Force-select tab 1 first so the click actually changes something.
    tabs.active = 1;
    dispatch_event(&mut tabs, mouse);
    assert_eq!(
        tabs.active, 0,
        "clicking the first tab's label must switch to it"
    );
    fs::remove_dir_all(&a).ok();
    fs::remove_dir_all(&b).ok();
}

// ---------------------------------------------------------------------------
// event loop
// ---------------------------------------------------------------------------

#[test]
fn event_loop_key_quit_sets_should_quit() {
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut app = app_for(&dir);
    assert!(!app.should_quit);
    app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::empty()));
    assert!(app.should_quit);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn event_loop_key_search_toggles_search() {
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut app = app_for(&dir);
    assert!(app
        .overlays
        .command_palette
        .as_ref()
        .and_then(|p| p.route_search())
        .is_none());
    // ctrl+f opens the full-text content search overlay.
    app.focus = mantis::app::Focus::Content;
    app.current_file = None;
    app.handle_key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
    assert!(app
        .overlays
        .command_palette
        .as_ref()
        .and_then(|p| p.route_search())
        .is_some());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()));
    assert!(app
        .overlays
        .command_palette
        .as_ref()
        .and_then(|p| p.route_search())
        .is_none());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn event_loop_key_theme_toggles_picker() {
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut app = app_for(&dir);
    assert!(app.overlays.theme_picker.is_none());
    app.handle_key(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::empty()));
    assert!(app.overlays.theme_picker.is_some());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()));
    assert!(app.overlays.theme_picker.is_none());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn event_loop_key_help_toggles() {
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut app = app_for(&dir);
    assert!(!app.overlays.show_help);
    app.handle_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::empty()));
    assert!(app.overlays.show_help);
    app.handle_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::empty()));
    assert!(!app.overlays.show_help);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn event_loop_key_command_palette_toggles() {
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut app = app_for(&dir);
    assert!(app.overlays.command_palette.is_none());
    // command_palette = ctrl+p; matching is case-insensitive so an
    // uppercase event (CapsLock / stray Shift) must open it too.
    app.handle_key(KeyEvent::new(KeyCode::Char('P'), KeyModifiers::CONTROL));
    assert!(app.overlays.command_palette.is_some());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()));
    assert!(app.overlays.command_palette.is_none());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn run_event_loop_quits_on_q() {
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut tabs = Tabs::new(vec![app_for(&dir)], 0);
    let backend = TestBackend::new(80, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let mut events = ScriptedEvents::new(vec![key_event('q')]);
    run_event_loop(&mut terminal, &mut tabs, &mut events).unwrap();
    assert!(tabs.active_app().should_quit);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn run_event_loop_processes_events_before_quit() {
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut tabs = Tabs::new(vec![app_for(&dir)], 0);
    let backend = TestBackend::new(80, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    // Open search, close it, then quit; the loop renders between each event.
    let mut events = ScriptedEvents::new(vec![key_event('/'), esc_event(), key_event('q')]);
    run_event_loop(&mut terminal, &mut tabs, &mut events).unwrap();
    assert!(tabs.active_app().should_quit);
    assert!(tabs.active_app().overlays.command_palette.is_none());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn run_event_loop_handles_idle_none_event() {
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut tabs = Tabs::new(vec![app_for(&dir)], 0);
    let backend = TestBackend::new(80, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    // An idle frame (None) then quit exercises the no-event tick() path.
    let mut events = IdleThenQuit::new();
    run_event_loop(&mut terminal, &mut tabs, &mut events).unwrap();
    assert!(tabs.active_app().should_quit);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn render_frame_clears_when_requested() {
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut tabs = Tabs::new(vec![app_for(&dir)], 0);
    tabs.active_app_mut().needs_clear = true;
    let backend = TestBackend::new(80, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    render_frame(&mut terminal, &mut tabs).unwrap();
    assert!(!tabs.active_app().needs_clear);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn render_frame_draws_workspace_list_above_the_tree_with_multiple_tabs() {
    let a = temp_dir();
    let b = temp_dir();
    let mut tabs = Tabs::new(vec![app_for(&a), app_for(&b)], 0);
    let backend = TestBackend::new(80, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    render_frame(&mut terminal, &mut tabs).unwrap();
    let list = tabs.strip_area;
    assert_eq!(list.height, 4, "two workspace rows plus borders");
    assert_eq!((list.x, list.y), (0, 0));
    let tree = tabs.active_app().geo.tree_area;
    assert!(
        tree.x >= list.x && tree.right() <= list.right(),
        "tree shares the list's column"
    );
    assert!(tree.y >= list.bottom(), "the tree must sit below the list");
    assert!(tabs.active_app().geo.content_area.y < list.bottom());
    fs::remove_dir_all(&a).ok();
    fs::remove_dir_all(&b).ok();
}

// ---------------------------------------------------------------------------
// run_app
// ---------------------------------------------------------------------------

#[test]
fn run_app_builds_and_runs_to_quit() {
    let dir = temp_dir();
    let _state = IsolatedState::welcome_shown(&dir);
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let backend = TestBackend::new(80, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let mut events = ScriptedEvents::new(vec![key_event('q')]);
    run_app(
        &mut terminal,
        vec![dir.clone()],
        0,
        InitialContent::None,
        &mut events,
    )
    .unwrap();
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn run_app_opens_one_tab_per_root_and_persists_the_workspace_on_quit() {
    let a = temp_dir();
    let b = temp_dir();
    let _state = IsolatedState::welcome_shown(&a);
    fs::write(a.join("a.txt"), "hello\n").unwrap();
    fs::write(b.join("b.txt"), "hello\n").unwrap();
    let backend = TestBackend::new(80, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let mut events = ScriptedEvents::new(vec![key_event('q')]);
    run_app(
        &mut terminal,
        vec![a.clone(), b.clone()],
        1,
        InitialContent::None,
        &mut events,
    )
    .unwrap();
    let workspace = mantis::session::load_workspace().expect("quitting must persist the workspace");
    assert_eq!(workspace.roots, vec![a.clone(), b.clone()]);
    assert_eq!(workspace.active, 1);
    fs::remove_dir_all(&a).ok();
    fs::remove_dir_all(&b).ok();
}

#[test]
fn run_app_opens_and_reveals_file() {
    let dir = temp_dir();
    let _state = IsolatedState::welcome_shown(&dir);
    let file_path = dir.join("a.txt");
    fs::write(&file_path, "hello\nworld\n").unwrap();
    let backend = TestBackend::new(80, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    // Opening a file switches focus to Content, where the tree-scoped `q`
    // quit binding doesn't apply; use the global ctrl+c binding instead.
    let mut events = ScriptedEvents::new(vec![Event::Key(KeyEvent::new(
        KeyCode::Char('c'),
        KeyModifiers::CONTROL,
    ))]);
    run_app(
        &mut terminal,
        vec![dir.clone()],
        0,
        InitialContent::File(file_path),
        &mut events,
    )
    .unwrap();
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn explicit_file_selection_replaces_restored_session_file() {
    let dir = temp_dir();
    let _state = IsolatedState::welcome_shown(&dir);
    let old_file = dir.join("old.txt");
    let requested = dir.join("requested.json");
    fs::write(&old_file, "old\n").unwrap();
    fs::write(&requested, "{\"selected\":true}\n").unwrap();

    let mut app = app_for(&dir);
    app.open_file(&old_file);
    app.save_session();

    let mut restored = app_for(&dir);
    restored.current_file = None;
    restored.open_and_reveal(&requested);

    assert_eq!(restored.current_file.as_deref(), Some(requested.as_path()));
    assert!(restored
        .doc
        .content
        .iter()
        .any(|line| line.contains("selected")));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn run_app_surfaces_config_error_without_failing() {
    let dir = temp_dir();
    let _state = IsolatedState::welcome_shown(&dir);
    fs::write(dir.join("mantis.toml"), "garbage [[[ = 1").unwrap();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let backend = TestBackend::new(80, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let mut events = ScriptedEvents::new(vec![key_event('q')]);
    // A bad config is reported (to stderr) but must not abort the run.
    run_app(
        &mut terminal,
        vec![dir.clone()],
        0,
        InitialContent::None,
        &mut events,
    )
    .unwrap();
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn run_app_first_run_shows_welcome_then_esc_dismisses_and_persists() {
    let dir = temp_dir();
    let _state = IsolatedState::fresh(&dir);
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let backend = TestBackend::new(80, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    // On a fresh state dir the welcome overlay swallows keys until Esc
    // dismisses it; only then does `q` reach the tree-scoped quit binding.
    let mut events = ScriptedEvents::new(vec![esc_event(), key_event('q')]);
    run_app(
        &mut terminal,
        vec![dir.clone()],
        0,
        InitialContent::None,
        &mut events,
    )
    .unwrap();
    assert!(
        mantis::session::is_welcome_shown(),
        "dismissing the welcome overlay must persist the flag"
    );
    fs::remove_dir_all(&dir).ok();
}

// ---------------------------------------------------------------------------
// misc helpers
// ---------------------------------------------------------------------------

#[test]
fn config_error_surfaces_from_invalid_toml() {
    let dir = temp_dir();
    fs::write(dir.join("mantis.toml"), "garbage [[[ = 1").unwrap();
    let (_cfg, _path, err) = mantis::config::load(&dir);
    assert!(err.is_some());
    assert!(err.unwrap().contains("mantis.toml"));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn restore_terminal_is_idempotent() {
    // Calling restore_terminal() multiple times must not panic even when the
    // terminal is not in raw/alternate-screen mode.
    mantis::app::restore_terminal();
    mantis::app::restore_terminal();
}

#[cfg(unix)]
#[test]
fn redirect_stdin_to_tty_reports_missing_controlling_terminal() {
    let err = redirect_stdin_to_tty_with(|| Err(std::io::Error::other("no controlling terminal")))
        .expect_err("missing controlling terminal should be reported");
    assert!(err.to_string().contains("failed to open /dev/tty"));
}

#[test]
fn should_render_skips_an_unchanged_idle_screen() {
    let now = std::time::Instant::now();
    let just_now = Some(now);
    // Idle, nothing changed, rendered a moment ago: no frame.
    assert!(!should_render(false, false, just_now, now));
    // First frame, a change, or recent input: draw.
    assert!(should_render(false, false, None, now));
    assert!(should_render(true, false, just_now, now));
    assert!(should_render(false, true, just_now, now));
    // Heartbeat: an idle screen is still redrawn once per IDLE_HEARTBEAT.
    let long_ago = Some(now - IDLE_HEARTBEAT);
    assert!(should_render(false, false, long_ago, now));
}

// SAFETY: plain libc calls on a descriptor this code owns, with pointers to live local buffers.
#[allow(unsafe_code)]
#[cfg(unix)]
#[test]
fn detaching_a_dead_output_makes_later_writes_succeed() {
    use std::os::unix::io::FromRawFd;
    // A pipe with its read end closed stands in for a terminal that went away:
    // writing to it fails, like stderr after the window is closed.
    let mut fds = [0; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    unsafe { libc::close(fds[0]) };
    let dead = fds[1];
    let write = |fd: libc::c_int| unsafe { libc::write(fd, b"x".as_ptr().cast(), 1) };
    assert_eq!(write(dead), -1, "writing to the dead pipe fails");

    detach_fds(&[dead]).unwrap();
    assert_eq!(write(dead), 1, "after detaching, writes go to /dev/null");
    drop(unsafe { std::fs::File::from_raw_fd(dead) });
}

#[test]
fn the_termination_watchdog_exits_when_shutdown_hangs() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    static REQUESTED: AtomicBool = AtomicBool::new(false);
    let exits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&exits);
    std::thread::spawn(move || {
        termination_watchdog(
            &REQUESTED,
            Duration::from_millis(1),
            Duration::from_millis(20),
            || {
                counter.fetch_add(1, Ordering::SeqCst);
            },
        )
    });
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(exits.load(Ordering::SeqCst), 0, "no signal, no exit");
    REQUESTED.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        exits.load(Ordering::SeqCst),
        1,
        "a hung shutdown is ended once the grace period passes"
    );
}
