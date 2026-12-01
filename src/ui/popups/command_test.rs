use ratatui::backend::TestBackend;
use ratatui::Terminal;

use crate::app::App;
use crate::command_palette::CommandPalette;
use crate::config::Config;
use crate::ui::popups::draw_command_palette;

fn make_app(root: &std::path::Path) -> App {
    let cfg = Config {
        git: crate::config::GitConfig {
            status: false,
            ..Default::default()
        },
        ..Config::default()
    };
    App::new(root.to_path_buf(), cfg, None, None).unwrap()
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

#[test]
fn pinned_entries_show_star_prefix_when_query_empty() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = make_app(dir.path());
    // Build a palette with the help action pinned.
    let help_idx = crate::command_palette::COMMANDS
        .iter()
        .position(|c| c.action_id == "help")
        .expect("help must be in COMMANDS");
    let mut order: Vec<usize> = vec![help_idx];
    for i in 0..crate::command_palette::COMMANDS.len() {
        if i != help_idx {
            order.push(i);
        }
    }
    let keymap = app.keys().clone();
    app.overlays.command_palette = Some(CommandPalette::new(
        &keymap,
        order,
        1,
        vec![None; crate::command_palette::COMMANDS.len()],
    ));

    let backend = TestBackend::new(80, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| draw_command_palette(f, &mut app, f.area()))
        .unwrap();
    let joined = buffer_rows(&terminal).join("\n");
    assert!(
        joined.contains('★'),
        "pinned entry must render with ★ prefix when query is empty"
    );
}

#[test]
fn star_prefix_hidden_when_query_is_typed() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = make_app(dir.path());
    let help_idx = crate::command_palette::COMMANDS
        .iter()
        .position(|c| c.action_id == "help")
        .expect("help must be in COMMANDS");
    let mut order: Vec<usize> = vec![help_idx];
    for i in 0..crate::command_palette::COMMANDS.len() {
        if i != help_idx {
            order.push(i);
        }
    }
    let keymap = app.keys().clone();
    let mut palette = CommandPalette::new(
        &keymap,
        order,
        1,
        vec![None; crate::command_palette::COMMANDS.len()],
    );
    // Typing a query disables the pin prefix.
    palette.push('h');
    app.overlays.command_palette = Some(palette);

    let backend = TestBackend::new(80, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| draw_command_palette(f, &mut app, f.area()))
        .unwrap();
    let joined = buffer_rows(&terminal).join("\n");
    assert!(
        !joined.contains('★'),
        "star prefix must not appear when a query is active"
    );
}

#[test]
fn category_label_appears_in_palette_rendering() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = make_app(dir.path());
    // Select git_mode_toggle and type a query that shows it.
    let git_idx = crate::command_palette::COMMANDS
        .iter()
        .position(|c| c.action_id == "git_mode_toggle")
        .expect("git_mode_toggle must be in COMMANDS");
    let keymap = app.keys().clone();
    app.overlays.command_palette = Some(CommandPalette::new(
        &keymap,
        (0..crate::command_palette::COMMANDS.len()).collect(),
        0,
        vec![None; crate::command_palette::COMMANDS.len()],
    ));

    if let Some(p) = &mut app.overlays.command_palette {
        p.filtered = vec![git_idx];
        p.selected = 0;
    }

    let backend = TestBackend::new(80, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| draw_command_palette(f, &mut app, f.area()))
        .unwrap();
    let joined = buffer_rows(&terminal).join("\n");
    assert!(
        joined.contains("Git:"),
        "category 'Git:' should appear in command rendering"
    );
}

#[test]
fn description_appears_in_palette_rendering() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = make_app(dir.path());
    let help_idx = crate::command_palette::COMMANDS
        .iter()
        .position(|c| c.action_id == "help")
        .expect("help must be in COMMANDS");
    let keymap = app.keys().clone();
    app.overlays.command_palette = Some(CommandPalette::new(
        &keymap,
        (0..crate::command_palette::COMMANDS.len()).collect(),
        0,
        vec![None; crate::command_palette::COMMANDS.len()],
    ));

    if let Some(p) = &mut app.overlays.command_palette {
        p.filtered = vec![help_idx];
        p.selected = 0;
    }

    let backend = TestBackend::new(120, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| draw_command_palette(f, &mut app, f.area()))
        .unwrap();
    let joined = buffer_rows(&terminal).join("\n");
    assert!(
        joined.contains("keybinding"),
        "help action description should appear in rendering"
    );
}

// Modified for test requirements

// -- prefix routing rendering ----------------------------------------------------

