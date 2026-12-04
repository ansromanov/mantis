//! Key handling when no overlay is open.
//!
//! `handle_normal_key` dispatches the main editing surface: global actions
//! (quit, help, open the menu bar, toggle hidden files, reload, open the
//! search/history/theme/recent-files/command/symbol-outline overlays, theme cycling,
//! git-mode toggles) plus
//! focus-specific movement that it forwards to the tree or content handlers
//! based on `App::focus`. It also handles the entry into visual-line mode and
//! clearing an active text selection. This is the busiest handler in the app;
//! keep new global keybindings here and route panel-specific motion to the
//! tree/content helpers rather than inlining it.

use crossterm::event::KeyEvent;

use crate::config::{pressed_in, static_keys, BindingScope};

use super::super::{App, Focus};

impl App {
    /// Handles all key events when no overlay is active. Dispatches global
    /// actions (quit, help, search, reload, etc.) and routes to tree/content
    /// handlers based on `self.focus`.
    pub(crate) fn handle_normal_key(&mut self, key: KeyEvent) {
        // Clear transient status messages on the next handled keypress.
        self.status_message = None;

        if static_keys::is_close(&key) {
            if self.show_blame {
                self.show_blame = false;
                return;
            }
            if self.selection.is_some() {
                self.clear_selection();
                return;
            }
            if self.file_at_revision.is_some() {
                self.file_at_revision = None;
                // A blame commit opens a file-at-revision snapshot on top of
                // the commit diff. Esc closes that whole transient view,
                // matching the single-step close used by file history.
                if self.viewing_revision.is_none() {
                    self.show_blame = self.blame_before_commit;
                    self.blame_before_commit = false;
                    return;
                }
            }
            if self.viewing_revision.is_some() {
                self.viewing_revision = None;
                if let Some(path) = self.current_file.clone() {
                    if self.git.mode {
                        self.show_working_tree_diff(&path);
                    } else {
                        self.reopen_file(&path);
                    }
                }
                self.show_blame = self.blame_before_commit;
                self.blame_before_commit = false;
                return;
            }
            if self.git.mode && (self.git.compare_base.is_some() || self.git.commit_base.is_some())
            {
                self.toggle_git_mode();
                return;
            }
            // Nothing else to dismiss: Esc in the content pane steps back to
            // the tree, the inverse of opening a file with Enter.
            if self.focus == Focus::Content {
                self.focus = Focus::Tree;
                return;
            }
        }
        let scope = match self.focus {
            Focus::Tree => BindingScope::Tree,
            Focus::Content => BindingScope::Content,
        };
        let k = &self.keys;
        // Which bound action this key triggers. Order matters where two actions
        // share a key; the action bodies live in `run_action`.
        let action: Option<&'static str> = if pressed_in(&k.context_menu, &key, scope) {
            Some("context_menu")
        } else if pressed_in(&k.menu_bar, &key, scope)
            || (key.code == crossterm::event::KeyCode::Null
                && key.modifiers == crossterm::event::KeyModifiers::ALT)
        {
            Some("menu_bar")
        } else if self.show_blame
            && self.has_text_cursor()
            && pressed_in(&k.blame_open_commit, &key, scope)
        {
            // Must precede `open_external`: both default to 'o', and with the
            // blame pane open the blame action wins.
            Some("blame_open_commit")
        } else {
            [
                ("quit", &k.quit),
                ("help", &k.help),
                ("toggle_hidden", &k.toggle_hidden),
                ("find_files", &k.find_files),
                ("search_files", &k.search_files),
                ("reload", &k.reload),
                ("search_content", &k.search_content),
                ("file_history", &k.file_history),
                ("repo_commit_log", &k.repo_commit_log),
                ("recent_files", &k.recent_files),
                ("toggle_bookmark", &k.toggle_bookmark),
                ("bookmarks", &k.bookmarks),
                ("jump_back", &k.jump_back),
                ("jump_forward", &k.jump_forward),
                ("copy_reference", &k.copy_reference),
                ("copy_markdown_block", &k.copy_markdown_block),
                ("theme_picker", &k.theme_picker),
                ("command_palette", &k.command_palette),
                ("symbol_outline", &k.symbol_outline),
                ("diagnostics_picker", &k.diagnostics_picker),
                ("switch_panel", &k.switch_panel),
                ("goto_line", &k.goto_line),
                ("git_mode_toggle", &k.git_mode_toggle),
                ("git_mode_flat_toggle", &k.git_mode_flat_toggle),
                ("open_in_editor", &k.open_in_editor),
                ("open_external", &k.open_external),
                ("toggle_watch", &k.toggle_watch),
                ("tree_width_grow", &k.tree_width_grow),
                ("tree_width_shrink", &k.tree_width_shrink),
                ("copy_path", &k.copy_path),
                ("copy_relative_path", &k.copy_relative_path),
                ("new_tab", &k.new_tab),
                ("close_tab", &k.close_tab),
                ("next_tab", &k.next_tab),
                ("prev_tab", &k.prev_tab),
                ("move_tab_prev", &k.move_tab_prev),
                ("move_tab_next", &k.move_tab_next),
                ("tab_picker", &k.tab_picker),
                ("reopen_tab", &k.reopen_tab),
                ("new_tab_home", &k.new_tab_home),
            ]
            .into_iter()
            .find(|(_, bindings)| pressed_in(bindings, &key, scope))
            .map(|(id, _)| id)
        };
        if let Some(id) = action {
            self.run_bound_action(id);
        } else {
            match self.focus {
                Focus::Tree => self.handle_tree_key(key),
                Focus::Content => self.handle_content_key(key),
            }
        }
    }

    /// Runs a key-bound action through the shared `run_action` bodies.
    fn run_bound_action(&mut self, id: &'static str) {
        let handled = self.run_action(id);
        debug_assert!(handled, "key-bound action {id} has no run_action arm");
    }

    /// Handles navigation and expand/collapse keys when the tree panel is focused.
    pub(super) fn handle_tree_key(&mut self, key: KeyEvent) {
        let scope = BindingScope::Tree;
        let k = &self.keys;

        // When full-file blame is active, navigation keys move the content cursor
        // (active_line) instead of tree selection. Mirrors the cursor-movement
        // branches in handle_content_key, including the before/after diff that
        // marks the session dirty and the scrollbar transient — so the cursor
        // position persists across quit/reopen the same way it does when the
        // content panel is focused.
        if self.show_blame && self.has_text_cursor() {
            let scroll_before = self.content_scroll;
            let active_line_before = self.active_line;
            if pressed_in(&k.nav_up, &key, scope) {
                if self.active_line > 0 {
                    self.active_line -= 1;
                    self.scroll_active_line_into_view();
                }
            } else if pressed_in(&k.nav_down, &key, scope) {
                let max = self.display_line_count().saturating_sub(1);
                if self.active_line < max {
                    self.active_line += 1;
                    self.scroll_active_line_into_view();
                }
            } else if pressed_in(&k.content_top, &key, scope) {
                self.active_line = 0;
                self.set_content_scroll(0);
                self.scroll_active_line_into_view();
            } else if pressed_in(&k.content_bottom, &key, scope) {
                self.active_line = self.display_line_count().saturating_sub(1);
                self.scroll_active_line_into_view();
            } else if pressed_in(&k.content_page_up, &key, scope) {
                self.active_line = self.active_line.saturating_sub(self.page_rows());
                self.scroll_active_line_into_view();
            } else if pressed_in(&k.content_page_down, &key, scope) {
                let max = self.display_line_count().saturating_sub(1);
                self.active_line = (self.active_line + self.page_rows()).min(max);
                self.scroll_active_line_into_view();
            }
            if self.content_scroll != scroll_before || self.active_line != active_line_before {
                self.scroll_blame_into_view();
                self.mark_content_scrolled();
                self.mark_session_dirty();
            }
            return;
        }

        if pressed_in(&k.nav_up, &key, scope) {
            if self.tree_selected > 0 {
                self.tree_selected -= 1;
                self.scroll_tree_into_view();
                self.try_open_selected();
            }
        } else if pressed_in(&k.nav_down, &key, scope) {
            if self.tree_selected + 1 < self.nodes.len() {
                self.tree_selected += 1;
                self.scroll_tree_into_view();
                self.try_open_selected();
            }
        } else if pressed_in(&k.tree_expand, &key, scope) {
            self.activate_selected_and_focus();
        } else if self.config.tree.independent_scroll && pressed_in(&k.content_page_up, &key, scope)
        {
            let page = self.tree_page_size();
            self.tree_scroll = self.tree_scroll.saturating_sub(page);
        } else if self.config.tree.independent_scroll
            && pressed_in(&k.content_page_down, &key, scope)
        {
            let page = self.tree_page_size();
            self.tree_scroll = (self.tree_scroll + page).min(self.tree_scroll_max());
        } else if pressed_in(&k.content_top, &key, scope) {
            if self.config.tree.independent_scroll {
                // Move only the viewport; leave the selection where it is.
                self.tree_scroll = 0;
            } else if self.tree_selected != 0 {
                self.tree_selected = 0;
                self.scroll_tree_into_view();
                self.try_open_selected();
            }
        } else if pressed_in(&k.content_bottom, &key, scope) {
            if self.config.tree.independent_scroll {
                self.tree_scroll = self.tree_scroll_max();
            } else {
                let last = self.nodes.len().saturating_sub(1);
                if self.tree_selected != last {
                    self.tree_selected = last;
                    self.scroll_tree_into_view();
                    self.try_open_selected();
                }
            }
        } else if pressed_in(&k.tree_collapse, &key, scope) {
            if let Some(node) = self.nodes.get(self.tree_selected) {
                let depth = node.depth;
                let path = node.path.clone();
                let is_dir = node.is_dir;

                if is_dir && self.expanded.contains(&path) {
                    self.expanded.remove(&path);
                    self.mark_session_dirty();
                    self.rebuild(true);
                } else if depth > 0 {
                    for i in (0..self.tree_selected).rev() {
                        let Some(nd) = self.nodes.get(i) else {
                            continue;
                        };
                        if nd.depth < depth {
                            self.tree_selected = i;
                            break;
                        }
                    }
                }
                self.scroll_tree_into_view();
            }
        } else if pressed_in(&k.tree_collapse_all, &key, scope) {
            self.run_bound_action("tree_collapse_all");
        } else if pressed_in(&k.tree_expand_all, &key, scope) {
            self.run_bound_action("tree_expand_all");
        } else if pressed_in(&k.tree_up_dir, &key, scope) {
            self.run_bound_action("tree_up_dir");
        }
    }

    /// Number of tree rows that fit in the visible viewport, from the geometry
    /// captured during the last render. Falls back to 1 before the first draw.
    fn tree_page_size(&self) -> usize {
        (self.geo.tree_area.height as usize).max(1)
    }

    /// Largest valid `tree_scroll` value so the last row can sit at the bottom
    /// of the viewport without scrolling past the end of the tree.
    pub(crate) fn tree_scroll_max(&self) -> usize {
        self.nodes.len().saturating_sub(self.tree_page_size())
    }

    /// Nudges `tree_scroll` so the current selection stays within the viewport
    /// after a cursor move.
    pub(crate) fn scroll_tree_into_view(&mut self) {
        let height = self.tree_page_size();
        if self.tree_selected < self.tree_scroll {
            self.tree_scroll = self.tree_selected;
        } else if self.tree_selected >= self.tree_scroll + height {
            self.tree_scroll = self.tree_selected + 1 - height;
        }
    }

    /// Handles scrolling, wrapping, and markdown-raw toggle keys when the
    /// content panel is focused.
    pub(super) fn handle_content_key(&mut self, key: KeyEvent) {
        let scope = BindingScope::Content;
        let k = &self.keys;
        let scroll_before = self.content_scroll;
        let hscroll_before = self.content_hscroll;
        let active_line_before = self.active_line;
        let has_folds =
            !self.fold_regions.is_empty() || (self.doc.is_jsonl && self.has_text_cursor());
        let viewing_revision = self.doc.is_diff || self.file_at_revision.is_some();
        // Content-pane actions, with the context each key needs; the bodies
        // live in `run_action`.
        let action = [
            ("toggle_pretty_json", &k.toggle_pretty_json, true),
            ("toggle_table_view", &k.toggle_table_view, true),
            ("toggle_raw_markdown", &k.toggle_raw_markdown, true),
            ("toggle_blame", &k.toggle_blame, true),
            (
                "toggle_diff_side_by_side",
                &k.toggle_diff_side_by_side,
                self.doc.is_diff,
            ),
            (
                "toggle_diff_staged",
                &k.toggle_diff_staged,
                self.doc.is_diff,
            ),
            (
                "toggle_file_revision",
                &k.toggle_file_revision,
                viewing_revision,
            ),
            ("diff_hunk_next", &k.diff_hunk_next, self.doc.is_diff),
            ("diff_hunk_prev", &k.diff_hunk_prev, self.doc.is_diff),
            ("fold_toggle", &k.fold_toggle, has_folds),
            ("toggle_wrap", &k.toggle_wrap, true),
            ("toggle_line_numbers", &k.toggle_line_numbers, true),
            ("follow_tail", &k.follow_tail, true),
            ("filter_lines", &k.filter_lines, true),
        ]
        .into_iter()
        .find(|(_, bindings, enabled)| *enabled && pressed_in(bindings, &key, scope))
        .map(|(id, _, _)| id);
        if let Some(id) = action {
            self.run_bound_action(id);
        } else if self.has_text_cursor() && pressed_in(&k.nav_up, &key, scope) {
            // Move active line up (non-diff content).
            if self.active_line > 0 {
                self.active_line -= 1;
                self.scroll_active_line_into_view();
                self.mark_content_scrolled();
            }
        } else if self.has_text_cursor() && pressed_in(&k.nav_down, &key, scope) {
            // Move active line down (non-diff content).
            let max = self.display_line_count().saturating_sub(1);
            if self.active_line < max {
                self.active_line += 1;
                self.scroll_active_line_into_view();
                self.mark_content_scrolled();
            }
        } else if pressed_in(&k.nav_up, &key, scope) {
            // Cursorless content: fall back to scrolling.
            self.set_content_scroll(self.content_scroll.saturating_sub(1));
        } else if pressed_in(&k.nav_down, &key, scope) {
            // Cursorless content: fall back to scrolling.
            self.set_content_scroll(self.content_scroll.saturating_add(1));
        } else if pressed_in(&k.content_top, &key, scope) {
            if self.has_text_cursor() {
                self.active_line = 0;
                self.scroll_active_line_into_view();
            }
            self.set_content_scroll(0);
        } else if pressed_in(&k.content_bottom, &key, scope) {
            if self.follow_mode {
                self.follow_pinned = true;
            }
            if self.has_text_cursor() {
                self.active_line = self.display_line_count().saturating_sub(1);
                self.scroll_active_line_into_view();
            } else {
                self.set_content_scroll(usize::MAX);
            }
        } else if pressed_in(&k.content_page_up, &key, scope) {
            if self.has_text_cursor() {
                self.active_line = self.active_line.saturating_sub(self.page_rows());
                self.scroll_active_line_into_view();
            } else {
                self.set_content_scroll(self.content_scroll.saturating_sub(self.page_rows()));
            }
        } else if pressed_in(&k.content_page_down, &key, scope) {
            if self.has_text_cursor() {
                let max = self.display_line_count().saturating_sub(1);
                self.active_line = (self.active_line + self.page_rows()).min(max);
                self.scroll_active_line_into_view();
            } else {
                self.set_content_scroll(self.content_scroll.saturating_add(self.page_rows()));
            }
        } else if pressed_in(&k.content_left, &key, scope) {
            // At the left edge (or with wrap on, where there is no horizontal
            // scroll) Left steps back to the tree, mirroring Right/Enter there.
            if self.word_wrap || self.content_hscroll == 0 {
                self.focus = Focus::Tree;
            } else {
                self.content_hscroll = self.content_hscroll.saturating_sub(4);
            }
        } else if !self.word_wrap && pressed_in(&k.content_right, &key, scope) {
            self.content_hscroll += 4;
        } else if !self.word_wrap && pressed_in(&k.content_reset_col, &key, scope) {
            self.content_hscroll = 0;
        } else if pressed_in(&k.copy_line, &key, scope) {
            self.run_bound_action("copy_line");
        } else if pressed_in(&k.copy_file, &key, scope) {
            self.run_bound_action("copy_file");
        } else if self.has_text_cursor() && pressed_in(&k.blame_line, &key, scope) {
            self.run_bound_action("blame_line");
        }
        if self.follow_mode && self.active_line < active_line_before {
            self.follow_pinned = false;
        }
        if self.content_scroll != scroll_before || self.content_hscroll != hscroll_before {
            self.mark_content_scrolled();
        }
        if self.content_scroll != scroll_before || self.active_line != active_line_before {
            self.mark_session_dirty();
        }
    }

    /// Copies the current line (or the active text selection if one exists)
    /// to the clipboard.
    pub(crate) fn copy_line_or_selection(&mut self) {
        if let Some(sel) = &self.selection {
            if !sel.is_empty() {
                let text = self.selection_text();
                if !text.is_empty() {
                    self.copy_to_clipboard(text, "selection");
                }
                return;
            }
        }
        let phys = self.display_to_physical(self.active_line);
        let text = self.line_text(phys).unwrap_or("").to_string();
        self.copy_to_clipboard(text, "line");
    }

    /// Copies the entire file content to the clipboard.
    pub(crate) fn copy_file_content(&mut self) {
        let total = self.line_count();
        let mut result = String::new();
        for i in 0..total {
            if let Some(line) = self.line_text(i) {
                if !result.is_empty() {
                    result.push('\n');
                }
                result.push_str(line);
            }
        }
        self.copy_to_clipboard(result, "file");
    }

    pub(crate) fn copy_path_to_clipboard(&mut self, relative: bool) {
        let path = match self.focus {
            Focus::Tree => self.nodes.get(self.tree_selected).map(|n| n.path.clone()),
            Focus::Content => self.current_file.clone(),
        };
        let Some(path) = path else {
            self.set_status("nothing selected");
            return;
        };
        let text = if relative {
            path.strip_prefix(&self.root)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| path.display().to_string())
        } else {
            path.display().to_string()
        };
        self.copy_to_clipboard(text, if relative { "relative path" } else { "path" });
    }

    /// Toggles content word wrap, persisting the new value and clamping the
    /// scroll position to the (possibly narrower) content.
    pub(crate) fn toggle_word_wrap(&mut self) {
        self.set_word_wrap(!self.word_wrap);
        self.config.content.word_wrap = self.word_wrap;
        self.save_config();
    }

    /// Toggles between rendered and raw markdown on a markdown file; otherwise
    /// surfaces a status message.
    pub(crate) fn toggle_raw_markdown(&mut self) {
        let is_markdown = self
            .current_file
            .as_ref()
            .is_some_and(|path| crate::file::is_markdown_path(path));
        if !is_markdown {
            self.set_status("markdown render toggle: not available (not a markdown file)");
            return;
        }
        self.show_raw_markdown = !self.show_raw_markdown;
        if let Some(path) = self.current_file.clone() {
            let scroll = self.content_scroll;
            let active_line = self.active_line;
            if self.show_raw_markdown {
                self.clear_native_markdown(&path);
            }
            // Re-opening re-renders synchronously when not raw, so the view
            // flips in a single frame.
            self.reload_content();
            self.active_line = active_line.min(self.display_line_count().saturating_sub(1));
            self.set_content_scroll(scroll);
            self.clamp_content_scroll();
        }
    }

    /// Nudges `content_scroll` so `active_line` stays within the visible
    /// viewport after a cursor move. Delegates to the unified helper.
    pub(crate) fn scroll_active_line_into_view(&mut self) {
        self.scroll_line_into_view(self.active_line);
    }
}
