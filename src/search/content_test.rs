use super::*;
use std::sync::atomic::AtomicUsize;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("mantis_content_{label}_{}_{n}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn query(q: &str) -> ContentQuery {
    ContentQuery {
        query: q.into(),
        regex: false,
        whole_word: false,
        case_sensitive: false,
        context_lines: 0,
    }
}

fn files(paths: &[PathBuf]) -> Arc<[PathBuf]> {
    paths.to_vec().into()
}

#[test]
fn results_are_capped_and_marked_truncated() {
    let dir = temp_dir("cap");
    let path = dir.join("many.txt");
    let text: String = (0..MAX_CONTENT_RESULTS + 10)
        .map(|i| format!("needle {i}\n"))
        .collect();
    fs::write(&path, text).unwrap();

    let mut searcher = ContentSearcher::default();
    searcher.start(files(&[path]), query("needle"));
    let batch = searcher.wait().unwrap();
    assert_eq!(batch.results.len(), MAX_CONTENT_RESULTS);
    assert!(batch.truncated);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_newer_scan_replaces_the_one_in_flight() {
    let dir = temp_dir("newer");
    let path = dir.join("a.txt");
    fs::write(&path, "alpha\nbeta\n").unwrap();

    let mut searcher = ContentSearcher::default();
    searcher.start(files(std::slice::from_ref(&path)), query("alpha"));
    searcher.start(files(&[path]), query("beta"));
    let batch = searcher.wait().unwrap();
    assert_eq!(batch.results.len(), 1);
    assert_eq!(batch.results[0].line, "beta");
    assert!(
        searcher.poll().is_none(),
        "the older scan's result is dropped"
    );
    assert!(!searcher.is_running());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_cancelled_scan_stops_before_the_next_file() {
    let dir = temp_dir("cancel");
    let path = dir.join("a.txt");
    fs::write(&path, "needle\n").unwrap();
    let cache = Mutex::new(HashMap::new());
    assert!(scan(&[path], &query("needle"), &cache, &|| true).is_none());
    assert!(cache.lock().unwrap().is_empty(), "no file was read");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn cancel_drops_the_running_scan() {
    let dir = temp_dir("cancel_running");
    let path = dir.join("a.txt");
    fs::write(&path, "needle\n").unwrap();
    let mut searcher = ContentSearcher::default();
    searcher.start(files(&[path]), query("needle"));
    searcher.cancel();
    assert!(!searcher.is_running());
    assert!(searcher.wait().is_none());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_changed_file_is_read_again() {
    let dir = temp_dir("changed");
    let path = dir.join("a.txt");
    fs::write(&path, "old text\n").unwrap();
    let mut searcher = ContentSearcher::default();
    searcher.start(files(std::slice::from_ref(&path)), query("new"));
    assert!(searcher.wait().unwrap().results.is_empty());

    // A different size invalidates the cached lines even within the same
    // modification-time tick.
    fs::write(&path, "brand new text\n").unwrap();
    searcher.start(files(&[path]), query("new"));
    let batch = searcher.wait().unwrap();
    assert_eq!(batch.results.len(), 1);
    assert_eq!(batch.results[0].line, "brand new text");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn retain_drops_files_no_longer_listed() {
    let dir = temp_dir("retain");
    let a = dir.join("a.txt");
    let b = dir.join("b.txt");
    fs::write(&a, "needle\n").unwrap();
    fs::write(&b, "needle\n").unwrap();
    let mut searcher = ContentSearcher::default();
    searcher.start(files(&[a.clone(), b.clone()]), query("needle"));
    assert_eq!(searcher.wait().unwrap().results.len(), 2);

    searcher.retain(std::slice::from_ref(&a));
    let cache = searcher.cache.lock().unwrap();
    assert!(cache.contains_key(&a));
    assert!(!cache.contains_key(&b));
    drop(cache);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn binary_and_oversized_files_are_skipped() {
    let dir = temp_dir("skip");
    let bin = dir.join("a.bin");
    fs::write(&bin, b"needle\0\x01\x02").unwrap();
    let big = dir.join("big.txt");
    fs::write(&big, "needle\n".repeat((MAX_FILE_BYTES as usize / 7) + 1)).unwrap();
    let mut searcher = ContentSearcher::default();
    searcher.start(files(&[bin, big]), query("needle"));
    assert!(searcher.wait().unwrap().results.is_empty());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn case_insensitive_literal_folds_unicode_and_ignores_regex_syntax() {
    let dir = temp_dir("caseless");
    let path = dir.join("a.txt");
    fs::write(&path, "ПРИВЕТ мир\nfn a.b()\nfn axb()\n").unwrap();
    let mut searcher = ContentSearcher::default();
    searcher.start(files(std::slice::from_ref(&path)), query("привет"));
    assert_eq!(searcher.wait().unwrap().results.len(), 1);
    searcher.start(files(&[path]), query("a.b"));
    let batch = searcher.wait().unwrap();
    assert_eq!(batch.results.len(), 1, "`.` is literal outside regex mode");
    assert_eq!(batch.results[0].line, "fn a.b()");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_scan_that_dies_ends_the_search() {
    // A worker that panics drops its sender without a result.
    let mut searcher = ContentSearcher::default();
    let (tx, rx) = channel::<ContentBatch>();
    searcher.running = Some(rx);
    drop(tx);
    assert!(searcher.poll().is_none());
    assert!(!searcher.is_running(), "no endless \"searching…\"");

    let (tx, rx) = channel::<ContentBatch>();
    searcher.running = Some(rx);
    drop(tx);
    assert!(
        searcher.wait().is_none(),
        "wait returns instead of blocking"
    );
    assert!(!searcher.is_running());
}

#[test]
fn the_cache_is_not_locked_between_files() {
    let dir = temp_dir("lock");
    let paths: Vec<PathBuf> = (0..3)
        .map(|i| {
            let p = dir.join(format!("{i}.txt"));
            fs::write(&p, "needle\n").unwrap();
            p
        })
        .collect();
    let cache = Mutex::new(HashMap::new());
    let free = || {
        assert!(cache.try_lock().is_ok(), "retain() would wait for the scan");
        false
    };
    let (results, _) = scan(&paths, &query("needle"), &cache, &free).unwrap();
    assert_eq!(results.len(), 3);
    fs::remove_dir_all(&dir).ok();
}
