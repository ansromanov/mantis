use super::*;

use std::ffi::OsString;

fn args(editor: &str, line: Option<usize>) -> Vec<String> {
    let (program, args) = editor_command(editor, Path::new("/p/src/main.rs"), line).unwrap();
    std::iter::once(OsString::from(program))
        .chain(args)
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn plus_line_editors_get_the_line_before_the_file() {
    for editor in [
        "vim",
        "nvim",
        "/usr/bin/vi",
        "nano",
        "emacs",
        "emacsclient -t",
        "micro",
        "kak",
    ] {
        let got = args(editor, Some(42));
        assert_eq!(got[got.len() - 2..], ["+42", "/p/src/main.rs"], "{editor}");
    }
}

#[test]
fn vs_code_style_editors_use_goto() {
    assert_eq!(
        args("code --wait", Some(7)),
        ["code", "--wait", "--goto", "/p/src/main.rs:7"]
    );
    assert_eq!(
        args("cursor", Some(7)),
        ["cursor", "--goto", "/p/src/main.rs:7"]
    );
}

#[test]
fn path_colon_line_editors_get_a_suffix() {
    assert_eq!(args("hx", Some(3)), ["hx", "/p/src/main.rs:3"]);
    assert_eq!(args("zed", Some(3)), ["zed", "/p/src/main.rs:3"]);
    assert_eq!(args("subl -w", Some(3)), ["subl", "-w", "/p/src/main.rs:3"]);
}

#[test]
fn unknown_editors_and_no_line_get_just_the_file() {
    assert_eq!(
        args("myedit --flag", Some(3)),
        ["myedit", "--flag", "/p/src/main.rs"]
    );
    assert_eq!(args("vim", None), ["vim", "/p/src/main.rs"]);
    assert!(editor_command("  ", Path::new("/p/a"), Some(1)).is_none());
}

#[cfg(windows)]
#[test]
fn a_windows_exe_suffix_is_ignored() {
    assert_eq!(
        args("code.exe", Some(2)),
        ["code.exe", "--goto", "/p/src/main.rs:2"]
    );
}
