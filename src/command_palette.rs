//! The Ctrl-P command palette: a fuzzy-filterable picker over the
//! palette-invokable subset of the canonical action registry, with prefix
//! routing to file search, content search, go-to-line, file symbols, and
//! diagnostics.
//!
//! `COMMANDS` is derived from `crate::actions::ACTIONS`, keeping only entries
//! with `palette: Some(_)`, so this module no longer hand-maintains its own
//! parallel action list. Each entry pairs a human-readable `name` with a
//! stable `action_id` string. The `CommandPalette` picker holds the query,
//! the scored-and-filtered subset, and the selected index, refreshing via
//! `SkimMatcherV2` as the user types. Selecting an entry yields its
//! `action_id`, which `app::key_handlers::editor` dispatches to the matching
//! `App` method - so the palette and direct keybindings share one set of
//! canonical ids. Add new commands to `ACTIONS` (not here) and wire the
//! `action_id` into that dispatcher.
//!
//! **Prefix routing** lets one Ctrl-P entry point reach multiple pickers.
//! The first character of the query is checked for a prefix:
//!
//! | Prefix | Route      | Sub-picker       |
//! |--------|------------|------------------|
//! | (none) | Commands   | —                |
//! | `>`    | Commands   | (alias)          |
//! | `/`    | Files      | `SearchState`    |
//! | `#`    | Content    | `SearchState`    |
//! | `:`    | Go to Line | `GotoLineState`  |
//! | `@`    | Symbols    | `SymbolPicker`   |
//!
//! `inapplicability_reasons` carries, per `COMMANDS` index, why a command
//! can't run right now (from `App::check_applicability`, driven by
//! `ActionSpec::applicability()`). Commands with a reason are sunk below
//! applicable ones in the empty-query `base_order` and rendered dimmed by
//! `ui::popups::command`; dispatch refuses them with a status message
//! instead of running.

use std::sync::LazyLock;

use fuzzy_matcher::skim::SkimMatcherV2;

use crate::actions::ACTIONS;
use crate::config::Keymap;
use crate::list_picker::ListPicker;
use crate::search::fuzzy_refilter;
use crate::search::{DiagnosticPicker, GotoLineState, SearchState, SymbolPicker};

/// Routes the command palette query to different picker modes via a
/// single-character prefix typed as the first character in the query bar.
///
/// | Prefix | Route            | Source picker      |
/// |--------|------------------|--------------------|
/// | (none) | Commands         | existing Ctrl+P    |
/// | `>`    | Commands (alias) | —                  |
/// | `/`    | File search      | `SearchState`      |
/// | `#`    | Content search   | `SearchState`      |
/// | `:`    | Go to line       | `GotoLineState`    |
/// | `@`    | Symbols          | `SymbolPicker`     |
///
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteRoute {
    Commands,
    Files,
    Content,
    GotoLine,
    Symbols,
    Diagnostics,
}

impl PaletteRoute {
    /// Maps a prefix character to a route. Returns `None` for characters
    /// that are not recognized prefixes (they become part of the query).
    pub fn from_char(c: char) -> Option<Self> {
        match c {
            '>' => Some(Self::Commands),
            '/' => Some(Self::Files),
            '#' => Some(Self::Content),
            ':' => Some(Self::GotoLine),
            '@' => Some(Self::Symbols),
            '!' => Some(Self::Diagnostics),
            _ => None,
        }
    }

    /// Human-readable label shown in the popup title.
    pub fn label(self) -> &'static str {
        match self {
            Self::Commands => "Commands",
            Self::Files => "Files",
            Self::Content => "Content",
            Self::GotoLine => "Go to Line",
            Self::Symbols => "Symbols",
            Self::Diagnostics => "Diagnostics",
        }
    }

    /// The prefix character that activates this route.
    pub fn prefix_char(self) -> char {
        match self {
            Self::Commands => '>',
            Self::Files => '/',
            Self::Content => '#',
            Self::GotoLine => ':',
            Self::Symbols => '@',
            Self::Diagnostics => '!',
        }
    }
}

#[derive(Clone)]
pub struct CommandEntry {
    pub name: String,
    pub action_id: String,
    pub category: Option<String>,
    pub description: Option<String>,
}

/// Palette-invokable actions, in `ACTIONS` order.
pub static COMMANDS: LazyLock<Vec<CommandEntry>> = LazyLock::new(|| {
    ACTIONS
        .iter()
        .filter_map(|a| {
            a.palette.map(|name| CommandEntry {
                name: name.to_string(),
                action_id: a.id.to_string(),
                category: Some(a.category.to_string()),
                description: a.description.map(str::to_string),
            })
        })
        .collect()
});

