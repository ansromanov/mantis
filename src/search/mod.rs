//! Fuzzy file and content search, plus the shared fuzzy-picker overlays.
//!
//! Provides the search engine and the state behind several look-alike overlays.
//! `SearchState` drives the main picker, which fuzzy-matches either file paths
//! (`SearchMode::Files`) or file contents (`SearchMode::Content`) using
//! `SkimMatcherV2`, debouncing the expensive content scans. `ContentMatch`
//! carries a hit's path, line number, and surrounding context. The same
//! query/filtered-list/selected-index shape backs `HistoryState`, `ThemePicker`,
//! `CommandPalette`, `RecentFilesState`, the in-file search
//! (`InFileSearch`), the go-to-line dialog (`GotoLineState`), symbol outline
//! (`SymbolPicker`), and per-file diagnostics (`DiagnosticPicker`), all defined
//! here. The shared `fuzzy_refilter` helper scores
//! and sorts typed item lists by descending fuzzy score; binary files are
//! skipped via `is_binary_bytes`.

mod content;
mod history;
mod pickers;
mod repo_log;

pub use content::MAX_CONTENT_RESULTS;
pub use history::HistoryState;
pub use repo_log::RepoLogState;
// All picker types are re-exported for `crate::search` consumers.
// `InFileMatch` is separated to avoid an unused-import warning in the binary
// target (it is used only by test code and as a field type of `InFileSearch`).
#[allow(unused_imports)]
pub use pickers::{
    BugReportFocus, BugReportState, DiagnosticPicker, FilterBarState, GotoLineState, InFileMatch,
    InFileSearch, RecentFilesState, RevisionItem, RevisionPicker, RevisionTab, SymbolPicker,
    TabPicker, TabPickerItem, ThemePicker, TreeFilter, WorktreeEnter, WorktreePicker,
};

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use fuzzy_matcher::{skim::SkimMatcherV2, FuzzyMatcher};

use crate::tree::collect_all_files;

pub(crate) fn fuzzy_refilter<T>(
    items: &[T],
    matcher: &SkimMatcherV2,
    query: &str,
    haystack: impl for<'a> Fn(&'a T) -> std::borrow::Cow<'a, str>,
    with_positions: bool,
) -> Vec<(usize, Vec<usize>)> {
    if query.is_empty() {
        return (0..items.len()).map(|i| (i, Vec::new())).collect();
    }
    let mut scored: Vec<(usize, i64, Vec<usize>)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let text = haystack(item);
            if with_positions {
                matcher
                    .fuzzy_indices(text.as_ref(), query)
                    .map(|(s, indices)| (i, s, indices))
            } else {
                matcher
                    .fuzzy_match(text.as_ref(), query)
                    .map(|s| (i, s, Vec::new()))
            }
        })
        .collect();
    scored.sort_by_key(|(_, s, _)| std::cmp::Reverse(*s));
    scored
        .into_iter()
        .map(|(i, _, indices)| (i, indices))
        .collect()
}

#[derive(Debug, PartialEq)]
pub enum SearchMode {
    Files,
    Content,
}

pub struct ContentMatch {
    pub path: PathBuf,
    pub line_num: usize,
    pub line: String,
    pub context: Vec<String>,
}

pub struct SearchState {
    pub query: String,
    pub mode: SearchMode,
    all_files: Arc<[PathBuf]>,
    /// `all_files` relative to the search root, as strings, built once so a
    /// keystroke does not convert every path again. The fuzzy match runs on
    /// these, so the root's own path does not match every file.
    file_names: Vec<String>,
    /// Indices into `all_files` matching `matched_query`; a query that only
    /// grows is matched against these instead of every file.
    matched: Vec<usize>,
    matched_query: String,
    pub file_results: Vec<PathBuf>,
    pub content_results: Vec<ContentMatch>,
    /// The last content scan stopped at `MAX_CONTENT_RESULTS`.
    pub content_truncated: bool,
    pub selected: usize,
    matcher: SkimMatcherV2,
    /// Runs content scans on a worker thread and caches file lines.
    content: content::ContentSearcher,
    pending_refresh: Option<Instant>,
    context_lines: usize,
    /// When `true`, the search index is scoped to a subset of files (e.g. git
    /// mode's changed files). Displayed as "(changed files)" in the overlay title.
    pub scoped: bool,
    /// Interpret the content query as a regular expression (Ctrl+R).
    pub regex: bool,
    /// Match case-sensitively instead of the default smart-insensitive (Ctrl+A).
    pub case_sensitive: bool,
    /// Match whole words only (Ctrl+W).
    pub whole_word: bool,
}

