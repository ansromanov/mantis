//! Things worth telling the user about a config that still loads fine:
//! deprecated settings (each with what replaced it) and one key bound to two
//! actions. They are computed when the config is loaded or reloaded and kept in
//! `Config::notices`. A hard error (a file that does not parse, an unknown key)
//! goes through `config_error` instead.
//!
//! The app shows them as a status message at startup and on live reload, as a
//! `[config: N notices]` badge, and in full when it exits (`exit_report`).

use std::collections::BTreeMap;
use std::path::Path;

use super::keymap::{parse_binding, BindingScope, KeyBinding, Keymap};

/// One thing to tell the user. The headline is short enough for the status
/// line (which drops a message that does not fit); the detail is for the
/// report printed when mantis exits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub headline: String,
    pub detail: String,
}

impl Notice {
    /// The headline and detail as one line.
    pub fn full(&self) -> String {
        format!("{}: {}", self.headline, self.detail)
    }
}

/// Every notice for a config: the deprecated settings found in each source
/// file's text, then the key clashes in `keys` that the default keymap does
/// not already have.
pub(crate) fn collect(keys: &Keymap, sources: &[&str]) -> Vec<Notice> {
    let mut out: Vec<Notice> = Vec::new();
    for source in sources {
        for notice in super::validate::deprecated_notices(source) {
            if !out.contains(&notice) {
                out.push(notice);
            }
        }
    }
    out.extend(key_clash_notices(keys));
    out
}

/// One short line for the status bar: the first headline, with how many more
/// there are, and where to find the rest.
pub(crate) fn summary(notices: &[Notice]) -> String {
    match notices {
        [] => String::new(),
        [only] => format!("{} (details when you quit)", only.headline),
        [first, rest @ ..] => format!(
            "{}, +{} more (details when you quit)",
            first.headline,
            rest.len()
        ),
    }
}

/// The full list, for printing once the terminal is back on the normal screen
/// (text written earlier would vanish with the alternate screen). `configs`
/// holds, per open tab, the config file's path and its notices; a notice that
/// several tabs share is listed once. `None` when there is nothing to say.
pub fn exit_report<'a>(
    configs: impl Iterator<Item = (Option<&'a Path>, &'a [Notice])>,
) -> Option<String> {
    let mut seen: Vec<&Notice> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for (path, notices) in configs {
        for notice in notices {
            if !seen.contains(&notice) {
                seen.push(notice);
                lines.push(match path {
                    Some(path) => format!("  - {} ({})", notice.full(), path.display()),
                    None => format!("  - {}", notice.full()),
                });
            }
        }
    }
    (!lines.is_empty()).then(|| format!("mantis: notes about your config:\n{}", lines.join("\n")))
}

/// Two actions that one key triggers, in the same panel.
#[derive(PartialEq, Eq, Clone)]
struct Clash {
    /// The two action names, in alphabetical order.
    actions: (String, String),
    /// The key as the user reads it (`g`, `Ctrl+P`), without the panel.
    key: String,
    /// Where it fires: "" (everywhere), "tree" or "content".
    panel: &'static str,
    /// The key is a bare letter, so the case-insensitive match may be the cause.
    bare_letter: bool,
}

impl Clash {
    fn notice(&self) -> Notice {
        let (a, b) = &self.actions;
        let place = match self.panel {
            "" => String::new(),
            panel => format!(" in the {panel} pane"),
        };
        let note = if self.bare_letter {
            " (letters ignore case: `G` and `g` are one key)"
        } else {
            ""
        };
        Notice {
            headline: format!("key `{}` is bound to both `{a}` and `{b}`{place}", self.key),
            detail: format!("only one of them runs{note}"),
        }
    }
}

/// The clashes in `keys` that the shipped keymap does not already have. A few
/// pairs share a key on purpose (`o` opens a blame commit or the file,
/// depending on what is shown), and those are never reported.
fn key_clash_notices(keys: &Keymap) -> Vec<Notice> {
    let shipped = clashes(&Keymap::default());
    clashes(keys)
        .into_iter()
        .filter(|clash| !shipped.contains(clash))
        .map(|clash| clash.notice())
        .collect()
}

fn clashes(keys: &Keymap) -> Vec<Clash> {
    // Serializing the keymap lists every action with its key specs, so a new
    // action needs no entry here.
    let table: BTreeMap<String, toml::Value> = toml::Table::try_from(keys)
        .unwrap_or_default()
        .into_iter()
        .collect();
    let mut bindings: Vec<(&str, KeyBinding)> = Vec::new();
    for (action, value) in &table {
        let Some(specs) = value.as_array() else {
            continue;
        };
        for spec in specs.iter().filter_map(toml::Value::as_str) {
            if let Ok(binding) = parse_binding(spec) {
                bindings.push((action, binding));
            }
        }
    }
    let mut found: Vec<Clash> = Vec::new();
    for (i, (first, a)) in bindings.iter().enumerate() {
        for (second, b) in &bindings[i + 1..] {
            if first == second || !same_key(a, b) {
                continue;
            }
            let Some(panel) = shared_panel(a.scope, b.scope) else {
                continue;
            };
            let (x, y) = if first < second {
                (first, second)
            } else {
                (second, first)
            };
            let clash = Clash {
                actions: (x.to_string(), y.to_string()),
                key: a.key_label(),
                panel,
                bare_letter: !(a.ctrl || a.alt || a.super_key)
                    && matches!(a.code, crossterm::event::KeyCode::Char(c) if c.is_ascii_alphabetic()),
            };
            if !found.contains(&clash) {
                found.push(clash);
            }
        }
    }
    found
}

fn same_key(a: &KeyBinding, b: &KeyBinding) -> bool {
    a.code == b.code
        && a.ctrl == b.ctrl
        && a.alt == b.alt
        && a.shift == b.shift
        && a.super_key == b.super_key
}

/// The panel where both scopes are live, or `None` when they never meet (a
/// tree-only key and a content-only key). A global key meets every panel.
fn shared_panel(a: BindingScope, b: BindingScope) -> Option<&'static str> {
    let name = |scope| match scope {
        BindingScope::Global => "",
        BindingScope::Tree => "tree",
        BindingScope::Content => "content",
    };
    match (a, b) {
        (BindingScope::Global, other) | (other, BindingScope::Global) => Some(name(other)),
        (x, y) if x == y => Some(name(x)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "notices_test.rs"]
mod tests;
