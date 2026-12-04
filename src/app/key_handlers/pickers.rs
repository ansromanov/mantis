//! Key handling for the revision, worktree and go-to-line overlays.

use crossterm::event::{KeyCode, KeyEvent};

use crate::list_picker::{handle_list_picker_key, OverlayKey};

use super::super::App;

impl App {
    /// Handles keyboard input while the revision picker is open.
    /// Uses the shared list-picker dispatcher for navigation, plus Enter to
    /// select (falling back to the typed query as a raw revspec when the
    /// filtered list is empty) and Esc to close. Left/Right arrows switch
    /// between tabs when the query is empty.
    pub(super) fn handle_revision_key(&mut self, key: KeyEvent) {
        let Some(ref mut p) = self.overlays.revision_picker else {
            return;
        };
        // Left/Right switch tabs when the query is empty.
        if p.query.is_empty() {
            match key.code {
                KeyCode::Left => {
                    p.prev_tab();
                    return;
                }
                KeyCode::Right => {
                    p.next_tab();
                    return;
                }
                _ => {}
            }
        }
        match handle_list_picker_key(p, &key) {
            OverlayKey::Activate => {
                let rev = if p.results_len() > 0 && p.selected < p.results_len() {
                    p.selected_rev().map(|r| r.to_string())
                } else if !p.query.is_empty() {
                    Some(p.query.clone())
                } else {
                    None
                };
                self.overlays.revision_picker = None;
                if let Some(rev) = rev {
                    self.enter_compare_mode(rev);
                }
            }
            OverlayKey::Close => {
                self.overlays.revision_picker = None;
            }
            _ => {}
        }
    }

    /// Handles worktree-picker keys: Enter does what the picker's
    /// `WorktreeEnter` says, Ctrl+Enter opens a tab, and Ctrl+R opens the
    /// worktree's changes against its base in a tab.
    pub(super) fn handle_worktree_key(&mut self, key: KeyEvent) {
        use crossterm::event::KeyModifiers;

        use crate::search::WorktreeEnter;

        let Some(ref mut picker) = self.overlays.worktree_picker else {
            return;
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == KeyCode::Enter {
            self.finish_worktree_picker(WorktreeEnter::NewTab);
            return;
        }
        if ctrl && matches!(key.code, KeyCode::Char('r' | 'R')) {
            self.finish_worktree_picker(WorktreeEnter::Review);
            return;
        }
        match handle_list_picker_key(picker, &key) {
            OverlayKey::Activate => {
                let enter = picker.enter;
                self.finish_worktree_picker(enter);
            }
            OverlayKey::Close => self.overlays.worktree_picker = None,
            _ => {}
        }
    }

    /// Closes the worktree picker and applies `action` to its selection.
    pub(crate) fn finish_worktree_picker(&mut self, action: crate::search::WorktreeEnter) {
        use crate::search::WorktreeEnter;

        let Some(picker) = self.overlays.worktree_picker.take() else {
            return;
        };
        let Some(item) = picker.selected_item() else {
            return;
        };
        let path = item.worktree.path.clone();
        match action {
            WorktreeEnter::SwitchRoot => self.set_root(&path),
            WorktreeEnter::NewTab => {
                self.tab_action_request = Some(super::super::TabAction::OpenRoot(path));
            }
            WorktreeEnter::Review => {
                let merge_base = item
                    .base
                    .as_ref()
                    .map(|b| b.merge_base.clone())
                    .or_else(|| {
                        let base_ref = crate::git::default_base_ref(&path)?;
                        crate::git::base_stats(&path, &base_ref).map(|b| b.merge_base)
                    });
                let Some(merge_base) = merge_base else {
                    self.set_status(
                        "review: no default branch (origin/HEAD, main or master) to compare with"
                            .to_string(),
                    );
                    return;
                };
                let rev = crate::git::short_revision(&path, &merge_base).unwrap_or(merge_base);
                self.tab_action_request =
                    Some(super::super::TabAction::ReviewRoot { root: path, rev });
            }
        }
    }
}