/// The picker behind a routed palette mode.
pub enum RoutePicker {
    /// `/` file names or `#` contents (the search's mode says which).
    Search(SearchState),
    /// `:` go to line.
    GotoLine(GotoLineState),
    /// `@` symbols of the current file.
    Symbols(SymbolPicker),
    /// `!` diagnostics of the current file.
    Diagnostics(DiagnosticPicker),
}

pub struct CommandPalette {
    pub query: String,
    pub filtered: Vec<usize>,
    pub selected: usize,
    pub binding_labels: Vec<String>,
    /// Index order used when the query is empty. Always a permutation of
    /// `0..all_commands.len()`. Built by [`ranked_base_order`] for the
    /// commands.
    pub base_order: Vec<usize>,
    /// How many of the first entries in `base_order` are pinned (recent +
    /// frequent). Used by the UI to show a star prefix for pinned commands
    /// when the query is empty.
    pub base_pinned: usize,
    /// Fuzzy match character positions for each entry in `filtered`, used by
    /// `draw_command_palette` to highlight matched characters. Empty when the
    /// query is empty. Each inner vec corresponds to `filtered[i]`.
    pub match_positions: Vec<Vec<usize>>,
    matcher: SkimMatcherV2,
    /// Inapplicability reason for each command index, if any.
    pub inapplicability_reasons: Vec<Option<&'static str>>,
    /// The picker of the routed mode, if any; `None` lists commands. The
    /// current route is derived from it (see [`CommandPalette::route`]), so a
    /// route can never exist without its picker.
    route_picker: Option<RoutePicker>,
    /// A route prefix the user just typed (`/`, `#`, `:`, `@`, `!`). The key
    /// handler builds that route's picker from app state in the same key event
    /// and hands it to [`CommandPalette::enter_route`].
    requested_route: Option<PaletteRoute>,
    /// True when a shortcut opened the palette straight into a route (file
    /// search, content search, go-to-line, symbols, diagnostics). Esc then
    /// closes the whole palette instead of falling back to the command list.
    pub opened_in_route: bool,
    /// All commands. Indices in `filtered`
    /// and `base_order` reference this list.
    pub all_commands: Vec<CommandEntry>,
}

impl Default for CommandPalette {
    fn default() -> Self {
        Self::new(
            &Keymap::default(),
            Vec::new(),
            0,
            vec![None; COMMANDS.len()],
        )
    }
}

impl CommandPalette {
    pub fn new(
        keymap: &Keymap,
        base_order: Vec<usize>,
        base_pinned: usize,
        inapplicability_reasons: Vec<Option<&'static str>>,
    ) -> Self {
        let all_commands: Vec<CommandEntry> = COMMANDS.to_vec();
        let total = all_commands.len();

        let binding_labels = all_commands
            .iter()
            .map(|cmd| keymap.label_for_action(&cmd.action_id))
            .collect();

        // Sanitise base_order: drop out-of-range indices, de-duplicate, then
        // append any missing indices in natural order so it is always a valid
        // permutation of 0..all_commands.len().
        let base_order = if base_order.is_empty() {
            (0..total).collect()
        } else {
            let mut seen = vec![false; total];
            let mut order: Vec<usize> = Vec::with_capacity(total);
            for &i in &base_order {
                if i < total && !seen[i] {
                    seen[i] = true;
                    order.push(i);
                }
            }
            for (i, s) in seen.iter_mut().enumerate() {
                if !*s {
                    *s = true;
                    order.push(i);
                }
            }
            order
        };

        // Empty-query ranking keeps pinned/frequent ordering but sinks
        // inapplicable entries below applicable ones.
        let mut applicable = Vec::new();
        let mut inapplicable = Vec::new();
        let mut applicable_pinned_count = 0;
        for (idx, &i) in base_order.iter().enumerate() {
            let is_pinned = idx < base_pinned;
            let is_applicable = inapplicability_reasons.get(i).and_then(|r| *r).is_none();
            if is_applicable {
                applicable.push(i);
                if is_pinned {
                    applicable_pinned_count += 1;
                }
            } else {
                inapplicable.push(i);
            }
        }
        let base_pinned = applicable_pinned_count;
        let mut base_order = applicable;
        base_order.extend(inapplicable);

        let mut inapplicability_reasons = inapplicability_reasons;
        inapplicability_reasons.resize(total, None);

        let len = base_order.len();
        CommandPalette {
            query: String::new(),
            filtered: base_order.clone(),
            selected: 0,
            binding_labels,
            base_order,
            base_pinned,
            match_positions: vec![Vec::new(); len],
            matcher: SkimMatcherV2::default(),
            inapplicability_reasons,
            route_picker: None,
            requested_route: None,
            opened_in_route: false,
            all_commands,
        }
    }

