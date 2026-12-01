//! Content-pane geometry and scroll math for `App`.
//!
//! These helpers translate between the logical content (lines, columns, folds,
//! line-number gutter) and the on-screen viewport: the maximum legal scroll
//! offset, the width of the line-number/fold gutter prefix, and clamping of the
//! cursor/scroll so the last line never scrolls past the bottom edge. They are
//! pure functions of the current `App` state and the recorded `content_area`
//! rectangle, so they read geometry captured during the last render rather than
//! computing layout themselves. Mouse and keyboard handlers rely on this module
//! to keep click coordinates and scrolling consistent.

use std::num::NonZeroUsize;

use unicode_width::UnicodeWidthStr;

use super::App;

/// Number of lines to scroll per mouse wheel tick or drag-edge auto-scroll.
pub const WHEEL_STEP: usize = 3;

/// Extract the selected text from styled span lines (rendered content or rendered
/// markdown share the same `Vec<Vec<(Style, String)>>` shape). `start`/`end` are
/// the normalized selection bounds in (line, char-column) space.
fn spans_selection_text(
    lines: &[Vec<(ratatui::style::Style, String)>],
    start_line: usize,
    start_col: usize,
    end_line: usize,
    end_col: usize,
) -> String {
    if start_line >= lines.len() {
        return String::new();
    }
    let mut result = String::new();
    let last = end_line.min(lines.len().saturating_sub(1));
    for (line_idx, spans) in lines
        .iter()
        .enumerate()
        .skip(start_line)
        .take(last - start_line + 1)
    {
        let line_text: String = spans.iter().map(|(_, t)| t.as_str()).collect();
        let chars: Vec<char> = line_text.chars().collect();
        let col_start = if line_idx == start_line { start_col } else { 0 };
        let col_end = if line_idx == end_line {
            end_col.min(chars.len())
        } else {
            chars.len()
        };
        if !result.is_empty() {
            result.push('\n');
        }
        result.extend(&chars[col_start.min(chars.len())..col_end]);
    }
    result
}

/// Extract the selected text from raw string lines (pretty JSON, CSV table, or
/// inline fallback). `start`/`end` are normalized selection bounds in (line,
/// char-column) space.
fn raw_lines_selection_text(
    lines: &[String],
    start_line: usize,
    start_col: usize,
    end_line: usize,
    end_col: usize,
) -> String {
    if start_line >= lines.len() {
        return String::new();
    }
    let mut result = String::new();
    let last = end_line.min(lines.len().saturating_sub(1));
    for (line_idx, line) in lines
        .iter()
        .enumerate()
        .skip(start_line)
        .take(last - start_line + 1)
    {
        let chars: Vec<char> = line.chars().collect();
        let col_start = if line_idx == start_line { start_col } else { 0 };
        let col_end = if line_idx == end_line {
            end_col.min(chars.len())
        } else {
            chars.len()
        };
        if !result.is_empty() {
            result.push('\n');
        }
        result.extend(&chars[col_start.min(chars.len())..col_end]);
    }
    result
}

/// What a wrapped row layout was computed for.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct WrapKey {
    display_revision: u64,
    content_revision: u64,
    width: usize,
    display_lines: usize,
    lines: usize,
    views: (bool, bool, bool, bool, bool, bool),
    file: Option<std::path::PathBuf>,
}

/// Cached start row of every display line (see `App::wrap_starts`).
pub(crate) struct WrapRows {
    key: WrapKey,
    starts: Vec<usize>,
}

impl App {
    /// Maximum valid content_scroll so the last line sits at the bottom edge,
    /// not the top. Falls back to `total - 1` before the first render (height 0).
    pub fn content_scroll_max(&self) -> usize {
        let vh = (self.geo.content_area.height as usize).max(1);
        let total = if self.word_wrap {
            self.wrapped_content_rows()
        } else {
            self.display_line_count()
        };
        total.saturating_sub(vh)
    }

    /// Text width available for wrapped content in a pane `area_width` cells wide:
    /// the pane minus the line-number/fold gutter.
    fn wrap_text_width(&self, area_width: usize) -> usize {
        area_width.saturating_sub(self.line_prefix_width())
    }

