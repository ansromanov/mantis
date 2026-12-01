use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use notify::event::{CreateKind, ModifyKind};
use notify::{Event, EventKind};

use crate::app::App;
use crate::config::Config;

/// An app over a repository-like tree whose `.gitignore` ignores `target/`,
/// with its root watch fed from the returned channel instead of the OS.
fn app_with_fake_root_watch(
    config: Config,
) -> (tempfile::TempDir, App, Sender<notify::Result<Event>>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("target/debug")).unwrap();
    fs::write(root.join(".gitignore"), "target/\n*.log\n").unwrap();
    fs::write(root.join("src/a.rs"), "fn a() {}\n").unwrap();
    let mut app = App::new(root, config, None, None).unwrap();
    app.watch_root();
    let (tx, rx) = std::sync::mpsc::channel();
    app.background.root_watch_rx = Some(rx);
    (dir, app, tx)
}

fn send(tx: &Sender<notify::Result<Event>>, path: PathBuf) {
    let event = Event::new(EventKind::Create(CreateKind::File)).add_path(path);
    tx.send(Ok(event)).unwrap();
}

fn changed(app: &App) -> bool {
    app.drain_root_watch().0
}

#[test]
fn changes_inside_gitignored_paths_do_not_invalidate_the_tree() {
    let (_dir, app, tx) = app_with_fake_root_watch(Config::default());
    let root: &Path = &app.root.clone();
    send(&tx, root.join("target/debug/build.o"));
    send(&tx, root.join("target"));
    send(&tx, root.join("src/debug.log"));
    assert!(
        !changed(&app),
        "a build in target/ must not reload the tree"
    );
    let modify = Event::new(EventKind::Modify(ModifyKind::Any)).add_path(root.join("src/a.rs"));
    tx.send(Ok(modify)).unwrap();
    assert!(changed(&app), "a tracked file still reloads the tree");
}

#[test]
fn ignored_paths_still_count_when_the_tree_shows_ignored_files() {
    let mut config = Config::default();
    config.git.ignore_gitignore = true;
    let (_dir, app, tx) = app_with_fake_root_watch(config);
    send(&tx, app.root.join("target/debug/build.o"));
    assert!(
        changed(&app),
        "ignored files are visible, so their changes matter"
    );
}

#[test]
fn the_file_finder_reuses_one_walk_until_the_tree_reloads() {
    let (_dir, mut app, _tx) = app_with_fake_root_watch(Config::default());
    let count = |app: &App| app.project_search().file_results.len();
    let before = count(&app);
    fs::write(app.root.join("src/added.rs"), "fn b() {}\n").unwrap();
    assert_eq!(count(&app), before, "opening again reuses the cached walk");
    app.reload_tree();
    assert_eq!(
        count(&app),
        before + 1,
        "a tree reload picks up the new file"
    );
}

#[test]
fn a_background_tab_drains_its_watcher_and_only_marks_the_tree_dirty() {
    let (_dir, mut app, tx) = app_with_fake_root_watch(Config::default());
    let root = app.root.clone();
    for i in 0..500 {
        send(&tx, root.join(format!("src/new_{i}.rs")));
    }
    let nodes_before = app.nodes.len();
    app.background_tick();
    assert!(
        app.background
            .root_watch_rx
            .as_ref()
            .unwrap()
            .try_recv()
            .is_err(),
        "the queue is drained, so it cannot grow while the tab is hidden"
    );
    assert!(
        app.background.tree_dirty,
        "the tree reloads once the tab is active again"
    );
    assert_eq!(app.nodes.len(), nodes_before, "no reload work while hidden");
}
