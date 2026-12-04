//! App construction: `App::new` and its helpers.
//!
//! Building the app requires walking the root directory, loading git status,
//! resolving the theme, constructing the highlighter and loader, and applying
//! any persisted session state on top of the config.
//! This module isolates the constructor so the main `App` struct definition
//! in `mod.rs` stays focused on the data model.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::highlight::Highlighter;
use crate::tree::build_visible;

use super::loader::Loader;
use super::{App, Focus};

/// The root-dependent part of construction: git status and the first tree
/// walk (with the session's expanded directories applied). `App::new` loads
/// it at once; a deferred tab loads it when first shown (`App::ensure_loaded`).
#[derive(Default)]
struct RootState {
    expanded: HashSet<PathBuf>,
    git_details: crate::git::GitStatusDetails,
    git_info: Option<crate::git::GitRepoInfo>,
    worktree_count: usize,
    nodes: Vec<crate::tree::TreeNode>,
    walk_errors: usize,
}

impl RootState {
    /// Loads the session, runs the git queries and walks the tree.
    fn load(
        root: &Path,
        cfg: &crate::config::Config,
    ) -> (Option<crate::session::SessionState>, Self) {
        // The session's expanded directories are applied before the first
        // walk, so a restored tree is walked once rather than twice.
        let session_state = crate::session::load(root);
        let expanded: HashSet<PathBuf> = session_state
            .as_ref()
            .map(|s| {
                s.expanded
                    .iter()
                    .filter(|dir| dir.starts_with(root) && dir.is_dir())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let git_status_enabled = cfg.git.status;
        let effective_show_ignored = cfg.git.show_ignored || cfg.git.ignore_gitignore;
        // The three git queries are independent subprocesses; running them at
        // once takes as long as the slowest instead of their sum.
        let (git_details, git_info, worktree_count) = std::thread::scope(|scope| {
            let status = scope.spawn(|| {
                if git_status_enabled {
                    crate::git::repo_status_details(
                        root,
                        cfg.git.show_untracked,
                        effective_show_ignored,
                    )
                } else {
                    crate::git::GitStatusDetails::default()
                }
            });
            let info = scope.spawn(|| {
                git_status_enabled
                    .then(|| crate::git::repo_info(root))
                    .flatten()
            });
            let worktrees = scope.spawn(|| crate::git::worktree_list(root).len());
            (
                status.join().unwrap_or_default(),
                info.join().unwrap_or_default(),
                worktrees.join().unwrap_or_default(),
            )
        });
        let deleted = super::deleted_set(&git_details.status_map, cfg.git.show_deleted);
        let (nodes, walk_errors) = build_visible(
            root,
            &expanded,
            cfg.tree.show_hidden,
            cfg.git.ignore_gitignore,
            &deleted,
        );
        (
            session_state,
            Self {
                expanded,
                git_details,
                git_info,
                worktree_count,
                nodes,
                walk_errors,
            },
        )
    }
}

impl App {
    /// Builds the app: walks the root directory, loads git status, resolves
    /// the theme, and opens the first selected file.
    pub fn new(
        root: PathBuf,
        cfg: crate::config::Config,
        config_path: Option<std::path::PathBuf>,
        config_error: Option<String>,
    ) -> anyhow::Result<Self> {
        let (session_state, state) = RootState::load(&root, &cfg);
        let mut app = Self::assemble(root, cfg, config_path, config_error, state);
        app.apply_session(session_state);
        app.announce_config_notices();
        Ok(app)
    }

    /// Builds a tab without touching its root: no git, no tree walk, no file.
    /// It loads the first time it is shown (`ensure_loaded`), so restoring
    /// many tabs costs only the active one before the first frame.
    pub fn new_deferred(
        root: PathBuf,
        cfg: crate::config::Config,
        config_path: Option<std::path::PathBuf>,
        config_error: Option<String>,
    ) -> Self {
        let mut app = Self::assemble(root, cfg, config_path, config_error, RootState::default());
        app.deferred = true;
        app
    }

    /// Whether this tab was built with `new_deferred` and not shown yet.
    pub fn is_deferred(&self) -> bool {
        self.deferred
    }

    /// Loads a deferred tab, as `App::new` would have, and installs its root
    /// and config watchers. No-op for a loaded tab.
    pub fn ensure_loaded(&mut self) {
        if !self.deferred {
            return;
        }
        self.deferred = false;
        let (session_state, state) = RootState::load(&self.root, &self.config);
        self.expanded = state.expanded;
        self.git.status_map = state.git_details.status_map;
        self.git.staged = state.git_details.staged;
        self.git.unstaged = state.git_details.unstaged;
        self.git.untracked = state.git_details.untracked;
        self.git.info = state.git_info;
        self.git.worktree_count = state.worktree_count;
        self.nodes = state.nodes;
        self.walk_errors = state.walk_errors;
        self.tree_revision += 1;
        self.apply_session(session_state);
        self.watch_root();
        self.install_config_watcher();
        self.announce_config_notices();
    }

    /// Tells the user about deprecated settings and key clashes in the config
    /// they started with: one status line now, the badge from then on, the
    /// full list when mantis exits.
    pub(crate) fn announce_config_notices(&mut self) {
        if !self.config.notices.is_empty() {
            self.set_status(format!(
                "mantis.toml: {}",
                crate::config::notices::summary(&self.config.notices)
            ));
        }
    }

    /// Builds the `App` value from the config and a loaded (or empty) root
    /// state. Opens nothing.
    fn assemble(
        root: PathBuf,
        cfg: crate::config::Config,
        config_path: Option<std::path::PathBuf>,
        config_error: Option<String>,
        state: RootState,
    ) -> Self {
        let RootState {
            expanded,
            git_details,
            git_info,
            worktree_count,
            nodes,
            walk_errors,
        } = state;
        let git_status_enabled = cfg.git.status;
        let git_status_map = git_details.status_map;
        let git_staged_files = git_details.staged;
        let git_unstaged_files = git_details.unstaged;
        let git_untracked_files = git_details.untracked;
        let theme = cfg.theme.resolve();

        let saved_config = cfg.clone();

        let highlighter = Highlighter::new(&theme.syntax);
        let loader = Loader::new(&theme, cfg.content.prettify_size_limit);
        let (diagnostics_tx, diagnostics_rx) = std::sync::mpsc::channel();
        let (new_version_available, update_rx) =
            crate::update::check_for_updates(cfg.updates.check);

        App {
            initial_root: root.clone(),
            root,
            nodes,
            expanded,
            tree_selected: 0,
            tree_scroll: 0,
            doc: Default::default(),
            content_scroll: 0,
            content_hscroll: 0,
            scroll_wrap_width: 0,
            active_line: 0,
            show_line_blame: false,
            word_wrap: cfg.content.word_wrap,
            current_file: None,
            diff_side_by_side: cfg.git.diff.side_by_side,
            viewing_revision: None,
            viewing_revision_hash: None,
            viewing_revision_path: None,
            file_at_revision: None,
            focus: Focus::Tree,
            last_search_query: String::new(),
            in_file_search: None,
            in_file_search_open: false,
            json_query: None,
            json_query_original: Vec::new(),
            overlays: Default::default(),
            command_usage: crate::command_usage::UsageStats::load(),
            recent_ring: Vec::new(),
            bookmark_paths: Vec::new(),
            jumps: Default::default(),
            geo: Default::default(),
            tree_revision: 0,
            tree_width: cfg.tree.width,
            should_quit: false,
            tab_action_request: None,
            theme,
            git: super::GitState {
                status_enabled: git_status_enabled,
                info: git_info,
                worktree_count,
                status_map: git_status_map,
                staged: git_staged_files,
                unstaged: git_unstaged_files,
                untracked: git_untracked_files,
                mode: false,
                flat: false,
                compare_base: None,
                commit_base: None,
            },
            show_blame: false,
            blame_before_commit: false,
            walk_errors,
            deferred: false,
            config_error,
            keys: cfg.keys,
            config_baseline: saved_config.clone(),
            config: saved_config,
            config_path,
            tree_visible_indices: None,
            tree_guide_cache: None,
            tree_affordance_cache: None,
            last_click: None,
            last_breadcrumb_click: None,
            content_scrolled_at: Instant::now() - std::time::Duration::from_secs(10),
            highlighter,
            background: Default::default(),
            display_revision: 0,
            wrap_rows: std::cell::RefCell::new(None),
            project_files: std::cell::RefCell::new(None),
            selection: None,
            drag_start: None,
            scrollbar_drag: false,
            splitter_drag: false,
            needs_clear: false,
            fold_regions: Vec::new(),
            folded: HashSet::new(),
            symbols: HashMap::new(),
            file_diagnostics: HashMap::new(),
            file_diagnostic_lines: HashMap::new(),
            diagnostics_tx,
            diagnostics_rx,
            diagnostic_seq: 0,
            latest_diagnostic_requests: HashMap::new(),
            fold_display_map: Vec::new(),
            loader,
            loading: false,
            rendered_content: HashMap::new(),
            rendered_text: HashMap::new(),
            cursor_positions: HashMap::new(),
            rendered_active: false,
            show_raw_markdown: false,
            rendered_active_path: None,
            status_message: None,
            content_highlight_cache: RefCell::new(None),
            follow_mode: false,
            follow_pinned: false,
            follow_candidate: None,
            follow_paused_until: None,
            log_highlight_cache: RefCell::new(std::collections::HashMap::new()),
            content_revision: 0,
            filter_query: None,
            filter_display_map: Vec::new(),
            filter_cache: RefCell::new(std::collections::HashMap::new()),
            filter_bar: None,
            #[cfg(test)]
            clipboard_capture: Vec::new(),
            new_version_available,
            update_rx,
        }
    }

    /// Applies the rest of the session over the config-driven defaults (its
    /// expanded directories went into the walk) and opens the selected file.
    fn apply_session(&mut self, session_state: Option<crate::session::SessionState>) {
        let app = self;
        if let Some(ref s) = session_state {
            if let Some(ref ir) = s.initial_root {
                if ir.exists() && *ir == app.root {
                    app.initial_root = ir.clone();
                }
            }
        }

        // If the session specifies a file, select it in the tree.
        if let Some(ref s) = session_state {
            app.bookmark_paths = s
                .bookmarks
                .iter()
                .filter(|p| p.starts_with(&app.root) && p.is_file())
                .cloned()
                .collect();
            if let Some(ref cf) = s.current_file {
                if let Some(i) = app.nodes.iter().position(|n| n.path == *cf) {
                    app.tree_selected = i;
                }
            }
        }

        // Remember the saved position of the session's file: a large first
        // file loads on a later tick (see `open_selected_at_startup`), and
        // `apply_file_load` restores a newly opened file's position from here.
        if let Some(ref s) = session_state {
            if let Some(ref cf) = s.current_file {
                app.cursor_positions
                    .insert(cf.clone(), (s.active_line, s.content_scroll));
            }
        }

        // A small first file opens right here, so it is visible on the first
        // frame and callers/tests can observe content right after
        // construction; a large one is handed to the loader.
        app.open_selected_at_startup();

        // Restore scroll/active-line position of a file that is already open.
        if let Some(ref s) = session_state {
            if s.current_file.as_deref() == app.current_file.as_deref() {
                app.set_content_scroll(s.content_scroll);
                app.active_line = s.active_line.min(app.line_count().saturating_sub(1));
            }
        }
    }
}

#[cfg(test)]
#[path = "init_test.rs"]
mod init_tests;
