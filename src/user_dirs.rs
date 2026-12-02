//! Per-user base directories for config and state.
//!
//! `config_base()` is `$XDG_CONFIG_HOME` (else `~/.config`), `state_base()` is
//! `$XDG_STATE_HOME` (else `~/.local/state`), and both are `%APPDATA%` on
//! Windows; callers append `mantis`. Following the XDG spec, a variable that is
//! empty or holds a relative path counts as unset.
//!
//! Under a test harness (a unit, integration or bench binary in
//! `target/*/deps`) the user's real directories are never used: only a
//! directory a test pointed the variable at under the system temp dir is
//! honoured, otherwise a shared `mantis-test` directory under the temp dir. So
//! running the test suite or the benches cannot touch the developer's config or
//! state, nor reach the network through the update check.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The base for per-user config (`$XDG_CONFIG_HOME`, `~/.config`, `%APPDATA%`).
pub fn config_base() -> Option<PathBuf> {
    base("XDG_CONFIG_HOME", &[".config"], "config")
}

/// The base for per-user state (`$XDG_STATE_HOME`, `~/.local/state`, `%APPDATA%`).
pub fn state_base() -> Option<PathBuf> {
    base("XDG_STATE_HOME", &[".local", "state"], "state")
}

/// The user's home directory: `$HOME`, or `%USERPROFILE%` on Windows.
/// `None` when it is unset, empty or not absolute.
pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE");
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    home.map(PathBuf::from).filter(|dir| dir.is_absolute())
}

/// True in the crate's own unit tests and in any binary cargo builds into
/// `target/<profile>/deps` (other crates' unit tests, integration tests,
/// benches), never in the installed or `cargo run` binary.
pub fn running_under_test_harness() -> bool {
    cfg!(test)
        || std::env::current_exe()
            .ok()
            .and_then(|exe| {
                exe.parent()
                    .and_then(Path::file_name)
                    .map(|dir| dir == "deps")
            })
            .unwrap_or(false)
}

fn base(xdg_var: &str, home_rel: &[&str], isolated_name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    let (var, home) = {
        let _ = xdg_var;
        (std::env::var_os("APPDATA"), None)
    };
    #[cfg(not(windows))]
    let (var, home) = (std::env::var_os(xdg_var), std::env::var_os("HOME"));
    resolve(&Inputs {
        var,
        home,
        home_rel,
        under_test: running_under_test_harness(),
        temp: &std::env::temp_dir(),
        isolated_name,
    })
}

/// Everything `resolve` decides on, passed in so it can be tested without
/// touching process-global environment variables.
struct Inputs<'a> {
    var: Option<OsString>,
    home: Option<OsString>,
    home_rel: &'a [&'a str],
    under_test: bool,
    temp: &'a Path,
    isolated_name: &'a str,
}

fn resolve(inputs: &Inputs) -> Option<PathBuf> {
    let from_var = inputs
        .var
        .as_ref()
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute());
    if inputs.under_test {
        if let Some(dir) = from_var.filter(|dir| dir.starts_with(inputs.temp)) {
            return Some(dir);
        }
        return Some(inputs.temp.join("mantis-test").join(inputs.isolated_name));
    }
    from_var.or_else(|| {
        let mut dir = PathBuf::from(inputs.home.as_ref()?);
        dir.extend(inputs.home_rel);
        Some(dir)
    })
}

#[cfg(test)]
#[path = "user_dirs_test.rs"]
mod tests;
