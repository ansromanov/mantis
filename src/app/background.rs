//! Background plumbing for `App`: filesystem watchers and their debounce
//! flags, load sequence numbers, and session-save bookkeeping. Grouped out of
//! `App` (#921) because none of it is document or view state.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use notify::RecommendedWatcher;

pub(crate) struct Background {
    pub(crate) last_refresh: Instant,
    pub(crate) file_watcher: Option<RecommendedWatcher>,
    pub(crate) file_watch_rx: Option<Receiver<notify::Result<notify::Event>>>,
    pub(crate) file_watch_path: Option<PathBuf>,
    /// A change to the open file is waiting for its reload (see
    /// `FILE_RELOAD_INTERVAL`).
    pub(crate) file_reload_pending: bool,
    /// When the open file was last reloaded by its watcher.
    pub(crate) last_file_reload: Option<std::time::Instant>,
    /// A watcher-driven reload running on the background loader, with the view
    /// state to restore once it lands.
    pub(crate) pending_reload: Option<super::file_ops::PendingReload>,
    /// Recursive watcher on the view root, used to drive tree/git refreshes from
    /// filesystem events instead of a blind timer. `None` if it could not be
    /// installed (e.g. the OS hit a watch-descriptor limit on a huge tree), in
    /// which case `tick` falls back to the periodic reload.
    pub(crate) root_watcher: Option<RecommendedWatcher>,
    pub(crate) root_watch_rx: Option<Receiver<notify::Result<notify::Event>>>,
    /// The root's ignore rules (`.gitignore`, `.git/info/exclude`), built with
    /// the root watcher so events from ignored paths (a build in `target/`)
    /// do not reload the tree. `None` when ignored files are shown.
    pub(crate) root_ignore: Option<ignore::gitignore::Gitignore>,
    pub(crate) config_watcher: Option<RecommendedWatcher>,
    pub(crate) config_watch_rx: Option<Receiver<notify::Result<notify::Event>>>,
    /// A relevant config-file event was seen and a debounced reload is due.
    pub(crate) config_dirty: bool,
    /// Instant of the most recent config-watch event, used to debounce bursts
    /// (e.g. an editor's atomic temp-write-then-rename save) into a single
    /// reload once the config file goes quiet, mirroring `tree_dirty_at`.
    pub(crate) config_dirty_at: Option<Instant>,
    /// A relevant root filesystem event was seen and a debounced reload is due.
    pub(crate) tree_dirty: bool,
    /// Instant of the most recent root event, used to debounce bursts (e.g. a
    /// build touching many files) into a single reload once the tree goes quiet.
    pub(crate) tree_dirty_at: Option<Instant>,
    /// Sequence number of the most recently dispatched load. Worker responses
    /// tagged with an older `seq` are stale (superseded by a newer navigation)
    /// and discarded.
    pub(crate) load_seq: u64,
    /// Sequence number for the most recently dispatched git-status request.
    /// Responses with a lower seq are stale and discarded, which coalesces
    /// rapid root changes / toggles into one scan.
    pub(crate) git_seq: u64,
    /// When `true`, the session cache needs to be re-written.
    pub(crate) session_dirty: bool,
    /// When the session was last dirtied, for debounced writes.
    pub(crate) session_dirty_at: Option<std::time::Instant>,
    /// Last time the session cache was flushed to disk.
    pub(crate) session_last_save: std::time::Instant,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            last_refresh: Instant::now(),
            file_watcher: None,
            file_watch_rx: None,
            file_watch_path: None,
            file_reload_pending: false,
            last_file_reload: None,
            pending_reload: None,
            root_watcher: None,
            root_watch_rx: None,
            root_ignore: None,
            config_watcher: None,
            config_watch_rx: None,
            config_dirty: false,
            config_dirty_at: None,
            tree_dirty: false,
            tree_dirty_at: None,
            load_seq: 0,
            git_seq: 0,
            session_dirty: false,
            session_dirty_at: None,
            session_last_save: Instant::now(),
        }
    }
}

#[cfg(test)]
#[path = "background_test.rs"]
mod tests;
