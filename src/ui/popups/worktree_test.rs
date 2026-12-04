use super::*;

use ratatui::{backend::TestBackend, Terminal};

#[test]
fn draw_worktree_picker_records_list_area() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::app::App::new(
        dir.path().to_path_buf(),
        crate::config::Config::default(),
        None,
        None,
    )
    .unwrap();
    app.overlays.worktree_picker = Some(crate::search::WorktreePicker::for_test(Vec::new()));
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|f| draw_worktree_picker(f, &mut app, f.area()))
        .unwrap();
    assert!(app.geo.worktree_picker_area.height > 0);
}

fn item(name: &str, branch: &str) -> WorktreeItem {
    WorktreeItem::new(crate::git::Worktree {
        path: std::path::PathBuf::from("/work").join(name),
        head: "abc".into(),
        branch: Some(branch.into()),
        locked: false,
        prunable: false,
    })
}

fn line_text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn fit_pads_and_cuts_to_display_width() {
    assert_eq!(fit("ab", 4), "ab  ");
    assert_eq!(fit("abcdef", 4), "abc…");
    assert_eq!(fit("日本語", 4), "日… ");
}

#[test]
fn row_shows_branch_standing_counts_agent_age_and_task() {
    let now = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    let mut row = item("agent-a", "claude/fix");
    row.changed = 2;
    row.base = Some(crate::git::BaseStats {
        base_ref: "main".into(),
        merge_base: "0123456789abcdef".into(),
        ahead: 3,
        behind: 1,
        committed_files: 5,
    });
    row.agents = vec![crate::agents::AgentSession {
        agent: crate::agents::Agent::Claude,
        title: Some("Fix the parser".into()),
        last_activity: Some(now - std::time::Duration::from_secs(30)),
    }];
    let cols = Columns::fit(&[&row]);
    let theme = Theme::default();

    let text = line_text(&row_line(&row, cols, now, true, &theme));
    assert!(text.starts_with("● agent-a"), "{text}");
    for part in [
        "claude/fix",
        "↑3 ↓1",
        " 5 ",
        " 2 ",
        "claude",
        "30s ago",
        "Fix the parser",
    ] {
        assert!(text.contains(part), "{part:?} missing in {text:?}");
    }
    // The header columns line up with the row columns.
    let header = header_line(cols);
    let column = |s: &str, needle: &str| s.find(needle).map(|i| s[..i].chars().count());
    assert_eq!(column(&header, "BRANCH"), column(&text, "claude/fix"));
    assert_eq!(column(&header, "TASK"), column(&text, "Fix the parser"));

    let later = now + std::time::Duration::from_secs(600);
    let text = line_text(&row_line(&row, cols, later, true, &theme));
    assert!(
        text.starts_with("○ "),
        "an old session is not active: {text}"
    );
    assert!(text.contains("10m ago"), "{text}");
}

#[test]
fn row_before_the_scan_shows_placeholders_and_no_marker() {
    let row = item("main", "main");
    let cols = Columns::fit(&[&row]);
    let text = line_text(&row_line(
        &row,
        cols,
        SystemTime::now(),
        false,
        &Theme::default(),
    ));
    assert!(text.starts_with("  main"), "{text}");
    assert!(text.contains('…'), "{text}");
}

#[test]
fn footer_names_the_path_base_and_other_agents() {
    let mut row = item("agent-a", "claude/fix");
    row.base = Some(crate::git::BaseStats {
        base_ref: "origin/main".into(),
        merge_base: "0123456789abcdef".into(),
        ahead: 0,
        behind: 0,
        committed_files: 0,
    });
    let session = |agent| crate::agents::AgentSession {
        agent,
        title: None,
        last_activity: None,
    };
    row.agents = vec![
        session(crate::agents::Agent::Claude),
        session(crate::agents::Agent::Aider),
    ];
    // The footer shows the path as the platform writes it (`\` on Windows).
    let path = row.worktree.path.display().to_string();
    let picker = crate::search::WorktreePicker::for_test(vec![row]);
    let footer = footer_line(&picker);
    assert!(footer.contains(&path), "{footer}");
    assert!(footer.contains("base origin/main @ 0123456"), "{footer}");
    assert!(footer.contains("also aider"), "{footer}");
}

#[test]
fn key_hint_matches_what_enter_does() {
    assert!(worktree_key_hint(WorktreeEnter::Review).starts_with(" Enter review vs base"));
    assert!(worktree_key_hint(WorktreeEnter::SwitchRoot).contains("Ctrl+R review vs base"));
    assert!(worktree_key_hint(WorktreeEnter::NewTab).starts_with(" Enter open tab"));
}

#[test]
fn agents_view_draws_with_its_own_title() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::app::App::new(
        dir.path().to_path_buf(),
        crate::config::Config::default(),
        None,
        None,
    )
    .unwrap();
    let mut picker = crate::search::WorktreePicker::for_test(vec![item("agent-a", "codex/x")]);
    picker.enter = WorktreeEnter::Review;
    app.overlays.worktree_picker = Some(picker);
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal
        .draw(|f| draw_worktree_picker(f, &mut app, f.area()))
        .unwrap();
    let screen: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(screen.contains(" Agents "));
    assert!(screen.contains("VS BASE"));
    assert!(screen.contains("agent-a"));
}
