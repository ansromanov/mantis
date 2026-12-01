// Tests for plugin-content geometry: selection extraction over styled spans and
// the line-number gutter being suppressed for plugin-rendered content.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::app::App;
use crate::config::Config;
use crate::selection::TextSelection;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_root() -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tv_cpos_test_{}_{n}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("doc.md"), "placeholder\n").unwrap();
    dir.canonicalize().unwrap()
}

fn app_for(root: &std::path::Path) -> App {
    let mut app = App::new(root.to_path_buf(), Config::default(), None, None).unwrap();
    // App::new auto-opens the placeholder markdown file, which now renders
    // natively; these tests drive `content` / seeded rendered content directly.
    app.rendered_active = false;
    app.rendered_content.clear();
    app.rendered_text.clear();
    app
}

fn span(text: &str) -> Vec<(Style, String)> {
    vec![(Style::default(), text.to_string())]
}

/// Seed `rendered_content` (styled spans) and `rendered_text` for `path`.
fn seed_plugin(app: &mut App, path: PathBuf, lines: &[&str]) {
    let rendered: Vec<Vec<(Style, String)>> = lines.iter().map(|l| span(l)).collect();
    let text: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    app.rendered_text.insert(path.clone(), text);
    app.rendered_content.insert(path.clone(), rendered);
    app.current_file = Some(path);
}

#[test]
fn selection_text_single_line_plugin_content() {
    let root = temp_root();
    let mut app = app_for(&root);
    let path = root.join("doc.md");
    seed_plugin(&mut app, path, &["hello world", "second line"]);
    app.selection = Some(TextSelection {
        anchor: (0, 0),
        active: (0, 5),
    });
    assert_eq!(app.selection_text(), "hello");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn closed_search_does_not_suppress_inline_images() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.in_file_search = Some(crate::search::InFileSearch::new());
    app.in_file_search_open = false;
    assert!(!app.image_overlay_suppressed());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn selection_text_multi_line_plugin_content() {
    let root = temp_root();
    let mut app = app_for(&root);
    let path = root.join("doc.md");
    seed_plugin(&mut app, path, &["hello world", "second line"]);
    // From col 6 of line 0 through col 6 of line 1.
    app.selection = Some(TextSelection {
        anchor: (0, 6),
        active: (1, 6),
    });
    assert_eq!(app.selection_text(), "world\nsecond");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn selection_text_plugin_clamps_out_of_range_end() {
    let root = temp_root();
    let mut app = app_for(&root);
    let path = root.join("doc.md");
    seed_plugin(&mut app, path, &["abc"]);
    // end_line past the buffer must clamp to the last line without panicking.
    app.selection = Some(TextSelection {
        anchor: (0, 0),
        active: (9, 99),
    });
    assert_eq!(app.selection_text(), "abc");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn line_prefix_width_zero_for_plugin_content() {
    let root = temp_root();
    let mut app = app_for(&root);
    let path = root.join("doc.md");
    seed_plugin(&mut app, path, &["x", "y"]);
    app.config.content.line_numbers = true;
    assert_eq!(app.line_prefix_width(), 0);
    fs::remove_dir_all(&root).ok();
}

// -- content_scroll_max / set_content_scroll / clamp_content_scroll tests --

#[test]
fn set_content_scroll_clamps_to_max() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.virtual_file = None;
    // Simulate a content area 10 rows tall with 20 lines of content.
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 10,
    };
    app.doc.content = (0..20).map(|i| format!("line {i}")).collect();
    assert_eq!(app.content_scroll_max(), 20usize.saturating_sub(10)); // 10

    app.set_content_scroll(usize::MAX);
    assert_eq!(app.content_scroll, app.content_scroll_max());

    app.set_content_scroll(5);
    assert_eq!(app.content_scroll, 5);

    app.set_content_scroll(app.content_scroll_max() + 100);
    assert_eq!(app.content_scroll, app.content_scroll_max());

    fs::remove_dir_all(&root).ok();
}

#[test]
fn set_content_scroll_zero_always_works() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 10,
    };
    app.doc.content = (0..5).map(|i| format!("line {i}")).collect();
    app.content_scroll = 3;
    app.set_content_scroll(0);
    assert_eq!(app.content_scroll, 0);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn clamp_content_scroll_reduces_when_content_shrinks() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.virtual_file = None; // clear auto-loaded vf from temp_root doc.md
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 5,
    };
    app.doc.content = (0..100).map(|i| format!("line {i}")).collect();
    app.content_scroll = 90;
    // max = 100 - 5 = 95; 90 <= 95, so no change.
    app.clamp_content_scroll();
    assert_eq!(app.content_scroll, 90);

    // Content shrinks to 10 lines → max = 10 - 5 = 5.
    app.doc.content = (0..10).map(|i| format!("line {i}")).collect();
    app.clamp_content_scroll();
    assert_eq!(app.content_scroll, 5);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn clamp_content_scroll_does_not_increase_when_content_grows() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.virtual_file = None; // clear auto-loaded vf from temp_root doc.md
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 5,
    };
    app.doc.content = (0..10).map(|i| format!("line {i}")).collect();
    app.content_scroll = 4;
    // Content grows → max increases, clamp leaves scroll at 4.
    app.doc.content = (0..100).map(|i| format!("line {i}")).collect();
    app.clamp_content_scroll();
    assert_eq!(app.content_scroll, 4);
    fs::remove_dir_all(&root).ok();
}

