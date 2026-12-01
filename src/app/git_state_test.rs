use super::*;

#[test]
fn a_new_git_state_shows_the_plain_tree() {
    let git = GitState::default();
    assert!(!git.mode && !git.flat);
    assert!(git.compare_base.is_none() && git.commit_base.is_none());
    assert!(git.status_map.is_empty() && git.info.is_none());
}