    /// The current mode, derived from the routed picker.
    pub fn route(&self) -> PaletteRoute {
        match &self.route_picker {
            None => PaletteRoute::Commands,
            Some(RoutePicker::Search(search)) => match search.mode {
                crate::search::SearchMode::Files => PaletteRoute::Files,
                crate::search::SearchMode::Content => PaletteRoute::Content,
            },
            Some(RoutePicker::GotoLine(_)) => PaletteRoute::GotoLine,
            Some(RoutePicker::Symbols(_)) => PaletteRoute::Symbols,
            Some(RoutePicker::Diagnostics(_)) => PaletteRoute::Diagnostics,
        }
    }

    /// Switches to a routed mode with its picker.
    pub fn enter_route(&mut self, picker: RoutePicker) {
        self.requested_route = None;
        self.route_picker = Some(picker);
    }

    /// Returns to the command list.
    pub fn leave_route(&mut self) {
        self.route_picker = None;
        self.requested_route = None;
        self.selected = 0;
        self.filtered = self.base_order.clone();
        self.match_positions = vec![Vec::new(); self.filtered.len()];
    }

    /// Takes the route prefix typed since the last call, if any.
    pub fn take_requested_route(&mut self) -> Option<PaletteRoute> {
        self.requested_route.take()
    }

    /// The file/content search, in the `/` and `#` routes.
    pub fn route_search(&self) -> Option<&SearchState> {
        match &self.route_picker {
            Some(RoutePicker::Search(search)) => Some(search),
            _ => None,
        }
    }

    /// Mutable [`route_search`](Self::route_search).
    pub fn route_search_mut(&mut self) -> Option<&mut SearchState> {
        match &mut self.route_picker {
            Some(RoutePicker::Search(search)) => Some(search),
            _ => None,
        }
    }

    /// The go-to-line input, in the `:` route.
    pub fn route_goto_line(&self) -> Option<&GotoLineState> {
        match &self.route_picker {
            Some(RoutePicker::GotoLine(goto)) => Some(goto),
            _ => None,
        }
    }

    /// Mutable [`route_goto_line`](Self::route_goto_line).
    pub fn route_goto_line_mut(&mut self) -> Option<&mut GotoLineState> {
        match &mut self.route_picker {
            Some(RoutePicker::GotoLine(goto)) => Some(goto),
            _ => None,
        }
    }

    /// The symbol outline, in the `@` route.
    pub fn route_symbols(&self) -> Option<&SymbolPicker> {
        match &self.route_picker {
            Some(RoutePicker::Symbols(symbols)) => Some(symbols),
            _ => None,
        }
    }

    /// Mutable [`route_symbols`](Self::route_symbols).
    pub fn route_symbols_mut(&mut self) -> Option<&mut SymbolPicker> {
        match &mut self.route_picker {
            Some(RoutePicker::Symbols(symbols)) => Some(symbols),
            _ => None,
        }
    }

    /// The diagnostics list, in the `!` route.
    pub fn route_diagnostics(&self) -> Option<&DiagnosticPicker> {
        match &self.route_picker {
            Some(RoutePicker::Diagnostics(diagnostics)) => Some(diagnostics),
            _ => None,
        }
    }

    /// Mutable [`route_diagnostics`](Self::route_diagnostics).
    pub fn route_diagnostics_mut(&mut self) -> Option<&mut DiagnosticPicker> {
        match &mut self.route_picker {
            Some(RoutePicker::Diagnostics(diagnostics)) => Some(diagnostics),
            _ => None,
        }
    }

    pub fn push(&mut self, c: char) {
        match &mut self.route_picker {
            None => {
                // A prefix as the first character asks for a routed mode;
                // `>` (commands) is already the current one.
                if self.query.is_empty() {
                    if let Some(route) = PaletteRoute::from_char(c) {
                        if route != PaletteRoute::Commands {
                            self.requested_route = Some(route);
                        }
                        return;
                    }
                }
                self.query.push(c);
                self.refilter();
            }
            Some(RoutePicker::Search(search)) => search.push(c),
            Some(RoutePicker::GotoLine(goto)) => goto.push(c),
            Some(RoutePicker::Symbols(symbols)) => symbols.push(c),
            Some(RoutePicker::Diagnostics(diagnostics)) => diagnostics.push(c),
        }
    }

    pub fn pop(&mut self) {
        // Popping the last routed-query char keeps the route; only a further
        // backspace on the now-empty query (the dispatcher's empty-backspace
        // Close) returns to commands mode.
        match &mut self.route_picker {
            None => {
                self.query.pop();
                self.refilter();
            }
            Some(RoutePicker::Search(search)) => search.pop(),
            Some(RoutePicker::GotoLine(goto)) => goto.pop(),
            Some(RoutePicker::Symbols(symbols)) => symbols.pop(),
            Some(RoutePicker::Diagnostics(diagnostics)) => diagnostics.pop(),
        }
    }

