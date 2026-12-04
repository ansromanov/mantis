//! Parsers for each agent's session records.
//!
//! Every parser takes the *head* of a session file (at most `HEAD_BYTES`, so a
//! last line may be cut off) and returns what the agents view needs: the
//! session's working directory and title. Records are deserialised into small
//! borrowed structs that name only the wanted fields, and a line is parsed only
//! when a cheap substring test says it can hold one, so multi-kilobyte
//! assistant records are skipped without building a JSON tree. Anything that
//! does not match the expected shape is ignored.
//!
//! Formats:
//! - Claude Code: JSON lines; records carry `cwd`, user prompts are
//!   `{"type":"user","message":{"role":"user","content": <string | parts>}}`,
//!   and a renamed session has a `{"type":"custom-title","customTitle":..}`.
//! - Codex CLI: JSON lines; the first is
//!   `{"type":"session_meta","payload":{"cwd":..}}`, prompts are
//!   `{"type":"event_msg","payload":{"type":"user_message","message":..}}`
//!   (or `response_item` user messages with `input_text` parts).
//! - opencode: one JSON object per session with `directory`, `title` and
//!   `time.updated` (milliseconds since the epoch).
//! - Aider: `.aider.chat.history.md`; each prompt is a `#### ` line.

use std::borrow::Cow;

use serde::Deserialize;

use super::one_line;

/// What a session file says about itself.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ParsedSession {
    /// Working directory the session ran in.
    pub cwd: Option<String>,
    /// Session title or first prompt, on one line.
    pub title: Option<String>,
    /// Last update in milliseconds since the Unix epoch, when recorded.
    pub updated_ms: Option<u64>,
}

#[derive(Deserialize)]
struct CwdRecord<'a> {
    #[serde(borrow)]
    cwd: Option<Cow<'a, str>>,
}

#[derive(Deserialize)]
struct TypedRecord<'a> {
    #[serde(rename = "type", borrow)]
    kind: Option<Cow<'a, str>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Content<'a> {
    #[serde(borrow)]
    Text(Cow<'a, str>),
    #[serde(borrow)]
    Parts(Vec<Part<'a>>),
}

#[derive(Deserialize)]
struct Part<'a> {
    #[serde(rename = "type", borrow)]
    kind: Option<Cow<'a, str>>,
    #[serde(borrow)]
    text: Option<Cow<'a, str>>,
}

#[derive(Deserialize)]
struct Message<'a> {
    #[serde(borrow)]
    role: Option<Cow<'a, str>>,
    #[serde(borrow)]
    content: Option<Content<'a>>,
}

#[derive(Deserialize)]
struct ClaudeUser<'a> {
    #[serde(rename = "isMeta")]
    is_meta: Option<bool>,
    #[serde(borrow)]
    message: Option<Message<'a>>,
}

#[derive(Deserialize)]
struct ClaudeTitle<'a> {
    #[serde(rename = "customTitle", borrow)]
    custom_title: Option<Cow<'a, str>>,
}

/// The non-blank lines of a head. A line cut off by the head limit is not
/// valid JSON, so the record parsers skip it like any other unknown line.
fn complete_lines(head: &str) -> impl DoubleEndedIterator<Item = &str> {
    head.lines().map(str::trim).filter(|l| !l.is_empty())
}

/// A prompt worth showing: not empty and not a wrapper the tool injected
/// (`<command-name>`, `<environment_context>`, ...).
fn prompt_title(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('<') {
        return None;
    }
    one_line(trimmed)
}

/// First user-typed text in a message's content.
fn content_title(content: &Content<'_>, part_kind: &str) -> Option<String> {
    match content {
        Content::Text(text) => prompt_title(text),
        Content::Parts(parts) => parts
            .iter()
            .filter(|p| p.kind.as_deref() == Some(part_kind))
            .find_map(|p| p.text.as_deref().and_then(prompt_title)),
    }
}

/// Parses the head of a Claude Code `<session>.jsonl`.
/// The last `cwd` recorded in `text` (JSON lines, newest last). Claude Code
/// writes the working directory on every record, so a session that moved into
/// a worktree (`EnterWorktree`, `cd`) is found where it is now, not where it
/// started.
pub fn last_cwd(text: &str) -> Option<String> {
    complete_lines(text)
        .rev()
        .filter(|line| line.contains("\"cwd\""))
        .find_map(|line| match serde_json::from_str(line) {
            Ok(CwdRecord { cwd: Some(cwd) }) => Some(cwd.into_owned()),
            _ => None,
        })
}

/// The `description` a Claude Code subagent was launched with, from its
/// `agent-<id>.meta.json`.
pub fn subagent_description(meta: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Meta<'a> {
        #[serde(borrow)]
        description: Option<Cow<'a, str>>,
    }
    let meta: Meta = serde_json::from_str(meta).ok()?;
    one_line(&meta.description?)
}

