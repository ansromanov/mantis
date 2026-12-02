//! Schema validation for the loaded config.
//!
//! Deserialization with `#[serde(default)]` silently drops unrecognized keys, so
//! a typo like `qiut` under `[keys]` would take effect as nothing, with no
//! feedback to the user. To catch that, `validate_keys` re-parses the raw TOML
//! and walks it against a schema table derived from a fully-populated `Config`,
//! flagging every unknown key by its full dotted path (e.g. `keys.qiut`,
//! `theme.acent`) and attaching a nearest-match suggestion when one is close
//! enough. The loader calls this after a successful parse and surfaces the
//! warnings without failing the launch. Validation is best-effort: unparseable
//! input is left to the caller's error path.

use super::notices::Notice;
use super::{Config, StatusBarConfig};
use crate::theme::{ThemeConfig, THEME_COLOR_ROLES};

/// Deprecated keys accepted without warning, by full dotted path. Either folded
/// into their new home by a `migrate_legacy_*` step, or genuinely gone and safe
/// to drop silently.
const DEPRECATED_KEYS: &[&str] = &[
    // the plugin system was removed; old `[plugins]` tables are ignored, except
    // `plugins.iconize.enabled`, which `Config::migrate_legacy_plugins` reads
    "plugins",
    // local telemetry was removed
    "telemetry",
    "telemetry.enabled",
    "telemetry.notice_shown",
    "keys.plugin_picker",
    "statusbar.colors.pluginerror",
    "statusbar.colors.pluginfacts",
    // git (#342)
    "git_status",
    "git_show_deleted",
    "git_show_untracked",
    "git_show_ignored",
    "ignore_gitignore",
    "diff_mode",
    // tree/content/search
    "show_hidden",
    "tree_width",
    "tree_independent_scroll",
    "indent_guides",
    "icons",
    "word_wrap",
    "line_numbers",
    "scrollbar",
    "scroll_percentage",
    "watch",
    "show_file_info",
    "in_file_search",
    "search_context_lines",
    "keep_search_query",
    // runtime view-state, never a config value (#553)
    "git_mode",
    "git_mode_flat",
    // [keys] actions renamed or removed by the keymap refactor (#553). The
    // renamed ones are folded by `Keymap::migrate_legacy_keys`; the removed
    // ones have no current equivalent and are just dropped.
    "keys.yaml_fold_toggle",
    "keys.visual_line_blame",
    "keys.toggle_raw_markdown",
    "keys.visual_line_toggle",
];

/// Returns the canonical set of recognized config paths as dotted strings
/// (e.g. `"tree.show_hidden"`, `"keys.quit"`), sorted alphabetically.
/// This is the schema that `validate_keys` checks against, excluding deprecated
/// and legacy paths. The result is the source of truth for the CI-enforced
/// snapshot test in `tests/config_tests.rs` — any removal must be accompanied
/// by a `legacy_*` migration or an entry in `DEPRECATED_KEYS`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn schema_paths() -> Vec<String> {
    let mut paths = Vec::new();
    collect_schema_paths(&schema_table(), "", &mut paths);
    paths.sort();
    paths
}

/// Recursively walks a `toml::Table` schema and collects every dotted path.
#[cfg_attr(not(test), allow(dead_code))]
fn collect_schema_paths(table: &toml::Table, prefix: &str, out: &mut Vec<String>) {
    for (key, val) in table {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        out.push(path.clone());
        if let Some(sub) = val.as_table() {
            collect_schema_paths(sub, &path, out);
        }
    }
}

/// Validates the raw TOML against the config schema, returning a message for
/// every unrecognized key (with a nearest-match suggestion where one is close
/// enough). Keys are reported by full path, e.g. `keys.qiut` or `theme.acent`.
/// Value-level violations (invalid statusbar segment ids, color roles, or
/// height) are appended as well. Returns an empty list for a fully valid config.
pub(crate) fn validate_keys(src: &str) -> Vec<String> {
    let Ok(actual) = src.parse::<toml::Table>() else {
        return Vec::new(); // unparseable input is handled by the caller's error path
    };
    let mut out = Vec::new();
    collect_unknown(&actual, &schema_table(), "", &mut out);
    out.extend(validate_statusbar_values(&actual));
    out
}

