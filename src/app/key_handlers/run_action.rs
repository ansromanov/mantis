//! The behaviour of every registry action, in one place.
//!
//! `run_action` executes a canonical action id from `crate::actions::ACTIONS`.
//! Both entry points use it: key presses (`normal.rs`, after resolving which
//! binding fired and any key-specific precedence) and the command palette /
//! menu bar (`dispatch_action_id`, after the applicability check and usage
//! recording). Keeping one body per action means a key and its palette entry
//! cannot drift apart.

use super::super::{App, Focus, TabAction};

impl App {
    /// Runs the action `id`. Returns `false` for an unknown id.
    pub(crate) fn run_action(&mut self, id: &str) -> bool {
        match id {
            "context_menu" => {
                self.open_focused_context_menu();
                true
            }
            "command_palette" => {
                self.open_command_palette();
                true
            }
            "switch_panel" => {
                self.focus = match self.focus {
                    Focus::Tree => Focus::Content,
                    Focus::Content => Focus::Tree,
                };
                true
            }
            "help" => {
                self.overlays.show_help = !self.overlays.show_help;
                true
            }
            "menu_bar" => {
                self.open_menu_bar();
                true
            }
            "bug_report" => {
                let report = crate::diagnostics::DiagnosticReport::collect(self);
                self.overlays.bug_report =
                    Some(crate::search::BugReportState::new(report.to_markdown()));
                true
            }
            "quit" => {
                self.should_quit = true;
                true
            }
            "toggle_hidden" => {
                self.update_config(|c| c.tree.show_hidden = !c.tree.show_hidden);
                self.reload();
                true
            }
            "search_files" => {
                self.open_local_search();
                true
            }
            "find_files" => {
                self.open_file_search();
                true
            }
            "search_content" => {
                self.open_content_search();
                true
            }
            "reload" => {
                // An explicit reload also leaves a revision view, so the
                // working copy is re-read (reload_content skips revisions).
                self.viewing_revision = None;
                self.reload();
                true
            }
            "file_history" => {
                self.open_file_history();
                true
            }
            "repo_commit_log" => {
                self.open_repo_log();
                true
            }
            "theme_picker" => {
                self.overlays.context_menu = None;
                self.overlays.theme_picker = Some(crate::search::ThemePicker::default());
                true
            }
            "new_tab" => {
                self.tab_action_request = Some(TabAction::New);
                true
            }
            "close_tab" => {
                self.tab_action_request = Some(TabAction::Close);
                true
            }
            "next_tab" => {
                self.tab_action_request = Some(TabAction::Next);
                true
            }
            "prev_tab" => {
                self.tab_action_request = Some(TabAction::Prev);
                true
            }
            "move_tab_prev" => {
                self.tab_action_request = Some(TabAction::MovePrev);
                true
            }
            "move_tab_next" => {
                self.tab_action_request = Some(TabAction::MoveNext);
                true
            }
            "tab_picker" => {
                self.tab_action_request = Some(TabAction::Picker);
                true
            }
            "reopen_tab" => {
                self.tab_action_request = Some(TabAction::Reopen);
                true
            }
            "new_tab_home" => {
                match crate::user_dirs::home_dir() {
                    Some(home) => self.tab_action_request = Some(TabAction::Open(home)),
                    None => self.set_status("new tab: no home directory is set"),
                }
                true
            }
            "git_mode_toggle" => {
                self.toggle_git_mode();
                true
            }
            "git_mode_flat_toggle" => {
                if self.git.mode {
                    self.git.flat = !self.git.flat;
                    self.rebuild(true);
                    self.try_open_selected();
                    self.save_config();
                } else {
                    let label = self.keys.label_for_action("git_mode_toggle");
                    self.set_status(format!("flat view: only in git mode ({label})"));
                }
                true
            }
            "toggle_wrap" => {
                self.toggle_word_wrap();
                true
            }
            "toggle_line_numbers" => {
                self.update_config(|c| c.content.line_numbers = !c.content.line_numbers);
                true
            }
            "toggle_pretty_json" => {
                if self.doc.is_json && !self.doc.json_pretty_lines.is_empty() {
                    let active_line = self.active_line;
                    let scroll = self.content_scroll;
                    self.doc.show_pretty_json = !self.doc.show_pretty_json;
                    self.content_hscroll = 0;
                    self.active_line = active_line.min(self.display_line_count().saturating_sub(1));
                    self.clamp_content_scroll();
                    // Clamp against the new representation, then restore the
                    // old viewport offset (which may have been illegal for
                    // the representation that was active before the toggle).
                    self.set_content_scroll(scroll);
                } else if !self.doc.is_json {
                    self.set_status("pretty JSON: not a JSON file");
                } else {
                    self.set_status("pretty JSON: could not parse");
                }
                true
            }
            "toggle_table_view" => {
                if self.doc.is_csv && !self.doc.csv_table_lines.is_empty() {
                    self.doc.show_csv_table = !self.doc.show_csv_table;
                    self.content_hscroll = 0;
                    self.clamp_content_scroll();
                } else if !self.doc.is_csv {
                    self.set_status("table view: not a CSV/TSV file");
                } else {
                    self.set_status("table view: could not parse table");
                }
                true
            }
            "toggle_secret_reveal" => {
                if self.doc.secret_original.is_empty() || !self.doc.secret_masked {
                    self.set_status("secret masking: no detected credentials");
                } else {
                    self.doc.secret_revealed = !self.doc.secret_revealed;
                    self.display_revision += 1;
                    self.doc.content = if self.doc.secret_revealed {
                        self.doc.secret_original.clone()
                    } else {
                        self.doc
                            .secret_original
                            .iter()
                            .map(|line| crate::secret_mask::mask_line(line))
                            .collect()
                    };
                    self.doc.highlighted = self.highlighter.highlight(
                        &self.current_file.clone().unwrap_or_default(),
                        &self.doc.content,
                    );
                    self.set_status(if self.doc.secret_revealed {
                        "secrets revealed"
                    } else {
                        "secrets masked"
                    });
                }
                true
            }
            "json_query" => {
                self.open_json_query();
                true
            }
            "toggle_blame" => {
                if self.has_text_cursor() {
                    self.show_blame = !self.show_blame;
                } else {
                    self.set_status("blame: not available in a diff");
                }
                true
            }
            "toggle_diff_side_by_side" => {
                if self.doc.is_diff {
                    self.diff_side_by_side = !self.diff_side_by_side;
                    self.config.git.diff.side_by_side = self.diff_side_by_side;
                    self.save_config();
                    self.content_hscroll = 0;
                    self.clamp_content_scroll();
                }
                true
            }
            "toggle_diff_staged" => {
                if self.doc.is_diff && self.diff_commit_label().is_some() {
                    self.set_status("staged/unstaged applies to working-tree diffs");
                } else if self.doc.is_diff {
                    self.update_config(|c| c.git.diff.mode = c.git.diff.mode.next());
                    if let Some(path) = self.current_file.clone() {
                        self.show_working_tree_diff(&path);
                    }
                }
                true
            }
            "diff_hunk_next" => {
                if self.doc.is_diff {
                    self.diff_next_hunk();
                }
                true
            }
            "diff_hunk_prev" => {
                if self.doc.is_diff {
                    self.diff_prev_hunk();
                }
                true
            }
            "open_in_editor" => {
                self.open_in_editor();
                true
            }
            "open_external" => {
                self.open_external_file();
                true
            }
            "open_config_in_editor" => {
                self.open_config_in_editor();
                true
            }
            "show_about" => {
                self.overlays.show_about = !self.overlays.show_about;
                true
            }
            "fold_all" => {
                if !self.fold_regions.is_empty() {
                    self.fold_all();
                    self.mark_content_scrolled();
                }
                true
            }
            "unfold_all" => {
                if !self.fold_regions.is_empty() {
                    self.unfold_all();
                    self.mark_content_scrolled();
                }
                true
            }
            "fold_toggle" => {
                if self.doc.is_jsonl && self.has_text_cursor() {
                    let source_line = self.display_to_physical(self.active_line);
                    if !self.doc.jsonl_expanded.remove(&source_line) {
                        self.doc.jsonl_expanded.insert(source_line);
                    }
                    self.rebuild_jsonl_display();
                    self.active_line = self
                        .physical_to_display(source_line)
                        .min(self.display_line_count().saturating_sub(1));
                    self.clamp_content_scroll();
                    return true;
                }
                if !self.fold_regions.is_empty() {
                    let phys = self.display_to_physical(self.content_scroll);
                    if let Some(ri) = self.region_idx_at(phys) {
                        self.toggle_fold_region(ri);
                        self.mark_content_scrolled();
                    }
                }
                true
            }
            "blame_line" => {
                if self.has_text_cursor() {
                    self.show_line_blame = !self.show_line_blame;
                }
                true
            }
            "follow_tail" => {
                self.toggle_follow_mode();
                true
            }
            "filter_lines" => {
                self.filter_bar = Some(crate::search::FilterBarState::new());
                true
            }
            "copy_path" => {
                self.copy_path_to_clipboard(false);
                true
            }
            "copy_relative_path" => {
                self.copy_path_to_clipboard(true);
                true
            }
            "copy_line" => {
                self.copy_line_or_selection();
                true
            }
            "copy_file" => {
                self.copy_file_content();
                true
            }
            "copy_reference" => {
                self.copy_reference();
                true
            }
            "copy_markdown_block" => {
                self.copy_markdown_block();
                true
            }
            "tree_collapse_all" => {
                self.collapse_all();
                true
            }
            "tree_expand_all" => {
                self.expand_all();
                true
            }
            "tree_up_dir" => {
                self.tree_up_dir();
                true
            }
            "tree_width_grow" => {
                self.tree_width = (self.tree_width + 2).min(95);
                self.config.tree.width = self.tree_width;
                self.save_config();
                true
            }
            "tree_width_shrink" => {
                self.tree_width = self.tree_width.saturating_sub(2).max(5);
                self.config.tree.width = self.tree_width;
                self.save_config();
                true
            }
            "recent_files" => {
                self.open_recent_files();
                true
            }
            "toggle_bookmark" => {
                self.toggle_bookmark();
                true
            }
            "bookmarks" => {
                self.open_bookmarks();
                true
            }
            "jump_back" => {
                self.jump_back();
                true
            }
            "jump_forward" => {
                self.jump_forward();
                true
            }
            "worktree_picker" => {
                self.overlays.worktree_picker =
                    Some(crate::search::WorktreePicker::new(&self.root));
                true
            }
            "agents_view" => {
                self.overlays.worktree_picker =
                    Some(crate::search::WorktreePicker::agents(&self.root));
                true
            }
            "open_worktree_new_tab" => {
                self.overlays.worktree_picker =
                    Some(crate::search::WorktreePicker::new_tab(&self.root));
                true
            }
            "toggle_watch" => {
                self.update_config(|c| c.content.watch = !c.content.watch);
                true
            }
            "goto_line" => {
                self.open_palette_goto_line();
                true
            }
            "symbol_outline" => {
                self.open_symbol_outline();
                true
            }
            "diagnostics_picker" => {
                self.open_diagnostics_picker();
                true
            }
            "compare_against" => {
                self.overlays.revision_picker =
                    Some(crate::search::RevisionPicker::new(&self.root));
                true
            }
            "toggle_file_revision" => {
                self.toggle_file_revision();
                true
            }
            "blame_open_commit" => {
                if !self.show_blame {
                    self.set_status("blame open commit: blame view not active");
                    return true;
                }
                self.open_blame_commit_at_active_line();
                true
            }
            "toggle_raw_markdown" => {
                self.toggle_raw_markdown();
                true
            }
            _ => false,
        }
    }

