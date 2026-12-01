use super::*;

#[test]
fn markdown_fence_grows_past_backtick_runs_in_file_content() {
    assert_eq!(markdown_code_fence("line with ``` inside"), "````");
}

#[test]
fn action_builder_preserves_id_and_label() {
    let entry = action(ContextActionId::CopyPath, "Copy absolute path");

    assert!(matches!(
        entry,
        ContextMenuEntry::Action {
            id: ContextActionId::CopyPath,
            label
        } if label == "Copy absolute path"
    ));
}

#[test]
fn statusbar_entries_includes_git_mode_toggle_when_git_segment() {
    use crate::config::Config;
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().to_path_buf(), Config::default(), None, None).unwrap();
    app.git_info = Some(crate::git::GitRepoInfo {
        head: crate::git::GitHead::Branch("main".into()),
        ahead: 0,
        behind: 0,
        total_changed: 1,
        staged: 0,
        untracked: 0,
    });

    use crate::ui::statusbar::StatusSegment;
    let entries = statusbar_entries(&app, Some(StatusSegment::Git));
    assert!(entries.iter().any(|e| matches!(e, ContextMenuEntry::Action { id: ContextActionId::DiffVsHead, label } if label.contains("Toggle git mode"))));

    app.git_mode = true;
    let entries_in_git_mode = statusbar_entries(&app, Some(StatusSegment::Git));
    assert!(entries_in_git_mode.iter().any(|e| matches!(e, ContextMenuEntry::Action { id: ContextActionId::DiffVsHead, label } if label.contains("Exit git mode"))));
}

#[test]
fn statusbar_entries_follow_the_segment_not_its_text() {
    use crate::config::Config;
    use crate::ui::statusbar::StatusSegment;
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path().to_path_buf(), Config::default(), None, None).unwrap();
    let ids = |segment| -> Vec<ContextActionId> {
        statusbar_entries(&app, segment)
            .into_iter()
            .filter_map(|e| match e {
                ContextMenuEntry::Action { id, .. } => Some(id),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        ids(Some(StatusSegment::Worktrees)),
        vec![ContextActionId::StatusWorktreePicker]
    );
    assert_eq!(
        ids(Some(StatusSegment::Type)),
        vec![ContextActionId::StatusThemePicker],
        "the file-type segment's left click opens the theme picker too"
    );
    // Without git info the branch segment falls back to the default entries,
    // as any other segment does.
    let default = vec![
        ContextActionId::StatusRecentFiles,
        ContextActionId::StatusBookmarks,
        ContextActionId::StatusThemePicker,
    ];
    assert_eq!(ids(Some(StatusSegment::Git)), default);
    assert_eq!(ids(None), default);
}