/// One notice per deprecated setting present in `src`, each saying what
/// replaced it. A path that is also a current setting (listed here from an
/// older rename) is not reported, and a parent covers its children
/// (`telemetry` covers `telemetry.enabled`).
pub(crate) fn deprecated_notices(src: &str) -> Vec<Notice> {
    let Ok(actual) = src.parse::<toml::Table>() else {
        return Vec::new();
    };
    let schema = schema_table();
    let mut found: Vec<&str> = DEPRECATED_KEYS
        .iter()
        .copied()
        .filter(|path| path_present(&actual, path) && !path_present(&schema, path))
        .collect();
    let all = found.clone();
    found.retain(|path| {
        !all.iter()
            .any(|parent| path.starts_with(&format!("{parent}.")))
    });
    found
        .into_iter()
        .map(|path| Notice {
            headline: format!("`{path}` is deprecated"),
            detail: deprecation_hint(path).to_string(),
        })
        .collect()
}

/// Whether the dotted `path` names a value in `table`.
fn path_present(table: &toml::Table, path: &str) -> bool {
    let mut current = table;
    let mut parts = path.split('.').peekable();
    while let Some(part) = parts.next() {
        match current.get(part) {
            Some(toml::Value::Table(next)) if parts.peek().is_some() => current = next,
            Some(_) => return parts.peek().is_none(),
            None => return false,
        }
    }
    false
}

/// What to do about a deprecated path. The test `every_deprecated_key_has_a_hint`
/// keeps this in step with `DEPRECATED_KEYS`.
pub(crate) fn deprecation_hint(path: &str) -> &'static str {
    match path {
        "plugins" => {
            "the plugin system was removed and its features are built in; \
             `[plugins.iconize] enabled = true` is now `tree.icons = true`. Delete the table"
        }
        "telemetry" | "telemetry.enabled" | "telemetry.notice_shown" => {
            "local telemetry was removed. Delete it"
        }
        "keys.plugin_picker" => "the plugin picker was removed. Delete this key",
        "statusbar.colors.pluginerror" | "statusbar.colors.pluginfacts" => {
            "the plugin status segments were removed. Delete this key"
        }
        "git_status" => "moved to `status` in the `[git]` table",
        "git_show_deleted" => "moved to `show_deleted` in the `[git]` table",
        "git_show_untracked" => "moved to `show_untracked` in the `[git]` table",
        "git_show_ignored" => "moved to `show_ignored` in the `[git]` table",
        "ignore_gitignore" => "moved to `ignore_gitignore` in the `[git]` table",
        "diff_mode" => "moved to `mode` in the `[git.diff]` table",
        "show_hidden" => "moved to `show_hidden` in the `[tree]` table",
        "tree_width" => "moved to `width` in the `[tree]` table",
        "tree_independent_scroll" => "moved to `independent_scroll` in the `[tree]` table",
        "indent_guides" => "moved to `indent_guides` in the `[tree]` table",
        "icons" => "moved to `icons` in the `[tree]` table",
        "word_wrap" => "moved to `word_wrap` in the `[content]` table",
        "line_numbers" => "moved to `line_numbers` in the `[content]` table",
        "scrollbar" => "moved to `scrollbar` in the `[content]` table",
        "scroll_percentage" => "moved to `scroll_percentage` in the `[content]` table",
        "watch" => "moved to `watch` in the `[content]` table",
        "show_file_info" => "moved to `show_file_info` in the `[content]` table",
        "in_file_search" => "moved to `in_file_search` in the `[search]` table",
        "search_context_lines" => "moved to `context_lines` in the `[search]` table",
        "keep_search_query" => "moved to `keep_query` in the `[search]` table",
        "git_mode" | "git_mode_flat" => {
            "this is view state mantis keeps itself, not a setting. Delete it"
        }
        "keys.yaml_fold_toggle" => "renamed to `fold_toggle` in the `[keys]` table",
        "keys.visual_line_blame" => "renamed to `blame_line` in the `[keys]` table",
        "keys.visual_line_toggle" => "visual-line mode was removed. Delete this key",
        _ => "no longer used. Delete it",
    }
}

