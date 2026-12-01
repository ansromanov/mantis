//! The stack of overlays layered above the tree and content panes.
//!
//! Every popup, picker, bar and menu used to be a separate `Option`/`bool` field
//! on `App`, and three places (key dispatch, mouse dispatch, drawing) each
//! hard-coded their own `if … else if …` chain over them, in three slightly
//! different orders. An overlay drawn on top could therefore be starved of input
//! by one drawn below it. This module is the single source of truth for which
//! overlays exist and how they stack: [`Overlay::STACK`] lists them from the
//! bottom of the z-order to the top, [`App::open_overlays`] returns the ones that
//! are currently open in that order, and [`App::top_overlay`] is the one that
//! receives input.
//!
//! Public items:
//! - [`Overlay`]: one kind of overlay.
//! - [`App::is_overlay_open`], [`App::open_overlays`], [`App::top_overlay`].

use super::{menu_bar, App, ContextMenuState};
use crate::search::{
    BugReportState, CommandPalette, HistoryState, RecentFilesState, RepoLogState, RevisionPicker,
    ThemePicker, TreeFilter, WorktreePicker,
};

/// One kind of overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Overlay {
    /// In-file search bar or the JSON query bar (they share one slot).
    InFileBar,
    FilterBar,
    TreeFilter,
    RevisionPicker,
    WorktreePicker,
    CommandPalette,
    History,
    RepoLog,
    ThemePicker,
    RecentFiles,
    Bookmarks,
    BugReport,
    About,
    Help,
    ContextMenu,
    Welcome,
    /// The open menu-bar dropdown. It is painted by the menu bar itself (which is
    /// always visible when enabled), but it receives input above everything else.
    MenuBar,
}

impl Overlay {
    /// Every overlay, from the bottom of the z-order to the top. Later entries are
    /// drawn over earlier ones and take input first.
    pub(crate) const STACK: &'static [Overlay] = &[
        Overlay::InFileBar,
        Overlay::FilterBar,
        Overlay::TreeFilter,
        Overlay::RevisionPicker,
        Overlay::WorktreePicker,
        Overlay::CommandPalette,
        Overlay::History,
        Overlay::RepoLog,
        Overlay::RecentFiles,
        Overlay::Bookmarks,
        Overlay::BugReport,
        Overlay::About,
        Overlay::Help,
        Overlay::ContextMenu,
        // Above the context menu on purpose: a context menu left open by a stale
        // state must never swallow input meant for the theme picker.
        Overlay::ThemePicker,
        Overlay::Welcome,
        Overlay::MenuBar,
    ];

    /// Whether this overlay sits above the menu bar and so takes clicks aimed
    /// at it: the modal ones from `About` up the stack. Derived from `STACK`
    /// so the mouse handler cannot drift from the draw and key order.
    pub(crate) fn blocks_menu_bar(self) -> bool {
        if self == Overlay::MenuBar {
            return false;
        }
        let rank = |overlay: Overlay| Overlay::STACK.iter().position(|&o| o == overlay);
        rank(self) >= rank(Overlay::About)
    }
}

/// The state each overlay keeps while it is open (`None` / `false` when
/// closed). `App::is_overlay_open` maps these onto [`Overlay`]. Grouped out of
/// `App` (#921).
pub struct Overlays {
    /// Inline tree name filter, open when the user presses `/` with the tree
    /// focused. `None` means no filter is active; the full node list is shown.
    pub tree_filter: Option<TreeFilter>,
    pub command_palette: Option<CommandPalette>,
    pub history: Option<HistoryState>,
    /// State for the repo-wide commit log overlay. `Some` while the picker
    /// is open; `None` otherwise.
    pub repo_log: Option<RepoLogState>,
    pub theme_picker: Option<ThemePicker>,
    /// State for the recent-files overlay. `Some` while the picker is open.
    pub recent_files: Option<RecentFilesState>,
    /// State for the bookmarks overlay. `Some` while the picker is open.
    pub bookmarks: Option<RecentFilesState>,
    /// State for the right-click context menu. `Some` while the menu is open.
    pub context_menu: Option<ContextMenuState>,
    /// Keyboard or pointer-opened action menu dropdown state.
    pub(crate) menu_bar_state: Option<menu_bar::MenuBarState>,
    pub show_help: bool,
    pub help_scroll: crate::scroll::ScrollState,
    pub help_tab: usize,
    /// State for the compare-against-revision picker overlay. `Some` while the
    /// picker is open; `None` otherwise.
    pub revision_picker: Option<RevisionPicker>,
    /// State for the git worktree switcher overlay.
    pub worktree_picker: Option<WorktreePicker>,
    pub bug_report: Option<BugReportState>,
    pub show_about: bool,
    /// When `true`, the welcome overlay is shown on top of everything else.
    /// Set during construction on first-ever launch; cleared on dismiss and
    /// never set again (persisted via `welcome_shown.flag` in the state dir).
    pub show_welcome: bool,
}

impl Default for Overlays {
    fn default() -> Self {
        Self {
            tree_filter: None,
            command_palette: None,
            history: None,
            repo_log: None,
            theme_picker: None,
            recent_files: None,
            bookmarks: None,
            context_menu: None,
            menu_bar_state: None,
            show_help: false,
            help_scroll: crate::scroll::ScrollState::new(),
            help_tab: 0,
            revision_picker: None,
            worktree_picker: None,
            bug_report: None,
            show_about: false,
            show_welcome: false,
        }
    }
}

impl App {
    /// Whether `overlay` is currently open.
    pub(crate) fn is_overlay_open(&self, overlay: Overlay) -> bool {
        match overlay {
            Overlay::InFileBar => self.in_file_search_open || self.json_query.is_some(),
            Overlay::FilterBar => self.filter_bar.is_some(),
            Overlay::TreeFilter => self.overlays.tree_filter.is_some(),
            Overlay::RevisionPicker => self.overlays.revision_picker.is_some(),
            Overlay::WorktreePicker => self.overlays.worktree_picker.is_some(),
            Overlay::CommandPalette => self.overlays.command_palette.is_some(),
            Overlay::History => self.overlays.history.is_some(),
            Overlay::RepoLog => self.overlays.repo_log.is_some(),
            Overlay::ThemePicker => self.overlays.theme_picker.is_some(),
            Overlay::RecentFiles => self.overlays.recent_files.is_some(),
            Overlay::Bookmarks => self.overlays.bookmarks.is_some(),
            Overlay::BugReport => self.overlays.bug_report.is_some(),
            Overlay::About => self.overlays.show_about,
            Overlay::Help => self.overlays.show_help,
            Overlay::ContextMenu => self.overlays.context_menu.is_some(),
            Overlay::Welcome => self.overlays.show_welcome,
            Overlay::MenuBar => self.overlays.menu_bar_state.is_some(),
        }
    }

    /// The open overlays, bottom of the z-order first.
    pub(crate) fn open_overlays(&self) -> Vec<Overlay> {
        Overlay::STACK
            .iter()
            .copied()
            .filter(|&overlay| self.is_overlay_open(overlay))
            .collect()
    }

    /// The topmost open overlay: the one that receives input. `None` when only
    /// the tree and content panes are showing.
    pub(crate) fn top_overlay(&self) -> Option<Overlay> {
        Overlay::STACK
            .iter()
            .rev()
            .copied()
            .find(|&overlay| self.is_overlay_open(overlay))
    }
}

#[cfg(test)]
#[path = "overlay_test.rs"]
mod tests;
