//! Worktree switcher / agents view popup rendering.
//!
//! Each git worktree is one fuzzy-filterable row with aligned columns: an
//! activity marker (`●` while an agent session wrote in the last two minutes,
//! `○` for an older session), the worktree name, its branch, ahead/behind
//! against the default branch, files committed on the branch since the
//! merge-base, uncommitted files, the detected agent(s), the last activity and
//! the session title. A footer details the selected worktree; the status bar
//! lists the keys (`worktree_key_hint`). Columns show `…` until the background scan reports. Rendering records
//! the list rectangle and scroll offset on `App`, so the shared mouse picker
//! handler uses the same one-row-per-item geometry as the keyboard UI.

use std::time::SystemTime;

use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};

use super::util::centered_rect;
use crate::app::App;
use crate::git::WorktreeItem;
use crate::search::{WorktreeEnter, WorktreePicker};
use crate::text_width::{char_width, str_width};
use crate::theme::Theme;

/// Widths of the variable columns, sized to the widest visible value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Columns {
    name: usize,
    branch: usize,
    agent: usize,
}

const NAME_MAX: usize = 36;
const BRANCH_MAX: usize = 32;
const AGENT_MAX: usize = 16;
const BASE_W: usize = 9;
const COUNT_W: usize = 6;
const AGE_W: usize = 9;

impl Columns {
    pub(crate) fn fit(items: &[&WorktreeItem]) -> Self {
        let mut cols = Columns {
            name: "WORKTREE".len(),
            branch: "BRANCH".len(),
            agent: "AGENT".len(),
        };
        for item in items {
            cols.name = cols.name.max(str_width(&item.name()));
            cols.branch = cols.branch.max(str_width(branch(item)));
            cols.agent = cols.agent.max(str_width(&agent_labels(item)));
        }
        cols.name = cols.name.min(NAME_MAX);
        cols.branch = cols.branch.min(BRANCH_MAX);
        cols.agent = cols.agent.min(AGENT_MAX);
        cols
    }
}

fn branch(item: &WorktreeItem) -> &str {
    item.worktree.branch.as_deref().unwrap_or("detached")
}

fn agent_labels(item: &WorktreeItem) -> String {
    let labels: Vec<&str> = item.agents.iter().map(|s| s.agent.label()).collect();
    labels.join("+")
}

/// Pads or cuts `text` to exactly `width` display columns (cut text ends `…`).
pub(crate) fn fit(text: &str, width: usize) -> String {
    let mut out = String::with_capacity(width + 2);
    let mut used = str_width(text);
    if used <= width {
        out.push_str(text);
    } else {
        used = 0;
        for c in text.chars() {
            let w = char_width(c);
            if used + w + 1 > width {
                break;
            }
            out.push(c);
            used += w;
        }
        out.push('…');
        used += 1;
    }
    out.extend(std::iter::repeat_n(' ', width.saturating_sub(used)));
    out
}

/// The column headings, aligned with `row_line`.
pub(crate) fn header_line(cols: Columns) -> String {
    format!(
        "  {} {} {} {} {} {} {} TASK",
        fit("WORKTREE", cols.name),
        fit("BRANCH", cols.branch),
        fit("VS BASE", BASE_W),
        fit("COMMIT", COUNT_W),
        fit("DIRTY", COUNT_W),
        fit("AGENT", cols.agent),
        fit("LAST", AGE_W),
    )
}

/// One worktree row. `scanned` is false until the background scan reported,
/// which shows `…` in the computed columns.
pub(crate) fn row_line(
    item: &WorktreeItem,
    cols: Columns,
    now: SystemTime,
    scanned: bool,
    theme: &Theme,
) -> Line<'static> {
    let dim = Style::default().fg(theme.dim);
    let primary = item.agents.first();
    let marker = if item.agents.iter().any(|s| s.is_active(now)) {
        Span::styled("● ", Style::default().fg(theme.git_clean))
    } else if primary.is_some_and(|s| s.last_activity.is_some()) {
        Span::styled("○ ", dim)
    } else {
        Span::raw("  ")
    };
    let pending = |text: String| if scanned { text } else { "…".to_string() };
    let (vs_base, committed) = match &item.base {
        Some(base) => (
            format!("↑{} ↓{}", base.ahead, base.behind),
            base.committed_files.to_string(),
        ),
        None => ("-".to_string(), "-".to_string()),
    };
    let mut flags = String::new();
    if item.worktree.locked {
        flags.push_str(" locked");
    }
    if item.worktree.prunable {
        flags.push_str(" prunable");
    }
    let dirty_style = if item.changed > 0 {
        Style::default().fg(theme.git_dirty)
    } else {
        Style::default()
    };
    let age = primary
        .and_then(|s| s.age_label(now))
        .unwrap_or_else(|| "-".to_string());
    let title = primary.and_then(|s| s.title.clone()).unwrap_or_default();
    Line::from(vec![
        marker,
        Span::styled(
            format!("{} ", fit(&item.name(), cols.name)),
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{} ", fit(branch(item), cols.branch)),
            Style::default().fg(theme.accent_alt),
        ),
        Span::raw(format!("{} ", fit(&pending(vs_base), BASE_W))),
        Span::raw(format!("{} ", fit(&pending(committed), COUNT_W))),
        Span::styled(
            format!("{} ", fit(&pending(item.changed.to_string()), COUNT_W)),
            dirty_style,
        ),
        Span::styled(
            format!("{} ", fit(&agent_labels(item), cols.agent)),
            Style::default().fg(theme.accent),
        ),
        Span::styled(format!("{} ", fit(&age, AGE_W)), dim),
        Span::raw(title),
        Span::styled(flags, dim),
    ])
}

