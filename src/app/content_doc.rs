//! The open document of an `App`: the loaded lines and their highlighting
//! (or the memory-mapped `VirtualFile` for large files), the file's kind
//! (JSON, CSV, JSONL, log, diff), encoding and line ending, and the
//! presentations derived from it (pretty JSON, CSV table, masked secrets,
//! expanded JSONL rows, YAML and Kubernetes facts, diff rows, image).
//! `App::reset_content_view` clears it on every content switch. Grouped out
//! of `App` (#921).

use std::collections::HashSet;

use crate::virtual_file::VirtualFile;

#[derive(Default)]
pub struct ContentDoc {
    pub content: Vec<String>,
    pub highlighted: Vec<Vec<(ratatui::style::Style, String)>>,
    pub virtual_file: Option<VirtualFile>,
    /// Detected syntax/language name for the open file, or `None` for plain text
    /// or diffs. Set by `apply_file_load`; used by the status bar.
    pub current_syntax: Option<String>,
    pub is_json: bool,
    pub is_csv: bool,
    pub is_jsonl: bool,
    pub is_log: bool,
    pub is_diff: bool,
    pub file_encoding: Option<String>,
    pub file_line_ending: Option<String>,
    pub show_pretty_json: bool,
    pub json_pretty_text: Vec<String>,
    pub json_pretty_lines: Vec<Vec<(ratatui::style::Style, String)>>,
    /// JSON value path aligned with pretty-printed display lines.
    pub json_path_map: Vec<Option<String>>,
    pub show_csv_table: bool,
    pub csv_table_text: Vec<String>,
    pub csv_table_lines: Vec<Vec<(ratatui::style::Style, String)>>,
    pub secret_original: Vec<String>,
    pub secret_masked: bool,
    pub secret_revealed: bool,
    pub(crate) jsonl_source: Vec<String>,
    pub(crate) jsonl_expanded: HashSet<usize>,
    pub(crate) jsonl_display_map: Vec<usize>,
    /// Number of YAML anchors (`&name`) found in the current file.
    pub yaml_anchor_count: usize,
    /// Number of YAML aliases (`*name`) found in the current file.
    pub yaml_alias_count: usize,
    /// YAML parse error message, if any; only set for `.yaml`/`.yml` files.
    pub yaml_error: Option<String>,
    /// Kubernetes manifest summary for the open YAML file, shown in the status bar.
    pub k8s_summary: Option<crate::k8s_facts::K8sSummary>,
    /// Side-by-side rows parsed from the current diff; empty for non-diffs.
    pub diff_rows: Vec<crate::diff::DiffRow>,
    pub content_title: Option<String>,
    /// Raw bytes + dimensions of the image in `current_file`, when it is an
    /// image and the terminal supports inline rendering. `None` otherwise. Set
    /// by the loader; consumed by `graphics::render_overlay` after each frame.
    pub content_image: Option<crate::graphics::ContentImage>,
}