/// Compiles the regex used when the `regex` or `whole_word` search options are
/// on, shared by the content search and the in-file search. A non-regex
/// whole-word query is escaped first. Returns `None` while the pattern is
/// invalid (e.g. a regex mid-typing), which callers treat as "no matches".
pub(crate) fn build_search_regex(
    query: &str,
    is_regex: bool,
    whole_word: bool,
    case_sensitive: bool,
) -> Option<regex::Regex> {
    let pattern = if whole_word {
        let inner = if is_regex {
            query.to_string()
        } else {
            regex::escape(query)
        };
        format!(r"\b(?:{inner})\b")
    } else {
        query.to_string()
    };
    regex::RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .ok()
}

/// Each path relative to `root` as a string, for fuzzy matching. Every caller
/// passes files under `root` (a walk of it, or changed files filtered to it);
/// a path outside it would fall back to matching its full path.
fn relative_names(root: &Path, files: &[PathBuf]) -> Vec<String> {
    files
        .iter()
        .map(|path| {
            path.strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

fn filter_changed_paths(paths: &HashSet<PathBuf>, root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = paths
        .iter()
        .filter(|p| p.starts_with(root))
        .cloned()
        .collect();
    files.sort();
    files
}

impl SearchState {
    pub fn new(
        root: &Path,
        show_hidden: bool,
        ignore_gitignore: bool,
        context_lines: usize,
        changed_only: Option<&HashSet<PathBuf>>,
    ) -> Self {
        let all_files = match changed_only {
            Some(paths) => filter_changed_paths(paths, root),
            None => collect_all_files(root, show_hidden, ignore_gitignore),
        };
        Self::with_files(root, all_files, context_lines, changed_only.is_some())
    }

    /// A search over a ready list of files under `root` (for example a cached
    /// walk of the tree). `scoped` marks a subset such as git's changed files.
    pub fn with_files(
        root: &Path,
        all_files: Vec<PathBuf>,
        context_lines: usize,
        scoped: bool,
    ) -> Self {
        let file_names = relative_names(root, &all_files);
        let file_results = all_files.clone();
        let all_files: Arc<[PathBuf]> = all_files.into();
        SearchState {
            query: String::new(),
            mode: SearchMode::Files,
            all_files,
            file_names,
            matched: Vec::new(),
            matched_query: String::new(),
            file_results,
            content_results: Vec::new(),
            content_truncated: false,
            selected: 0,
            matcher: SkimMatcherV2::default(),
            content: content::ContentSearcher::default(),
            pending_refresh: None,
            context_lines,
            scoped,
            regex: false,
            case_sensitive: false,
            whole_word: false,
        }
    }

    pub fn push(&mut self, c: char) {
        self.query.push(c);
        match self.mode {
            SearchMode::Files => self.refresh(),
            SearchMode::Content => {
                self.pending_refresh = Some(Instant::now());
            }
        }
    }

    pub fn pop(&mut self) {
        self.query.pop();
        match self.mode {
            SearchMode::Files => self.refresh(),
            SearchMode::Content => {
                self.pending_refresh = Some(Instant::now());
            }
        }
    }

    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            SearchMode::Files => SearchMode::Content,
            SearchMode::Content => SearchMode::Files,
        };
        self.selected = 0;
        self.pending_refresh = None;
        self.refresh();
    }

    pub fn results_len(&self) -> usize {
        match self.mode {
            SearchMode::Files => self.file_results.len(),
            SearchMode::Content => self.content_results.len(),
        }
    }

    fn refresh(&mut self) {
        self.selected = 0;
        match self.mode {
            SearchMode::Files => self.refresh_files(),
            SearchMode::Content => self.refresh_content(),
        }
    }

    pub fn reload_files(
        &mut self,
        root: &Path,
        show_hidden: bool,
        ignore_gitignore: bool,
        changed_only: Option<&HashSet<PathBuf>>,
    ) {
        self.all_files = match changed_only {
            Some(paths) => filter_changed_paths(paths, root),
            None => collect_all_files(root, show_hidden, ignore_gitignore),
        }
        .into();
        self.file_names = relative_names(root, &self.all_files);
        self.matched.clear();
        self.matched_query.clear();
        self.scoped = changed_only.is_some();
        // Unchanged files keep their cached lines; removed ones are dropped.
        self.content.retain(&self.all_files);
        self.pending_refresh = None;
        self.refresh();
    }

    /// Called from every frame tick: starts a debounced content scan once 100ms
    /// have passed since the last keystroke, and picks up the result of a
    /// finished scan. Returns `true` when what the search shows changed.
    pub fn maybe_refresh(&mut self) -> bool {
        let mut changed = false;
        if let Some(t) = self.pending_refresh {
            if t.elapsed() >= std::time::Duration::from_millis(100) {
                self.pending_refresh = None;
                self.refresh();
                changed = true;
            }
        }
        if let Some(batch) = self.content.poll() {
            self.apply_content(batch);
            changed = true;
        }
        changed
    }

    /// Whether a content scan is running or waiting out the debounce.
    pub fn is_searching(&self) -> bool {
        self.pending_refresh.is_some() || self.content.is_running()
    }

    /// Blocks until the running content scan has finished and shows its
    /// result. For tests and benchmarks; the UI polls `maybe_refresh` instead.
    pub fn wait_for_content(&mut self) {
        if let Some(batch) = self.content.wait() {
            self.apply_content(batch);
        }
    }

    fn apply_content(&mut self, batch: content::ContentBatch) {
        self.content_results = batch.results;
        self.content_truncated = batch.truncated;
        self.selected = 0;
    }

    /// Force an immediate refresh, bypassing any debounce.
    pub fn refresh_now(&mut self) {
        self.pending_refresh = None;
        self.refresh();
    }

    fn refresh_files(&mut self) {
        if self.query.is_empty() {
            self.matched.clear();
            self.matched_query.clear();
            self.file_results = self.all_files.to_vec();
            return;
        }
        // A fuzzy match of the longer query implies a match of its prefix, so
        // when the query only grew, only the previous matches can still match.
        let narrowing =
            !self.matched_query.is_empty() && self.query.starts_with(&self.matched_query);
        let candidates: Vec<usize> = if narrowing {
            std::mem::take(&mut self.matched)
        } else {
            (0..self.all_files.len()).collect()
        };
        let mut scored: Vec<(usize, i64)> = candidates
            .into_iter()
            .filter_map(|i| {
                let name = self.file_names.get(i)?;
                self.matcher
                    .fuzzy_match(name, &self.query)
                    .map(|sc| (i, sc))
            })
            .collect();
        // Stable sort on score; ties keep the files' walk order.
        scored.sort_by_key(|&(i, score)| (std::cmp::Reverse(score), i));
        // Order is irrelevant here: results are re-sorted by (score, index).
        self.matched = scored.iter().map(|&(i, _)| i).collect();
        self.matched_query = self.query.clone();
        self.file_results = scored
            .into_iter()
            .filter_map(|(i, _)| self.all_files.get(i).cloned())
            .collect();
    }

    /// Starts a content scan on the worker. The previous results stay on
    /// screen until it finishes.
    fn refresh_content(&mut self) {
        // Plain substring search needs 2+ chars to avoid overly broad scans;
        // regex/whole-word narrow the match enough that a single char (e.g. a
        // one-letter word, or an anchor like `^`) is still a useful query.
        // Use char count so a single multibyte character doesn't bypass the guard.
        let min_len = if self.regex || self.whole_word { 1 } else { 2 };
        if self.query.chars().count() < min_len {
            self.content.cancel();
            self.content_results = Vec::new();
            self.content_truncated = false;
            return;
        }
        self.content.start(
            Arc::clone(&self.all_files),
            content::ContentQuery {
                query: self.query.clone(),
                regex: self.regex,
                whole_word: self.whole_word,
                case_sensitive: self.case_sensitive,
                context_lines: self.context_lines,
            },
        );
    }
}

pub use crate::command_palette::CommandPalette;

use crate::list_picker::ListPicker;

impl ListPicker for SearchState {
    fn query_push(&mut self, c: char) {
        self.push(c);
    }
    fn query_pop(&mut self) {
        self.pop();
    }
    fn query_is_empty(&self) -> bool {
        self.query.is_empty()
    }
    fn results_len(&self) -> usize {
        self.results_len()
    }
    fn selected(&self) -> usize {
        self.selected
    }
    fn set_selected(&mut self, i: usize) {
        self.selected = i;
    }
}

#[cfg(test)]
#[path = "../search_test.rs"]
mod tests;
