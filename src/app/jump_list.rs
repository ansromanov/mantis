//! The jump list: back/forward through visited locations (file and line), like
//! an editor's Ctrl+O / Ctrl+I.
//!
//! A location is recorded just before a *jump* moves away from it: opening a
//! file from a picker or search ([`App::open_and_reveal`]), go to line, the
//! symbol outline and the diagnostics list. Ordinary cursor movement and tree
//! previews are not jumps. `jump_back` returns to the last recorded location
//! (remembering where it came from, so `jump_forward` can return); a new jump
//! drops the forward list. Locations whose file no longer exists are skipped.
//! The list lives on `App`, so each workspace tab has its own, for the session.

use std::path::PathBuf;

use super::{App, Focus};

/// One visited location: a file and a physical (0-based) line, or the scroll
/// offset for views without a line cursor (rendered markdown, diffs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JumpPos {
    pub path: PathBuf,
    pub line: usize,
}

/// Back and forward stacks of visited locations, newest last.
#[derive(Debug, Default)]
pub struct JumpList {
    back: Vec<JumpPos>,
    forward: Vec<JumpPos>,
}

impl JumpList {
    /// The most locations kept on the back stack.
    pub const CAP: usize = 100;

    /// Records `pos` as a place to come back to. A new jump drops the forward
    /// list; an immediate repeat of the newest entry is ignored.
    pub fn record(&mut self, pos: JumpPos) {
        self.forward.clear();
        if self.back.last() == Some(&pos) {
            return;
        }
        self.back.push(pos);
        if self.back.len() > Self::CAP {
            self.back.remove(0);
        }
    }

    /// Pops the newest usable back entry that differs from `current`, pushing
    /// `current` onto the forward stack. Unusable entries are dropped.
    pub fn back(
        &mut self,
        current: Option<JumpPos>,
        usable: impl Fn(&JumpPos) -> bool,
    ) -> Option<JumpPos> {
        step(&mut self.back, &mut self.forward, current, usable)
    }

    /// The mirror of [`JumpList::back`].
    pub fn forward(
        &mut self,
        current: Option<JumpPos>,
        usable: impl Fn(&JumpPos) -> bool,
    ) -> Option<JumpPos> {
        step(&mut self.forward, &mut self.back, current, usable)
    }
}

fn step(
    from: &mut Vec<JumpPos>,
    to: &mut Vec<JumpPos>,
    current: Option<JumpPos>,
    usable: impl Fn(&JumpPos) -> bool,
) -> Option<JumpPos> {
    while let Some(pos) = from.pop() {
        if Some(&pos) == current.as_ref() || !usable(&pos) {
            continue;
        }
        if let Some(current) = current {
            to.push(current);
        }
        return Some(pos);
    }
    None
}

impl App {
    /// The location shown now: the open file and the cursor line (or the
    /// scroll offset when the view has no line cursor).
    pub(crate) fn current_jump_pos(&self) -> Option<JumpPos> {
        let path = self.current_file.clone()?;
        let line = if self.has_text_cursor() {
            self.display_to_physical(self.active_line)
        } else {
            self.content_scroll
        };
        Some(JumpPos { path, line })
    }

    /// Records the current location before a jump moves away from it.
    pub(crate) fn record_jump(&mut self) {
        if let Some(pos) = self.current_jump_pos() {
            self.jumps.record(pos);
        }
    }

    /// Returns to the previous location in the jump list.
    pub(crate) fn jump_back(&mut self) {
        let current = self.current_jump_pos();
        match self.jumps.back(current, |p| p.path.is_file()) {
            Some(pos) => self.go_to_jump(pos),
            None => self.set_status("no earlier location"),
        }
    }

    /// Goes forward again after [`App::jump_back`].
    pub(crate) fn jump_forward(&mut self) {
        let current = self.current_jump_pos();
        match self.jumps.forward(current, |p| p.path.is_file()) {
            Some(pos) => self.go_to_jump(pos),
            None => self.set_status("no later location"),
        }
    }

    /// Shows `pos` without recording a jump.
    fn go_to_jump(&mut self, pos: JumpPos) {
        if self.current_file.as_ref() != Some(&pos.path) {
            self.show_and_reveal(&pos.path);
        }
        if self.has_text_cursor() {
            let max = self.display_line_count().saturating_sub(1);
            self.active_line = self.physical_to_display(pos.line).min(max);
            self.scroll_active_line_into_view();
        } else {
            self.set_content_scroll(pos.line);
        }
        self.mark_content_scrolled();
        self.mark_session_dirty();
        self.focus = Focus::Content;
    }
}

#[cfg(test)]
#[path = "jump_list_test.rs"]
mod tests;
