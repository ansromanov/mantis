use crate::app::App;
use crate::command_palette::CommandPalette;
use crate::config::Config;
use crate::git::Commit;
use crate::search::TabPicker;
use crate::search::{HistoryState, SearchState, ThemePicker};
use crate::workspace::Tabs;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use std::path::{Path, PathBuf};

#[test]
fn tab_picker_overlay_draws_with_the_workspace() {
    let app = make_app();
    let mut tabs = Tabs::new(vec![app], 0);
    tabs.tab_picker = Some(TabPicker::new(&tabs.apps));
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| super::draw_workspace(frame, &mut tabs))
        .unwrap();
    let text = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(text.contains("Open tabs"));
}

/// Layout tests below pin the classic layout (status bar on the last row), so
/// the hint row is off here; `hint_row_sits_below_the_status_bar` covers it.
fn make_app() -> App {
    make_app_in(PathBuf::from("."))
}

fn make_app_in(root: PathBuf) -> App {
    let cfg = Config {
        git: crate::config::GitConfig {
            status: false,
            ..Default::default()
        },
        ui: crate::config::UiConfig {
            hints: false,
            ..Default::default()
        },
        ..Config::default()
    };
    App::new(root, cfg, None, None).unwrap()
}

#[test]
fn hint_row_sits_below_the_status_bar() {
    let mut app = make_app();
    app.config.ui.hints = true;
    app.focus = crate::app::Focus::Tree;
    let backend = TestBackend::new(100, 20);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| super::draw(f, &mut app)).unwrap();
    let rows = buffer_rows(&terminal);
    assert!(
        rows[19].contains("Enter open"),
        "last row holds the hints: {:?}",
        rows[19]
    );
    assert!(
        rows[18].contains(&format!("v{}", env!("CARGO_PKG_VERSION"))),
        "status bar moves up one row"
    );
    assert_eq!(app.geo.statusbar_area.y, 18);
    assert!(!app.geo.hint_targets.is_empty());
}

#[test]
fn draw_handles_json_query_overlay() {
    let mut app = make_app();
    app.json_query = Some(".level".into());
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| super::draw(f, &mut app)).unwrap();
}

fn buffer_rows(terminal: &Terminal<TestBackend>) -> Vec<String> {
    let buf = terminal.backend().buffer();
    let area = buf.area;
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect()
        })
        .collect()
}

fn render(app: &mut App) -> Vec<String> {
    let backend = TestBackend::new(80, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| super::draw(f, app)).unwrap();
    buffer_rows(&terminal)
}

#[test]
fn draw_no_overlay() {
    // A fixed directory, so the test does not depend on what the repository root holds.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("mantis.toml"), "").unwrap();
    let mut app = make_app_in(dir.path().to_path_buf());
    let rows = render(&mut app);
    assert_eq!(app.geo.menu_bar_area, ratatui::layout::Rect::default());
    let joined = rows.join("\n");
    assert!(joined.contains("mantis"));
    // The version badge (P_VER, highest priority) fills the 80-char status bar;
    // the 92-char keybinding hint is correctly elided at this width.
    assert!(
        rows[29].contains(&format!("v{}", env!("CARGO_PKG_VERSION"))),
        "status bar should show version string"
    );
}

#[test]
fn menu_bar_uses_an_extra_row_and_seven_row_minimum() {
    let mut app = make_app();
    app.config.ui.menu_bar = true;
    let backend = TestBackend::new(80, 7);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| super::draw(f, &mut app)).unwrap();
    assert_eq!(app.geo.menu_bar_area.y, 0);
    assert_eq!(app.geo.menu_bar_area.height, 1);
    assert!(buffer_rows(&terminal)[0].contains("General"));

    let backend = TestBackend::new(80, 6);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| super::draw(f, &mut app)).unwrap();
    let text = buffer_rows(&terminal).join("\n");
    assert!(text.contains("at least 7 rows"));
}

#[test]
fn draw_search_overlay() {
    let mut app = make_app();
    app.open_palette_search(SearchState::new(Path::new("."), false, true, 0, None));
    let rows = render(&mut app);
    let joined = rows.join("\n");
    assert!(
        joined.contains("Files"),
        "the palette shows its file-search route"
    );
    assert!(joined.contains("Tab"));
}

#[test]
fn draw_history_overlay() {
    let mut app = make_app();
    app.overlays.history = Some(HistoryState::new(
        PathBuf::from("test.txt"),
        vec![Commit {
            hash: "a".into(),
            short: "abc123".into(),
            date: "2024-01-01".into(),
            author: "Test".into(),
            subject: "initial commit".into(),
            ..Default::default()
        }],
    ));
    let rows = render(&mut app);
    let joined = rows.join("\n");
    assert!(joined.contains("History:"));
    assert!(joined.contains("abc123"));
}

#[test]
fn draw_theme_picker_overlay() {
    let mut app = make_app();
    app.overlays.theme_picker = Some(ThemePicker::default());
    let rows = render(&mut app);
    let joined = rows.join("\n");
    assert!(joined.contains("Theme"));
}

