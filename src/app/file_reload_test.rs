use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use notify::event::ModifyKind;
use notify::{Event, EventKind};

use crate::app::App;
use crate::config::Config;

fn app_watching_a_file() -> (
    tempfile::TempDir,
    App,
    PathBuf,
    Sender<notify::Result<Event>>,
) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join("app.log");
    fs::write(&file, "one\n").unwrap();
    let mut config = Config::default();
    config.content.watch = true;
    let mut app = App::new(root, config, None, None).unwrap();
    app.open_file(&file);
    let (tx, rx) = std::sync::mpsc::channel();
    app.background.file_watch_rx = Some(rx);
    (dir, app, file, tx)
}

fn file_event(tx: &Sender<notify::Result<Event>>, file: &Path) {
    let event = Event::new(EventKind::Modify(ModifyKind::Any)).add_path(file.to_path_buf());
    tx.send(Ok(event)).unwrap();
}

#[test]
fn a_burst_of_writes_reloads_the_file_at_most_once_per_interval() {
    let (_dir, mut app, file, tx) = app_watching_a_file();
    // First write: reloads at once.
    fs::write(&file, "one\ntwo\n").unwrap();
    file_event(&tx, &file);
    app.tick();
    app.pump_loads();
    assert_eq!(app.line_count(), 2, "the first change shows immediately");
    // Another write right after: held back, not lost.
    fs::write(&file, "one\ntwo\nthree\n").unwrap();
    file_event(&tx, &file);
    app.tick();
    app.pump_loads();
    assert_eq!(app.line_count(), 2, "a write inside the interval waits");
    // Once the interval has passed, the pending change is applied.
    app.background.last_file_reload = Some(std::time::Instant::now() - App::FILE_RELOAD_INTERVAL);
    app.tick();
    app.pump_loads();
    assert_eq!(app.line_count(), 3, "the last write is never dropped");
}

#[test]
fn reopening_the_same_file_keeps_its_watcher() {
    let (_dir, mut app, file, _tx) = app_watching_a_file();
    let watcher = |app: &App| app.background.file_watcher.as_ref().map(|w| w as *const _);
    let before = watcher(&app);
    assert!(before.is_some(), "test setup: the file is watched");
    // set_file_watch for the same path must not tear down and rebuild it
    // (which would also drop the injected channel here).
    app.set_file_watch(Some(&file));
    assert_eq!(watcher(&app), before, "the same watcher instance is kept");
    let (tx2, rx2) = std::sync::mpsc::channel::<notify::Result<Event>>();
    app.background.file_watch_rx = Some(rx2);
    app.set_file_watch(Some(&file));
    file_event(&tx2, &file);
    assert!(app.drain_file_watch(), "the same channel is still in place");
}

#[test]
fn a_manual_reload_cancels_a_pending_watcher_reload() {
    let (_dir, mut app, file, tx) = app_watching_a_file();
    fs::write(&file, "one\ntwo\n").unwrap();
    file_event(&tx, &file);
    app.tick(); // reloads at once and starts the interval
    app.pump_loads();
    fs::write(&file, "one\ntwo\nthree\n").unwrap();
    file_event(&tx, &file);
    app.tick(); // held back: a reload is now pending
    app.reload(); // the user reloads by hand, picking up the write
    assert_eq!(app.line_count(), 3);
    assert!(
        !app.background.file_reload_pending,
        "the manual reload already showed the change; no second reload is due"
    );
}

#[test]
fn a_watcher_reload_reads_the_file_on_the_background_loader() {
    let (_dir, mut app, file, tx) = app_watching_a_file();
    fs::write(&file, "one\ntwo\n").unwrap();
    file_event(&tx, &file);
    app.tick();
    // The tick only queued the reload: the old content stays until it lands,
    // without a "loading" title.
    assert_eq!(app.line_count(), 1);
    assert!(!app.loading);
    app.pump_loads();
    assert_eq!(app.line_count(), 2);
}

#[test]
fn a_background_reload_keeps_the_scroll_position() {
    let (_dir, mut app, file, tx) = app_watching_a_file();
    let text: String = (0..500).map(|i| format!("line {i}\n")).collect();
    fs::write(&file, &text).unwrap();
    app.reload_content();
    app.set_content_scroll(200);
    fs::write(&file, format!("{text}line 500\n")).unwrap();
    file_event(&tx, &file);
    app.tick();
    app.pump_loads();
    assert_eq!(app.line_count(), 501);
    assert_eq!(app.content_scroll, 200);
}

#[test]
fn a_write_during_a_background_reload_stays_pending() {
    let (_dir, mut app, file, tx) = app_watching_a_file();
    fs::write(&file, "one\ntwo\n").unwrap();
    file_event(&tx, &file);
    app.tick(); // queues the reload
                // Another write arrives before the reload lands; the worker may have read
                // the file before it.
    file_event(&tx, &file);
    app.tick();
    app.pump_loads();
    assert!(
        app.background.file_reload_pending,
        "the newer write is reloaded on a later tick, not dropped"
    );
}

#[test]
fn a_watcher_reload_never_cancels_a_navigation_in_flight() {
    let (dir, mut app, file, tx) = app_watching_a_file();
    let other = dir.path().canonicalize().unwrap().join("other.txt");
    fs::write(&other, "a\nb\nc\n").unwrap();
    app.request_open_file(&other);
    fs::write(&file, "one\ntwo\n").unwrap();
    file_event(&tx, &file);
    app.tick();
    app.pump_loads();
    assert_eq!(app.current_file.as_deref(), Some(other.as_path()));
    assert_eq!(app.line_count(), 3);
}
