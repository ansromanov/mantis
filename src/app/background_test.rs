use super::*;

#[test]
fn a_new_app_has_no_background_work_pending() {
    let bg = Background::default();
    assert!(!bg.tree_dirty && bg.tree_dirty_at.is_none());
    assert!(!bg.config_dirty && bg.config_dirty_at.is_none());
    assert!(!bg.file_reload_pending && bg.pending_reload.is_none());
    assert!(!bg.session_dirty && bg.session_dirty_at.is_none());
    assert!(bg.file_watcher.is_none() && bg.root_watcher.is_none() && bg.config_watcher.is_none());
    assert_eq!((bg.load_seq, bg.git_seq), (0, 0));
}