/// The status-bar key hint while the picker is open, by what Enter does.
pub(crate) fn worktree_key_hint(enter: WorktreeEnter) -> &'static str {
    match enter {
        WorktreeEnter::SwitchRoot => {
            " Enter switch root  Ctrl+Enter open tab  Ctrl+R review vs base  Esc cancel"
        }
        WorktreeEnter::NewTab => " Enter open tab  Ctrl+R review vs base  Esc cancel",
        WorktreeEnter::Review => " Enter review vs base  Ctrl+Enter open tab  Esc cancel",
    }
}

/// The footer: the selected worktree's path, its base and further agents.
pub(crate) fn footer_line(picker: &WorktreePicker) -> String {
    let Some(item) = picker.selected_item() else {
        return String::new();
    };
    let mut text = item.worktree.path.display().to_string();
    if let Some(base) = &item.base {
        let short: String = base.merge_base.chars().take(7).collect();
        text.push_str(&format!("  ·  base {} @ {short}", base.base_ref));
    }
    for session in item.agents.iter().skip(1) {
        text.push_str(&format!("  ·  also {}", session.agent.label()));
    }
    text
}

pub(crate) fn draw_worktree_picker(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(picker) = app.overlays.worktree_picker.as_ref() else {
        return;
    };
    let popup = centered_rect(90, 70, area);
    f.render_widget(Clear, popup);
    let title = match picker.enter {
        WorktreeEnter::Review => " Agents ",
        _ => " Worktrees ",
    };
    let dim = Style::default().fg(app.theme.dim);
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .style(Style::default().bg(app.theme.background))
        .border_style(Style::default().fg(app.theme.accent_alt));
    let inner = block.inner(popup);
    f.render_widget(block, popup);
    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(inner);
    let scanned = !picker.scanning();
    let mut heading = vec![
        Span::styled(
            "Worktree",
            Style::default()
                .fg(app.theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            "  {}/{}",
            picker.selected.saturating_add(1),
            picker.filtered.len()
        )),
    ];
    if !scanned {
        heading.push(Span::styled("  scanning…", dim));
    }
    f.render_widget(Paragraph::new(Line::from(heading)), parts[0]);
    f.render_widget(Paragraph::new(format!("> {}█", picker.query)), parts[1]);
    let visible: Vec<&WorktreeItem> = picker
        .filtered
        .iter()
        .filter_map(|&i| picker.items.get(i))
        .collect();
    let cols = Columns::fit(&visible);
    f.render_widget(Paragraph::new(header_line(cols)).style(dim), parts[2]);
    f.render_widget(
        Paragraph::new("-".repeat(inner.width as usize)).style(dim),
        parts[3],
    );
    let now = SystemTime::now();
    let items = visible
        .iter()
        .map(|item| ListItem::new(row_line(item, cols, now, scanned, &app.theme)))
        .collect::<Vec<_>>();
    let list =
        List::new(items).highlight_style(app.theme.selection_style().add_modifier(Modifier::BOLD));
    let mut state = ListState::default();
    if !picker.filtered.is_empty() {
        state.select(Some(picker.selected));
    }
    f.render_stateful_widget(list, parts[4], &mut state);
    f.render_widget(Paragraph::new(footer_line(picker)).style(dim), parts[5]);
    app.geo.worktree_picker_area = parts[4];
    app.geo.worktree_picker_offset = state.offset();
}

#[cfg(test)]
#[path = "worktree_test.rs"]
mod tests;
