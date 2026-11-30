//! Key handling for the command palette and its routed sub-pickers.

use crossterm::event::KeyEvent;

use crate::config::static_keys;
use crate::list_picker::{handle_list_picker_key, OverlayKey};

use super::super::App;

impl App {
    /// Handles keyboard input while the command palette is open.
    ///
    /// Prefix routing: the first character of the query can be a prefix
    /// (`/` → files, `#` → content, `:` → go-to-line, `>` → commands)
    /// that delegates the remaining query to the corresponding sub-picker.
    /// Backspace on an empty routed query returns to commands mode.
    pub(super) fn handle_command_key(&mut self, key: KeyEvent) {
        // Detect Tab mode-toggle in the file/content routes (mirrors search overlay).
        if static_keys::is_toggle_modal(&key) {
            if let Some(ref mut p) = self.command_palette {
                if matches!(
                    p.route(),
                    crate::command_palette::PaletteRoute::Files
                        | crate::command_palette::PaletteRoute::Content
                ) {
                    // The route follows the search's mode.
                    if let Some(s) = p.route_search_mut() {
                        s.toggle_mode();
                    }
                }
            }
            return;
        }

        // Regex / case / whole-word toggles in the content route, the same
        // Ctrl+R / Ctrl+A / Ctrl+W the standalone search window had.
        if let Some(toggle) = static_keys::search_toggle(&key) {
            if let Some(search) = self
                .command_palette
                .as_mut()
                .filter(|p| p.route() == crate::command_palette::PaletteRoute::Content)
                .and_then(|p| p.route_search_mut())
            {
                match toggle {
                    static_keys::SearchToggle::Regex => search.regex = !search.regex,
                    static_keys::SearchToggle::CaseSensitive => {
                        search.case_sensitive = !search.case_sensitive
                    }
                    static_keys::SearchToggle::WholeWord => search.whole_word = !search.whole_word,
                }
                search.refresh_now();
                return;
            }
        }

        // Use a block so the mutable borrow on command_palette is released
        // before we potentially call self methods in Handled/Activate arms.
        let action = self
            .command_palette
            .as_mut()
            .map(|p| handle_list_picker_key(p, &key));

        match action {
            Some(OverlayKey::Activate) => self.activate_palette_selection(),
            Some(OverlayKey::Close) => {
                self.remember_palette_search_query();
                if let Some(ref mut p) = self.command_palette {
                    let in_routed_mode =
                        p.route() != crate::command_palette::PaletteRoute::Commands;
                    if in_routed_mode && p.opened_in_route {
                        // Opened by a shortcut straight into this mode: Esc
                        // closes the window, like every other popup.
                        self.command_palette = None;
                    } else if in_routed_mode {
                        p.leave_route();
                    } else {
                        self.command_palette = None;
                    }
                }
            }
            Some(OverlayKey::Handled) => {
                let requested = self
                    .command_palette
                    .as_mut()
                    .and_then(|p| p.take_requested_route());
                if let Some(route) = requested {
                    self.enter_palette_route(route);
                }
            }
            _ => {}
        }
    }

    /// Runs the palette's selection for its current route (Enter or a
    /// double-click): a command, a file, a content match, a line, a symbol or
    /// a diagnostic.
    pub(crate) fn activate_palette_selection(&mut self) {
        use crate::command_palette::PaletteRoute;
        self.remember_palette_search_query();
        let route = self
            .command_palette
            .as_ref()
            .map_or(PaletteRoute::Commands, |p| p.route());
        match route {
            PaletteRoute::Commands => {
                self.dispatch_command();
            }
            PaletteRoute::Files => self.dispatch_palette_file(),
            PaletteRoute::Content => self.dispatch_palette_content(),
            PaletteRoute::GotoLine => self.dispatch_palette_goto_line(),
            PaletteRoute::Symbols => self.dispatch_palette_symbol(),
            PaletteRoute::Diagnostics => self.dispatch_palette_diagnostic(),
        }
    }

    /// Stores the palette's search query for `search.keep_query`, whether the
    /// search ends with Enter (or a double-click) or with Esc.
    pub(crate) fn remember_palette_search_query(&mut self) {
        if let Some(query) = self
            .command_palette
            .as_ref()
            .and_then(|p| p.route_search())
            .map(|s| s.query.clone())
        {
            self.last_search_query = query;
        }
    }

    /// Builds the picker for a route prefix the user just typed and switches
    /// the palette to it. Kept out of `handle_command_key` so the mutable
    /// borrow of `command_palette` is released before reading app state.
    fn enter_palette_route(&mut self, route: crate::command_palette::PaletteRoute) {
        use crate::command_palette::{PaletteRoute, RoutePicker};
        let picker = match route {
            PaletteRoute::Files | PaletteRoute::Content => {
                let changed = self.git_changed_files_set();
                let mut search = crate::search::SearchState::new(
                    &self.root,
                    self.config.tree.show_hidden,
                    self.config.git.ignore_gitignore,
                    self.config.search.context_lines,
                    changed.as_ref(),
                );
                if route == PaletteRoute::Content {
                    search.toggle_mode();
                }
                RoutePicker::Search(search)
            }
            PaletteRoute::GotoLine => RoutePicker::GotoLine(crate::search::GotoLineState::new()),
            PaletteRoute::Symbols => {
                let symbols = self
                    .current_file
                    .as_deref()
                    .and_then(|path| self.symbols.get(path))
                    .cloned()
                    .unwrap_or_default();
                RoutePicker::Symbols(crate::search::SymbolPicker::new(
                    symbols,
                    Some(self.display_to_physical(self.active_line)),
                ))
            }
            PaletteRoute::Diagnostics => {
                let diagnostics = self
                    .current_file
                    .as_deref()
                    .and_then(|path| self.file_diagnostics.get(path))
                    .cloned()
                    .unwrap_or_default();
                RoutePicker::Diagnostics(crate::search::DiagnosticPicker::new(diagnostics))
            }
            PaletteRoute::Commands => return,
        };
        if let Some(palette) = self.command_palette.as_mut() {
            palette.enter_route(picker);
        }
    }
}
