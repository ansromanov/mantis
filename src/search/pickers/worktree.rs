//! Picker: the worktree switcher, which doubles as the agents view.
//!
//! Opening it lists `git worktree list` at once; a worker thread then fills in
//! each worktree's uncommitted count, its branch's standing against the
//! default branch (`git::base_stats`) and the coding agents detected for it
//! (`agents::detect`). Results are cached per repository for a few seconds so
//! reopening the picker does not rescan. `WorktreeEnter` picks what Enter does.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use fuzzy_matcher::skim::SkimMatcherV2;

use crate::list_picker::ListPicker;

const WORKTREE_CACHE_TTL: Duration = Duration::from_secs(5);

struct WorktreeCacheEntry {
    updated: Instant,
    items: Vec<crate::git::WorktreeItem>,
}

static WORKTREE_CACHE: OnceLock<Mutex<HashMap<PathBuf, WorktreeCacheEntry>>> = OnceLock::new();

fn worktree_cache() -> &'static Mutex<HashMap<PathBuf, WorktreeCacheEntry>> {
    WORKTREE_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// What Enter does on the selected worktree.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum WorktreeEnter {
    /// Switch this tab's root to the worktree (the worktree switcher).
    SwitchRoot,
    /// Open or activate the worktree in its own tab.
    NewTab,
    /// Open the worktree in a tab, reviewing its changes against the merge-base
    /// with the default branch (the agents view).
    Review,
}

/// Background-scan result for one worktree.
pub(crate) struct WorktreeDetails {
    path: PathBuf,
    changed: usize,
    base: Option<crate::git::BaseStats>,
    agents: Vec<crate::agents::AgentSession>,
}

/// Fuzzy-filterable worktree overview shown by the worktree switcher.
pub struct WorktreePicker {
    pub items: Vec<crate::git::WorktreeItem>,
    pub query: String,
    pub filtered: Vec<usize>,
    pub selected: usize,
    /// What Enter does. Ctrl+Enter always opens a tab; Ctrl+R always reviews.
    pub enter: WorktreeEnter,
    pub(super) matcher: SkimMatcherV2,
    pub(super) details_rx: Option<Receiver<Vec<WorktreeDetails>>>,
    cache_key: PathBuf,
}

impl WorktreePicker {
    #[cfg(test)]
    pub fn for_test(items: Vec<crate::git::WorktreeItem>) -> Self {
        let mut picker = Self {
            items,
            query: String::new(),
            filtered: Vec::new(),
            selected: 0,
            enter: WorktreeEnter::SwitchRoot,
            matcher: SkimMatcherV2::default(),
            details_rx: None,
            cache_key: PathBuf::new(),
        };
        picker.refresh();
        picker
    }

    pub fn new(root: &std::path::Path) -> Self {
        let cache_key = root.to_path_buf();
        let cached = worktree_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&cache_key)
            .filter(|entry| entry.updated.elapsed() < WORKTREE_CACHE_TTL)
            .map(|entry| entry.items.clone());
        let needs_scan = cached.is_none();
        let items = cached.unwrap_or_else(|| {
            crate::git::worktree_list(root)
                .into_iter()
                .map(crate::git::WorktreeItem::new)
                .collect()
        });
        let details_rx = needs_scan.then(|| Self::spawn_scan(root, &items));
        let mut picker = Self {
            items,
            query: String::new(),
            filtered: Vec::new(),
            selected: 0,
            enter: WorktreeEnter::SwitchRoot,
            matcher: SkimMatcherV2::default(),
            details_rx,
            cache_key,
        };
        picker.refresh();
        picker
    }

    /// Scans counts, base standing and agents for `items` on a worker thread.
    fn spawn_scan(
        root: &std::path::Path,
        items: &[crate::git::WorktreeItem],
    ) -> Receiver<Vec<WorktreeDetails>> {
        let worktrees: Vec<(PathBuf, Option<String>)> = items
            .iter()
            .map(|item| (item.worktree.path.clone(), item.worktree.branch.clone()))
            .collect();
        let root = root.to_path_buf();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("mantis-worktree-info".into())
            .spawn(move || {
                let base_ref = crate::git::default_base_ref(&root);
                let agents =
                    crate::agents::detect(&worktrees, &crate::agents::AgentHomes::from_env());
                let updates = worktrees
                    .into_iter()
                    .zip(agents)
                    .map(|((path, _), agents)| WorktreeDetails {
                        changed: crate::git::repo_info(&path).map_or(0, |info| info.total_changed),
                        base: base_ref
                            .as_deref()
                            .and_then(|base| crate::git::base_stats(&path, base)),
                        agents,
                        path,
                    })
                    .collect();
                let _ = tx.send(updates);
            })
            .ok();
        rx
    }

    /// Builds the picker with Enter set to open the selection in a tab.
    pub fn new_tab(root: &std::path::Path) -> Self {
        let mut picker = Self::new(root);
        picker.enter = WorktreeEnter::NewTab;
        picker
    }

    /// Builds the agents view: Enter reviews the selection against its base.
    pub fn agents(root: &std::path::Path) -> Self {
        let mut picker = Self::new(root);
        picker.enter = WorktreeEnter::Review;
        picker
    }

    /// Applies a completed background scan, if one has arrived.
    pub(crate) fn poll_details(&mut self) -> bool {
        let Some(rx) = &self.details_rx else {
            return false;
        };
        let updates = match rx.try_recv() {
            Ok(updates) => updates,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.details_rx = None;
                return false;
            }
        };
        self.details_rx = None;
        for details in updates {
            if let Some(item) = self
                .items
                .iter_mut()
                .find(|item| item.worktree.path == details.path)
            {
                item.changed = details.changed;
                item.base = details.base;
                item.agents = details.agents;
            }
        }
        worktree_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                self.cache_key.clone(),
                WorktreeCacheEntry {
                    updated: Instant::now(),
                    items: self.items.clone(),
                },
            );
        self.refresh();
        true
    }

    /// True while the background scan has not reported yet.
    pub fn scanning(&self) -> bool {
        self.details_rx.is_some()
    }

    fn refresh(&mut self) {
        self.filtered = crate::search::fuzzy_refilter(
            &self.items,
            &self.matcher,
            &self.query,
            |item| std::borrow::Cow::Owned(item.display()),
            false,
        )
        .into_iter()
        .map(|(index, _)| index)
        .collect();
        self.selected = self.selected.min(self.filtered.len().saturating_sub(1));
    }

    /// The highlighted worktree.
    pub fn selected_item(&self) -> Option<&crate::git::WorktreeItem> {
        self.filtered
            .get(self.selected)
            .and_then(|&i| self.items.get(i))
    }

    pub fn selected_path(&self) -> Option<std::path::PathBuf> {
        self.selected_item().map(|i| i.worktree.path.clone())
    }
}

impl ListPicker for WorktreePicker {
    fn query_push(&mut self, c: char) {
        self.query.push(c);
        self.refresh();
    }
    fn query_pop(&mut self) {
        self.query.pop();
        self.refresh();
    }
    fn query_is_empty(&self) -> bool {
        self.query.is_empty()
    }
    fn results_len(&self) -> usize {
        self.filtered.len()
    }
    fn selected(&self) -> usize {
        self.selected
    }
    fn set_selected(&mut self, i: usize) {
        self.selected = i.min(self.filtered.len().saturating_sub(1));
    }
}