/// Builds the set of recognized keys, keyed by table, by serializing a fully
/// populated `Config`. The theme and statusbar must be populated explicitly
/// because their default fields are all `None`, which TOML omits.
fn schema_table() -> toml::Table {
    let cfg = Config {
        general: crate::config::GeneralConfig::schema(),
        theme: ThemeConfig::schema(),
        statusbar: StatusBarConfig::schema(),
        ..Config::default()
    };
    toml::Table::try_from(cfg).unwrap_or_default()
}

/// Walks `actual` against `schema`, recording any key absent from the schema.
/// Recurses into nested tables (`[keys]`, `[theme]`) so typos there are caught
/// with their full path.
fn collect_unknown(
    actual: &toml::Table,
    schema: &toml::Table,
    prefix: &str,
    out: &mut Vec<String>,
) {
    for (key, val) in actual {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match schema.get(key) {
            None => {
                // Skip known-deprecated keys (moved, renamed, or removed).
                if DEPRECATED_KEYS.contains(&path.as_str()) {
                    continue;
                }
                let names: Vec<&str> = schema.keys().map(String::as_str).collect();
                let hint = nearest_match(key, &names)
                    .map(|m| format!(" (did you mean '{m}'?)"))
                    .unwrap_or_default();
                out.push(format!("unknown key '{path}'{hint}"));
            }
            Some(schema_val) => {
                if let (Some(a), Some(s)) = (val.as_table(), schema_val.as_table()) {
                    collect_unknown(a, s, &path, out);
                }
            }
        }
    }
}

/// Value-level validation for `[statusbar]`: the minuscule set of keys whose
/// *values* carry meaning the schema can't encode. `height` must be 1 or 2;
/// each `[statusbar.colors]` value must name a valid theme color role. Segment
/// ids already surface via schema key checks (`statusbar.colors.<id>`), so a
/// color configured for an unknown segment is reported there.
fn validate_statusbar_values(table: &toml::Table) -> Vec<String> {
    let Some(statusbar) = table.get("statusbar").and_then(toml::Value::as_table) else {
        return Vec::new();
    };
    let mut out = Vec::new();

    if let Some(h) = statusbar.get("height") {
        let ok = matches!(h.as_integer(), Some(1 | 2));
        if !ok {
            out.push("invalid statusbar.height: must be 1 or 2".to_string());
        }
    }
    // Validation of `[statusbar.colors]` values (role names). Bad values
    // silently fall back to the segment's default styling, so they must be
    // reported rather than ignored.
    if let Some(colors) = statusbar.get("colors").and_then(toml::Value::as_table) {
        for (seg, val) in colors {
            match val.as_str() {
                Some(role) if THEME_COLOR_ROLES.contains(&role) => {}
                Some(role) => out.push(format!(
                    "invalid theme color role '{role}' for statusbar.colors.{seg}"
                )),
                None => out.push(format!(
                    "statusbar.colors.{seg} must be a theme color role name (a string)"
                )),
            }
        }
    }
    out
}

/// Returns the candidate closest to `input` by edit distance, if one is within
/// a small threshold — close enough to be a plausible typo rather than noise.
fn nearest_match(input: &str, candidates: &[&str]) -> Option<String> {
    candidates
        .iter()
        .map(|c| (levenshtein(input, c), *c))
        .filter(|(d, _)| *d <= 3)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c.to_string())
}

/// Standard Levenshtein edit distance over Unicode scalar values.
fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0; b.len() + 1];
    for (i, ca) in a.chars().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

#[cfg(test)]
#[path = "validate_test.rs"]
mod tests;