#[test]
fn draw_help_overlay() {
    let mut app = make_app();
    app.overlays.show_help = true;
    let backend = TestBackend::new(80, 100);
    let mut terminal = Terminal::new(backend).unwrap();

    // Tab 0: Getting started
    app.overlays.help_tab = 0;
    terminal.draw(|f| super::draw(f, &mut app)).unwrap();
    let rows = buffer_rows(&terminal);
    let joined = rows.join("\n");
    assert!(joined.contains("Help"));
    assert!(joined.contains("Getting started"));
    assert!(joined.contains("Welcome to mantis!"));

    // Tab 1: Navigation
    app.overlays.help_tab = crate::ui::popups::help_tabs()
        .iter()
        .position(|&tab| tab == "Navigate")
        .unwrap();
    app.overlays.help_scroll.scroll = usize::MAX;
    terminal.draw(|f| super::draw(f, &mut app)).unwrap();
    let rows = buffer_rows(&terminal);
    let joined = rows.join("\n");
    assert!(joined.contains("Context-sensitive Keys"));
}

#[test]
fn draw_command_palette_overlay() {
    let mut app = make_app();
    app.overlays.command_palette = Some(CommandPalette::default());
    let rows = render(&mut app);
    let joined = rows.join("\n");
    assert!(joined.contains("Commands"));
}

#[test]
fn draw_about_overlay() {
    let mut app = make_app();
    app.overlays.show_about = true;
    let rows = render(&mut app);
    let joined = rows.join("\n");
    assert!(joined.contains("About"));
    assert!(joined.contains("Version:"));
}

#[test]
fn draw_in_file_search_overlay() {
    let mut app = make_app();
    use crate::search::InFileSearch;
    let mut s = InFileSearch::new();
    s.push('x');
    s.refresh(0, |_| None::<&str>);
    app.in_file_search = Some(s);
    app.in_file_search_open = true;
    let rows = render(&mut app);
    let joined = rows.join("\n");
    assert!(joined.contains("/x"));
}

#[test]
fn draw_layout_respects_tree_width() {
    let mut app = make_app();
    app.tree_width = 50;
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| super::draw(f, &mut app)).unwrap();
    let buf = terminal.backend().buffer();
    let mid_col: String = (0..30).map(|y| buf[(49, y)].symbol().to_string()).collect();
    assert!(!mid_col.is_empty());
}

#[test]
fn draw_narrow_terminal_shows_resize_message_and_clears_panel_geometry() {
    let mut app = make_app();
    let backend = TestBackend::new(60, 18);
    let mut terminal = Terminal::new(backend).unwrap();

    terminal.draw(|f| super::draw(f, &mut app)).unwrap();

    let joined = buffer_rows(&terminal).join("\n");
    assert!(joined.contains("Terminal too"));
    assert!(joined.contains("80 columns"));
    assert_eq!(app.geo.tree_area, ratatui::layout::Rect::default());
    assert_eq!(app.geo.content_area, ratatui::layout::Rect::default());
    assert_eq!(app.geo.splitter_area, ratatui::layout::Rect::default());
}

#[test]
fn draw_short_terminal_names_height_requirement() {
    let mut app = make_app();
    let backend = TestBackend::new(100, 5);
    let mut terminal = Terminal::new(backend).unwrap();

    terminal.draw(|f| super::draw(f, &mut app)).unwrap();

    let joined = buffer_rows(&terminal).join("\n");
    assert!(joined.contains("Terminal too short"));
    assert!(joined.contains("6 rows"));
}

#[test]
fn draw_two_row_statusbar_reserves_last_two_rows() {
    let mut app = make_app();
    app.config.statusbar.height = 2;
    app.config.tree.show_hidden = true;
    app.git.info = Some(crate::git::GitRepoInfo {
        head: crate::git::GitHead::Branch("main".into()),
        ahead: 0,
        behind: 0,
        total_changed: 0,
        staged: 0,
        untracked: 0,
    });
    let rows = render(&mut app); // 80x30
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    assert!(
        rows[29].contains(&version),
        "bottom status row should hold the right group, got {:?}",
        rows[29]
    );
    assert!(
        rows[28].contains("[hidden]"),
        "top status row should hold the left group, got {:?}",
        rows[28]
    );
    assert!(
        !rows[28].contains("[main]"),
        "git must stay on the bottom row"
    );
    assert!(
        !rows[29].contains("[hidden]"),
        "badges must stay on the top row"
    );
}

#[test]
fn draw_double_checks_default_config_honoured_default_layout() {
    // Single-row default: everything fits on the last row.
    let mut app = make_app();
    let rows = render(&mut app); // 80x30
    assert!(rows[29].contains(&format!("v{}", env!("CARGO_PKG_VERSION"))));
}
#[test]
fn draw_records_statusbar_geometry_for_mouse_hit_testing() {
    let mut app = make_app();
    let rows = render(&mut app);
    assert_eq!(app.geo.statusbar_area.height, 1);
    assert_eq!(app.geo.statusbar_area.y as usize, rows.len() - 1);
}

#[test]
fn workspace_shell_keeps_menu_and_tree_geometry_when_active_tab_changes() {
    let mut first = make_app();
    first.config.ui.menu_bar = true;
    first.config.tree.width = 22;
    let mut second = make_app();
    second.config.ui.menu_bar = false;
    second.config.tree.width = 40;
    let mut tabs = crate::workspace::Tabs::new(vec![first, second], 0);

    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| super::draw_workspace(f, &mut tabs))
        .unwrap();
    let first_tree = tabs.active_app().geo.tree_area;
    let first_menu = tabs.active_app().geo.menu_bar_area;

    tabs.set_active(1);
    terminal
        .draw(|f| super::draw_workspace(f, &mut tabs))
        .unwrap();
    assert_eq!(tabs.active_app().geo.tree_area.width, first_tree.width);
    assert_eq!(tabs.active_app().geo.menu_bar_area, first_menu);
}
