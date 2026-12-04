//! Hunk-to-hunk navigation within a diff for `App`.
//!
//! When the content pane shows a diff, these helpers let the user jump between
//! `@@` hunk headers instead of scrolling line by line. `diff_hunk_rows`
//! collects the display-row index of every hunk header in the coordinate space
//! of the active layout (unified or side-by-side), and the `diff_next_hunk` /
//! `diff_prev_hunk` methods move the scroll position to the nearest header above
//! or below the current viewport. They are no-ops when the current content is
//! not a diff, so they can be wired to keybindings unconditionally.

use super::App;

impl App {
    /// Returns the display-row indices of hunk headers (`@@`) in the current
    /// diff, in the coordinate space matching the active layout.
    pub(crate) fn diff_hunk_rows(&self) -> Vec<usize> {
        if self.diff_sbs_active() {
            self.doc
                .diff_rows
                .iter()
                .enumerate()
                .filter(|(_, r)| matches!(r, crate::diff::DiffRow::Header(_)))
                .map(|(i, _)| i)
                .collect()
        } else {
            self.doc
                .content
                .iter()
                .enumerate()
                .filter(|(_, l)| l.starts_with("@@"))
                .map(|(i, _)| i)
                .collect()
        }
    }

    /// The short hash when the diff on screen is one commit's patch (file
    /// history or commit mode) rather than a working-tree diff, where the
    /// staged/unstaged mode does not apply.
    pub(crate) fn diff_commit_label(&self) -> Option<String> {
        if let Some(short) = &self.viewing_revision {
            return Some(short.clone());
        }
        let base = self.git.commit_base.as_ref()?;
        Some(base.chars().take(7).collect())
    }

    /// Scrolls to the next hunk header below the current scroll position. In
    /// git mode, past the last hunk it opens the next changed file in the tree
    /// at its first hunk, so a review walks every change with one key.
    pub(crate) fn diff_next_hunk(&mut self) {
        let cur = self.content_scroll;
        let next = self.diff_hunk_rows().into_iter().find(|&i| i > cur);
        // At the bottom the remaining hunks are already on screen.
        let can_scroll = cur < self.content_scroll_max();
        if let Some(next) = next.filter(|_| can_scroll) {
            self.set_content_scroll(next);
            self.mark_content_scrolled();
        } else {
            self.diff_hunk_cross_file(true);
        }
    }

    /// Scrolls to the previous hunk header above the current scroll position.
    /// In git mode, before the first hunk it opens the previous changed file
    /// at its last hunk.
    pub(crate) fn diff_prev_hunk(&mut self) {
        let cur = self.content_scroll;
        if let Some(&prev) = self.diff_hunk_rows().iter().rev().find(|&&i| i < cur) {
            self.set_content_scroll(prev);
            self.mark_content_scrolled();
        } else {
            self.diff_hunk_cross_file(false);
        }
    }

    /// Opens the neighbouring file of the git-mode tree (`forward`: the next
    /// one, at its first hunk; otherwise the previous one, at its last hunk).
    /// Only for the live changed-files view: a history diff or a diff outside
    /// git mode stays put. The diff loads synchronously so the scroll can be
    /// placed on the hunk right away.
    fn diff_hunk_cross_file(&mut self, forward: bool) {
        if !self.git.mode || !self.doc.is_diff || self.viewing_revision.is_some() {
            return;
        }
        let Some(cur) = self.current_file.as_deref() else {
            return;
        };
        let Some(pos) = self.nodes.iter().position(|n| n.path == cur) else {
            return;
        };
        let target = if forward {
            self.nodes
                .iter()
                .enumerate()
                .skip(pos + 1)
                .find(|(_, n)| !n.is_dir)
        } else {
            self.nodes
                .iter()
                .enumerate()
                .take(pos)
                .rev()
                .find(|(_, n)| !n.is_dir)
        };
        let Some((idx, node)) = target else {
            self.set_status(if forward {
                "Hunks: last change of the last file"
            } else {
                "Hunks: first change of the first file"
            });
            return;
        };
        let path = node.path.clone();
        let deleted = node.deleted;
        self.tree_selected = idx;
        self.scroll_tree_into_view();
        if self.git.commit_base.is_some() {
            self.show_commit_diff(&path);
        } else if deleted {
            self.show_deleted(&path);
        } else {
            self.show_working_tree_diff(&path);
        }
        let rows = self.diff_hunk_rows();
        let row = if forward { rows.first() } else { rows.last() };
        self.set_content_scroll(row.copied().unwrap_or(0));
        self.mark_content_scrolled();
        let rel = path.strip_prefix(&self.root).unwrap_or(&path);
        self.set_status(format!("Hunks: {}", rel.display()));
    }
}

#[cfg(test)]
#[path = "diff_nav_test.rs"]
mod tests;
