use std::fs;
use std::time::{Duration, SystemTime};

use super::*;

fn write_aged(path: &Path, text: &str, age: Duration) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - age).unwrap();
}

fn claude_line(cwd: &Path, prompt: &str) -> String {
    format!(
        "{{\"type\":\"user\",\"cwd\":{},\"message\":{{\"role\":\"user\",\"content\":{}}}}}\n",
        serde_json::to_string(&cwd.to_string_lossy()).unwrap(),
        serde_json::to_string(prompt).unwrap()
    )
}

struct Fixture {
    _tmp: tempfile::TempDir,
    store: PathBuf,
    wt_a: PathBuf,
    wt_b: PathBuf,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let wt_a = base.join("repo");
    let wt_b = base.join("repo.wt").join("agent-b");
    fs::create_dir_all(&wt_a).unwrap();
    fs::create_dir_all(wt_b.join("src")).unwrap();
    Fixture {
        store: base.join("store"),
        _tmp: tmp,
        wt_a,
        wt_b,
    }
}

fn worktrees(f: &Fixture) -> Vec<(PathBuf, Option<String>)> {
    vec![
        (f.wt_a.clone(), Some("main".to_string())),
        (f.wt_b.clone(), Some("claude/agent-b".to_string())),
    ]
}

#[test]
fn claude_sessions_are_matched_by_encoded_project_dir_and_cwd() {
    let f = fixture();
    let projects = f.store.join("claude/projects");
    let dir_b = projects.join(claude_project_dir_name(&f.wt_b));
    write_aged(
        &dir_b.join("old.jsonl"),
        &claude_line(&f.wt_b, "old task"),
        Duration::from_secs(3600),
    );
    write_aged(
        &dir_b.join("new.jsonl"),
        &claude_line(&f.wt_b, "new task"),
        Duration::from_secs(10),
    );
    // Started in a subdirectory of worktree B.
    let sub = f.wt_b.join("src");
    write_aged(
        &projects.join(claude_project_dir_name(&sub)).join("s.jsonl"),
        &claude_line(&sub, "sub task"),
        Duration::from_secs(7200),
    );
    // A project dir unrelated to any worktree is never read.
    write_aged(
        &projects.join("-elsewhere").join("x.jsonl"),
        &claude_line(Path::new("/elsewhere"), "nope"),
        Duration::from_secs(1),
    );
    let homes = AgentHomes {
        claude_projects: Some(projects),
        ..AgentHomes::default()
    };

    let found = detect(&worktrees(&f), &homes);
    assert!(found[0].is_empty(), "{:?}", found[0]);
    assert_eq!(
        found[1].len(),
        1,
        "newest session per agent: {:?}",
        found[1]
    );
    assert_eq!(found[1][0].agent, Agent::Claude);
    assert_eq!(found[1][0].title.as_deref(), Some("new task"));
    assert!(found[1][0].is_active(SystemTime::now()));
}

#[test]
fn claude_session_without_cwd_uses_its_exact_project_dir() {
    let f = fixture();
    let projects = f.store.join("projects");
    let line = "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hi\"}}\n";
    write_aged(
        &projects
            .join(claude_project_dir_name(&f.wt_a))
            .join("s.jsonl"),
        line,
        Duration::from_secs(600),
    );
    let homes = AgentHomes {
        claude_projects: Some(projects),
        ..AgentHomes::default()
    };
    let found = detect(&worktrees(&f), &homes);
    assert_eq!(found[0].len(), 1);
    assert_eq!(found[0][0].title.as_deref(), Some("hi"));
    assert!(!found[0][0].is_active(SystemTime::now()));
}

#[test]
fn codex_rollouts_are_matched_by_session_meta_cwd() {
    let f = fixture();
    let sessions = f.store.join("codex/sessions");
    let meta = format!(
        "{{\"type\":\"session_meta\",\"payload\":{{\"cwd\":{}}}}}\n{}\n",
        serde_json::to_string(&f.wt_a.to_string_lossy()).unwrap(),
        r#"{"type":"event_msg","payload":{"type":"user_message","message":"codex task"}}"#
    );
    write_aged(
        &sessions.join("2026/11/30/rollout-2026-11-30T10-00-00-x.jsonl"),
        &meta,
        Duration::from_secs(90),
    );
    write_aged(
        &sessions.join("2026/11/30/notes.jsonl"),
        &meta,
        Duration::from_secs(1),
    );
    let homes = AgentHomes {
        codex_sessions: Some(sessions),
        ..AgentHomes::default()
    };
    let found = detect(&worktrees(&f), &homes);
    assert_eq!(found[0].len(), 1);
    assert_eq!(found[0][0].agent, Agent::Codex);
    assert_eq!(found[0][0].title.as_deref(), Some("codex task"));
}

#[test]
fn opencode_sessions_use_their_recorded_update_time() {
    let f = fixture();
    let sessions = f.store.join("opencode/storage/session");
    let text = format!(
        "{{\"directory\":{},\"title\":\"oc task\",\"time\":{{\"updated\":1000}}}}",
        serde_json::to_string(&f.wt_b.to_string_lossy()).unwrap()
    );
    write_aged(
        &sessions.join("proj1").join("ses_1.json"),
        &text,
        Duration::from_secs(1),
    );
    let homes = AgentHomes {
        opencode_sessions: Some(sessions),
        ..AgentHomes::default()
    };
    let found = detect(&worktrees(&f), &homes);
    let oc = found[1]
        .iter()
        .find(|s| s.agent == Agent::Opencode)
        .expect("opencode session");
    assert_eq!(oc.title.as_deref(), Some("oc task"));
    assert_eq!(
        oc.last_activity,
        Some(SystemTime::UNIX_EPOCH + Duration::from_millis(1000))
    );
}

