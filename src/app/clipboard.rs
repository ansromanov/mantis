//! Clipboard access for `App` and the copy actions that build prompt-ready text.
//!
//! Every copy goes through [`App::copy_to_clipboard`]: the system clipboard
//! first, then, when there is none (SSH, a headless box, no X/Wayland), the
//! terminal's OSC 52 escape, which most terminals and tmux forward to the
//! local clipboard. `copy_reference` copies `path:line` (or `path:start-end`
//! for a selection); `copy_markdown_block` copies the selection, or the whole
//! file, as a fenced markdown block headed by that reference.

use std::io::Write;
use std::path::Path;

use super::App;

impl App {
    /// Copies `text` to the clipboard, reporting success or failure in the
    /// status bar. Single source of truth for clipboard writes.
    pub(crate) fn copy_to_clipboard(&mut self, text: String, label: &str) {
        if text.is_empty() {
            return;
        }
        match self.clipboard_set(text) {
            Ok(()) => self.set_status(format!("copied {label}")),
            Err(e) => self.set_status(format!("copy failed: {e}")),
        }
    }

    /// Writes `text` to the system clipboard, falling back to OSC 52 when no
    /// system clipboard is reachable and stdout is a terminal.
    #[cfg(not(test))]
    fn clipboard_set(&mut self, text: String) -> Result<(), String> {
        use std::io::IsTerminal;
        match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text.clone())) {
            Ok(()) => Ok(()),
            Err(_) if std::io::stdout().is_terminal() => {
                write_osc52(&mut std::io::stdout(), &text).map_err(|_| "no clipboard".to_string())
            }
            Err(_) => Err("no clipboard".to_string()),
        }
    }

    /// Test double: captures `text` in `clipboard_capture` so `cargo test`
    /// never touches (or races on) the real system clipboard.
    #[cfg(test)]
    fn clipboard_set(&mut self, text: String) -> Result<(), String> {
        self.clipboard_capture.push(text);
        Ok(())
    }

    /// Copies the open file's path relative to the root with the selected
    /// lines (`:2-5`) or the cursor line (`:3`); no line for views without one.
    pub(crate) fn copy_reference(&mut self) {
        let Some(path) = self.current_file.clone() else {
            self.set_status("nothing selected");
            return;
        };
        let mut text = self.relative_display(&path);
        if let Some(lines) = self.reference_lines() {
            text.push_str(&lines);
        }
        self.copy_to_clipboard(text, "reference");
    }

    /// Copies the selected lines (whole lines, so the body matches its
    /// `path:start-end` header) or, without a selection, the whole open file
    /// as a fenced markdown block. Views without a line cursor copy the
    /// selected text under a bare path header.
    pub(crate) fn copy_markdown_block(&mut self) {
        let Some(path) = self.current_file.clone() else {
            self.set_status("nothing selected");
            return;
        };
        let relative = self.relative_display(&path);
        let block = match (self.selected_lines(), self.reference_lines()) {
            (Some((start, end)), Some(lines)) => {
                let body: Vec<&str> = (start..=end).filter_map(|i| self.line_text(i)).collect();
                markdown_block(&format!("{relative}{lines}"), &path, &body.join("\n"))
            }
            (Some(_), None) => markdown_block(&relative, &path, &self.selection_text()),
            (None, _) => return self.copy_file_markdown_block(&path),
        };
        self.copy_to_clipboard(block, "markdown block");
    }

    /// Copies the file at `path` (read from disk) as a fenced markdown block.
    pub(crate) fn copy_file_markdown_block(&mut self, path: &Path) {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                self.set_status(format!("cannot read file: {error}"));
                return;
            }
        };
        let header = self.relative_display(path);
        let body = text.strip_suffix('\n').unwrap_or(&text);
        self.copy_to_clipboard(markdown_block(&header, path, body), "markdown block");
    }

    /// `path` relative to the viewer root when it is inside it, with `/`
    /// separators on every platform (what editors, agents and forges expect).
    fn relative_display(&self, path: &Path) -> String {
        let relative = path.strip_prefix(&self.root).unwrap_or(path);
        forward_slashes(relative)
    }

    /// The `:line` / `:start-end` suffix for the selection or cursor line, or
    /// `None` when the view has no line cursor (rendered markdown, diffs).
    fn reference_lines(&self) -> Option<String> {
        if !self.has_text_cursor() {
            return None;
        }
        let (start, end) = self.selected_lines().unwrap_or_else(|| {
            let line = self.display_to_physical(self.active_line);
            (line, line)
        });
        Some(if start == end {
            format!(":{}", start + 1)
        } else {
            format!(":{}-{}", start + 1, end + 1)
        })
    }

    /// First and last physical line of a non-empty selection. A drag that
    /// ends at column 0 of a line does not include that line.
    fn selected_lines(&self) -> Option<(usize, usize)> {
        let sel = self.selection.as_ref().filter(|s| !s.is_empty())?;
        let ((start, _), (end, end_col)) = sel.normalized();
        let end = if end_col == 0 && end > start {
            end - 1
        } else {
            end
        };
        Some((start, end))
    }
}

/// `path` as text with `/` between components, even on Windows.
fn forward_slashes(path: &Path) -> String {
    let text = path.display().to_string();
    if std::path::MAIN_SEPARATOR == '/' {
        text
    } else {
        text.replace(std::path::MAIN_SEPARATOR, "/")
    }
}

/// `header`, a blank line, then `body` fenced with the file's extension as
/// the language tag.
fn markdown_block(header: &str, path: &Path, body: &str) -> String {
    let language = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let fence = markdown_code_fence(body);
    format!("{header}\n\n{fence}{language}\n{body}\n{fence}")
}

/// A backtick fence one longer than the longest backtick run in `text`
/// (at least three), so the block cannot be closed early.
pub(crate) fn markdown_code_fence(text: &str) -> String {
    let mut max_run = 0usize;
    let mut run = 0usize;
    for ch in text.chars() {
        if ch == '`' {
            run += 1;
            max_run = max_run.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat(max_run.max(2) + 1)
}

/// Writes the OSC 52 "set clipboard" escape for `text` to `out`.
fn write_osc52(out: &mut impl Write, text: &str) -> std::io::Result<()> {
    crossterm::execute!(
        out,
        crossterm::clipboard::CopyToClipboard::to_clipboard_from(text)
    )
}

#[cfg(test)]
#[path = "clipboard_test.rs"]
mod tests;
