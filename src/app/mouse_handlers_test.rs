use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use crate::app::App;
use crate::app::Focus;
use crate::config::Config;
use crate::list_picker::ListPicker;

use super::{handle_picker_mouse, PickerMouseAction};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_tree() -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tv_mouse_test_{}_{n}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let long: String = (1..=200).map(|i| format!("line {i}\n")).collect();
    fs::write(dir.join("long.txt"), long).unwrap();
    dir.canonicalize().unwrap()
}

fn tree_with_dir() -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tv_mouse_dir_test_{}_{n}", std::process::id()));
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    fs::write(dir.join("b.txt"), "world\n").unwrap();
    dir.canonicalize().unwrap()
}

fn app_for(root: &std::path::Path) -> App {
    App::new(root.to_path_buf(), Config::default(), None, None).unwrap()
}

#[test]
fn clicking_outside_bookmarks_closes_picker() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.bookmarks = Some(crate::search::RecentFilesState::new(vec![
        root.join("long.txt")
    ]));
    app.geo.recent_area = Rect::new(10, 10, 20, 5);
    app.handle_mouse(left_down_at(0, 0));
    assert!(app.overlays.bookmarks.is_none());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn double_clicking_symbol_result_jumps_to_declaration() {
    let root = temp_tree();
    let mut app = app_for(&root);
    let path = root.join("long.txt");
    app.open_file(&path);
    app.focus = Focus::Content;
    app.symbols.insert(
        path.clone(),
        vec![crate::code_intel::Symbol {
            name: "target".into(),
            kind: "function".into(),
            line: 8,
            end_line: Some(10),
            parent: None,
        }],
    );
    let mut palette = crate::command_palette::CommandPalette::default();
    palette.enter_route(crate::command_palette::RoutePicker::Symbols(
        crate::search::SymbolPicker::new(app.symbols.get(&path).unwrap().clone(), None),
    ));
    app.overlays.command_palette = Some(palette);
    app.geo.command_palette_area = Rect::new(10, 5, 40, 8);

    app.handle_mouse(left_down_at(11, 5));
    app.handle_mouse(left_down_at(11, 5));

    assert!(app.overlays.command_palette.is_none());
    assert_eq!(app.active_line, 8);
    fs::remove_dir_all(root).ok();
}

fn left_down_at(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: crossterm::event::KeyModifiers::empty(),
    }
}

fn scroll_down_at(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column,
        row,
        modifiers: crossterm::event::KeyModifiers::empty(),
    }
}

fn scroll_up_at(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::ScrollUp,
        column,
        row,
        modifiers: crossterm::event::KeyModifiers::empty(),
    }
}

fn right_down_at(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Right),
        column,
        row,
        modifiers: crossterm::event::KeyModifiers::empty(),
    }
}

