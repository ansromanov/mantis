//! Status-bar rendering: the bottom row (or two) of the UI.
//!
//! `draw_statusbar` renders the bottom row or rows of the screen. When an
//! overlay is active it shows that overlay's key hints; otherwise it summarizes
//! the focused panel, file path, git state, position, symbol scope, diagnostics,
//! and active modes. Colors come from the active theme, with per-segment overrides from
//! `[statusbar.colors]`. It is a read-only projection of `App` and is drawn
//! last so it reflects the final per-frame state. `hit_test` maps clicks to
//! actionable segments, while `segment_at` returns visible text for the
//! status-bar context menu.
//!
//! On narrow terminals the bar elides low-priority segments so it never
//! overflows `area.width`. Status messages (`P_META`) are dropped
//! first, then fold stats, badges, and file info (`P_INFO`), then git info;
//! error indicators and the version string are
//! always shown. When `[statusbar] height = 2`, the left-aligned segments fill
//! the top row and right-aligned segments the bottom row instead of sharing a
//! single row, so narrow terminals spread segments rather than dropping them;
//! elision still applies per row. Segments are joined by the configured
//! `separator` (default: a single space, reproducing the historical bytes
//! exactly). Keybinding hints are no longer rendered — the `?` help overlay
//! and the command palette are the discovery surfaces for bindings.

use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::app::{App, Focus};
use crate::git::{GitHead, GitRepoInfo};

pub(super) mod fit;
use self::fit::{
    fit_two_row_with_ranges, fit_two_sided_with_ranges, P_ERR, P_GIT, P_INFO, P_META, P_VER,
};

/// Named segment identifiers for status-bar alignment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StatusSegment {
    Badges,
    /// The `[git mode]` badge; part of the `badges` group.
    GitModeBadge,
    /// The `[diff: …]` badge in a git-mode diff; part of the `badges` group.
    DiffModeBadge,
    /// The `[sxs]` / `[unified]` badge in a git-mode diff; part of the
    /// `badges` group.
    DiffLayoutBadge,
    Worktrees,
    Scroll,
    Lnum,
    Type,
    JsonPath,
    Scope,
    FileInfo,
    Git,
    Errors,
    Folds,
    K8s,
    Diagnostics,
    DiagnosticMessage,
    Message,
    Version,
    Update,
}

/// Rendered horizontal bounds and screen row for an actionable status segment.
pub(crate) type StatusbarHit = (StatusSegment, u16, u16, u16);

impl StatusSegment {
    pub(crate) fn id_str(&self) -> &str {
        match self {
            StatusSegment::Badges
            | StatusSegment::GitModeBadge
            | StatusSegment::DiffModeBadge
            | StatusSegment::DiffLayoutBadge => "badges",
            StatusSegment::Worktrees => "worktrees",
            StatusSegment::Scroll => "scroll",
            StatusSegment::Lnum => "lnum",
            StatusSegment::Type => "type",
            StatusSegment::JsonPath => "jsonpath",
            StatusSegment::Scope => "scope",
            StatusSegment::FileInfo => "fileinfo",
            StatusSegment::Git => "git",
            StatusSegment::Errors => "errors",
            StatusSegment::Folds => "folds",
            StatusSegment::K8s => "k8s",
            StatusSegment::Diagnostics | StatusSegment::DiagnosticMessage => "diagnostics",
            StatusSegment::Message => "message",
            StatusSegment::Version => "version",
            StatusSegment::Update => "update",
        }
    }

    /// Returns which side this segment belongs to in **default** mode
    /// (both `left` and `right` are `None`). Explicit mode uses `split_sides`
    /// directly and never calls this.
    fn side(&self) -> StatusSide {
        if [
            "lnum", "type", "jsonpath", "scope", "git", "version", "update",
        ]
        .contains(&self.id_str())
        {
            StatusSide::Right
        } else {
            StatusSide::Left
        }
    }