    /// Opens the command palette on its command list, ranked by usage.
    fn open_command_palette(&mut self) {
        self.last_click = None;
        let (base_order, base_pinned) = crate::command_palette::ranked_base_order(
            &self.command_usage,
            self.config.palette_pin_recent,
            self.config.palette_frequent_count,
        );
        let inapplicability_reasons = crate::command_palette::COMMANDS
            .iter()
            .map(|cmd| self.check_applicability(&cmd.action_id).err())
            .collect();
        self.overlays.command_palette = Some(crate::search::CommandPalette::new(
            &self.keys,
            base_order,
            base_pinned,
            inapplicability_reasons,
        ));
    }

    /// `/`: the search that belongs to the focused pane — the in-file search
    /// bar in the content pane (when something is loaded), the tree name
    /// filter in the tree, otherwise the file finder.
    fn open_local_search(&mut self) {
        // A real file or piped stdin content (pager mode has no path but does
        // fill `content`) both count as something to search within.
        let has_content = self.current_file.is_some() || !self.doc.content.is_empty();
        if self.focus == Focus::Content && has_content && self.config.search.in_file_search {
            self.in_file_search = Some(crate::search::InFileSearch::new());
            self.in_file_search_open = true;
        } else if self.focus == Focus::Tree {
            self.overlays.tree_filter = Some(crate::search::TreeFilter::new());
        } else {
            self.open_file_search();
        }
    }
}