pub fn parse_claude(head: &str) -> ParsedSession {
    let mut parsed = ParsedSession::default();
    let mut custom_title = None;
    for line in complete_lines(head) {
        if parsed.cwd.is_none() && line.contains("\"cwd\"") {
            if let Ok(CwdRecord { cwd: Some(cwd) }) = serde_json::from_str(line) {
                parsed.cwd = Some(cwd.into_owned());
            }
        }
        if custom_title.is_none() && line.contains("\"customTitle\"") {
            if let Ok(ClaudeTitle {
                custom_title: Some(title),
            }) = serde_json::from_str(line)
            {
                custom_title = one_line(&title);
            }
        }
        if parsed.title.is_none() && line.contains("\"user\"") {
            parsed.title = claude_prompt(line);
        }
        if parsed.cwd.is_some() && parsed.title.is_some() && custom_title.is_some() {
            break;
        }
    }
    if custom_title.is_some() {
        parsed.title = custom_title;
    }
    parsed
}

fn claude_prompt(line: &str) -> Option<String> {
    let kind: TypedRecord = serde_json::from_str(line).ok()?;
    if kind.kind.as_deref() != Some("user") {
        return None;
    }
    let record: ClaudeUser = serde_json::from_str(line).ok()?;
    if record.is_meta == Some(true) {
        return None;
    }
    let message = record.message?;
    if message.role.as_deref() != Some("user") {
        return None;
    }
    content_title(message.content.as_ref()?, "text")
}

#[derive(Deserialize)]
struct CodexLine<'a> {
    #[serde(rename = "type", borrow)]
    kind: Option<Cow<'a, str>>,
    #[serde(borrow)]
    payload: Option<CodexPayload<'a>>,
}

#[derive(Deserialize)]
struct CodexPayload<'a> {
    #[serde(rename = "type", borrow)]
    kind: Option<Cow<'a, str>>,
    #[serde(borrow)]
    cwd: Option<Cow<'a, str>>,
    #[serde(borrow)]
    message: Option<Cow<'a, str>>,
    #[serde(borrow)]
    role: Option<Cow<'a, str>>,
    #[serde(borrow)]
    content: Option<Content<'a>>,
}

/// Parses the head of a Codex CLI `rollout-*.jsonl`. `None` unless the first
/// record is a `session_meta` carrying a `cwd`.
pub fn parse_codex(head: &str) -> Option<ParsedSession> {
    let mut lines = complete_lines(head);
    let meta: CodexLine = serde_json::from_str(lines.next()?).ok()?;
    if meta.kind.as_deref() != Some("session_meta") {
        return None;
    }
    let cwd = meta.payload?.cwd?.into_owned();
    let mut fallback = None;
    let mut title = None;
    for line in lines {
        if line.contains("\"user_message\"") {
            if let Ok(CodexLine {
                payload: Some(payload),
                ..
            }) = serde_json::from_str(line)
            {
                if payload.kind.as_deref() == Some("user_message") {
                    title = payload.message.as_deref().and_then(prompt_title);
                    if title.is_some() {
                        break;
                    }
                }
            }
        } else if fallback.is_none() && line.contains("\"user\"") {
            fallback = codex_response_prompt(line);
        }
    }
    Some(ParsedSession {
        cwd: Some(cwd),
        title: title.or(fallback),
        updated_ms: None,
    })
}

fn codex_response_prompt(line: &str) -> Option<String> {
    let record: CodexLine = serde_json::from_str(line).ok()?;
    if record.kind.as_deref() != Some("response_item") {
        return None;
    }
    let payload = record.payload?;
    if payload.kind.as_deref() != Some("message") || payload.role.as_deref() != Some("user") {
        return None;
    }
    content_title(payload.content.as_ref()?, "input_text")
}

#[derive(Deserialize)]
struct OpencodeSession<'a> {
    #[serde(borrow)]
    directory: Option<Cow<'a, str>>,
    #[serde(borrow)]
    title: Option<Cow<'a, str>>,
    time: Option<OpencodeTime>,
}

#[derive(Deserialize)]
struct OpencodeTime {
    updated: Option<u64>,
}

/// Parses an opencode session JSON file. `None` unless it names a `directory`.
pub fn parse_opencode(text: &str) -> Option<ParsedSession> {
    let session: OpencodeSession = serde_json::from_str(text).ok()?;
    Some(ParsedSession {
        cwd: Some(session.directory?.into_owned()),
        title: session.title.as_deref().and_then(one_line),
        updated_ms: session.time.and_then(|t| t.updated),
    })
}

/// The first prompt (`#### ` line) of an Aider chat history.
pub fn parse_aider(head: &str) -> Option<String> {
    head.lines()
        .find_map(|line| line.strip_prefix("#### "))
        .and_then(one_line)
}

#[cfg(test)]
#[path = "parsers_test.rs"]
mod tests;
