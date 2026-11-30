use std::ffi::OsString;
use std::path::PathBuf;

use super::*;

/// An absolute path on every platform (`C:/...` on Windows, where `/x` is
/// relative to the current drive and so not absolute).
fn abs(s: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(format!("C:{s}"))
    } else {
        PathBuf::from(s)
    }
}

fn os(s: &str) -> Option<OsString> {
    Some(abs(s).into_os_string())
}

fn tmp() -> PathBuf {
    abs("/tmp")
}

fn resolve_base(
    var: Option<OsString>,
    home: Option<OsString>,
    under_test: bool,
) -> Option<PathBuf> {
    resolve(&Inputs {
        var,
        home,
        home_rel: &[".config"],
        under_test,
        temp: &tmp(),
        isolated_name: "config",
    })
}

#[test]
fn an_absolute_xdg_variable_wins_over_home() {
    assert_eq!(
        resolve_base(os("/xdg"), os("/home/u"), false),
        Some(abs("/xdg"))
    );
}

#[test]
fn an_empty_or_relative_xdg_variable_counts_as_unset() {
    // The XDG spec: empty or relative values must be ignored. Treating "" as a
    // base wrote config and state into the current directory.
    for value in ["", "relative/dir"] {
        assert_eq!(
            resolve_base(Some(OsString::from(value)), os("/home/u"), false),
            Some(abs("/home/u").join(".config")),
            "{value:?}"
        );
    }
}

#[test]
fn no_variable_and_no_home_gives_nothing() {
    assert_eq!(resolve_base(None, None, false), None);
}

#[test]
fn under_a_test_harness_the_home_directory_is_never_used() {
    let base = resolve_base(None, os("/home/u"), true).unwrap();
    assert!(base.starts_with(tmp()), "{base:?}");
    assert!(!base.starts_with(abs("/home/u")));
}

#[test]
fn under_a_test_harness_a_real_xdg_directory_is_not_used_either() {
    let base = resolve_base(os("/home/u/.config"), os("/home/u"), true).unwrap();
    assert!(base.starts_with(tmp()), "{base:?}");
}

#[test]
fn under_a_test_harness_a_temp_xdg_directory_set_by_a_test_is_honoured() {
    assert_eq!(
        resolve_base(os("/tmp/case-42"), os("/home/u"), true),
        Some(abs("/tmp/case-42"))
    );
}

#[test]
fn the_isolated_directory_is_per_kind() {
    let config = resolve_base(None, None, true).unwrap();
    let state = resolve(&Inputs {
        var: None,
        home: None,
        home_rel: &[".local", "state"],
        under_test: true,
        temp: &tmp(),
        isolated_name: "state",
    })
    .unwrap();
    assert_ne!(config, state);
    assert_eq!(config, tmp().join("mantis-test").join("config"));
}

#[test]
fn this_test_binary_counts_as_a_test_harness() {
    assert!(running_under_test_harness());
}