// -- page_rows tests --

#[test]
fn page_rows_defaults_to_viewport_height_minus_one() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 25,
    };
    assert_eq!(app.page_rows(), 24);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn page_rows_at_least_one() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 0,
    };
    assert_eq!(app.page_rows(), 1);
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 1,
    };
    assert_eq!(app.page_rows(), 1);
    fs::remove_dir_all(&root).ok();
}

// -- has_text_cursor tests --

#[test]
fn has_text_cursor_true_for_normal_text() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.is_diff = false;
    app.current_file = None;
    assert!(app.has_text_cursor());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn has_text_cursor_false_for_diff() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.is_diff = true;
    assert!(!app.has_text_cursor());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn has_text_cursor_false_for_plugin_content() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.is_diff = false;
    let path = root.join("doc.md");
    seed_plugin(&mut app, path, &["plugin content"]);
    assert!(!app.has_text_cursor());
    fs::remove_dir_all(&root).ok();
}

// -- can_mouse_select tests --

#[test]
fn can_mouse_select_true_for_normal_text() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.is_diff = false;
    assert!(app.can_mouse_select());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn can_mouse_select_false_for_diff() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.is_diff = true;
    assert!(!app.can_mouse_select());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn can_mouse_select_true_for_plugin_content() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.is_diff = false;
    let path = root.join("doc.md");
    seed_plugin(&mut app, path, &["plugin content"]);
    assert!(app.can_mouse_select());
    fs::remove_dir_all(&root).ok();
}

// -- set_active_line_from_physical tests --

#[test]
fn set_active_line_from_physical_maps_through_fold_display_map() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.content = (0..20).map(|i| format!("line {i}")).collect();
    // Display line 1 shows physical line 6 (physical lines 1..=5 are folded away).
    app.fold_display_map = vec![0, 6, 7, 8, 9, 10];
    app.set_active_line_from_physical(6);
    assert_eq!(
        app.active_line, 1,
        "active_line must be the display index, not the physical index"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn set_active_line_from_physical_clamps_to_display_line_count() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.content = (0..20).map(|i| format!("line {i}")).collect();
    app.fold_display_map = vec![0, 1, 2];
    // Physical line 19 is past the end of the fold display map.
    app.set_active_line_from_physical(19);
    assert_eq!(app.active_line, app.display_line_count() - 1);
    fs::remove_dir_all(&root).ok();
}

// -- scroll_line_into_view tests --