#[test]
fn statusbar_segment_click_opens_revision_picker_and_blank_space_is_noop() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.geo.statusbar_area = Rect::new(0, 0, 30, 1);
    app.geo.statusbar_segments = vec![(crate::ui::statusbar::StatusSegment::Git, 4, 14, 0)];

    app.handle_mouse(left_down_at(7, 0));
    assert_eq!(
        app.overlays
            .revision_picker
            .as_ref()
            .map(|picker| picker.tab),
        Some(crate::search::RevisionTab::Branches)
    );

    app.overlays.revision_picker = None;
    app.handle_mouse(left_down_at(20, 0));
    assert!(app.overlays.revision_picker.is_none());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn statusbar_overlay_hint_line_has_no_click_targets() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.install_palette_goto_line(crate::search::GotoLineState::new());
    app.geo.statusbar_area = Rect::new(0, 0, 30, 1);
    app.geo.statusbar_segments.clear();

    app.handle_mouse(left_down_at(5, 0));
    // The hint row has no targets: the click only dismisses the popup (like
    // any click outside a popup) and never reaches a status-bar segment.
    assert!(app.overlays.revision_picker.is_none());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scrolling_content_marks_session_dirty() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    // Give the content pane a real area so the scroll has somewhere to land and
    // content_scroll_max() is non-zero.
    app.geo.content_area = Rect {
        x: 40,
        y: 0,
        width: 40,
        height: 10,
    };
    app.background.session_dirty = false;
    app.handle_mouse(scroll_down_at(50, 5));
    assert!(
        app.content_scroll > 0,
        "precondition: scrolling inside the content area must move content_scroll"
    );
    assert!(
        app.background.session_dirty,
        "scrolling content with the mouse must mark the session dirty so scroll position persists"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scroll_up_at_content_top_is_noop() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.geo.content_area = Rect {
        x: 40,
        y: 0,
        width: 40,
        height: 10,
    };
    assert_eq!(app.content_scroll, 0, "precondition: starts at top");
    app.background.session_dirty = false;
    app.handle_mouse(scroll_up_at(50, 5));
    assert_eq!(
        app.content_scroll, 0,
        "wheel-up at the first line must stay at the top"
    );
    assert!(
        !app.background.session_dirty,
        "wheel-up at a bound must not mark the session dirty since scroll state did not change"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn wheel_scrolling_keeps_text_cursor_visible() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.geo.content_area = Rect {
        x: 40,
        y: 0,
        width: 40,
        height: 10,
    };
    app.active_line = 0;

    app.handle_mouse(scroll_down_at(50, 5));

    assert_eq!(app.content_scroll, 3);
    assert_eq!(app.active_line, 3);

    app.handle_mouse(scroll_up_at(50, 5));

    assert_eq!(app.content_scroll, 0);
    assert_eq!(
        app.active_line, 3,
        "cursor should remain visible when scrolling up"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scroll_outside_content_does_not_mark_dirty() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.geo.content_area = Rect {
        x: 40,
        y: 0,
        width: 40,
        height: 10,
    };
    app.geo.tree_area = Rect {
        x: 0,
        y: 0,
        width: 40,
        height: 10,
    };
    app.background.session_dirty = false;
    // Scroll over the tree pane: content_scroll is untouched, so no session write.
    app.handle_mouse(scroll_down_at(5, 5));
    assert_eq!(app.content_scroll, 0, "content scroll must be unchanged");
    assert!(
        !app.background.session_dirty,
        "scrolling outside the content pane must not mark the session dirty"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn help_overlay_intercepts_wheel_before_content_pane() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 10,
    };
    app.overlays.show_help = true;
    app.handle_mouse(scroll_down_at(40, 5));
    assert_eq!(
        app.overlays.help_scroll.scroll, 3,
        "wheel scroll while the help overlay is open must move help_scroll, not content_scroll"
    );
    assert_eq!(
        app.content_scroll, 0,
        "help overlay must intercept the wheel event before it reaches the content pane"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn help_overlay_wheel_up_does_not_underflow() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.show_help = true;
    app.handle_mouse(scroll_up_at(40, 5));
    assert_eq!(
        app.overlays.help_scroll.scroll, 0,
        "wheel-up at the top of the help overlay must saturate at zero"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn closed_in_file_search_does_not_capture_mouse_wheel() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.in_file_search = Some(crate::search::InFileSearch::new());
    app.in_file_search_open = false;
    app.in_file_search.as_mut().unwrap().matches = vec![
        crate::search::InFileMatch {
            line: 0,
            col: 0,
            len: 1,
        },
        crate::search::InFileMatch {
            line: 1,
            col: 0,
            len: 1,
        },
    ];
    app.handle_mouse(scroll_down_at(40, 5));
    assert_eq!(app.in_file_search.as_ref().unwrap().current, 0);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn help_overlay_mouse_click_actions() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.show_help = true;
    app.geo.help_area = Rect {
        x: 10,
        y: 10,
        width: 80,
        height: 20,
    };
    app.overlays.help_tab = 0;

    // Left click outside: should close help overlay and reset tab
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 5,
        row: 5,
        modifiers: crossterm::event::KeyModifiers::empty(),
    });
    assert!(!app.overlays.show_help);
    assert_eq!(app.overlays.help_tab, 0);

    // Reopen help
    app.overlays.show_help = true;
    // Click on Tab 1 "Navigation" (ranges are computed from help_area.x + 1 which is 11)
    let ranges = crate::ui::popups::help_tab_ranges(11);
    let nav_tab_x = ranges[1].0;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: nav_tab_x,
        row: 11, // help_area.y + 1
        modifiers: crossterm::event::KeyModifiers::empty(),
    });
    assert_eq!(app.overlays.help_tab, 1);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn wheel_over_tree_scrolls_without_moving_cursor() {
    let root = temp_tree();
    // Create enough files so the tree overflows a 1-row viewport.
    for i in 0..10 {
        fs::write(root.join(format!("extra{i}.txt")), "").unwrap();
    }
    let mut app = app_for(&root);
    assert!(!app.config.tree.independent_scroll); // default is false
    assert!(
        app.nodes.len() > 2,
        "temp_tree must have >2 nodes for this test; got {}",
        app.nodes.len()
    );
    app.geo.content_area = Rect {
        x: 40,
        y: 0,
        width: 40,
        height: 10,
    };
    app.geo.tree_area = Rect {
        x: 0,
        y: 0,
        width: 40,
        height: 1,
    };
    let selected_before = app.tree_selected;
    let scroll_before = app.tree_scroll;
    let max_scroll = app.tree_scroll_max();
    assert!(
        max_scroll > 0,
        "precondition: tree_scroll_max() must be > 0 (nodes={}, height={})",
        app.nodes.len(),
        app.geo.tree_area.height
    );

    app.handle_mouse(scroll_down_at(5, 0));

    assert_eq!(
        app.tree_selected, selected_before,
        "mouse wheel must not move the selection"
    );
    assert!(
        app.tree_scroll > scroll_before,
        "mouse wheel must scroll the tree viewport"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn double_click_dir_descends_root() {
    let root = tree_with_dir();
    let mut app = app_for(&root);

    // Set up tree area so clicks land on the tree panel.
    app.geo.tree_area = Rect {
        x: 0,
        y: 0,
        width: 40,
        height: 20,
    };

    // First node is sub/ (dirs first, sorted by name).
    let sub_path = root.join("sub");
    assert!(
        app.nodes
            .first()
            .is_some_and(|n| n.is_dir && n.path == sub_path),
        "first node should be the sub/ directory"
    );

    // First click: single-click behavior — expands the directory.
    app.handle_mouse(left_down_at(5, 0));
    assert!(
        app.expanded.contains(&sub_path),
        "first click should expand the directory"
    );
    assert!(
        app.last_click.is_some(),
        "last_click should be set after first click"
    );

    // Second click (same row within 400ms): double-click — descend root.
    app.handle_mouse(left_down_at(5, 0));
    assert_eq!(
        app.root, sub_path,
        "double-click should change root to the clicked directory"
    );
    assert!(
        app.expanded.is_empty(),
        "expanded should be cleared after root change"
    );
    assert!(
        app.last_click.is_none(),
        "last_click cleared after a successful double-click"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn double_click_file_does_not_descend() {
    let root = tree_with_dir();
    let mut app = app_for(&root);

    app.geo.tree_area = Rect {
        x: 0,
        y: 0,
        width: 40,
        height: 20,
    };

    // a.txt is at index 1 (after sub/).
    let file_idx = app
        .nodes
        .iter()
        .position(|n| n.path == root.join("a.txt"))
        .expect("a.txt should exist");
    let orig_root = root.clone();

    // First click on a.txt.
    app.handle_mouse(left_down_at(5, file_idx as u16));

    // Second click on a.txt (simulated double-click).
    app.handle_mouse(left_down_at(5, file_idx as u16));

    // Root should NOT change for a file.
    assert_eq!(
        app.root, orig_root,
        "double-click on a file must not change root"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn breadcrumb_single_click_does_not_navigate() {
    let root = tree_with_dir();
    let mut app = app_for(&root);

    app.geo.breadcrumb_areas.push((
        root.clone(),
        Rect {
            x: 1,
            y: 1,
            width: 4,
            height: 1,
        },
    ));

    let prev = app.tree_selected;
    app.handle_mouse(left_down_at(2, 1));

    assert_eq!(
        app.tree_selected, prev,
        "single click on breadcrumb must not navigate"
    );
    assert!(
        app.last_breadcrumb_click.is_some(),
        "single click must store pending click"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn breadcrumb_double_click_navigates() {
    let root = tree_with_dir();
    let mut app = app_for(&root);

    app.geo.breadcrumb_areas.push((
        root.clone(),
        Rect {
            x: 1,
            y: 1,
            width: 4,
            height: 1,
        },
    ));

    // Prime the first click manually so the second is within 400 ms.
    app.last_breadcrumb_click = Some((Instant::now(), root.clone()));
    app.handle_mouse(left_down_at(2, 1));

    assert_eq!(
        app.tree_selected, 0,
        "double-click on root breadcrumb must select index 0"
    );
    assert!(
        app.last_breadcrumb_click.is_none(),
        "last_breadcrumb_click must be cleared after double-click"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn breadcrumb_double_click_expired_does_not_navigate() {
    let root = tree_with_dir();
    let mut app = app_for(&root);

    app.geo.breadcrumb_areas.push((
        root.clone(),
        Rect {
            x: 1,
            y: 1,
            width: 4,
            height: 1,
        },
    ));

    let prev = app.tree_selected;
    // Stale first click (600 ms ago — past the 400 ms window).
    app.last_breadcrumb_click = Some((Instant::now() - Duration::from_millis(600), root.clone()));
    app.handle_mouse(left_down_at(2, 1));

    assert_eq!(
        app.tree_selected, prev,
        "expired double-click must not navigate"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn breadcrumb_double_click_on_compact_dotdot_changes_root() {
    let root = tree_with_dir();
    let mut app = app_for(&root);
    let parent = root.parent().expect("temp dir has a parent").to_path_buf();
    app.initial_root = parent.clone();

    // Simulate a compact breadcrumb: a ".." segment pointing to the parent,
    // followed by the root segment.
    app.geo.breadcrumb_areas.push((
        parent.clone(),
        Rect {
            x: 1,
            y: 1,
            width: 2,
            height: 1,
        },
    ));
    app.geo.breadcrumb_areas.push((
        root.clone(),
        Rect {
            x: 6,
            y: 1,
            width: 4,
            height: 1,
        },
    ));

    // Double-click on the ".." rect.
    app.last_breadcrumb_click = Some((Instant::now(), parent.clone()));
    app.handle_mouse(left_down_at(2, 1));

    assert_eq!(
        app.root, parent,
        "double-click on compact .. must change root to parent"
    );
    assert!(
        app.last_breadcrumb_click.is_none(),
        "last_breadcrumb_click must be cleared after navigation"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn blame_area_click_moves_active_line() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.geo.content_area = Rect {
        x: 30,
        y: 1,
        width: 50,
        height: 20,
    };
    app.geo.blame_area = Rect {
        x: 30,
        y: 1,
        width: 30,
        height: 20,
    };
    app.content_scroll = 0;
    app.active_line = 0;
    app.show_blame = true;
    // Click the third row in the blame strip (row offset 3 → display line 3).
    app.handle_mouse(left_down_at(31, 4));
    assert_eq!(
        app.active_line, 3,
        "click in blame area should set active_line"
    );
    assert_eq!(
        app.focus,
        crate::app::Focus::Content,
        "click in blame area should focus content"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn blame_area_click_does_not_set_show_line_blame() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.geo.content_area = Rect {
        x: 30,
        y: 1,
        width: 50,
        height: 20,
    };
    app.geo.blame_area = Rect {
        x: 30,
        y: 1,
        width: 30,
        height: 20,
    };
    app.content_scroll = 0;
    app.active_line = 0;
    app.show_blame = true;
    app.show_line_blame = false;
    // Click the first row in the blame strip.
    app.handle_mouse(left_down_at(31, 1));
    assert!(
        !app.show_line_blame,
        "click in blame area should NOT set show_line_blame (it is now a display-only gutter)"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn tree_click_does_not_set_show_line_blame_when_blame_active() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.geo.tree_area = Rect {
        x: 0,
        y: 1,
        width: 30,
        height: 20,
    };
    app.geo.tree_offset = 0;
    app.active_line = 0;
    app.show_blame = true;
    app.show_line_blame = false;
    // Click the tree area (blame no longer replaces the tree).
    app.handle_mouse(left_down_at(1, 1));
    assert!(
        !app.show_line_blame,
        "click in the tree when blame is active must not open line blame"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn mouse_content_click_moves_active_line() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.geo.content_area = Rect {
        x: 5,
        y: 5,
        width: 50,
        height: 10,
    };
    app.content_scroll = 3;
    app.active_line = 0;
    // Click at row 5 + 4 -> content row 4 -> physical line = scroll(3) + 4 = 7
    app.handle_mouse(left_down_at(6, 5 + 4));
    assert_eq!(app.active_line, 7);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn mouse_content_click_moves_active_line_in_display_space_when_folded() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.geo.content_area = Rect {
        x: 5,
        y: 5,
        width: 50,
        height: 10,
    };
    // Simulate a fold hiding physical lines 1..=5: display line 1 -> physical line 6.
    app.fold_display_map = vec![0, 6, 7, 8, 9, 10];
    app.content_scroll = 0;
    app.active_line = 0;
    app.background.session_dirty = false;
    // Click at content row 1 -> display line 1 -> physical line 6 -> display line 1.
    app.handle_mouse(left_down_at(6, 5 + 1));
    assert_eq!(
        app.active_line, 1,
        "active_line must stay in display space, not the physical line index"
    );
    assert!(
        app.background.session_dirty,
        "moving the cursor via click must mark the session dirty, like keyboard navigation does"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn tree_click_with_no_filter_selects_node_directly() {
    let root = tree_with_dir();
    let mut app = app_for(&root);
    // tree_visible_indices is None (no filter) by default.
    assert!(app.tree_visible_indices.is_none());
    app.geo.tree_area = Rect {
        x: 0,
        y: 2,
        width: 20,
        height: 20,
    };
    app.geo.tree_offset = 0;
    // Click on the second row (index 1).
    app.handle_mouse(left_down_at(1, 3));
    assert_eq!(
        app.tree_selected, 1,
        "click on row 1 with no filter must select node index 1 directly"
    );
    fs::remove_dir_all(&root).ok();
}

// -- context menu mouse dispatch ---------------------------------------------

#[test]
fn right_click_on_tree_row_opens_context_menu_on_that_row() {
    let root = tree_with_dir();
    let mut app = app_for(&root);
    app.geo.tree_area = Rect {
        x: 0,
        y: 1,
        width: 40,
        height: 20,
    };
    app.geo.tree_offset = 0;
    let target = root.join("a.txt");
    let target_idx = app
        .nodes
        .iter()
        .position(|n| n.path == target)
        .expect("a.txt row must exist");

    app.handle_mouse(right_down_at(5, 1 + target_idx as u16));

    let menu = app.overlays.context_menu.expect("menu must open");
    assert!(matches!(
        &menu.target,
        crate::app::ContextMenuTarget::Tree { path, index }
            if *path == target && *index == target_idx
    ));
    assert_eq!(
        app.tree_selected, target_idx,
        "right-click must select the clicked row"
    );
    assert_eq!(app.focus, crate::app::Focus::Tree);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn right_click_in_content_pane_opens_content_menu() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.open_file(&root.join("long.txt"));
    app.geo.content_area = Rect {
        x: 40,
        y: 5,
        width: 40,
        height: 10,
    };
    app.geo.tree_area = Rect {
        x: 0,
        y: 5,
        width: 40,
        height: 10,
    };

    app.handle_mouse(right_down_at(50, 7));

    let menu = app.overlays.context_menu.expect("menu must open");
    assert!(matches!(
        &menu.target,
        crate::app::ContextMenuTarget::Content
    ));
    assert_eq!(
        app.focus,
        crate::app::Focus::Content,
        "right-click in the content pane must focus it"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn right_click_outside_panes_is_noop() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.geo.tree_area = Rect {
        x: 0,
        y: 0,
        width: 40,
        height: 10,
    };
    app.geo.content_area = Rect {
        x: 40,
        y: 0,
        width: 40,
        height: 10,
    };

    app.handle_mouse(right_down_at(100, 50));

    assert!(app.overlays.context_menu.is_none());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn right_click_out_of_range_tree_row_is_noop() {
    let root = tree_with_dir();
    let mut app = app_for(&root);
    app.geo.tree_area = Rect {
        x: 0,
        y: 0,
        width: 40,
        height: 20,
    };
    app.geo.tree_offset = 0;

    app.handle_mouse(right_down_at(5, 100));

    assert!(app.overlays.context_menu.is_none());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn open_context_menu_intercepts_subsequent_clicks() {
    let root = tree_with_dir();
    let mut app = app_for(&root);
    app.geo.tree_area = Rect {
        x: 0,
        y: 0,
        width: 40,
        height: 20,
    };
    app.geo.tree_offset = 0;
    app.handle_mouse(right_down_at(5, 1));
    assert!(app.overlays.context_menu.is_some());
    app.geo.context_menu_area = Rect {
        x: 10,
        y: 10,
        width: 30,
        height: 12,
    };

    // A left click on a tree row while the menu is open must NOT touch the
    // tree selection (it dismisses the menu via click-away instead).
    let selected_before = app.tree_selected;
    app.handle_mouse(left_down_at(5, 3));
    assert!(
        app.overlays.context_menu.is_none(),
        "click outside the popup must close the menu"
    );
    assert_eq!(app.tree_selected, selected_before, "tree must be untouched");
    fs::remove_dir_all(&root).ok();
}

// -- set_scroll_from_mouse_y tests --
// Note: app_for() auto-opens long.txt (200 lines) via open_selected_at_startup(),
// so display_line_count() = 200 in all three tests below.

#[test]
fn scrollbar_drag_no_op_when_content_fits_viewport() {
    let root = temp_tree();
    let mut app = app_for(&root);
    // Viewport taller than the 200-line file → total (200) <= inner_h (201), early return.
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 201,
    };
    app.content_scroll = 0;
    app.set_scroll_from_mouse_y(10);
    assert_eq!(app.content_scroll, 0);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scrollbar_drag_maps_top_row_to_zero_scroll() {
    let root = temp_tree();
    let mut app = app_for(&root);
    // 200 lines, 10-row viewport. Row 0 (top of track) must yield scroll 0.
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 10,
    };
    app.set_scroll_from_mouse_y(0);
    assert_eq!(app.content_scroll, 0);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scrollbar_drag_clamps_at_scroll_max() {
    let root = temp_tree();
    let mut app = app_for(&root);
    // 200 lines, 10-row viewport → scroll_max = 190. A row past the end must stay ≤ max.
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 10,
    };
    app.set_scroll_from_mouse_y(255);
    assert!(app.content_scroll <= app.content_scroll_max());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scrollbar_border_drag_does_not_start_text_selection() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.geo.content_area = Rect {
        x: 40,
        y: 0,
        width: 40,
        height: 10,
    };
    app.config.content.scrollbar = true;

    app.handle_mouse(left_down_at(80, 5));

    assert!(app.scrollbar_drag);
    assert!(app.drag_start.is_none());
    assert!(app.selection.is_none());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn splitter_drag_release_saves_tree_width_to_config() {
    let root = temp_tree();
    let mut app = app_for(&root);
    // Simulate a splitter drag: set splitter_drag and adjust tree_width, then release.
    app.geo.tree_area = Rect {
        x: 0,
        y: 0,
        width: 28,
        height: 40,
    };
    app.geo.content_area = Rect {
        x: 32,
        y: 0,
        width: 48,
        height: 40,
    };
    app.splitter_drag = true;
    app.tree_width = 35;
    // Mouse up ends the drag and persists to config.
    let up = MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        column: 35,
        row: 5,
        modifiers: crossterm::event::KeyModifiers::empty(),
    };
    app.handle_mouse(up);
    assert!(!app.splitter_drag, "drag flag should clear on release");
    assert_eq!(
        app.config.tree.width, 35,
        "config.tree.width should reflect the new tree_width"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn tree_click_out_of_range_is_noop() {
    let root = tree_with_dir();
    let mut app = app_for(&root);
    app.geo.tree_area = Rect {
        x: 0,
        y: 0,
        width: 20,
        height: 10,
    };
    app.geo.tree_offset = 0;
    let prev = app.tree_selected;
    // Click on row 100, well past the end of the node list.
    app.handle_mouse(left_down_at(1, 100));
    assert_eq!(
        app.tree_selected, prev,
        "click on out-of-range row must not change selection"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn wheel_over_tree_filter_does_not_scroll_underlying_panels() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.doc.content = (0..50).map(|i| format!("line {i}")).collect();
    app.geo.content_area = Rect::new(40, 0, 40, 10);
    app.overlays.tree_filter = Some(crate::search::TreeFilter::new());
    app.focus = Focus::Tree;
    let content_scroll = app.content_scroll;
    let tree_scroll = app.tree_scroll;

    app.handle_mouse(scroll_down_at(5, 5));

    assert_eq!(app.content_scroll, content_scroll);
    assert_eq!(app.tree_scroll, tree_scroll);
    assert_eq!(app.focus, Focus::Tree);
    fs::remove_dir_all(&root).ok();
}

// -- handle_picker_mouse unit tests --

struct FakePicker {
    len: usize,
    selected: usize,
}

impl ListPicker for FakePicker {
    fn query_push(&mut self, _c: char) {}
    fn query_pop(&mut self) {}
    fn query_is_empty(&self) -> bool {
        true
    }
    fn results_len(&self) -> usize {
        self.len
    }
    fn selected(&self) -> usize {
        self.selected
    }
    fn set_selected(&mut self, i: usize) {
        self.selected = i;
    }
}

fn picker_area() -> Rect {
    Rect {
        x: 10,
        y: 10,
        width: 40,
        height: 20,
    }
}

fn ev_scroll_down_at(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column,
        row,
        modifiers: crossterm::event::KeyModifiers::empty(),
    }
}

fn ev_scroll_up_at(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::ScrollUp,
        column,
        row,
        modifiers: crossterm::event::KeyModifiers::empty(),
    }
}

#[test]
fn picker_click_outside_closes_picker() {
    let mut picker: Option<FakePicker> = Some(FakePicker {
        len: 5,
        selected: 0,
    });
    let mut last_click = None;
    let action = handle_picker_mouse(
        left_down_at(0, 0), // outside picker_area
        picker_area(),
        0,
        &mut picker,
        &mut last_click,
    );
    assert_eq!(action, PickerMouseAction::None);
    assert!(picker.is_none(), "click outside area must close the picker");
}

#[test]
fn picker_single_click_inside_selects_row() {
    let mut picker: Option<FakePicker> = Some(FakePicker {
        len: 5,
        selected: 0,
    });
    let mut last_click = None;
    // area.y = 10; row 12 → index = offset(0) + (12 - 10) = 2
    let action = handle_picker_mouse(
        left_down_at(15, 12),
        picker_area(),
        0,
        &mut picker,
        &mut last_click,
    );
    assert_eq!(action, PickerMouseAction::None);
    assert_eq!(picker.as_ref().unwrap().selected, 2);
    assert!(
        last_click.is_some(),
        "single click must arm double-click detection"
    );
}

#[test]
fn picker_double_click_returns_activate() {
    let mut picker: Option<FakePicker> = Some(FakePicker {
        len: 5,
        selected: 0,
    });
    // Pre-arm: first click on index 2 just happened.
    let mut last_click: Option<(Instant, usize)> = Some((Instant::now(), 2));
    let action = handle_picker_mouse(
        left_down_at(15, 12), // same row → index 2 again
        picker_area(),
        0,
        &mut picker,
        &mut last_click,
    );
    assert_eq!(action, PickerMouseAction::Activate);
    assert!(
        last_click.is_none(),
        "last_click must clear after double-click"
    );
}

#[test]
fn picker_double_click_expired_is_single_click() {
    let mut picker: Option<FakePicker> = Some(FakePicker {
        len: 5,
        selected: 0,
    });
    // Stale first click (600 ms ago — past the 400 ms window).
    let mut last_click: Option<(Instant, usize)> =
        Some((Instant::now() - Duration::from_millis(600), 2));
    let action = handle_picker_mouse(
        left_down_at(15, 12),
        picker_area(),
        0,
        &mut picker,
        &mut last_click,
    );
    assert_eq!(
        action,
        PickerMouseAction::None,
        "expired double-click must not activate"
    );
    assert!(
        last_click.is_some(),
        "new single click must re-arm the timer"
    );
}

#[test]
fn picker_scroll_down_increments_selected() {
    let mut picker: Option<FakePicker> = Some(FakePicker {
        len: 5,
        selected: 2,
    });
    let mut last_click = None;
    handle_picker_mouse(
        ev_scroll_down_at(0, 0),
        picker_area(),
        0,
        &mut picker,
        &mut last_click,
    );
    assert_eq!(picker.unwrap().selected, 3);
}

#[test]
fn picker_scroll_down_clamps_at_last_item() {
    let mut picker: Option<FakePicker> = Some(FakePicker {
        len: 5,
        selected: 4,
    });
    let mut last_click = None;
    handle_picker_mouse(
        ev_scroll_down_at(0, 0),
        picker_area(),
        0,
        &mut picker,
        &mut last_click,
    );
    assert_eq!(
        picker.unwrap().selected,
        4,
        "scroll down at end must not overflow"
    );
}

#[test]
fn picker_scroll_up_decrements_selected() {
    let mut picker: Option<FakePicker> = Some(FakePicker {
        len: 5,
        selected: 3,
    });
    let mut last_click = None;
    handle_picker_mouse(
        ev_scroll_up_at(0, 0),
        picker_area(),
        0,
        &mut picker,
        &mut last_click,
    );
    assert_eq!(picker.unwrap().selected, 2);
}

#[test]
fn picker_scroll_up_clamps_at_zero() {
    let mut picker: Option<FakePicker> = Some(FakePicker {
        len: 5,
        selected: 0,
    });
    let mut last_click = None;
    handle_picker_mouse(
        ev_scroll_up_at(0, 0),
        picker_area(),
        0,
        &mut picker,
        &mut last_click,
    );
    assert_eq!(
        picker.unwrap().selected,
        0,
        "scroll up at first item must not underflow"
    );
}

#[test]
fn picker_click_in_range_with_offset_selects_correct_index() {
    let mut picker: Option<FakePicker> = Some(FakePicker {
        len: 20,
        selected: 0,
    });
    let mut last_click = None;
    // offset = 5, area.y = 10, click row = 13 → index = 5 + (13 - 10) = 8
    handle_picker_mouse(
        left_down_at(15, 13),
        picker_area(),
        5,
        &mut picker,
        &mut last_click,
    );
    assert_eq!(
        picker.unwrap().selected,
        8,
        "offset must be added to clicked row index"
    );
}

#[test]
fn picker_click_out_of_range_row_is_noop() {
    let mut picker: Option<FakePicker> = Some(FakePicker {
        len: 3,
        selected: 0,
    });
    let mut last_click = None;
    // area.y = 10, click row = 29 → index = 0 + 19 = 19, but len = 3 → out of range
    let action = handle_picker_mouse(
        left_down_at(15, 29),
        picker_area(),
        0,
        &mut picker,
        &mut last_click,
    );
    assert_eq!(action, PickerMouseAction::None);
    assert_eq!(
        picker.unwrap().selected,
        0,
        "out-of-range click must not change selection"
    );
}

#[test]
fn mouse_click_in_plugin_content_starts_drag() {
    let root = temp_tree();
    let path = root.join("doc.md");
    fs::write(&path, "plugin content line 1\nplugin content line 2\n").unwrap();
    let mut app = app_for(&root);
    app.open_file(&path);
    app.geo.content_area = Rect {
        x: 5,
        y: 5,
        width: 50,
        height: 20,
    };

    let text = vec![
        "plugin content line 1".to_string(),
        "plugin content line 2".to_string(),
    ];
    let style = ratatui::style::Style::default();
    let rendered = vec![
        vec![(style, "plugin content line 1".to_string())],
        vec![(style, "plugin content line 2".to_string())],
    ];
    app.rendered_text.insert(path.clone(), text);
    app.rendered_content.insert(path.clone(), rendered);

    let down_ev = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 5,
        row: 6,
        modifiers: crossterm::event::KeyModifiers::empty(),
    };
    app.handle_mouse(down_ev);
    assert_eq!(app.focus, crate::app::Focus::Content);
    assert!(app.drag_start.is_some());

    let drag_ev = MouseEvent {
        kind: MouseEventKind::Drag(MouseButton::Left),
        column: 40,
        row: 6,
        modifiers: crossterm::event::KeyModifiers::empty(),
    };
    app.handle_mouse(drag_ev);
    assert!(app.selection.is_some());

    let up_ev = MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        column: 40,
        row: 6,
        modifiers: crossterm::event::KeyModifiers::empty(),
    };
    app.handle_mouse(up_ev);
    assert!(app.drag_start.is_none());
    assert_eq!(
        app.clipboard_capture.last().map(String::as_str),
        Some("plugin content line 2")
    );
    fs::remove_dir_all(&root).ok();
}

// -- welcome overlay mouse handling ------------------------------------------

#[test]
fn click_outside_welcome_dismisses_it() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.show_welcome = true;
    app.geo.welcome_area = Rect {
        x: 10,
        y: 10,
        width: 20,
        height: 20,
    };

    // Click inside welcome does not dismiss it.
    app.handle_mouse(left_down_at(15, 15));
    assert!(
        app.overlays.show_welcome,
        "click inside welcome must not dismiss it"
    );

    // Click outside welcome dismisses it.
    app.handle_mouse(left_down_at(5, 5));
    assert!(
        !app.overlays.show_welcome,
        "click outside welcome must dismiss it"
    );
    fs::remove_dir_all(&root).ok();
}

// -- revision picker mouse handling ------------------------------------------

#[test]
fn revision_picker_click_outside_closes() {
    let root = temp_tree();
    let mut app = app_for(&root);
    let mut picker = crate::search::RevisionPicker::new(&root);
    // Clear items so we don't shell out to git; just check close-on-click-outside.
    picker.items.clear();
    picker.filtered.clear();
    app.overlays.revision_picker = Some(picker);
    app.geo.revision_picker_area = Rect {
        x: 10,
        y: 10,
        width: 40,
        height: 20,
    };
    // Click outside the picker area.
    app.handle_mouse(left_down_at(1, 1));
    assert!(
        app.overlays.revision_picker.is_none(),
        "click outside revision picker must close it"
    );
    assert!(
        app.git.compare_base.is_none(),
        "closing by outside click must not enter compare mode"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn revision_picker_double_click_selects_revision_and_enters_compare_mode() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.revision_picker = Some(crate::search::RevisionPicker::for_test(vec![
        crate::search::RevisionItem {
            rev: "HEAD".into(),
            display: "HEAD (current)".into(),
        },
    ]));
    app.geo.revision_picker_area = Rect {
        x: 10,
        y: 10,
        width: 40,
        height: 20,
    };
    // First click: select the item.
    app.handle_mouse(left_down_at(15, 10));
    assert!(
        app.overlays.revision_picker.is_some(),
        "first click must not close"
    );
    // Second click (same row within 400 ms): double-click -> activate.
    app.handle_mouse(left_down_at(15, 10));
    assert!(
        app.overlays.revision_picker.is_none(),
        "double-click must close the picker"
    );
    assert_eq!(
        app.git.compare_base.as_deref(),
        Some("HEAD"),
        "double-click must enter compare mode"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn revision_picker_double_click_with_empty_filtered_list_uses_typed_query() {
    let root = temp_tree();
    let mut app = app_for(&root);
    let mut picker = crate::search::RevisionPicker::for_test(vec![crate::search::RevisionItem {
        rev: "main".into(),
        display: "branch: main".into(),
    }]);
    picker.query = "HEAD~3".to_string();
    picker.filtered = vec![];
    app.overlays.revision_picker = Some(picker);
    app.geo.revision_picker_area = Rect {
        x: 10,
        y: 10,
        width: 40,
        height: 20,
    };
    // First click (row maps to index 0, but filtered list is empty → outside range).
    app.handle_mouse(left_down_at(15, 10));
    assert!(
        app.overlays.revision_picker.is_some(),
        "click on empty filtered list must not close the picker"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn revision_picker_scroll_down_navigates() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.revision_picker = Some(crate::search::RevisionPicker::for_test(vec![
        crate::search::RevisionItem {
            rev: "HEAD".into(),
            display: "HEAD (current)".into(),
        },
        crate::search::RevisionItem {
            rev: "main".into(),
            display: "branch: main".into(),
        },
    ]));
    app.geo.revision_picker_area = Rect {
        x: 10,
        y: 10,
        width: 40,
        height: 20,
    };
    app.handle_mouse(scroll_down_at(15, 15));
    assert_eq!(
        app.overlays.revision_picker.as_ref().unwrap().selected,
        1,
        "scroll down must move selection to next item"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn revision_picker_scroll_up_navigates() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.revision_picker = Some(crate::search::RevisionPicker::for_test(vec![
        crate::search::RevisionItem {
            rev: "HEAD".into(),
            display: "HEAD (current)".into(),
        },
        crate::search::RevisionItem {
            rev: "main".into(),
            display: "branch: main".into(),
        },
    ]));
    app.overlays.revision_picker.as_mut().unwrap().selected = 1;
    app.geo.revision_picker_area = Rect {
        x: 10,
        y: 10,
        width: 40,
        height: 20,
    };
    app.handle_mouse(scroll_up_at(15, 15));
    assert_eq!(
        app.overlays.revision_picker.as_ref().unwrap().selected,
        0,
        "scroll up must move selection to previous item"
    );
    fs::remove_dir_all(&root).ok();
}

// -- command palette routed-mode mouse dispatch ---------------------------------

#[test]
fn double_click_palette_file_route_opens_file_not_command() {
    let root = temp_tree();
    let mut app = app_for(&root);
    let mut p = crate::command_palette::CommandPalette::default();
    p.push('/');
    p.enter_route(crate::command_palette::RoutePicker::Search(
        crate::search::SearchState::new(&root, false, false, 0, None),
    ));
    app.overlays.command_palette = Some(p);
    app.geo.command_palette_area = Rect::new(0, 0, 40, 10);
    // Double-click the first (and only) file result.
    app.handle_mouse(left_down_at(5, 0));
    app.handle_mouse(left_down_at(5, 0));
    assert!(
        app.overlays.command_palette.is_none(),
        "activating a routed result closes the palette"
    );
    assert_eq!(
        app.current_file.as_deref(),
        Some(root.join("long.txt").as_path()),
        "double-click in the files route opens the file, not a command"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn double_click_palette_diagnostic_jumps_to_its_line() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.current_file = Some(root.join("long.txt"));
    app.doc.content = (0..20).map(|line| format!("line {line}")).collect();
    let mut palette = crate::command_palette::CommandPalette::default();
    palette.enter_route(crate::command_palette::RoutePicker::Diagnostics(
        crate::search::DiagnosticPicker::new(vec![crate::code_intel::Diagnostic {
            line: 8,
            column: 0,
            end_line: None,
            end_column: None,
            severity: crate::code_intel::DiagnosticSeverity::Error,
            message: "broken".into(),
            source: "test".into(),
        }]),
    ));
    app.overlays.command_palette = Some(palette);
    app.geo.command_palette_area = Rect::new(0, 0, 40, 10);

    app.handle_mouse(left_down_at(5, 0));
    app.handle_mouse(left_down_at(5, 0));

    assert!(app.overlays.command_palette.is_none());
    assert_eq!(app.active_line, 8);
    fs::remove_dir_all(&root).ok();
}

// -- repo log overlay ---------------------------------------------------------

fn repo_log_with_commits(root: PathBuf, n: usize) -> crate::search::RepoLogState {
    let mut s = crate::search::RepoLogState::new(root);
    s.commits = (0..n)
        .map(|i| crate::git::Commit {
            hash: format!("{i:040}"),
            short: format!("{i:07}"),
            date: "2024-01-01".to_string(),
            author: "Test".to_string(),
            subject: format!("commit {i}"),
            ..Default::default()
        })
        .collect();
    s.filtered = (0..n).collect();
    s.selected = 0;
    s
}

#[test]
fn repo_log_click_inside_selects_row() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.repo_log = Some(repo_log_with_commits(root.clone(), 3));
    app.geo.repo_log_area = Rect::new(10, 10, 40, 20);
    app.geo.repo_log_offset = 0;
    app.handle_repo_log_mouse(left_down_at(12, 11));
    assert_eq!(app.overlays.repo_log.as_ref().unwrap().selected, 1);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn repo_log_click_outside_closes_overlay() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.repo_log = Some(repo_log_with_commits(root.clone(), 3));
    app.geo.repo_log_area = Rect::new(10, 10, 40, 20);
    app.geo.repo_log_offset = 0;
    app.handle_repo_log_mouse(left_down_at(0, 0));
    assert!(app.overlays.repo_log.is_none());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn bug_report_scroll_down_in_preview_advances_scroll() {
    let root = temp_tree();
    let mut app = app_for(&root);
    let mut state = crate::search::BugReportState {
        title: "Custom title".to_string(),
        ..Default::default()
    };
    for c in "some description text".chars() {
        state.insert_char(c);
    }
    app.overlays.bug_report = Some(state);
    app.geo.bug_report_preview_area = Rect::new(0, 0, 40, 2);

    app.handle_bug_report_mouse(scroll_down_at(1, 1));
    assert!(
        app.overlays
            .bug_report
            .as_ref()
            .unwrap()
            .preview_scroll
            .scroll
            > 0
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn bug_report_click_outside_closes_modal() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.bug_report = Some(crate::search::BugReportState::default());
    app.geo.bug_report_area = Rect::new(10, 10, 40, 20);
    app.handle_bug_report_mouse(left_down_at(0, 0));
    assert!(app.overlays.bug_report.is_none());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn worktree_picker_click_outside_closes() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.overlays.worktree_picker = Some(crate::search::WorktreePicker::for_test(Vec::new()));
    app.geo.worktree_picker_area = Rect::new(10, 10, 20, 5);
    app.handle_mouse(left_down_at(0, 0));
    assert!(app.overlays.worktree_picker.is_none());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn mouse_input_pauses_follow_mode() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.follow_mode = true;
    app.follow_pinned = true;
    app.handle_mouse(scroll_down_at(0, 0));
    assert!(!app.follow_pinned);
    assert!(app.follow_paused_until.is_some());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn right_clicking_a_breadcrumb_opens_its_context_menu() {
    let root = temp_tree();
    let mut app = app_for(&root);
    let area = Rect::new(0, 1, 12, 1);
    app.geo.breadcrumb_areas.push((root.clone(), area));
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Right),
        column: 2,
        row: 1,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert!(
        matches!(app.overlays.context_menu.as_ref().map(|m| &m.target),
        Some(crate::app::ContextMenuTarget::Breadcrumb { path }) if path == &root)
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn right_clicking_the_statusbar_opens_status_actions() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.geo.statusbar_area = Rect::new(0, 23, 80, 1);
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Right),
        column: 75,
        row: 23,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert!(matches!(
        app.overlays.context_menu.as_ref().map(|m| &m.target),
        Some(crate::app::ContextMenuTarget::Statusbar)
    ));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn right_clicking_a_diff_header_opens_hunk_actions() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.git.mode = true;
    app.doc.is_diff = true;
    app.doc.content = vec![
        "@@ -1 +1 @@".to_string(),
        "-old".to_string(),
        "+new".to_string(),
    ];
    app.geo.content_area = Rect::new(40, 2, 40, 20);
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Right),
        column: 45,
        row: 2,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert!(matches!(
        app.overlays.context_menu.as_ref().map(|m| &m.target),
        Some(crate::app::ContextMenuTarget::DiffHunk { header_row: 0 })
    ));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn right_clicking_a_side_by_side_diff_row_targets_its_unified_hunk() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.doc.is_diff = true;
    app.diff_side_by_side = true;
    app.doc.content = vec![
        "diff --git a/file b/file".to_string(),
        "@@ -1 +1 @@".to_string(),
        "-old".to_string(),
        "+new".to_string(),
    ];
    app.doc.diff_rows = crate::diff::parse_side_by_side(&app.doc.content);
    app.geo.content_area = Rect::new(40, 2, 40, 20);
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Right),
        column: 45,
        row: 2,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert!(matches!(
        app.overlays.context_menu.as_ref().map(|m| &m.target),
        Some(crate::app::ContextMenuTarget::DiffHunk { header_row: 1 })
    ));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn right_clicking_a_blame_row_opens_blame_actions() {
    let root = temp_tree();
    let path = root.join("long.txt");
    assert!(std::process::Command::new("git")
        .args(["-C", root.to_str().unwrap(), "init", "-q"])
        .status()
        .unwrap()
        .success());
    assert!(std::process::Command::new("git")
        .args(["-C", root.to_str().unwrap(), "add", "long.txt"])
        .status()
        .unwrap()
        .success());
    assert!(std::process::Command::new("git")
        .args([
            "-C",
            root.to_str().unwrap(),
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-m",
            "initial",
            "-q"
        ])
        .status()
        .unwrap()
        .success());
    let mut app = app_for(&root);
    app.open_file(&path);
    app.show_blame = true;
    app.geo.blame_area = Rect::new(40, 2, 25, 10);
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Right),
        column: 42,
        row: 2,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert!(matches!(
        app.overlays.context_menu.as_ref().map(|m| &m.target),
        Some(crate::app::ContextMenuTarget::Blame { line: 0, .. })
    ));
    fs::remove_dir_all(&root).ok();
}
// touched for log follow mode

#[test]
fn hovering_a_menu_label_does_not_open_its_dropdown() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.config.ui.menu_bar = true;
    app.geo.menu_bar_area = Rect::new(0, 0, 80, 1);
    let (start, _) = crate::ui::menu_bar::menu_ranges(app.geo.menu_bar_area)[1];
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Moved,
        column: start,
        row: 0,
        modifiers: crossterm::event::KeyModifiers::empty(),
    });
    assert!(app.overlays.menu_bar_state.is_none());
    fs::remove_dir_all(root).ok();
}

#[test]
fn hovering_another_label_switches_an_open_menu_and_leaving_keeps_it_open() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.config.ui.menu_bar = true;
    app.geo.menu_bar_area = Rect::new(0, 0, 80, 1);
    let ranges = crate::ui::menu_bar::menu_ranges(app.geo.menu_bar_area);
    let at = |kind, column, row| MouseEvent {
        kind,
        column,
        row,
        modifiers: crossterm::event::KeyModifiers::empty(),
    };
    app.handle_mouse(at(MouseEventKind::Down(MouseButton::Left), ranges[0].0, 0));
    assert_eq!(app.overlays.menu_bar_state.unwrap().menu_index, 0);
    app.handle_mouse(at(MouseEventKind::Moved, ranges[1].0, 0));
    assert_eq!(app.overlays.menu_bar_state.unwrap().menu_index, 1);
    app.handle_mouse(at(MouseEventKind::Moved, 70, 20));
    assert_eq!(app.overlays.menu_bar_state.unwrap().menu_index, 1);
    app.handle_mouse(at(MouseEventKind::Down(MouseButton::Left), ranges[1].0, 0));
    assert!(app.overlays.menu_bar_state.is_none());
    fs::remove_dir_all(root).ok();
}

#[test]
fn clicking_tree_top_border_toggles_git_mode() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.git.info = Some(crate::git::GitRepoInfo {
        head: crate::git::GitHead::Branch("main".into()),
        ahead: 0,
        behind: 0,
        total_changed: 1,
        staged: 0,
        untracked: 0,
    });
    app.geo.tree_area = Rect::new(0, 1, 30, 20);
    assert!(!app.git.mode);

    app.handle_mouse(left_down_at(5, 0));
    assert!(app.git.mode);

    app.handle_mouse(left_down_at(5, 0));
    assert!(!app.git.mode);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn clicking_diff_header_area_cycles_mode_and_toggles_side_by_side() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.doc.is_diff = true;
    app.geo.diff_header_area = Rect::new(30, 1, 60, 1);
    app.config.git.diff.mode = crate::app::DiffMode::All;
    app.diff_side_by_side = false;

    // Click diff mode badge (rel_x < 20) -> cycles to Staged
    app.handle_mouse(left_down_at(35, 1));
    assert_eq!(app.config.git.diff.mode, crate::app::DiffMode::Staged);

    // Click layout toggle (rel_x in 20..36) -> toggles side-by-side
    app.handle_mouse(left_down_at(55, 1));
    assert!(app.diff_side_by_side);

    app.handle_mouse(left_down_at(55, 1));
    assert!(!app.diff_side_by_side);

    fs::remove_dir_all(&root).ok();
}

/// Draws the full UI so the status bar records its clickable segments, and
/// returns the screen position of `segment`.
fn statusbar_hit(app: &mut App, segment: crate::ui::statusbar::StatusSegment) -> (u16, u16) {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(160, 24)).unwrap();
    terminal.draw(|f| crate::ui::draw(f, app)).unwrap();
    app.geo
        .statusbar_segments
        .iter()
        .find(|(s, ..)| *s == segment)
        .map(|(_, start, _, row)| (*start + 1, *row))
        .unwrap_or_else(|| panic!("{segment:?} is not on the status bar"))
}

#[test]
fn clicking_statusbar_git_badges_toggles_git_mode_and_diff_modes() {
    use crate::ui::statusbar::StatusSegment;
    let root = temp_tree();
    let mut app = app_for(&root);
    app.git.mode = true;

    let (col, row) = statusbar_hit(&mut app, StatusSegment::GitModeBadge);
    app.handle_mouse(left_down_at(col, row));
    assert!(!app.git.mode);

    app.doc.is_diff = true;
    app.git.mode = true;
    app.config.git.diff.mode = crate::app::DiffMode::All;
    app.diff_side_by_side = false;

    let (col, row) = statusbar_hit(&mut app, StatusSegment::DiffModeBadge);
    app.handle_mouse(left_down_at(col, row));
    assert_eq!(app.config.git.diff.mode, crate::app::DiffMode::Staged);

    let (col, row) = statusbar_hit(&mut app, StatusSegment::DiffLayoutBadge);
    app.handle_mouse(left_down_at(col, row));
    assert!(app.diff_side_by_side);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_statusbar_badge_click_runs_the_same_action_as_its_key() {
    use crate::ui::statusbar::StatusSegment;
    // The badge clicks used to keep their own copy of each action.
    for segment in [
        StatusSegment::GitModeBadge,
        StatusSegment::DiffModeBadge,
        StatusSegment::DiffLayoutBadge,
    ] {
        let action = segment.action_id().expect("every badge maps to an action");
        assert!(
            crate::actions::ACTIONS.iter().any(|a| a.id == action),
            "{segment:?} -> {action} is a registered action"
        );
    }
}

#[test]
fn clicking_the_scope_and_diagnostics_segments_opens_their_pickers() {
    use crate::ui::statusbar::StatusSegment;
    // These segments mapped to actions the click handler never ran.
    let root = temp_tree();
    let mut app = app_for(&root);
    app.geo.statusbar_area = Rect::new(0, 0, 40, 1);
    app.geo.statusbar_segments = vec![(StatusSegment::Diagnostics, 0, 10, 0)];
    app.status_message = None;
    app.handle_mouse(left_down_at(3, 0));
    // No diagnostics in this file: the picker explains instead of opening.
    assert!(
        app.status_message
            .as_ref()
            .is_some_and(|sm| sm.text.starts_with("diagnostics:")),
        "the diagnostics segment runs the diagnostics picker action"
    );

    app.status_message = None;
    app.geo.statusbar_segments = vec![(StatusSegment::Scope, 0, 10, 0)];
    app.handle_mouse(left_down_at(3, 0));
    assert!(
        app.status_message
            .as_ref()
            .is_some_and(|sm| sm.text.starts_with("symbol outline:")),
        "the scope segment runs the symbol outline action"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_menu_bar_click_does_not_pass_through_an_open_theme_picker() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.geo.menu_bar_area = ratatui::layout::Rect::new(0, 0, 80, 1);
    app.overlays.theme_picker = Some(crate::search::ThemePicker::default());
    app.handle_mouse(left_down_at(2, 0));
    assert!(
        app.overlays.menu_bar_state.is_none(),
        "the theme picker sits above the menu bar and takes the click"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_menu_bar_click_works_below_non_modal_overlays() {
    let root = temp_tree();
    let mut app = app_for(&root);
    app.geo.menu_bar_area = ratatui::layout::Rect::new(0, 0, 80, 1);
    app.overlays.recent_files = Some(crate::search::RecentFilesState::new(Vec::new()));
    app.handle_mouse(left_down_at(2, 0));
    assert!(
        app.overlays.menu_bar_state.is_some(),
        "the bar is reachable"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn every_overlay_from_about_up_blocks_the_menu_bar() {
    use crate::app::Overlay;
    let about = Overlay::STACK
        .iter()
        .position(|o| *o == Overlay::About)
        .unwrap();
    for (i, overlay) in Overlay::STACK.iter().enumerate() {
        if *overlay == Overlay::MenuBar {
            continue;
        }
        assert_eq!(
            overlay.blocks_menu_bar(),
            i >= about,
            "{overlay:?}: modal overlays above the bar take its clicks"
        );
    }
}
