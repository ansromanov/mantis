use super::*;

#[test]
fn a_linked_worktree_names_its_project() {
    assert_eq!(
        project_from_gitdir_file("gitdir: /work/mantis/.git/worktrees/feat\n").as_deref(),
        Some("mantis")
    );
}

#[test]
fn a_bare_repository_drops_the_git_suffix() {
    assert_eq!(
        project_from_gitdir_file("gitdir: /srv/mantis.git/worktrees/feat").as_deref(),
        Some("mantis")
    );
}

#[test]
fn a_submodule_pointer_is_not_a_worktree() {
    assert_eq!(
        project_from_gitdir_file("gitdir: ../.git/modules/vendor/lib"),
        None
    );
    assert_eq!(project_from_gitdir_file("not a pointer"), None);
}

#[test]
fn labels_prefix_linked_worktrees_only() {
    let base = tempfile::tempdir().unwrap();
    let main = base.path().join("mantis");
    std::fs::create_dir_all(main.join(".git")).unwrap();
    let admin = main.join(".git/worktrees/feat");
    std::fs::create_dir_all(&admin).unwrap();
    std::fs::write(admin.join("commondir"), "../..\n").unwrap();
    let feat = base.path().join("feat");
    std::fs::create_dir_all(&feat).unwrap();
    std::fs::write(
        feat.join(".git"),
        format!("gitdir: {}\n", main.join(".git/worktrees/feat").display()),
    )
    .unwrap();

    assert_eq!(worktree_label(&main), "mantis");
    assert_eq!(worktree_label(&feat), "mantis/feat");
}

#[test]
fn a_worktree_named_like_its_project_is_not_doubled() {
    let base = tempfile::tempdir().unwrap();
    let admin = base.path().join("mantis/.git/worktrees/mantis");
    std::fs::create_dir_all(&admin).unwrap();
    std::fs::write(admin.join("commondir"), "../..\n").unwrap();
    let wt = base.path().join("other").join("mantis");
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
    assert_eq!(worktree_project(&wt).as_deref(), Some("mantis"));
    assert_eq!(worktree_label(&wt), "mantis");
}

#[test]
fn a_submodule_under_a_worktrees_directory_is_not_a_worktree() {
    let base = tempfile::tempdir().unwrap();
    let sub = base.path().join("repo/worktrees/sub");
    std::fs::create_dir_all(base.path().join("repo/.git/modules/worktrees/sub")).unwrap();
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        sub.join(".git"),
        "gitdir: ../../.git/modules/worktrees/sub\n",
    )
    .unwrap();
    assert_eq!(worktree_project(&sub), None);
    assert_eq!(worktree_label(&sub), "sub");
}