#[test]
fn scroll_line_into_view_already_visible_noop() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 10,
    };
    app.doc.content = (0..50).map(|i| format!("line {i}")).collect();
    app.content_scroll = 10;
    app.scroll_line_into_view(12); // line 12 is within [10, 20)
    assert_eq!(app.content_scroll, 10);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scroll_line_into_view_above_viewport() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.virtual_file = None;
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 10,
    };
    app.doc.content = (0..50).map(|i| format!("line {i}")).collect();
    app.content_scroll = 20;
    app.scroll_line_into_view(5); // line 5 is above scroll
    assert_eq!(app.content_scroll, 5);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scroll_line_into_view_below_viewport() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.virtual_file = None;
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 10,
    };
    app.doc.content = (0..50).map(|i| format!("line {i}")).collect();
    app.content_scroll = 5;
    // viewport covers lines 5..15, line 30 is below
    app.scroll_line_into_view(30);
    // target = 30 - 10 + 1 = 21
    assert_eq!(app.content_scroll, 21);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scroll_line_into_view_last_row() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.virtual_file = None;
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 10,
    };
    app.doc.content = (0..50).map(|i| format!("line {i}")).collect();
    app.content_scroll = 0;
    // line 49 is the last, viewport is 10 tall → scroll to 40
    app.scroll_line_into_view(49);
    assert_eq!(app.content_scroll, 40);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scroll_line_into_view_clamps_to_max() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.virtual_file = None;
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 10,
    };
    app.doc.content = (0..50).map(|i| format!("line {i}")).collect();
    // scroll_line_into_view of line 49 with height 10 should not exceed max
    // max = 50 - 10 = 40
    app.scroll_line_into_view(49);
    assert_eq!(app.content_scroll, 40);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scroll_blame_into_view_nudges_scroll_when_active_line_outside_viewport() {
    let root = temp_root();
    let mut app = app_for(&root);
    // Don't open_file — set content directly so line_count() reads app.doc.content.
    app.doc.content = (0..50).map(|i| format!("line {i}")).collect();
    app.doc.virtual_file = None;
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 30,
        height: 10,
    };
    app.content_scroll = 0;
    app.active_line = 15;
    // active_line (15) is past content_area height (10) from scroll (0).
    app.scroll_blame_into_view();
    assert!(
        app.content_scroll > 0,
        "content_scroll should advance so active_line is visible"
    );
    let vh = app.geo.content_area.height as usize;
    assert!(
        app.active_line >= app.content_scroll && app.active_line < app.content_scroll + vh,
        "active_line={} should be within [content_scroll={}, {}]",
        app.active_line,
        app.content_scroll,
        app.content_scroll + vh
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn scroll_blame_into_view_does_not_nudge_when_already_in_view() {
    let root = temp_root();
    let mut app = app_for(&root);
    // Don't open_file — set content directly so line_count() reads app.doc.content.
    app.doc.content = (0..50).map(|i| format!("line {i}")).collect();
    app.doc.virtual_file = None;
    app.geo.content_area = Rect {
        x: 0,
        y: 0,
        width: 30,
        height: 10,
    };
    app.content_scroll = 5;
    app.active_line = 7;
    app.scroll_blame_into_view();
    assert_eq!(app.content_scroll, 5, "content_scroll must not change");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn wrapped_content_uses_visual_rows_for_scroll_bounds() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.virtual_file = None;
    app.doc.content = vec!["x".repeat(100), "tail".into()];
    app.word_wrap = true;
    app.config.content.line_numbers = false;
    app.geo.content_area = Rect::new(0, 0, 20, 4);

    assert_eq!(app.wrapped_content_rows(), 7);
    assert_eq!(app.content_scroll_max(), 3);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn wrapped_scroll_into_view_accounts_for_rows_before_cursor() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.doc.virtual_file = None;
    app.doc.content = vec!["x".repeat(100), "tail".into()];
    app.word_wrap = true;
    app.config.content.line_numbers = false;
    app.geo.content_area = Rect::new(0, 0, 20, 4);
    app.scroll_line_into_view(1);

    assert_eq!(app.content_scroll, 3);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn selection_text_csv_table_content() {
    let root = temp_root();
    let mut app = app_for(&root);
    let path = root.join("items.csv");
    fs::write(&path, "colA,colB\n1,2\n").unwrap();
    app.open_file(&path);
    assert!(app.doc.is_csv);
    assert!(app.doc.show_csv_table);

    // Line 1 is the header row "│ colA │ colB │"
    app.selection = Some(TextSelection {
        anchor: (1, 0),
        active: (1, 6),
    });
    let text = app.selection_text();
    assert_eq!(text.chars().count(), 6);
    assert!(text.contains("colA") || text.contains('│'));

    fs::remove_dir_all(&root).ok();
}

#[test]
fn image_overlay_not_suppressed_by_default() {
    let root = temp_root();
    let app = app_for(&root);
    assert!(!app.image_overlay_suppressed());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn image_overlay_suppressed_while_help_is_shown() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.overlays.show_help = true;
    assert!(app.image_overlay_suppressed());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn image_overlay_suppressed_while_search_popup_is_open() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.open_palette_search(crate::search::SearchState::new(&root, false, true, 0, None));
    assert!(app.image_overlay_suppressed());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn image_overlay_suppressed_while_about_is_open() {
    let root = temp_root();
    let mut app = app_for(&root);
    app.overlays.show_about = true;
    assert!(app.image_overlay_suppressed());
    fs::remove_dir_all(&root).ok();
}

fn wrapped_app(root: &std::path::Path) -> App {
    let mut app = app_for(root);
    app.doc.virtual_file = None;
    app.word_wrap = true;
    app.doc.content = (0..30)
        .map(|i| {
            format!(
                "line {i}: the quick brown fox jumps over the lazy dog and keeps running far away"
            )
        })
        .collect();
    app
}

#[test]
fn resize_keeps_the_same_logical_line_at_the_top() {
    let root = temp_root();
    let mut app = wrapped_app(&root);
    app.geo.content_area = Rect::new(0, 0, 44, 10);
    app.scroll_wrap_width = 44;
    app.content_scroll = app.wrapped_line_start_at(44, 12);

    app.remap_scroll_for_width(22);

    let (line, row) = app.wrapped_display_position_at(22, app.content_scroll);
    assert_eq!((line, row), (12, 0), "line 12 must still start the view");
    assert_eq!(app.scroll_wrap_width, 22);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn remap_is_a_noop_when_width_is_unchanged_or_unknown() {
    let root = temp_root();
    let mut app = wrapped_app(&root);
    app.geo.content_area = Rect::new(0, 0, 44, 10);
    app.content_scroll = 17;
    app.remap_scroll_for_width(44); // first frame: width was unknown
    assert_eq!(app.content_scroll, 17);
    app.remap_scroll_for_width(44); // same width
    assert_eq!(app.content_scroll, 17);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn toggling_wrap_keeps_the_same_logical_line_at_the_top() {
    let root = temp_root();
    let mut app = wrapped_app(&root);
    app.word_wrap = false;
    app.geo.content_area = Rect::new(0, 0, 44, 10);
    app.content_scroll = 7; // logical line 7

    app.set_word_wrap(true);
    assert_eq!(app.wrapped_display_position(app.content_scroll), (7, 0));

    app.set_word_wrap(false);
    assert_eq!(app.content_scroll, 7);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn wrapped_rows_follow_a_filter_and_a_fold() {
    let root = temp_root();
    let mut app = wrapped_app(&root);
    app.geo.content_area = Rect::new(0, 0, 44, 10);
    let all = app.wrapped_content_rows();
    assert!(all > 30, "long lines wrap: {all}");

    // A filter shows fewer lines; the cached layout must follow.
    app.filter_query = Some("line 1".into());
    app.rebuild_filter_display_map();
    let filtered = app.wrapped_content_rows();
    assert!(filtered < all, "{filtered} < {all}");
    assert_eq!(app.wrapped_line_start(app.display_line_count()), filtered);

    // Clearing it and folding a region changes the layout again.
    app.filter_query = None;
    app.rebuild_filter_display_map();
    app.fold_regions = vec![crate::fold::FoldRegion { start: 0, end: 9 }];
    app.toggle_fold_region(0);
    let folded = app.wrapped_content_rows();
    assert!(folded < all, "{folded} < {all}");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn wrapped_positions_map_rows_to_lines_and_back() {
    let root = temp_root();
    let app = {
        let mut app = wrapped_app(&root);
        app.geo.content_area = Rect::new(0, 0, 44, 10);
        app
    };
    for line in [0, 1, 12, 29] {
        let start = app.wrapped_line_start(line);
        assert_eq!(
            app.wrapped_display_position(start),
            (line, 0),
            "line {line}"
        );
        assert_eq!(
            app.wrapped_display_position(start + 1),
            (line, 1),
            "line {line}"
        );
    }
    // Past the end: the last line.
    let total = app.wrapped_content_rows();
    assert_eq!(app.wrapped_display_position(total + 5), (29, 0));
    fs::remove_dir_all(&root).ok();
}
