use super::*;

#[test]
fn branch_prefixes_name_their_agent() {
    assert_eq!(agent_from_branch("claude/agents-view"), Some(Agent::Claude));
    assert_eq!(agent_from_branch("codex/fix"), Some(Agent::Codex));
    assert_eq!(agent_from_branch("cursor/x"), Some(Agent::Cursor));
    assert_eq!(agent_from_branch("copilot/x"), Some(Agent::Copilot));
    assert_eq!(agent_from_branch("opencode/x"), Some(Agent::Opencode));
    assert_eq!(agent_from_branch("devin/x"), Some(Agent::Devin));
    assert_eq!(agent_from_branch("jules/x"), Some(Agent::Jules));
    assert_eq!(agent_from_branch("feature/x"), None);
    assert_eq!(agent_from_branch("claude"), None);
    assert_eq!(agent_from_branch("claude/"), None);
}

#[test]
fn ages_are_compact() {
    assert_eq!(format_age(Duration::from_secs(3)), "just now");
    assert_eq!(format_age(Duration::from_secs(42)), "42s ago");
    assert_eq!(format_age(Duration::from_secs(185)), "3m ago");
    assert_eq!(format_age(Duration::from_secs(5 * 3600 + 10)), "5h ago");
    assert_eq!(format_age(Duration::from_secs(2 * 86_400)), "2d ago");
}

fn session_at(at: Option<SystemTime>) -> AgentSession {
    AgentSession {
        agent: Agent::Claude,
        title: None,
        last_activity: at,
    }
}

#[test]
fn active_within_two_minutes_of_now() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    assert!(session_at(Some(now - Duration::from_secs(30))).is_active(now));
    assert!(session_at(Some(now - ACTIVE_WINDOW)).is_active(now));
    assert!(!session_at(Some(now - ACTIVE_WINDOW - Duration::from_secs(1))).is_active(now));
    assert!(!session_at(None).is_active(now));
    // A timestamp slightly in the future (clock skew) still counts as active.
    assert!(session_at(Some(now + Duration::from_secs(5))).is_active(now));
}

#[test]
fn age_label_uses_the_injected_now() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let session = session_at(Some(now - Duration::from_secs(180)));
    assert_eq!(session.age_label(now).as_deref(), Some("3m ago"));
    assert_eq!(session_at(None).age_label(now), None);
}

#[test]
fn one_line_takes_the_first_non_blank_line_and_collapses_spaces() {
    assert_eq!(
        one_line("\n\n  fix   the\tparser  \nmore detail").as_deref(),
        Some("fix the parser")
    );
    assert_eq!(one_line("   \n  "), None);
    let long = "x".repeat(400);
    let cut = one_line(&long).unwrap();
    assert_eq!(cut.chars().count(), TITLE_MAX_CHARS + 1);
    assert!(cut.ends_with('…'));
}

#[test]
fn claude_dir_name_replaces_separators_and_dots() {
    assert_eq!(
        claude_project_dir_name(Path::new("/home/user/mantis")),
        "-home-user-mantis"
    );
    assert_eq!(
        claude_project_dir_name(Path::new("/home/u/.wt/my.app")),
        "-home-u--wt-my-app"
    );
}

#[test]
fn sessions_belong_to_the_deepest_containing_worktree() {
    let worktrees = vec![
        PathBuf::from("/repo"),
        PathBuf::from("/repo/.worktrees/a"),
        PathBuf::from("/repo-b"),
    ];
    assert_eq!(owning_worktree(Path::new("/repo"), &worktrees), Some(0));
    assert_eq!(owning_worktree(Path::new("/repo/src"), &worktrees), Some(0));
    assert_eq!(
        owning_worktree(Path::new("/repo/.worktrees/a/src"), &worktrees),
        Some(1)
    );
    assert_eq!(owning_worktree(Path::new("/repo-b"), &worktrees), Some(2));
    assert_eq!(owning_worktree(Path::new("/elsewhere"), &worktrees), None);
    // Component-wise: `/repo-bx` is not inside `/repo-b`.
    assert_eq!(owning_worktree(Path::new("/repo-bx"), &worktrees), None);
}
