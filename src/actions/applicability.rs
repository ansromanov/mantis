//! When an action applies: the [`Applicability`] precondition of each
//! registered action, checked by `App::check_applicability` before it runs
//! and used to hide or grey out menu and palette entries.

use super::ActionSpec;

/// The preconditions required for an action to be applicable.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Applicability {
    /// Always applicable.
    Always,
    /// Requires an open file.
    OpenFile,
    /// Requires an open JSON file.
    JsonFile,
    /// Requires an open CSV/TSV file.
    CsvFile,
    /// Requires being in a git repository.
    GitRepo,
    /// Requires being in a git repository and having an open file.
    GitRepoAndFile,
    /// Requires being in a git repository and a text cursor (not in diff).
    GitRepoAndNoDiff,
    /// Requires being in a git repository and a diff view.
    GitRepoAndDiffView,
    /// Requires being in a diff view.
    DiffView,
    /// Requires the current file to have fold regions.
    FoldRegions,
    /// Requires the current file to be shown by the built-in markdown renderer.
    RenderedMarkdownActive,
    /// Requires being in git mode.
    GitMode,
    /// Requires a current file with symbols from its language provider.
    Symbols,
    /// Requires a current file with diagnostics from its language provider.
    Diagnostics,
}

impl ActionSpec {
    /// Returns the applicability precondition for this action.
    pub fn applicability(&self) -> Applicability {
        match self.id {
            "toggle_pretty_json" => Applicability::JsonFile,
            "toggle_table_view" => Applicability::CsvFile,
            "blame_line" | "toggle_blame" => Applicability::GitRepoAndNoDiff,
            "file_history" => Applicability::GitRepoAndFile,
            "repo_commit_log" => Applicability::GitRepo,
            "git_mode_toggle" => Applicability::GitRepo,
            "compare_against" | "agents_view" => Applicability::GitRepo,
            "toggle_diff_staged" => Applicability::GitRepoAndDiffView,
            "toggle_diff_side_by_side" | "diff_hunk_next" | "diff_hunk_prev" => {
                Applicability::DiffView
            }
            "toggle_file_revision" => Applicability::GitRepoAndDiffView,
            "blame_open_commit" => Applicability::GitRepoAndNoDiff,
            "fold_toggle" | "fold_all" | "unfold_all" => Applicability::FoldRegions,
            "toggle_raw_markdown" => Applicability::RenderedMarkdownActive,
            "open_in_editor"
            | "open_external"
            | "copy_path"
            | "copy_relative_path"
            | "copy_line"
            | "copy_file"
            | "copy_reference"
            | "copy_markdown_block"
            | "goto_line" => Applicability::OpenFile,
            "symbol_outline" => Applicability::Symbols,
            "diagnostics_picker" => Applicability::Diagnostics,
            "git_mode_flat_toggle" => Applicability::GitMode,
            _ => Applicability::Always,
        }
    }
}