    /// Existing palette action id activated by clicking this segment.
    pub(crate) fn action_id(&self) -> Option<&'static str> {
        match self {
            StatusSegment::Git => Some("compare_against"),
            StatusSegment::Worktrees => Some("worktree_picker"),
            StatusSegment::Lnum => Some("goto_line"),
            StatusSegment::Scope => Some("symbol_outline"),
            StatusSegment::Diagnostics | StatusSegment::DiagnosticMessage => {
                Some("diagnostics_picker")
            }
            StatusSegment::Type => Some("theme_picker"),
            StatusSegment::Folds => Some("fold_all"),
            StatusSegment::Update => Some("show_about"),
            StatusSegment::FileInfo => Some("copy_path"),
            StatusSegment::GitModeBadge => Some("git_mode_toggle"),
            StatusSegment::DiffModeBadge => Some("toggle_diff_staged"),
            StatusSegment::DiffLayoutBadge => Some("toggle_diff_side_by_side"),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StatusSide {
    Left,
    Right,
}

pub(super) fn draw_statusbar(f: &mut Frame, app: &App, area: Rect) -> Vec<StatusbarHit> {
    let theme = &app.theme;
    let base = if theme.is_monochrome() {
        Style::default().add_modifier(Modifier::REVERSED)
    } else {
        Style::default().bg(theme.selection_bg).fg(theme.text)
    };

    let palette_route = app.command_palette.as_ref().map(|p| p.route());
    let (lines, segments) = if palette_route == Some(crate::command_palette::PaletteRoute::GotoLine)
    {
        (
            vec![overlay_line(
                " type line number  Enter jump  Esc cancel  +N forward  -N back",
                base,
                area.width,
            )],
            Vec::new(),
        )
    } else if let Some(picker) = &app.worktree_picker {
        let hint = if picker.open_in_new_tab {
            " Enter open tab  Esc cancel"
        } else {
            " Enter switch root  Ctrl+Enter open tab  Esc cancel"
        };
        (vec![overlay_line(hint, base, area.width)], Vec::new())
    } else if app.theme_picker.is_some() {
        (
            vec![overlay_line(
                " \u{2191}\u{2193} navigate  type to filter  Enter apply theme  Esc cancel",
                base,
                area.width,
            )],
            Vec::new(),
        )
    } else if app.history.is_some() {
        (
            vec![overlay_line(
                " \u{2191}\u{2193} navigate  type to filter  Enter show diff  Esc cancel",
                base,
                area.width,
            )],
            Vec::new(),
        )
    } else if palette_route == Some(crate::command_palette::PaletteRoute::Files) {
        (
            vec![overlay_line(
                " \u{2191}\u{2193} navigate  Enter open  Tab search contents  Esc close",
                base,
                area.width,
            )],
            Vec::new(),
        )
    } else if palette_route == Some(crate::command_palette::PaletteRoute::Content) {
        (
            vec![overlay_line(
                " \u{2191}\u{2193} navigate  Enter open  Tab file names  Ctrl+R regex  Ctrl+A case  Ctrl+W word  Esc close",
                base,
                area.width,
            )],
            Vec::new(),
        )
    } else {
        build_normal_lines(app, base, area.width)
    };

    f.render_widget(Paragraph::new(lines).style(base), area);
    segments
        .into_iter()
        .filter(|(segment, _, _, _)| segment.action_id().is_some())
        .map(|(segment, start, end, row)| {
            (
                segment,
                area.x.saturating_add(start),
                area.x.saturating_add(end),
                area.y.saturating_add(row),
            )
        })
        .collect()
}

/// Returns the segment under a click using geometry generated with the line.
pub(crate) fn hit_test(app: &App, column: u16, row: u16) -> Option<StatusSegment> {
    if row < app.geo.statusbar_area.y
        || row >= app.geo.statusbar_area.bottom()
        || column < app.geo.statusbar_area.x
        || column >= app.geo.statusbar_area.right()
    {
        return None;
    }
    app.geo
        .statusbar_segments
        .iter()
        .find(|(_, start, end, target_row)| row == *target_row && column >= *start && column < *end)
        .map(|(segment, _, _, _)| segment.clone())
}

/// Returns visible status-bar text under a right-click, excluding the spacer
/// between left and right groups and empty overlay hints.
pub(crate) fn segment_at(app: &App, area: Rect, column: u16, row: u16) -> Option<String> {
    if column < area.x || column >= area.right() || row < area.y || row >= area.bottom() {
        return None;
    }
    let (lines, _) = build_normal_lines(app, Style::default(), area.width);
    let row_index = usize::from(row.saturating_sub(area.y));
    let line = lines.get(row_index)?;
    let mut x = area.x;
    for span in &line.spans {
        let end = x.saturating_add(span.width() as u16);
        if column >= x && column < end {
            let text = span.content.to_string();
            return (!text.trim().is_empty()).then_some(text);
        }
        x = end;
    }
    None
}

/// Overlay hint text, truncated with ellipsis if it exceeds `max_width`.
fn overlay_line(text: &str, style: Style, max_width: u16) -> Line<'static> {
    let full = Span::styled(text.to_string(), style);
    let w = full.width();
    if w as u16 <= max_width {
        return Line::from(vec![full]);
    }
    // Truncate with ellipsis: reserve 1 column for "…".
    let prefix_len = (max_width as usize).saturating_sub(1);
    let prefix: String = text.chars().take(prefix_len).collect();
    let display = if prefix.is_empty() {
        String::from("\u{2026}")
    } else {
        format!("{prefix}\u{2026}")
    };
    Line::from(vec![Span::styled(display, style)])
}

/// Normal (non-overlay) status bar with priority-based elision and configurable
/// left/right alignment per segment. Returns one row in default `height = 1`
/// mode and two rows (left group on top, right group on the bottom) when the
/// config sets `height = 2`.
fn build_normal_lines(
    app: &App,
    base: Style,
    max_width: u16,
) -> (Vec<Line<'static>>, Vec<StatusbarHit>) {
    let badge = base.fg(app.theme.accent).add_modifier(Modifier::BOLD);
    let err_style = base.fg(app.theme.diff_del).add_modifier(Modifier::BOLD);
    let dim = base.fg(app.theme.dim);

    let mut segs: Vec<(Span<'static>, StatusSegment, u8)> = Vec::new();

    // -- Priority 2: active-mode badges --
    if matches!(app.focus, Focus::Tree) && app.config.tree.show_hidden {
        segs.push((
            Span::styled(" [hidden]", badge),
            StatusSegment::Badges,
            P_INFO,
        ));
    }
    if app.git.mode {
        let label = if app.git.flat {
            " [git:flat]"
        } else {
            " [git]"
        };
        segs.push((Span::styled(label, badge), StatusSegment::Badges, P_INFO));
    }
    if app.git.worktree_count > 1 {
        segs.push((
            Span::styled(format!(" [worktrees: {}]", app.git.worktree_count), badge),
            StatusSegment::Worktrees,
            P_INFO,
        ));
    }
    if app.git.mode {
        if let Some(ref base) = app.git.compare_base {
            segs.push((
                Span::styled(format!(" [compare: {base}]"), badge),
                StatusSegment::Badges,
                P_INFO,
            ));
        } else if let Some(ref commit) = app.git.commit_base {
            segs.push((
                Span::styled(format!(" [commit: {commit}]"), badge),
                StatusSegment::Badges,
                P_INFO,
            ));
        } else {
            let key = app.keys().label_for_action("git_mode_toggle");
            let label = if key.is_empty() {
                " [git mode]".to_string()
            } else {
                format!(" [git mode · {key}]")
            };
            segs.push((
                Span::styled(label, badge),
                StatusSegment::GitModeBadge,
                P_INFO,
            ));
        }
    }
    if app.show_blame && app.has_text_cursor() {
        segs.push((
            Span::styled(" [blame]", badge),
            StatusSegment::Badges,
            P_INFO,
        ));
    }
    let focus_label = match app.focus {
        Focus::Tree => " [focus: tree]",
        Focus::Content => " [focus: content]",
    };
    segs.push((
        Span::styled(focus_label, badge),
        StatusSegment::Badges,
        P_INFO,
    ));
    if app.config.content.watch {
        segs.push((
            Span::styled(" [watch]", badge),
            StatusSegment::Badges,
            P_INFO,
        ));
    }
    if app.secret_masked {
        let label = if app.secret_revealed {
            " [secrets: revealed]"
        } else {
            " [secrets: masked]"
        };
        segs.push((Span::styled(label, badge), StatusSegment::Badges, P_INFO));
    }
    if app.is_diff && app.git.mode {
        let key = app.keys().label_for_action("toggle_diff_staged");
        if key.is_empty() {
            segs.push((
                Span::styled(
                    format!(" [diff: {}]", app.config.git.diff.mode.label()),
                    badge,
                ),
                StatusSegment::DiffModeBadge,
                P_INFO,
            ));
        } else {
            segs.push((
                Span::styled(
                    format!(" [diff: {} · {key}]", app.config.git.diff.mode.label()),
                    badge,
                ),
                StatusSegment::DiffModeBadge,
                P_INFO,
            ));
        }
        let sxs_key = app.keys().label_for_action("toggle_diff_side_by_side");
        let layout_label = if app.diff_side_by_side {
            "sxs"
        } else {
            "unified"
        };
        if sxs_key.is_empty() {
            segs.push((
                Span::styled(format!(" [{layout_label}]"), badge),
                StatusSegment::DiffLayoutBadge,
                P_INFO,
            ));
        } else {
            segs.push((
                Span::styled(format!(" [{layout_label} · {sxs_key}]"), badge),
                StatusSegment::DiffLayoutBadge,
                P_INFO,
            ));
        }
    }

    // -- Priority 2: scroll percentage --
    if app.config.content.scroll_percentage && app.current_file.is_some() {
        let max = app.content_scroll_max();
        if max > 0 {
            let at_end = app.content_scroll >= max;
            let pct = (app.content_scroll * 100)
                .checked_div(max)
                .unwrap_or(0)
                .min(100);
            segs.push((
                Span::styled(
                    if at_end {
                        "  Bottom 100%".to_string()
                    } else {
                        format!("  Top {pct}%")
                    },
                    base,
                ),
                StatusSegment::Scroll,
                P_INFO,
            ));
        }
    }

    // -- Priority 2: active line number and language indicator --
    if app.current_file.is_some() && !app.is_diff {
        let ln = app.active_line + 1;
        segs.push((
            Span::styled(format!(" Cursor Ln {ln}"), dim),
            StatusSegment::Lnum,
            P_INFO,
        ));
        if let Some(symbol) = app
            .current_file
            .as_deref()
            .and_then(|path| app.symbols.get(path))
            .and_then(|symbols| {
                crate::code_intel::enclosing_symbol(
                    symbols,
                    app.display_to_physical(app.active_line),
                )
            })
        {
            let scope = symbol
                .parent
                .as_deref()
                .map(|parent| format!(" {parent}::{}", symbol.name))
                .unwrap_or_else(|| format!(" {}", symbol.name));
            segs.push((
                Span::styled(format!(" Scope{scope}"), base.fg(app.theme.accent)),
                StatusSegment::Scope,
                P_INFO,
            ));
        }
        if let Some(ref syn) = app.current_syntax {
            segs.push((
                Span::styled(format!(" [{syn}]"), dim),
                StatusSegment::Type,
                P_INFO,
            ));
        }
        if app.is_json || app.is_jsonl {
            if let Some(Some(path)) = app.json_path_map.get(app.active_line) {
                if !path.is_empty() {
                    segs.push((
                        Span::styled(format!(" {path}"), dim),
                        StatusSegment::JsonPath,
                        P_INFO,
                    ));
                }
            }
        }
    }

    // -- Priority 2: file encoding info --
    if app.config.content.show_file_info {
        if let Some(ref enc) = app.file_encoding {
            let (label, style) = if let Some(ref le) = app.file_line_ending {
                let s = if le == "mixed" { err_style } else { dim };
                (format!(" [{enc} {le}]"), s)
            } else {
                (format!(" [{enc}]"), dim)
            };
            segs.push((Span::styled(label, style), StatusSegment::FileInfo, P_INFO));
        }
    }

    // -- Priority 3: git info --
    if let Some(ref info) = app.git.info {
        let fg = match info.head {
            GitHead::Detached => app.theme.git_conflict,
            GitHead::Rebase | GitHead::Merge => app.theme.git_progress,
            GitHead::Branch(_) if info.is_dirty() => app.theme.git_dirty,
            GitHead::Branch(_) => app.theme.git_clean,
        };
        segs.push((
            Span::styled(git_info_str(info), base.fg(fg)),
            StatusSegment::Git,
            P_GIT,
        ));
    }

    // -- Diagnostic count and active-line message --
    let diagnostics = app
        .current_file
        .as_deref()
        .and_then(|path| app.file_diagnostics.get(path))
        .map(Vec::as_slice)
        .unwrap_or_default();
    let errors = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == crate::code_intel::DiagnosticSeverity::Error)
        .count();
    let warnings = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == crate::code_intel::DiagnosticSeverity::Warning)
        .count();
    let informational = diagnostics.len().saturating_sub(errors + warnings);
    if warnings > 0 {
        segs.push((
            Span::styled(
                format!(" ⚠{warnings}"),
                base.fg(app
                    .theme
                    .diagnostic_color(crate::code_intel::DiagnosticSeverity::Warning)),
            ),
            StatusSegment::Diagnostics,
            P_ERR,
        ));
    }
    if errors > 0 {
        segs.push((
            Span::styled(
                format!(" ✖{errors}"),
                base.fg(app
                    .theme
                    .diagnostic_color(crate::code_intel::DiagnosticSeverity::Error)),
            ),
            StatusSegment::Diagnostics,
            P_ERR,
        ));
    }
    if warnings == 0 && errors == 0 && informational > 0 {
        segs.push((
            Span::styled(
                format!(" ℹ{informational}"),
                base.fg(app
                    .theme
                    .diagnostic_color(crate::code_intel::DiagnosticSeverity::Info)),
            ),
            StatusSegment::Diagnostics,
            P_INFO,
        ));
    }
    if app.has_text_cursor() && !diagnostics.is_empty() {
        let line = app.display_to_physical(app.active_line);
        if let Some(diagnostic) = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.line == line)
            .max_by_key(|diagnostic| diagnostic.severity.rank())
        {
            let source = if diagnostic.source.is_empty() {
                diagnostic.severity.label()
            } else {
                diagnostic.source.as_str()
            };
            let text = crate::ansi::sanitize_terminal_text(&format!(
                " [{source}: {}]",
                diagnostic.message
            ));
            segs.push((
                Span::styled(
                    text,
                    base.fg(app.theme.diagnostic_color(diagnostic.severity)),
                ),
                StatusSegment::DiagnosticMessage,
                P_META,
            ));
        }
    }

    // -- Priority 4: error indicators --
    if app.walk_errors > 0 {
        segs.push((
            Span::styled(format!(" [!{}]", app.walk_errors), err_style),
            StatusSegment::Errors,
            P_ERR,
        ));
    }
    if app.config_error.is_some() {
        segs.push((
            Span::styled(" [config error]", err_style),
            StatusSegment::Errors,
            P_ERR,
        ));
    }
    if let Some(ref err) = app.yaml_error {
        let label = err.lines().next().unwrap_or(err);
        segs.push((
            Span::styled(format!(" [YAML: {label}]"), err_style),
            StatusSegment::Errors,
            P_ERR,
        ));
    }

    // -- Priority 2: Kubernetes manifest facts for the resource under the cursor --
    if let Some(k8s) = &app.k8s_summary {
        let line = app.display_to_physical(app.active_line) + 1;
        let facts = k8s.facts_at(Some(line));
        if !facts.is_empty() {
            segs.push((
                Span::styled(format!(" [{facts}]"), base.fg(app.theme.accent)),
                StatusSegment::K8s,
                P_INFO,
            ));
        }
    }

    // -- Priority 2: fold stats --
    if !app.fold_regions.is_empty() {
        let folded_count = app.folded.len();
        let total_regions = app.fold_regions.len();
        let yaml_suffix = if app.yaml_anchor_count > 0 || app.yaml_alias_count > 0 {
            format!("&{} *{} ", app.yaml_anchor_count, app.yaml_alias_count)
        } else {
            String::new()
        };
        segs.push((
            Span::styled(
                format!(" [{yaml_suffix}{folded_count}/{total_regions}]"),
                base.fg(app.theme.accent),
            ),
            StatusSegment::Folds,
            P_INFO,
        ));
    }

    // -- Priority 1: status messages --
    if let Some(ref sm) = app.status_message {
        segs.push((
            Span::styled(format!(" {}", sm.text), base.fg(app.theme.accent)),
            StatusSegment::Message,
            P_META,
        ));
    }
    // -- Priority 4: update notice --
    if let Some(ref latest) = app.new_version_available {
        let update_style = base.fg(app.theme.accent_alt).add_modifier(Modifier::BOLD);
        segs.push((
            Span::styled(format!(" [update: {latest}]"), update_style),
            StatusSegment::Update,
            P_ERR,
        ));
    }

    // -- Priority 5: version (always kept) --
    segs.push((
        Span::styled(
            format!(" v{}", env!("CARGO_PKG_VERSION")),
            base.fg(app.theme.dim),
        ),
        StatusSegment::Version,
        P_VER,
    ));

    let statusbar = &app.config.statusbar;
    if statusbar.height >= 2 {
        let (top, bottom, hits) =
            fit_two_row_with_ranges(segs, max_width as usize, statusbar, &app.theme);
        (vec![top, bottom], hits)
    } else {
        let (line, hits) =
            fit_two_sided_with_ranges(segs, max_width as usize, statusbar, &app.theme);
        (
            vec![line],
            hits.into_iter()
                .map(|(segment, start, end)| (segment, start, end, 0))
                .collect(),
        )
    }
}

#[cfg(test)]
fn build_normal_line(
    app: &App,
    base: Style,
    max_width: u16,
) -> (Line<'static>, Vec<(StatusSegment, u16, u16)>) {
    let (mut lines, hits) = build_normal_lines(app, base, max_width);
    let line = lines
        .pop()
        .unwrap_or_else(|| Line::from(Vec::<Span>::new()));
    (
        line,
        hits.into_iter()
            .map(|(segment, start, end, _)| (segment, start, end))
            .collect(),
    )
}

fn git_info_str(info: &GitRepoInfo) -> String {
    let head = info.head.display();
    let mut parts = Vec::new();

    if info.ahead > 0 {
        parts.push(format!("\u{2191}{}", info.ahead));
    }
    if info.behind > 0 {
        parts.push(format!("\u{2193}{}", info.behind));
    }
    if info.is_dirty() {
        parts.push(format!("+{}", info.total_changed));
    }

    if parts.is_empty() {
        format!(" [{}]", head)
    } else {
        format!(" [{} {}]", head, parts.join(" "))
    }
}

#[cfg(test)]
#[path = "statusbar_test.rs"]
mod tests;