#[test]
fn aider_history_and_branch_hints_need_no_session_store() {
    let f = fixture();
    write_aged(
        &f.wt_a.join(".aider.chat.history.md"),
        "# aider chat started at x\n\n#### tidy the readme\n",
        Duration::from_secs(30),
    );
    let found = detect(&worktrees(&f), &AgentHomes::default());
    assert_eq!(found[0].len(), 1);
    assert_eq!(found[0][0].agent, Agent::Aider);
    assert_eq!(found[0][0].title.as_deref(), Some("tidy the readme"));
    assert!(found[0][0].is_active(SystemTime::now()));
    assert_eq!(
        found[1],
        vec![AgentSession {
            agent: Agent::Claude,
            title: None,
            last_activity: None,
        }]
    );
}

#[test]
fn missing_stores_detect_nothing() {
    let f = fixture();
    let homes = AgentHomes {
        claude_projects: Some(f.store.join("nope")),
        codex_sessions: Some(f.store.join("nope")),
        opencode_sessions: Some(f.store.join("nope")),
    };
    let wts = vec![(f.wt_a.clone(), None)];
    assert_eq!(detect(&wts, &homes), vec![Vec::new()]);
}

#[test]
fn read_head_stops_at_the_byte_limit_on_a_char_boundary() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("big.jsonl");
    let mut text = "a".repeat(HEAD_BYTES - 1);
    text.push('é');
    text.push_str("tail");
    fs::write(&path, text).unwrap();
    let head = read_head(&path).unwrap();
    assert_eq!(head.len(), HEAD_BYTES - 1);
}

#[test]
fn from_env_reads_nothing_under_the_test_harness() {
    let homes = AgentHomes::from_env();
    assert!(homes.claude_projects.is_none());
    assert!(homes.codex_sessions.is_none());
    assert!(homes.opencode_sessions.is_none());
}

#[test]
fn claude_subagents_are_found_in_their_worktree_with_their_description() {
    let f = fixture();
    let projects = f.store.join("claude/projects");
    // The parent session runs in the main worktree; its subagent was launched
    // into worktree B and is stored under the parent's project directory.
    let session = projects.join(claude_project_dir_name(&f.wt_a));
    write_aged(
        &session.join("parent.jsonl"),
        &claude_line(&f.wt_a, "coordinate the work"),
        Duration::from_secs(600),
    );
    let subagents = session.join("parent").join("subagents");
    write_aged(
        &subagents.join("agent-1.jsonl"),
        &claude_line(&f.wt_b, "a very long brief the user never typed"),
        Duration::from_secs(5),
    );
    write_aged(
        &subagents.join("agent-1.meta.json"),
        r#"{"agentType":"general-purpose","description":"Fix the parser"}"#,
        Duration::from_secs(5),
    );
    let homes = AgentHomes {
        claude_projects: Some(projects),
        ..AgentHomes::default()
    };
    let found = detect(&worktrees(&f), &homes);
    assert_eq!(found[0][0].title.as_deref(), Some("coordinate the work"));
    assert_eq!(found[1][0].agent, Agent::Claude);
    assert_eq!(found[1][0].title.as_deref(), Some("Fix the parser"));
}

#[test]
fn a_claude_session_that_moved_into_a_worktree_belongs_to_it() {
    let f = fixture();
    let projects = f.store.join("claude/projects");
    let text = format!(
        "{}{}",
        claude_line(&f.wt_a, "set up a worktree and fix it"),
        claude_line(&f.wt_b, "follow-up")
    );
    write_aged(
        &projects
            .join(claude_project_dir_name(&f.wt_a))
            .join("s.jsonl"),
        &text,
        Duration::from_secs(5),
    );
    let homes = AgentHomes {
        claude_projects: Some(projects),
        ..AgentHomes::default()
    };
    let found = detect(&worktrees(&f), &homes);
    assert!(
        found[0].iter().all(|s| s.agent != Agent::Claude),
        "{found:?}"
    );
    assert_eq!(found[1][0].agent, Agent::Claude);
    assert_eq!(
        found[1][0].title.as_deref(),
        Some("set up a worktree and fix it")
    );
}

#[test]
fn the_tail_starts_at_a_line_boundary() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("big.jsonl");
    let filler = "x".repeat(HEAD_BYTES);
    fs::write(
        &path,
        format!("{{\"cwd\":\"/first\",\"pad\":\"{filler}\"}}\n{{\"cwd\":\"/last\"}}\n"),
    )
    .unwrap();
    let tail = read_tail(&path).unwrap();
    assert_eq!(tail, "{\"cwd\":\"/last\"}\n");
}

#[test]
fn a_tail_without_a_line_boundary_is_kept_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("one-line.jsonl");
    fs::write(&path, "y".repeat(HEAD_BYTES + 10)).unwrap();
    assert_eq!(read_tail(&path).unwrap().len(), HEAD_BYTES);
}

#[test]
fn a_tail_cut_inside_a_character_drops_it() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("partial.jsonl");
    let mut bytes = b"{\"cwd\":\"/a\"}\n".to_vec();
    bytes.extend_from_slice(&"é".as_bytes()[..1]);
    fs::write(&path, bytes).unwrap();
    assert_eq!(read_tail(&path).unwrap(), "{\"cwd\":\"/a\"}\n");
}
