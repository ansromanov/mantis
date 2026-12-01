use super::*;

#[test]
fn submenu_selection_is_scoped_to_visible_level() {
    let mut state = ContextMenuState {
        entries: vec![ContextMenuEntry::Action {
            id: ContextActionId::Open,
            label: "Open".to_string(),
        }],
        selected: 0,
        anchor: (0, 0),
        target: ContextMenuTarget::Content,
        submenu_stack: Vec::new(),
    };

    state.push_submenu(vec![ContextMenuEntry::Action {
        id: ContextActionId::CopyPath,
        label: "Copy path".to_string(),
    }]);
    state.set_visible_selected(0);

    assert_eq!(state.visible_entries().len(), 1);
    assert_eq!(state.visible_selected(), 0);
    assert_eq!(state.selected, 0);
}

#[test]
fn every_registry_action_of_a_context_entry_is_registered_and_handled() {
    use crate::config::Config;
    let dir = tempfile::tempdir().unwrap();
    let mut app =
        crate::app::App::new(dir.path().to_path_buf(), Config::default(), None, None).unwrap();
    for id in [
        ContextActionId::ToggleWordWrap,
        ContextActionId::ToggleRawMarkdown,
        ContextActionId::ExpandAll,
        ContextActionId::CollapseAll,
        ContextActionId::CopyLine,
        ContextActionId::CopyFile,
        ContextActionId::GotoLine,
        ContextActionId::FoldAll,
        ContextActionId::UnfoldAll,
        ContextActionId::OpenAtRevision,
        ContextActionId::FileHistory,
        ContextActionId::ToggleBlame,
        ContextActionId::NextHunk,
        ContextActionId::PreviousHunk,
        ContextActionId::StatusRecentFiles,
        ContextActionId::StatusBookmarks,
        ContextActionId::StatusThemePicker,
        ContextActionId::StatusWorktreePicker,
        ContextActionId::StatusRepoLog,
    ] {
        let action = id.registry_action().expect("target-free entry");
        assert!(
            crate::actions::ACTIONS.iter().any(|a| a.id == action),
            "{id:?} -> {action} is registered"
        );
        assert!(app.run_action(action), "{id:?} -> {action} has a body");
    }
    for id in [
        ContextActionId::Open,
        ContextActionId::CopyPath,
        ContextActionId::DiffVsHead,
        ContextActionId::CopyHunk,
    ] {
        assert_eq!(id.registry_action(), None, "{id:?} acts on its target");
    }
}
