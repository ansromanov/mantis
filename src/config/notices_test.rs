use super::*;
use crate::config::keymap::bind;

fn keys_with(edit: impl FnOnce(&mut Keymap)) -> Keymap {
    let mut keys = Keymap::default();
    edit(&mut keys);
    keys
}

fn notice(headline: &str) -> Notice {
    Notice {
        headline: headline.to_string(),
        detail: "a long explanation that would not fit on the status line".to_string(),
    }
}

#[test]
fn the_shipped_keymap_has_no_notices() {
    // Pairs that share a key on purpose (`o`, `Right`, ...) are not reported.
    assert_eq!(key_clash_notices(&Keymap::default()), Vec::<Notice>::new());
}

#[test]
fn two_actions_on_one_letter_in_a_panel_are_reported() {
    let keys = keys_with(|k| k.toggle_wrap = bind(&["content:b"])); // blame_line has it
    let notices = key_clash_notices(&keys);
    assert_eq!(notices.len(), 1, "{notices:?}");
    let text = notices[0].full();
    assert!(text.contains("`b`"), "{text}");
    assert!(
        text.contains("`blame_line`") && text.contains("`toggle_wrap`"),
        "{text}"
    );
    assert!(text.contains("in the content pane"), "{text}");
    assert!(text.contains("only one of them runs"), "{text}");
    assert!(
        !notices[0].headline.contains("only one"),
        "the headline stays short"
    );
}

#[test]
fn letters_clash_whatever_their_case() {
    // copy_line has content:y; a config written for the old case-sensitive
    // keys may bind `Y` to something else.
    let keys = keys_with(|k| k.copy_file = bind(&["content:Y"]));
    let notices = key_clash_notices(&keys);
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].headline.contains("`y`"), "{:?}", notices[0]);
    assert!(
        notices[0].detail.contains("letters ignore case"),
        "{:?}",
        notices[0]
    );
}

#[test]
fn the_old_g_and_big_g_pair_is_called_out() {
    // The pre-0.29 defaults: `g` for the top and `G` for the bottom.
    let keys = keys_with(|k| k.content_bottom = bind(&["ctrl+End", "G", "tree:End"]));
    let notices = key_clash_notices(&keys);
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].headline.contains("`content_top`"));
    assert!(notices[0].headline.contains("`content_bottom`"));
    assert!(notices[0].detail.contains("letters ignore case"));
}

#[test]
fn a_tree_only_key_and_a_content_only_key_do_not_clash() {
    // content:u is free, tree:u is copy_relative_path: different panels.
    let keys = keys_with(|k| k.toggle_wrap = bind(&["content:u"]));
    assert_eq!(key_clash_notices(&keys), Vec::<Notice>::new());
}

#[test]
fn a_global_key_clashes_with_a_panel_key_in_that_panel() {
    // `k` is nav_up everywhere; binding tree:k elsewhere clashes in the tree.
    let keys = keys_with(|k| k.tree_width_grow = bind(&["tree:k"]));
    let notices = key_clash_notices(&keys);
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(
        notices[0].headline.contains("in the tree pane"),
        "{:?}",
        notices[0]
    );
}

#[test]
fn modifiers_tell_keys_apart() {
    // Ctrl+B is toggle_blame; plain b in the content pane is blame_line.
    assert_eq!(key_clash_notices(&Keymap::default()), Vec::<Notice>::new());
    let keys = keys_with(|k| k.toggle_wrap = bind(&["ctrl+b"]));
    let notices = key_clash_notices(&keys);
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].headline.contains("`Ctrl+B`"), "{:?}", notices[0]);
    assert!(
        !notices[0].detail.contains("letters ignore case"),
        "{:?}",
        notices[0]
    );
}

#[test]
fn one_clash_is_reported_once_however_many_bindings_meet() {
    let keys = keys_with(|k| {
        k.toggle_wrap = bind(&["content:b", "content:B"]);
    });
    assert_eq!(key_clash_notices(&keys).len(), 1);
}

#[test]
fn summary_is_a_short_headline_with_a_count() {
    assert_eq!(summary(&[]), "");
    assert_eq!(summary(&[notice("one")]), "one (details when you quit)");
    let several = [notice("one"), notice("two"), notice("three")];
    assert_eq!(summary(&several), "one, +2 more (details when you quit)");
    assert!(
        !summary(&several).contains("explanation"),
        "details stay out of it"
    );
}

#[test]
fn a_real_summary_fits_a_normal_status_line() {
    // The status bar drops a message that does not fit instead of cutting it,
    // so a summary has to stay short even for the longest headline.
    let old = crate::config::validate::deprecated_notices("[plugins.iconize]\nenabled = true\n");
    let clash = key_clash_notices(&keys_with(|k| k.toggle_wrap = bind(&["content:b"])));
    for notices in [old, clash] {
        let line = summary(&notices);
        assert!(
            line.chars().count() <= 100,
            "{} chars: {line}",
            line.chars().count()
        );
    }
}

#[test]
fn collect_lists_each_deprecated_setting_once_across_files() {
    let global = "show_hidden = true\n";
    let project = "show_hidden = true\ntree_width = 30\n";
    let notices = collect(&Keymap::default(), &[global, project]);
    assert_eq!(notices.len(), 2, "{notices:?}");
}

#[test]
fn the_exit_report_lists_each_notice_once_with_its_file() {
    let path = std::path::Path::new("/home/me/.config/mantis/mantis.toml");
    let notices = vec![Notice {
        headline: "`plugins` is deprecated".to_string(),
        detail: "x".to_string(),
    }];
    let report = exit_report(
        [
            (Some(path), notices.as_slice()),
            (Some(path), notices.as_slice()), // another tab, same config
        ]
        .into_iter(),
    )
    .expect("something to say");
    assert!(
        report.starts_with("mantis: notes about your config:\n"),
        "{report}"
    );
    assert_eq!(
        report.matches("`plugins` is deprecated").count(),
        1,
        "{report}"
    );
    assert!(
        report.contains("/home/me/.config/mantis/mantis.toml"),
        "{report}"
    );
}

#[test]
fn the_exit_report_is_empty_when_there_are_no_notices() {
    let none: [Notice; 0] = [];
    assert_eq!(exit_report([(None, none.as_slice())].into_iter()), None);
}