#[test]
fn files_route_renders_title_prefix_and_results() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("hello.txt"), "hi\n").unwrap();
    let mut app = make_app(dir.path());
    let mut palette = CommandPalette::default();
    palette.push('/');
    palette.enter_route(crate::command_palette::RoutePicker::Search(
        crate::search::SearchState::new(&app.root.clone(), false, false, 0, None),
    ));
    app.overlays.command_palette = Some(palette);

    let backend = TestBackend::new(80, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| draw_command_palette(f, &mut app, f.area()))
        .unwrap();
    let joined = buffer_rows(&terminal).join("\n");
    assert!(joined.contains(" Files - "), "title shows the route label");
    assert!(joined.contains("/> "), "query bar shows the `/` prefix");
    assert!(joined.contains("hello.txt"), "file results are listed");
}

#[test]
fn goto_line_route_renders_hint() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = make_app(dir.path());
    let mut palette = CommandPalette::default();
    palette.push(':');
    palette.enter_route(crate::command_palette::RoutePicker::GotoLine(
        crate::search::GotoLineState::new(),
    ));
    app.overlays.command_palette = Some(palette);

    let backend = TestBackend::new(80, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| draw_command_palette(f, &mut app, f.area()))
        .unwrap();
    let joined = buffer_rows(&terminal).join("\n");
    assert!(
        joined.contains(" Go to Line - "),
        "title shows the route label"
    );
    assert!(
        joined.contains("Enter a line number"),
        "hint line renders for the goto route"
    );
}

#[test]
fn symbols_route_renders_symbol_name_and_source_line() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = make_app(dir.path());
    let mut palette = CommandPalette::default();
    palette.push('@');
    palette.enter_route(crate::command_palette::RoutePicker::Symbols(
        crate::search::SymbolPicker::new(
            vec![crate::code_intel::Symbol {
                name: "render_tree".into(),
                kind: "function".into(),
                line: 4,
                end_line: Some(8),
                parent: Some("App".into()),
            }],
            None,
        ),
    ));
    app.overlays.command_palette = Some(palette);

    let backend = TestBackend::new(80, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| draw_command_palette(frame, &mut app, frame.area()))
        .unwrap();
    let joined = buffer_rows(&terminal).join("\n");
    assert!(joined.contains(" Symbols - "));
    assert!(joined.contains("@> "));
    assert!(joined.contains("App::render_tree"));
    assert!(joined.contains(":5"));
}

#[test]
fn diagnostics_route_renders_message_and_source_line() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = make_app(dir.path());
    let mut palette = CommandPalette::default();
    palette.push('!');
    palette.enter_route(crate::command_palette::RoutePicker::Diagnostics(
        crate::search::DiagnosticPicker::new(vec![crate::code_intel::Diagnostic {
            line: 4,
            column: 1,
            end_line: None,
            end_column: None,
            severity: crate::code_intel::DiagnosticSeverity::Error,
            message: "bad token".into(),
            source: "ruff:E999".into(),
        }]),
    ));
    app.overlays.command_palette = Some(palette);

    let backend = TestBackend::new(80, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| draw_command_palette(frame, &mut app, frame.area()))
        .unwrap();
    let joined = buffer_rows(&terminal).join("\n");
    assert!(joined.contains(" Diagnostics - "));
    assert!(joined.contains("ruff:E999"));
    assert!(joined.contains("bad token"));
    assert!(joined.contains("error 5:2"));
}

// -- visible_window -------------------------------------------------------------

use super::visible_window;

#[test]
fn visible_window_covers_only_the_rows_that_fit() {
    assert_eq!(visible_window(0, 0, 0, 10, |_| 1), (0, 0));
    assert_eq!(visible_window(10_000, 0, 0, 10, |_| 1), (0, 10));
    // Items three rows tall: four of them cover ten rows.
    assert_eq!(visible_window(10_000, 0, 0, 10, |_| 3), (0, 4));
}

#[test]
fn visible_window_scrolls_just_enough_to_show_the_selection() {
    // Moving down past the bottom scrolls by one item.
    assert_eq!(visible_window(100, 10, 0, 10, |_| 1), (1, 11));
    // Moving up above the top scrolls to the selection.
    assert_eq!(visible_window(100, 3, 20, 10, |_| 1), (3, 13));
    // A selection visible from the previous offset keeps it.
    assert_eq!(visible_window(100, 25, 20, 10, |_| 1), (20, 30));
    // Tall items: the selected one must end inside the list.
    assert_eq!(visible_window(100, 5, 0, 10, |_| 3), (3, 7));
}

#[test]
fn visible_window_handles_the_end_of_the_list() {
    assert_eq!(visible_window(5, 4, 0, 10, |_| 1), (0, 5));
    // A stale selection past the end is clamped.
    assert_eq!(visible_window(5, 99, 0, 10, |_| 1), (0, 5));
}
