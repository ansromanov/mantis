//! Project-wide content search, run on a worker thread.
//!
//! `ContentSearcher` scans a list of files for a query on its own thread, so
//! typing in the content search never waits for the disk. Every scan carries a
//! generation number: starting a newer scan (or dropping the searcher) bumps
//! the shared counter, and an older scan stops at its next file. Results are
//! capped at `MAX_CONTENT_RESULTS`.
//!
//! File lines are cached across scans, keyed on each file's size and
//! modification time, so a scan after a tree reload rereads only the files
//! that changed.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use super::{build_search_regex, ContentMatch};
use crate::file::is_binary_bytes;

/// The most matches one scan returns; the scan stops once it has this many.
pub const MAX_CONTENT_RESULTS: usize = 5_000;

/// Files larger than this are not searched, to cap memory use.
const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// What a scan looks for.
#[derive(Clone, Debug)]
pub(crate) struct ContentQuery {
    pub query: String,
    pub regex: bool,
    pub whole_word: bool,
    pub case_sensitive: bool,
    pub context_lines: usize,
}

/// The finished result of one scan.
pub(crate) struct ContentBatch {
    generation: u64,
    pub results: Vec<ContentMatch>,
    /// The scan stopped at `MAX_CONTENT_RESULTS`; more matches exist.
    pub truncated: bool,
}

/// One file's cached lines. `lines` is `None` for a file that is not searched
/// (binary, too large, or not UTF-8), so it is not read again until it changes.
struct CachedFile {
    len: u64,
    modified: Option<SystemTime>,
    lines: Option<Box<[Box<str>]>>,
}

type Cache = Arc<Mutex<HashMap<PathBuf, CachedFile>>>;

pub(crate) struct ContentSearcher {
    cache: Cache,
    generation: Arc<AtomicU64>,
    tx: Sender<ContentBatch>,
    rx: Receiver<ContentBatch>,
    /// The generation of the scan whose result is still awaited.
    running: Option<u64>,
}

impl Default for ContentSearcher {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            cache: Cache::default(),
            generation: Arc::new(AtomicU64::new(0)),
            tx,
            rx,
            running: None,
        }
    }
}

impl Drop for ContentSearcher {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl ContentSearcher {
    /// Starts scanning `files` for `query`, cancelling any scan in flight.
    pub fn start(&mut self, files: Arc<[PathBuf]>, query: ContentQuery) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.running = Some(generation);
        let current = Arc::clone(&self.generation);
        let cache = Arc::clone(&self.cache);
        let tx = self.tx.clone();
        let spawned = std::thread::Builder::new()
            .name("mantis-content-search".into())
            .spawn(move || {
                let cancelled = || current.load(Ordering::SeqCst) != generation;
                if let Some((results, truncated)) = scan(&files, &query, &cache, &cancelled) {
                    // The receiver is gone once the search closes; nothing to do.
                    let _ = tx.send(ContentBatch {
                        generation,
                        results,
                        truncated,
                    });
                }
            });
        if spawned.is_err() {
            self.running = None;
        }
    }

    /// Stops the scan in flight, if any; its result is discarded.
    pub fn cancel(&mut self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.running = None;
    }

    /// Whether a scan is still running.
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// The result of the current scan, once it has finished. Results of
    /// cancelled scans are dropped.
    pub fn poll(&mut self) -> Option<ContentBatch> {
        while let Ok(batch) = self.rx.try_recv() {
            if Some(batch.generation) == self.running {
                self.running = None;
                return Some(batch);
            }
        }
        None
    }

    /// Blocks until the current scan has finished and returns its result.
    /// `None` when no scan is running.
    pub fn wait(&mut self) -> Option<ContentBatch> {
        while let Some(generation) = self.running {
            let batch = self.rx.recv().ok()?;
            if batch.generation == generation {
                self.running = None;
                return Some(batch);
            }
        }
        None
    }

    /// Drops cached files that are no longer in `files`.
    pub fn retain(&self, files: &[PathBuf]) {
        let keep: HashSet<&PathBuf> = files.iter().collect();
        if let Ok(mut cache) = self.cache.lock() {
            cache.retain(|path, _| keep.contains(path));
        }
    }
}

/// How a line is tested against the query.
enum LineMatcher {
    Regex(regex::Regex),
    Exact(String),
}

impl LineMatcher {
    /// `None` while the query cannot match anything (an invalid regex).
    fn new(q: &ContentQuery) -> Option<Self> {
        if q.regex || q.whole_word {
            return build_search_regex(&q.query, q.regex, q.whole_word, q.case_sensitive)
                .map(Self::Regex);
        }
        if q.case_sensitive {
            return Some(Self::Exact(q.query.clone()));
        }
        // A case-insensitive literal: the regex engine folds case without
        // allocating a lowercased copy of every line.
        build_search_regex(&regex::escape(&q.query), true, false, false).map(Self::Regex)
    }

    fn is_match(&self, line: &str) -> bool {
        match self {
            Self::Regex(re) => re.is_match(line),
            Self::Exact(q) => line.contains(q.as_str()),
        }
    }
}

/// Scans `files` in order. Returns `None` once `cancelled()` turns true.
fn scan(
    files: &[PathBuf],
    q: &ContentQuery,
    cache: &Mutex<HashMap<PathBuf, CachedFile>>,
    cancelled: &dyn Fn() -> bool,
) -> Option<(Vec<ContentMatch>, bool)> {
    let mut results = Vec::new();
    let Some(matcher) = LineMatcher::new(q) else {
        return Some((results, false));
    };
    let mut cache = cache.lock().ok()?;
    for path in files {
        if cancelled() {
            return None;
        }
        let Some(lines) = cached_lines(&mut cache, path) else {
            continue;
        };
        for (i, line) in lines.iter().enumerate() {
            if !matcher.is_match(line) {
                continue;
            }
            if results.len() == MAX_CONTENT_RESULTS {
                return Some((results, true));
            }
            let end = (i + 1 + q.context_lines).min(lines.len());
            results.push(ContentMatch {
                path: path.clone(),
                line_num: i + 1,
                line: line.to_string(),
                context: lines[i + 1..end].iter().map(|l| l.to_string()).collect(),
            });
        }
    }
    Some((results, false))
}

/// The lines of `path`, read from disk when the cached copy is missing or the
/// file's size or modification time changed. `None` for a file that is not
/// searched or cannot be read.
fn cached_lines<'a>(
    cache: &'a mut HashMap<PathBuf, CachedFile>,
    path: &PathBuf,
) -> Option<&'a [Box<str>]> {
    let meta = fs::metadata(path).ok()?;
    let (len, modified) = (meta.len(), meta.modified().ok());
    let fresh = cache
        .get(path)
        .is_some_and(|c| c.len == len && c.modified == modified && modified.is_some());
    if !fresh {
        cache.insert(
            path.clone(),
            CachedFile {
                len,
                modified,
                lines: read_lines(path, len),
            },
        );
    }
    cache.get(path)?.lines.as_deref()
}

fn read_lines(path: &PathBuf, len: u64) -> Option<Box<[Box<str>]>> {
    if len > MAX_FILE_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes.len() as u64 > MAX_FILE_BYTES || is_binary_bytes(&bytes) {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    Some(text.lines().map(Box::from).collect())
}

#[cfg(test)]
#[path = "content_test.rs"]
mod tests;