    pub fn results_len(&self) -> usize {
        match &self.route_picker {
            None => self.filtered.len(),
            Some(RoutePicker::Search(search)) => search.results_len(),
            Some(RoutePicker::GotoLine(goto)) => goto.results_len(),
            Some(RoutePicker::Symbols(symbols)) => symbols.results_len(),
            Some(RoutePicker::Diagnostics(diagnostics)) => diagnostics.results_len(),
        }
    }

    /// Returns `true` when the effective query (commands or routed) is empty.
    pub fn is_query_empty(&self) -> bool {
        self.active_query().is_empty()
    }

    /// Returns the effective query string for the active route.
    pub fn active_query(&self) -> &str {
        match &self.route_picker {
            None => &self.query,
            Some(RoutePicker::Search(search)) => &search.query,
            Some(RoutePicker::GotoLine(goto)) => &goto.query,
            Some(RoutePicker::Symbols(symbols)) => &symbols.query,
            Some(RoutePicker::Diagnostics(diagnostics)) => &diagnostics.query,
        }
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.filtered.get(self.selected).copied()
    }

    pub fn selected_command(&self) -> Option<&CommandEntry> {
        self.selected_index().and_then(|i| self.all_commands.get(i))
    }

    fn refilter(&mut self) {
        self.selected = 0;
        if self.query.is_empty() {
            self.filtered = self.base_order.clone();
            self.match_positions = vec![Vec::new(); self.filtered.len()];
            return;
        }
        let binding_labels = &self.binding_labels;
        let all_commands = &self.all_commands;
        let indices: Vec<usize> = (0..all_commands.len()).collect();
        let results = fuzzy_refilter(
            &indices,
            &self.matcher,
            &self.query,
            |&i| {
                let cmd = &all_commands[i];
                let mut haystack = cmd
                    .category
                    .as_deref()
                    .map(|c| format!("{c}: "))
                    .unwrap_or_default();
                haystack.push_str(&cmd.name);
                if !binding_labels[i].is_empty() {
                    haystack.push_str(&format!(" [{}]", binding_labels[i]));
                }
                std::borrow::Cow::Owned(haystack)
            },
            true,
        );
        self.filtered = results.iter().map(|&(i, _)| i).collect();
        self.match_positions = results
            .into_iter()
            .map(|(_, positions)| positions)
            .collect();
    }
}

/// Build the empty-query display order: `[last_used] ++ top_used(frequent) ++ rest`,
/// de-duplicated, with every remaining command appended in source order.
/// Returns the ordered indices and the number of pinned entries.
/// `pin_recent`/`frequent` come from config. Unknown action_ids (e.g. a renamed
/// command still in an old usage file) are ignored.
pub fn ranked_base_order(
    usage: &crate::command_usage::UsageStats,
    pin_recent: bool,
    frequent: usize,
) -> (Vec<usize>, usize) {
    let index_of = |id: &str| COMMANDS.iter().position(|c| c.action_id == id);
    let mut order: Vec<usize> = Vec::with_capacity(COMMANDS.len());
    let mut seen = vec![false; COMMANDS.len()];
    let mut pinned = 0;

    let mut push = |i: usize, is_pinned: bool| {
        if !seen[i] {
            seen[i] = true;
            order.push(i);
            if is_pinned {
                pinned += 1;
            }
        }
    };

    if pin_recent {
        if let Some(i) = usage.last_used().and_then(index_of) {
            push(i, true);
        }
    }
    for id in usage.top_used(frequent) {
        if let Some(i) = index_of(id) {
            push(i, true);
        }
    }
    for i in 0..COMMANDS.len() {
        push(i, false);
    }
    (order, pinned)
}

impl ListPicker for CommandPalette {
    fn query_push(&mut self, c: char) {
        self.push(c);
    }
    fn query_pop(&mut self) {
        self.pop();
    }
    fn query_is_empty(&self) -> bool {
        self.is_query_empty()
    }
    fn results_len(&self) -> usize {
        self.results_len()
    }
    fn selected(&self) -> usize {
        match &self.route_picker {
            None => self.selected,
            Some(RoutePicker::Search(search)) => search.selected,
            // Go-to-line has no selectable list.
            Some(RoutePicker::GotoLine(_)) => 0,
            Some(RoutePicker::Symbols(symbols)) => symbols.selected,
            Some(RoutePicker::Diagnostics(diagnostics)) => diagnostics.selected,
        }
    }
    fn set_selected(&mut self, i: usize) {
        match &mut self.route_picker {
            None => self.selected = i,
            Some(RoutePicker::Search(search)) => search.selected = i,
            Some(RoutePicker::GotoLine(_)) => {}
            Some(RoutePicker::Symbols(symbols)) => symbols.set_selected(i),
            Some(RoutePicker::Diagnostics(diagnostics)) => diagnostics.set_selected(i),
        }
    }
}

#[cfg(test)]
#[path = "command_palette_test.rs"]
mod tests;