    /// Number of visual rows display line `display` occupies at `width` cells.
    /// Uses the same wrap function as the renderer (`crate::text_width`), so the
    /// scroll range and the painted rows cannot disagree.
    fn line_rows(&self, display: usize, width: usize) -> usize {
        let physical = self.display_to_physical(display);
        match self.line_width(physical) {
            Some(w) if w <= width => 1,
            Some(_) => self
                .line_text(physical)
                .map_or(1, |text| crate::text_width::wrap_row_count(text, width)),
            None => 1,
        }
    }

    /// Everything the wrapped row layout depends on, for the cache key.
    fn wrap_key(&self, width: usize) -> WrapKey {
        WrapKey {
            display_revision: self.display_revision,
            content_revision: self.content_revision,
            width,
            display_lines: self.display_line_count(),
            lines: self.line_count(),
            views: (
                self.doc.show_pretty_json,
                self.doc.show_csv_table,
                self.rendered_active,
                self.filter_query.is_some(),
                self.doc.is_jsonl,
                self.diff_sbs_active(),
            ),
            file: self.current_file.clone(),
        }
    }

    /// The start row of each display line at text `width`, plus the total as
    /// the last entry, computed once per layout and then reused, so scrolling
    /// and drawing a wrapped file is a lookup instead of a walk from line 0.
    fn wrap_starts(&self, width: usize) -> std::cell::Ref<'_, WrapRows> {
        let key = self.wrap_key(width);
        let stale = self
            .wrap_rows
            .borrow()
            .as_ref()
            .is_none_or(|cached| cached.key != key);
        if stale {
            *self.wrap_rows.borrow_mut() = Some(WrapRows {
                starts: self.compute_wrap_starts(width),
                key,
            });
        } else {
            // Tests check every cache hit against a fresh layout, so a change
            // that forgets to bump `display_revision` fails loudly.
            #[cfg(test)]
            {
                let fresh = self.compute_wrap_starts(width);
                let cached = self.wrap_rows.borrow();
                let cached = cached.as_ref().map(|c| &c.starts);
                assert_eq!(cached, Some(&fresh), "stale wrapped-row cache");
            }
        }
        std::cell::Ref::map(self.wrap_rows.borrow(), |cached| {
            cached.as_ref().expect("filled above")
        })
    }

    fn compute_wrap_starts(&self, width: usize) -> Vec<usize> {
        let lines = self.display_line_count();
        let mut starts = Vec::with_capacity(lines + 1);
        let mut row = 0;
        starts.push(0);
        for display in 0..lines {
            row += self.line_rows(display, width);
            starts.push(row);
        }
        starts
    }

    /// Returns the number of visual rows occupied by the current content when
    /// wrapping is enabled. The calculation is shared by scrolling and
    /// rendering so a long logical line cannot make the viewport appear stuck.
    pub(crate) fn wrapped_content_rows(&self) -> usize {
        if !self.word_wrap {
            return self.display_line_count();
        }
        let width = self.wrap_text_width(self.geo.content_area.width as usize);
        if width == 0 {
            return self.display_line_count();
        }
        self.wrap_starts(width).starts.last().copied().unwrap_or(0)
    }

    /// Maps a visual wrapped-row offset to its logical display line and the
    /// number of visual rows to skip within that line.
    pub(crate) fn wrapped_display_position(&self, visual_offset: usize) -> (usize, usize) {
        self.wrapped_display_position_at(self.geo.content_area.width as usize, visual_offset)
    }

    /// Like [`wrapped_display_position`](Self::wrapped_display_position) for a
    /// pane of an explicit width (used to remap scroll across a resize).
    pub(crate) fn wrapped_display_position_at(
        &self,
        area_width: usize,
        visual_offset: usize,
    ) -> (usize, usize) {
        let width = self.wrap_text_width(area_width);
        if width == 0 {
            return (visual_offset.min(self.display_line_count()), 0);
        }
        let layout = self.wrap_starts(width);
        let starts = &layout.starts;
        let lines = starts.len().saturating_sub(1);
        // The last line whose start row is at or before the offset.
        let display = starts.partition_point(|&start| start <= visual_offset);
        if display == 0 || display > lines {
            return (lines.saturating_sub(1), 0);
        }
        let display = display - 1;
        (display, visual_offset - starts[display])
    }

    /// Returns the visual row at which a logical display line begins.
    pub(crate) fn wrapped_line_start(&self, target: usize) -> usize {
        self.wrapped_line_start_at(self.geo.content_area.width as usize, target)
    }

    /// Like [`wrapped_line_start`](Self::wrapped_line_start) for an explicit pane width.
    pub(crate) fn wrapped_line_start_at(&self, area_width: usize, target: usize) -> usize {
        let width = self.wrap_text_width(area_width);
        if width == 0 {
            return target;
        }
        let layout = self.wrap_starts(width);
        let lines = layout.starts.len().saturating_sub(1);
        layout.starts.get(target.min(lines)).copied().unwrap_or(0)
    }

    /// Turns word wrap on or off, keeping the same logical line at the top of the
    /// view. `content_scroll` counts wrapped rows when wrap is on and logical
    /// lines when it is off, so flipping the flag without converting it jumps the
    /// view to an unrelated place.
    pub(crate) fn set_word_wrap(&mut self, on: bool) {
        if self.word_wrap == on {
            return;
        }
        let top_line = if self.word_wrap {
            self.wrapped_display_position(self.content_scroll).0
        } else {
            self.content_scroll
        };
        self.word_wrap = on;
        self.content_scroll = if on {
            self.wrapped_line_start(top_line)
        } else {
            top_line
        };
        self.scroll_wrap_width = self.geo.content_area.width as usize;
        self.content_hscroll = 0;
        self.clamp_content_scroll();
    }

    /// Keeps the same logical line at the top of a wrapped view when the pane
    /// width changes (terminal resize, tree toggled, blame strip shown). Scroll
    /// is stored in wrapped rows, which are only meaningful for one width, so
    /// without this a resize leaves the view at a different place in the file.
    pub(crate) fn remap_scroll_for_width(&mut self, area_width: usize) {
        let previous = self.scroll_wrap_width;
        self.scroll_wrap_width = area_width;
        if !self.word_wrap || previous == 0 || previous == area_width {
            return;
        }
        let (display, _) = self.wrapped_display_position_at(previous, self.content_scroll);
        self.content_scroll = self.wrapped_line_start_at(area_width, display);
    }

    /// Width of the line-number gutter (fold marker + digits + space), or 0.
    pub fn line_prefix_width(&self) -> usize {
        if self.doc.is_diff {
            return 0;
        }
        if let Some(path) = &self.current_file {
            if self.rendered_content.contains_key(path) {
                return 0;
            }
        }
        let ln = if self.config.content.line_numbers {
            self.line_count().to_string().len().max(1) + 1
        } else {
            0
        };
        self.fold_gutter_width() + ln
    }

    /// Convert a terminal cell inside `content_area` to a `(buffer_line, buffer_col)` position.
    ///
    /// When word wrap is enabled a single logical line can span multiple visual
    /// rows, so `rel_row` must be translated through the per-line row counts
    /// rather than added directly to `content_scroll`.
    pub fn content_pos(&self, col: u16, row: u16) -> (usize, usize) {
        let ca = self.geo.content_area;
        let rel_row = (row.saturating_sub(ca.y)) as usize;
        let rel_col = (col.saturating_sub(ca.x)) as usize;
        let prefix = self.line_prefix_width();

        if self.word_wrap {
            let raw_wrap = (ca.width as usize).saturating_sub(prefix);
            if let Some(wrap_nz) = NonZeroUsize::new(raw_wrap) {
                let wrap_width = wrap_nz.get();
                let display_total = self.display_line_count();
                let (first_display, leading_rows) =
                    self.wrapped_display_position(self.content_scroll);
                let mut visual_remaining = leading_rows + rel_row;
                for display_idx in first_display..display_total {
                    let physical_idx = self.display_to_physical(display_idx);
                    let display_width: usize = if let Some(ref path) = self.current_file {
                        if let Some(rendered_lines) = self.rendered_content.get(path) {
                            rendered_lines
                                .get(physical_idx)
                                .map(|spans| spans.iter().map(|(_, t)| t.width()).sum())
                                .unwrap_or(0)
                        } else {
                            self.line_width(physical_idx).unwrap_or(0)
                        }
                    } else {
                        self.line_width(physical_idx).unwrap_or(0)
                    };
                    let visual_rows = display_width.div_ceil(wrap_width).max(1);
                    if visual_remaining < visual_rows {
                        let text_col = rel_col.saturating_sub(prefix);
                        return (physical_idx, visual_remaining * wrap_width + text_col);
                    }
                    visual_remaining -= visual_rows;
                }
                let last_phys = self.display_to_physical(display_total.saturating_sub(1));
                return (last_phys, rel_col.saturating_sub(prefix));
            }
        }

        let display_line = self.content_scroll + rel_row;
        let buf_line = self.display_to_physical(display_line);
        let buf_col = (rel_col + self.content_hscroll).saturating_sub(prefix);
        (buf_line, buf_col)
    }

    /// Moves the text cursor to the display line containing `physical`
    /// (the physical line index returned by `content_pos`), clamping to
    /// `display_line_count()` and marking the session dirty like keyboard
    /// navigation does, so the new cursor position persists.
    pub(super) fn set_active_line_from_physical(&mut self, physical: usize) {
        let max = self.display_line_count().saturating_sub(1);
        self.active_line = self.physical_to_display(physical).min(max);
        self.mark_session_dirty();
    }

    /// Extract the currently selected text from the content source.
    pub fn selection_text(&self) -> String {
        let Some(sel) = &self.selection else {
            return String::new();
        };
        if sel.is_empty() {
            return String::new();
        }
        let ((start_line, start_col), (end_line, end_col)) = sel.normalized();
        let total = self.line_count();

        // Rendered content: extract text from styled spans.
        if let Some(path) = &self.current_file {
            if let Some(rendered_lines) = self.rendered_content.get(path) {
                return spans_selection_text(
                    rendered_lines,
                    start_line,
                    start_col,
                    end_line,
                    end_col,
                );
            }
        }
        if self.doc.is_json && self.doc.show_pretty_json && !self.doc.json_pretty_text.is_empty() {
            return raw_lines_selection_text(
                &self.doc.json_pretty_text,
                start_line,
                start_col,
                end_line,
                end_col,
            );
        }
        if self.doc.is_csv && self.doc.show_csv_table && !self.doc.csv_table_text.is_empty() {
            return raw_lines_selection_text(
                &self.doc.csv_table_text,
                start_line,
                start_col,
                end_line,
                end_col,
            );
        }
        if self.doc.virtual_file.is_none() {
            // Fallback for inline content (diffs, errors, etc.)
            return raw_lines_selection_text(
                &self.doc.content,
                start_line,
                start_col,
                end_line,
                end_col,
            );
        }
        // VirtualFile path
        if start_line >= total {
            return String::new();
        }
        let mut result = String::new();
        let last = end_line.min(total.saturating_sub(1));
        for line_idx in start_line..=last {
            let Some(line) = self.line_text(line_idx) else {
                continue;
            };
            let chars: Vec<char> = line.chars().collect();
            let col_start = if line_idx == start_line { start_col } else { 0 };
            let col_end = if line_idx == end_line {
                end_col.min(chars.len())
            } else {
                chars.len()
            };
            if !result.is_empty() {
                result.push('\n');
            }
            result.extend(&chars[col_start.min(chars.len())..col_end]);
        }
        result
    }

    /// Clears any active text selection and resets the drag-start position.
    pub(super) fn clear_selection(&mut self) {
        self.selection = None;
        self.drag_start = None;
    }

    /// Sets `content_scroll` to `n`, clamping to `content_scroll_max()`.
    /// Route every raw `content_scroll = …` mutation through this helper.
    pub fn set_content_scroll(&mut self, n: usize) {
        self.content_scroll = n.min(self.content_scroll_max());
    }

    /// Clamps the current `content_scroll` to `content_scroll_max()`.
    /// Call after any content change (reload, fold toggle, markdown toggle, etc.).
    pub fn clamp_content_scroll(&mut self) {
        let max = self.content_scroll_max();
        if self.content_scroll > max {
            self.content_scroll = max;
        }
    }

    /// Scrolls the content viewport by a signed number of display lines.
    ///
    /// Mouse scrolling is allowed to move the viewport independently of the
    /// text cursor, but the cursor must not be left off-screen: the next
    /// cursor movement would otherwise snap the viewport back to it. When the
    /// viewport passes the cursor, move the cursor to the nearest visible
    /// display line instead.
    pub fn scroll_content_by(&mut self, delta: isize) {
        let previous_active_line = self.active_line;
        let next = if delta.is_negative() {
            self.content_scroll.saturating_sub(delta.unsigned_abs())
        } else {
            self.content_scroll.saturating_add(delta as usize)
        };
        let previous = self.content_scroll;
        self.set_content_scroll(next);
        if previous == self.content_scroll || !self.has_text_cursor() {
            return;
        }

        if self.word_wrap {
            let (first, _) = self.wrapped_display_position(self.content_scroll);
            let (last, _) = self.wrapped_display_position(
                self.content_scroll.saturating_add(
                    (self.geo.content_area.height as usize)
                        .max(1)
                        .saturating_sub(1),
                ),
            );
            self.active_line = self.active_line.clamp(first, last);
        } else {
            let last_line = self.display_line_count().saturating_sub(1);
            let last_visible = self
                .content_scroll
                .saturating_add(
                    (self.geo.content_area.height as usize)
                        .max(1)
                        .saturating_sub(1),
                )
                .min(last_line);
            self.active_line = self.active_line.clamp(self.content_scroll, last_visible);
        }
        if self.active_line != previous_active_line {}
    }

    /// Ensures `active_line` is visible in the content pane viewport. Since
    /// the blame annotation strip now shares `content_scroll` with the file
    /// content (both live in the content pane), this delegates to
    /// `scroll_line_into_view` to keep everything in sync. Callers in keyboard
    /// handlers already invoke `scroll_active_line_into_view` before calling
    /// this, so this is defensive — keeping it ensures old call-sites still
    /// work even if the redundant `scroll_line_into_view` is later removed.
    pub(crate) fn scroll_blame_into_view(&mut self) {
        self.scroll_line_into_view(self.active_line);
    }

    /// Number of rows in a page — viewport height minus one overlap row.
    pub fn page_rows(&self) -> usize {
        (self.geo.content_area.height as usize)
            .saturating_sub(1)
            .max(1)
    }

    /// Returns `true` when the content pane uses a text cursor (`active_line`)
    /// instead of raw scroll. Diff and rendered views are cursorless —
    /// they scroll directly without an active-line cursor.
    pub fn has_text_cursor(&self) -> bool {
        if self.doc.is_diff {
            return false;
        }
        // Rendered content has no cursor.
        if let Some(path) = &self.current_file {
            if self.rendered_content.contains_key(path) {
                return false;
            }
        }
        true
    }

    /// Returns `true` if mouse text selection can be initiated on the content.
    /// Rendered views support selection but diff views do not.
    pub fn can_mouse_select(&self) -> bool {
        !self.doc.is_diff
    }

    /// Returns `true` when a popup, modal, or picker is drawn over the content
    /// pane, so the inline image overlay must be withheld for this frame (it is
    /// written straight to the terminal and would otherwise cover the popup).
    pub(crate) fn image_overlay_suppressed(&self) -> bool {
        // The tree filter bar sits over the tree, never over the image.
        self.open_overlays()
            .into_iter()
            .any(|overlay| overlay != super::Overlay::TreeFilter)
    }

    /// Unified scroll-into-view helper: nudges `content_scroll` so the given
    /// `display_line` becomes visible. No-op when already visible.
    pub fn scroll_line_into_view(&mut self, display_line: usize) {
        let view_height = (self.geo.content_area.height as usize).max(1);
        if self.word_wrap {
            let start = self.wrapped_line_start(display_line);
            let rows = self
                .line_width(self.display_to_physical(display_line))
                .unwrap_or(0)
                .div_ceil(
                    (self.geo.content_area.width as usize)
                        .saturating_sub(self.line_prefix_width())
                        .max(1),
                )
                .max(1);
            if start < self.content_scroll {
                self.set_content_scroll(start);
            } else if start.saturating_add(rows) > self.content_scroll.saturating_add(view_height) {
                self.set_content_scroll(start.saturating_add(rows).saturating_sub(view_height));
            }
            return;
        }
        if display_line < self.content_scroll {
            self.set_content_scroll(display_line);
        } else if display_line >= self.content_scroll + view_height {
            self.set_content_scroll(display_line.saturating_sub(view_height).saturating_add(1));
        }
    }
}

#[cfg(test)]
#[path = "content_pos_test.rs"]
mod content_pos_test;
