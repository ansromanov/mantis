use super::*;

const CLAUDE: &str = concat!(
    r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-11-19T14:04:17.957Z","sessionId":"s1"}"#,
    "\n",
    r#"{"type":"user","isMeta":true,"cwd":"/work/wt-a","message":{"role":"user","content":"<local-command-caveat>ignore</local-command-caveat>"}}"#,
    "\n",
    r#"{"type":"assistant","cwd":"/work/wt-a","message":{"role":"assistant","content":[{"type":"text","text":"Hello user"}]}}"#,
    "\n",
    r#"{"type":"user","cwd":"/work/wt-a","gitBranch":"claude/x","sessionId":"s1","timestamp":"2026-11-19T14:04:18.153Z","message":{"role":"user","content":"Fix the \"parser\"\nand add tests"}}"#,
    "\n",
);

#[test]
fn claude_reads_cwd_and_first_real_prompt() {
    let parsed = parse_claude(CLAUDE);
    assert_eq!(parsed.cwd.as_deref(), Some("/work/wt-a"));
    assert_eq!(parsed.title.as_deref(), Some("Fix the \"parser\""));
}

#[test]
fn claude_prompt_from_text_parts_skips_tool_results() {
    let head = concat!(
        r#"{"type":"user","cwd":"/w","message":{"role":"user","content":[{"type":"tool_result","content":"x"}]}}"#,
        "\n",
        r#"{"type":"user","cwd":"/w","message":{"role":"user","content":[{"type":"image"},{"type":"text","text":"  Review the diff "}]}}"#,
        "\n",
    );
    assert_eq!(parse_claude(head).title.as_deref(), Some("Review the diff"));
}

#[test]
fn claude_custom_title_wins_over_the_prompt() {
    let head = format!(
        "{CLAUDE}{}\n",
        r#"{"type":"custom-title","customTitle":"Agents view","sessionId":"s1"}"#
    );
    assert_eq!(parse_claude(&head).title.as_deref(), Some("Agents view"));
}

#[test]
fn claude_tolerates_a_cut_off_last_line_and_garbage() {
    let head = format!("not json\n{CLAUDE}{{\"type\":\"user\",\"cwd\":\"/oth");
    let parsed = parse_claude(&head);
    assert_eq!(parsed.cwd.as_deref(), Some("/work/wt-a"));
    assert!(parsed.title.is_some());
    assert_eq!(parse_claude(""), ParsedSession::default());
}

#[test]
fn codex_reads_session_meta_and_user_message_event() {
    let head = concat!(
        r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"id":"abc","timestamp":"2026-01-01T00:00:00Z","cwd":"/work/wt-b","originator":"codex_cli_rs","cli_version":"0.50.0","instructions":null,"git":{"branch":"codex/x"}}}"#,
        "\n",
        r#"{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>cwd</environment_context>"}]}}"#,
        "\n",
        r#"{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"fallback prompt"}]}}"#,
        "\n",
        r#"{"timestamp":"t","type":"event_msg","payload":{"type":"user_message","message":"Port the CLI to clap\nthanks","images":[]}}"#,
        "\n",
    );
    let parsed = parse_codex(head).expect("codex session");
    assert_eq!(parsed.cwd.as_deref(), Some("/work/wt-b"));
    assert_eq!(parsed.title.as_deref(), Some("Port the CLI to clap"));
}

#[test]
fn codex_falls_back_to_a_response_item_prompt() {
    let head = concat!(
        r#"{"type":"session_meta","payload":{"cwd":"/w"}}"#,
        "\n",
        r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"do it"}]}}"#,
        "\n",
    );
    assert_eq!(parse_codex(head).unwrap().title.as_deref(), Some("do it"));
}

#[test]
fn codex_skips_files_without_session_meta() {
    // Legacy rollouts started with a bare `{id, timestamp, instructions}`.
    assert_eq!(
        parse_codex("{\"id\":\"x\",\"timestamp\":\"t\",\"instructions\":null}\n"),
        None
    );
    assert_eq!(
        parse_codex("{\"type\":\"session_meta\",\"payload\":{}}\n"),
        None
    );
    assert_eq!(parse_codex(""), None);
}

#[test]
fn opencode_reads_directory_title_and_update_time() {
    let text = r#"{"id":"ses_1","version":"0.3.0","projectID":"p","directory":"/work/wt-c","title":"Refactor loader","time":{"created":1700000000000,"updated":1700000123456}}"#;
    let parsed = parse_opencode(text).expect("opencode session");
    assert_eq!(parsed.cwd.as_deref(), Some("/work/wt-c"));
    assert_eq!(parsed.title.as_deref(), Some("Refactor loader"));
    assert_eq!(parsed.updated_ms, Some(1_700_000_123_456));
}

#[test]
fn opencode_skips_unknown_shapes() {
    assert_eq!(parse_opencode(r#"{"title":"no directory"}"#), None);
    assert_eq!(parse_opencode("[1,2]"), None);
    let minimal = parse_opencode(r#"{"directory":"/w"}"#).unwrap();
    assert_eq!(minimal.title, None);
    assert_eq!(minimal.updated_ms, None);
}

#[test]
fn aider_title_is_the_first_prompt_line() {
    let head = "\n# aider chat started at 2026-01-01 10:00:00\n\n> Aider v0.80\n\n#### add a  --verbose flag\n\nSure.\n\n#### second\n";
    assert_eq!(parse_aider(head).as_deref(), Some("add a --verbose flag"));
    assert_eq!(parse_aider("# aider chat started\n"), None);
}

#[test]
fn last_cwd_takes_the_newest_record() {
    let text = "{\"cwd\":\"/repo\"}\n{\"type\":\"x\"}\n{\"cwd\":\"/repo/.claude/worktrees/a\"}\nnot json\n";
    assert_eq!(last_cwd(text).as_deref(), Some("/repo/.claude/worktrees/a"));
    assert_eq!(last_cwd("{\"type\":\"x\"}\n"), None);
}

#[test]
fn subagent_description_is_one_line() {
    assert_eq!(
        subagent_description(r#"{"description":"Fix the parser\nmore","agentType":"x"}"#)
            .as_deref(),
        Some("Fix the parser")
    );
    assert_eq!(subagent_description(r#"{"agentType":"x"}"#), None);
    assert_eq!(subagent_description("garbage"), None);
}
