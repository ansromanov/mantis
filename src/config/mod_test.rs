use super::*;

use std::path::PathBuf;

use super::validate::validate_keys;

fn scratch_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "mantis_cfg_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn malformed_local_config_reports_warning_and_falls_back() {
    let dir = std::env::temp_dir().join(format!(
        "mantis_cfg_bad_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).unwrap();
    // `tree_width` expects an integer; a string makes parsing fail.
    fs::write(dir.join("mantis.toml"), "tree_width = \"oops\"\n").unwrap();

    let (_config, _path, error) = load(&dir);
    // The malformed file is ignored (the loader falls back to a valid
    // lower-precedence config or defaults) but the warning is still surfaced.
    let msg = error.expect("malformed config should produce a warning");
    assert!(
        msg.contains("mantis.toml"),
        "warning should name the file: {msg}"
    );

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn init_writes_stub_user_config_and_default_reference() {
    let dir = scratch_dir("init");
    let user = dir.join("mantis.toml");
    init_config_dir(&user);

    // User config is a minimal stub, not the full template.
    let stub = fs::read_to_string(&user).unwrap();
    assert!(stub.contains("your overrides only"), "stub missing header");
    assert!(
        !stub.contains("Open config in editor"),
        "user config must not be the full template"
    );
    // The fully-commented reference is written separately and parses as Config.
    let reference = fs::read_to_string(dir.join("mantis.default.toml")).unwrap();
    assert!(reference.contains("Open config in editor"));
    let cfg: Config = toml::from_str(&reference).expect("default reference should parse");
    assert_eq!(cfg.tree.width, 20);

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn init_never_overwrites_existing_user_config() {
    let dir = scratch_dir("noclobber");
    let user = dir.join("mantis.toml");
    fs::write(&user, "tree_width = 99\n").unwrap();
    init_config_dir(&user);
    // Upgrade path must leave the user's file byte-for-byte untouched.
    assert_eq!(fs::read_to_string(&user).unwrap(), "tree_width = 99\n");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn refresh_default_reference_rewrites_only_when_stale() {
    let dir = scratch_dir("refresh");
    // Missing -> written.
    assert!(refresh_default_reference(&dir));
    // Identical -> skipped.
    assert!(!refresh_default_reference(&dir));
    // Stale (simulating an old version) -> rewritten to the current template.
    fs::write(dir.join("mantis.default.toml"), "# outdated\n").unwrap();
    assert!(refresh_default_reference(&dir));
    assert_eq!(
        fs::read_to_string(dir.join("mantis.default.toml")).unwrap(),
        DEFAULT_CONFIG_TEMPLATE
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn sparse_toml_omits_defaults_and_keeps_overrides() {
    let mut cfg = Config::default();
    let out = sparse_toml(&cfg);
    // A pristine config serialises to (essentially) nothing.
    assert!(
        !out.contains("[tree]"),
        "default-valued key should be omitted: {out}"
    );

    cfg.tree.width = 42;
    cfg.tree.show_hidden = true;
    let out = sparse_toml(&cfg);
    assert!(out.contains("[tree]"), "missing [tree] section: {out}");
    assert!(out.contains("width = 42"), "override missing: {out}");
    assert!(
        out.contains("show_hidden = true"),
        "override missing: {out}"
    );
    // Untouched defaults stay out of the file.
    assert!(!out.contains("word_wrap"), "default leaked: {out}");

    // Round-trips: a sparse file re-parses to the same effective values.
    let reparsed: Config = toml::from_str(&out).unwrap();
    assert_eq!(reparsed.tree.width, 42);
    assert!(reparsed.tree.show_hidden);
    assert!(!reparsed.content.word_wrap); // falls back to default
}

#[test]
fn config_paths_are_local_first_then_global() {
    let root = Path::new("/a/b/c");
    let paths = config_paths(root);
    // Project-local: root first, then each ancestor.
    assert_eq!(paths[0], PathBuf::from("/a/b/c/mantis.toml"));
    assert_eq!(paths[1], PathBuf::from("/a/b/mantis.toml"));
    assert_eq!(paths[2], PathBuf::from("/a/mantis.toml"));
    assert_eq!(paths[3], PathBuf::from("/mantis.toml"));
    // Global config (if resolvable) comes after all local candidates.
    if let Some(global) = global_config_path() {
        assert_eq!(*paths.last().unwrap(), global);
        assert!(paths.iter().position(|p| *p == global).unwrap() >= 4);
    }
}

#[test]
fn local_config_overrides_global_without_hiding_unspecified_values() {
    let mut merged = toml::Value::Table(toml::map::Map::new());
    merge_config_tables(
        &mut merged,
        toml::toml! {
            ui = { menu_bar = true }
            theme = { name = "monokai", accent = "red" }
        }
        .into(),
    );
    merge_config_tables(
        &mut merged,
        toml::toml! {
            theme = { accent = "cyan" }
        }
        .into(),
    );

    let config: Config = merged.try_into().unwrap();
    assert!(
        config.ui.menu_bar,
        "local config must not hide global UI values"
    );
    assert_eq!(config.theme.name.as_deref(), Some("monokai"));
    assert_eq!(config.theme.accent.as_deref(), Some("cyan"));
}

#[test]
fn validate_keys_accepts_full_default_template() {
    // The shipped template must validate cleanly against the schema.
    assert!(validate_keys(DEFAULT_CONFIG_TEMPLATE).is_empty());
}

// The shipped template is the user-facing key reference, so it must list exactly
// the keys the code binds. macOS adds `cmd+` variants, hence the cfg.
#[test]
#[cfg(not(target_os = "macos"))]
fn default_template_keys_match_keymap_defaults() {
    use crate::config::keymap::{parse_binding, Keymap};

    let normalize = |specs: &toml::Value| -> Vec<String> {
        specs
            .as_array()
            .expect("key list")
            .iter()
            .map(|spec| {
                let binding = parse_binding(spec.as_str().expect("key spec")).expect("valid spec");
                toml::Value::try_from(binding)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect()
    };

    let template: toml::Value = toml::from_str(DEFAULT_CONFIG_TEMPLATE).unwrap();
    let template_keys = template["keys"].as_table().expect("[keys] table");
    let defaults = toml::Value::try_from(Keymap::default()).unwrap();
    let default_keys = defaults.as_table().unwrap();

    let mut missing: Vec<_> = default_keys
        .keys()
        .filter(|k| !template_keys.contains_key(*k))
        .collect();
    missing.sort();
    assert!(
        missing.is_empty(),
        "keys missing from mantis.toml: {missing:?}"
    );

    for (action, specs) in template_keys {
        let want = default_keys
            .get(action)
            .unwrap_or_else(|| panic!("mantis.toml binds unknown action {action}"));
        assert_eq!(
            normalize(specs),
            normalize(want),
            "mantis.toml disagrees with the code for `{action}`"
        );
    }
}

#[test]
fn validate_keys_flags_unknown_top_level_key_with_suggestion() {
    let warnings = validate_keys("tre = 30\n");
    assert_eq!(warnings.len(), 1);
    assert!(
        warnings[0].contains("unknown key 'tre'") && warnings[0].contains("did you mean 'tree'?"),
        "expected nearest-match hint: {}",
        warnings[0]
    );
}

#[test]
fn validate_keys_reports_nested_unknown_keys_by_path() {
    let warnings = validate_keys("[keys]\nqiut = [\"q\"]\n\n[theme]\nacent = \"red\"\n");
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("unknown key 'keys.qiut'") && w.contains("did you mean 'quit'?")),
        "missing keys.qiut warning: {warnings:?}"
    );
    assert!(
        warnings.iter().any(
            |w| w.contains("unknown key 'theme.acent'") && w.contains("did you mean 'accent'?")
        ),
        "missing theme.acent warning: {warnings:?}"
    );
}

#[test]
fn validate_keys_omits_hint_when_nothing_close() {
    let warnings = validate_keys("completely_unrelated_setting = true\n");
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("unknown key 'completely_unrelated_setting'"));
    assert!(
        !warnings[0].contains("did you mean"),
        "should not guess for a distant key: {}",
        warnings[0]
    );
}

#[test]
fn deprecated_diff_mode_is_silently_folded_to_default() {
    let dir = std::env::temp_dir().join(format!(
        "mantis_cfg_diff_mode_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).unwrap();
    // Old flat diff_mode key; "stagged" is invalid, so migration falls back to All.
    fs::write(dir.join("mantis.toml"), "diff_mode = \"stagged\"\n").unwrap();

    let (config, path, error) = load(&dir);
    assert!(path.is_some());
    // After migrate_legacy_git_fields, the invalid value is silently replaced
    // by the default (All). No warning because diff_mode is a known deprecated key.
    assert_eq!(config.git.diff.mode, crate::app::DiffMode::All);
    assert!(
        error.is_none(),
        "deprecated key should not produce a warning: {:?}",
        error
    );

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn unknown_key_surfaces_as_warning_but_config_still_loads() {
    let dir = std::env::temp_dir().join(format!(
        "mantis_cfg_unknown_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).unwrap();
    // Valid TOML, valid value, but a typo'd key name.
    fs::write(
        dir.join("mantis.toml"),
        "[tree]\nwidth = 20\n\ntree_widht = 40\n",
    )
    .unwrap();

    let (config, path, error) = load(&dir);
    // The config still loads (the typo'd key is simply ignored)...
    assert!(path.is_some());
    assert_eq!(config.tree.width, Config::default().tree.width);
    // ...but the typo is surfaced with a suggestion.
    let msg = error.expect("unknown key should produce a warning");
    assert!(
        msg.contains("tree_widht"),
        "warning should name the bad key: {msg}"
    );

    fs::remove_dir_all(&dir).ok();
}

// Serialize env-var manipulation across parallel tests.

fn unique_migrate_tmp(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "mantis_migrate_{}_{}_{label}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    ))
}

#[test]
#[cfg(not(windows))]
fn migrate_renames_old_dir_to_new() {
    let tmp = unique_migrate_tmp("a");
    let old_dir = tmp.join("tree-viewer");
    let new_dir = tmp.join("mantis");
    fs::create_dir_all(&old_dir).unwrap();
    fs::write(old_dir.join("tv.toml"), b"# config").unwrap();
    fs::write(old_dir.join("tv.default.toml"), b"# default").unwrap();

    // The directories are passed in: other tests read XDG_CONFIG_HOME in parallel, and
    // pointing it at this temp dir let them create or move its contents mid-test.
    migrate_legacy_dir(&tmp.join("tree-viewer"), &tmp.join("mantis"));

    assert!(new_dir.exists(), "new dir created");
    assert!(!old_dir.exists(), "old dir renamed away");
    assert!(new_dir.join("mantis.toml").exists(), "tv.toml renamed");
    assert!(
        new_dir.join("mantis.default.toml").exists(),
        "tv.default.toml renamed"
    );
    fs::remove_dir_all(&tmp).ok();
}

#[test]
#[cfg(not(windows))]
fn migrate_skips_when_new_dir_exists() {
    let tmp = unique_migrate_tmp("b");
    let old_dir = tmp.join("tree-viewer");
    let new_dir = tmp.join("mantis");
    fs::create_dir_all(&old_dir).unwrap();
    fs::write(old_dir.join("tv.toml"), b"# config").unwrap();
    fs::create_dir_all(&new_dir).unwrap();

    // The directories are passed in: other tests read XDG_CONFIG_HOME in parallel, and
    // pointing it at this temp dir let them create or move its contents mid-test.
    migrate_legacy_dir(&tmp.join("tree-viewer"), &tmp.join("mantis"));

    assert!(
        old_dir.exists(),
        "old dir untouched when new dir already exists"
    );
    fs::remove_dir_all(&tmp).ok();
}

#[test]
#[cfg(not(windows))]
fn migrate_no_op_when_old_dir_absent() {
    let tmp = unique_migrate_tmp("c");
    fs::create_dir_all(&tmp).unwrap();

    // The directories are passed in: other tests read XDG_CONFIG_HOME in parallel, and
    // pointing it at this temp dir let them create or move its contents mid-test.
    migrate_legacy_dir(&tmp.join("tree-viewer"), &tmp.join("mantis"));

    assert!(
        !tmp.join("mantis").exists(),
        "nothing created when old dir absent"
    );
    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn legacy_keys_produce_no_validate_warnings() {
    let warnings =
        validate_keys("git_status = false\nignore_gitignore = true\ndiff_mode = \"all\"\n");
    assert!(
        warnings.is_empty(),
        "deprecated keys should not produce warnings: {:?}",
        warnings
    );
}

#[test]
fn save_returns_err_on_unwritable_dir() {
    let dir = scratch_dir("save_err");
    // Don't create the subdir — save to a non-existent path.
    let bad = dir.join("nonexistent").join("mantis.toml");
    let cfg = Config {
        tree: TreeConfig {
            width: 42,
            ..Default::default()
        },
        ..Config::default()
    };
    let result = save_changes(&Config::default(), &cfg, &bad);
    assert!(result.is_err(), "save to unwritable dir should fail");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn save_returns_ok_on_success_and_round_trips() {
    let dir = scratch_dir("save_ok");
    let path = dir.join("mantis.toml");
    let cfg = Config {
        tree: TreeConfig {
            width: 42,
            show_hidden: true,
            ..Default::default()
        },
        ..Config::default()
    };

    let result = save_changes(&Config::default(), &cfg, &path);
    assert!(result.is_ok(), "save should succeed: {:?}", result);

    // Round-trip: re-load and verify overrides survive, defaults remain.
    let loaded_raw = fs::read_to_string(&path).unwrap();
    let loaded: Config = toml::from_str(&loaded_raw).unwrap();
    assert_eq!(loaded.tree.width, 42);
    assert!(loaded.tree.show_hidden);
    assert!(!loaded.content.word_wrap); // falls back to default

    // Output is sparse — only non-default keys appear.
    assert!(loaded_raw.contains("width = 42"), "{loaded_raw}");
    assert!(
        !loaded_raw.contains("word_wrap"),
        "default leaked: {loaded_raw}"
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn unknown_key_still_warns_even_alongside_deprecated_keys() {
    let warnings = validate_keys("git_staus = true\n");
    assert!(
        warnings.iter().any(|w| w.contains("git_staus")),
        "typo on deprecated key should still warn: {:?}",
        warnings
    );
}

#[test]
fn legacy_flat_keys_produce_no_validate_warnings() {
    let warnings = validate_keys(
        "show_hidden = true\ntree_width = 40\nword_wrap = true\nsearch_context_lines = 3\n",
    );
    assert!(
        warnings.is_empty(),
        "deprecated keys should not produce warnings: {:?}",
        warnings
    );
}

#[test]
fn typo_on_moved_key_still_warns() {
    let warnings = validate_keys("scrol_percentage = true\n");
    assert!(
        warnings.iter().any(|w| w.contains("scrol_percentage")),
        "typo on moved key should still warn: {:?}",
        warnings
    );
}

#[test]
fn sparse_toml_emits_nested_git_form_not_flat_keys() {
    let mut cfg = Config::default();
    cfg.git.status = false;
    cfg.git.show_untracked = false;
    let out = sparse_toml(&cfg);
    // Should NOT contain the legacy flat key names.
    assert!(!out.contains("git_status"), "flat key leaked: {out}");
    // Should contain the new nested form.
    assert!(out.contains("[git]"), "missing [git] section: {out}");
    assert!(
        out.contains("status = false"),
        "missing status override: {out}"
    );
    // Round-trips: re-parsing yields the same effective values.
    let reparsed: Config = toml::from_str(&out).unwrap();
    assert!(!reparsed.git.status);
    assert!(!reparsed.git.show_untracked);
    // Defaults not in the output still resolve correctly.
    assert!(reparsed.git.show_deleted == Config::default().git.show_deleted);
}

#[test]
fn sparse_toml_emits_nested_tree_content_search_form() {
    let mut cfg = Config::default();
    cfg.tree.width = 50;
    cfg.content.word_wrap = true;
    cfg.search.context_lines = 5;
    let out = sparse_toml(&cfg);
    // Should contain the new nested sections, not flat keys.
    assert!(out.contains("[tree]"), "missing [tree] section: {out}");
    assert!(
        out.contains("[content]"),
        "missing [content] section: {out}"
    );
    assert!(out.contains("[search]"), "missing [search] section: {out}");
    assert!(out.contains("width = 50"), "missing width override: {out}");
    assert!(
        out.contains("word_wrap = true"),
        "missing word_wrap override: {out}"
    );
    assert!(
        out.contains("context_lines = 5"),
        "missing context_lines override: {out}"
    );
    // Flat legacy keys must not appear.
    assert!(!out.contains("tree_width"), "flat key leaked: {out}");
    assert!(
        !out.contains("search_context_lines"),
        "flat key leaked: {out}"
    );
    // Round-trips.
    let reparsed: Config = toml::from_str(&out).unwrap();
    assert_eq!(reparsed.tree.width, 50);
    assert!(reparsed.content.word_wrap);
    assert_eq!(reparsed.search.context_lines, 5);
}

#[test]
fn init_writes_static_keys_reference() {
    let dir = scratch_dir("static_keys");
    let user = dir.join("mantis.toml");
    init_config_dir(&user);

    // Static keys reference is written alongside user config.
    let static_keys = fs::read_to_string(dir.join("mantis.static.toml"))
        .expect("mantis.static.toml should be created");
    assert!(
        static_keys.contains("Reserved modal keybindings"),
        "missing header in static keys"
    );
    assert!(
        static_keys.contains("modal_keys"),
        "missing [modal_keys] section"
    );
    assert!(
        static_keys.contains("close"),
        "missing close binding documentation"
    );

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn refresh_static_keys_reference_rewrites_only_when_stale() {
    let dir = scratch_dir("static_keys_refresh");
    // Missing -> written.
    assert!(refresh_static_keys_reference(&dir));
    // Identical -> skipped.
    assert!(!refresh_static_keys_reference(&dir));
    // Stale (simulating an old version) -> rewritten to the current template.
    fs::write(dir.join("mantis.static.toml"), "# outdated\n").unwrap();
    assert!(refresh_static_keys_reference(&dir));

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn ui_config_is_exported_for_callers() {
    let ui = super::UiConfig::default();
    assert!(!ui.menu_bar);
}

fn save_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("mantis_save_changes_{}_{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn load_from(text: &str) -> Config {
    toml::from_str(text).unwrap()
}

#[test]
fn save_changes_edits_only_the_changed_key_and_keeps_comments() {
    let dir = save_dir("comments");
    let path = dir.join("mantis.toml");
    let original = "# Project config -- keep this header\n\n[tree]\n# Width of the tree pane.\nwidth = 30 # percent\nshow_hidden = false\n\n[keys]\ncontext_menu = [\"shift+F10\"] # reserved\n";
    fs::write(&path, original).unwrap();
    let previous = load_from(original);
    let mut current = previous.clone();
    current.tree.width = 45;

    assert!(save_changes(&previous, &current, &path).unwrap());
    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(saved, original.replace("width = 30", "width = 45"));
    assert_eq!(load_from(&saved).tree.width, 45);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn save_changes_without_changes_does_not_touch_the_file() {
    let dir = save_dir("noop");
    let path = dir.join("mantis.toml");
    let original = "# only a comment\n[tree]\nwidth = 30\n";
    fs::write(&path, original).unwrap();
    let config = load_from(original);
    assert!(!save_changes(&config, &config.clone(), &path).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn save_changes_adds_new_non_default_keys_sparsely() {
    let dir = save_dir("add");
    let path = dir.join("mantis.toml");
    let original = "# header\n[tree]\nwidth = 30\n";
    fs::write(&path, original).unwrap();
    let previous = load_from(original);
    let mut current = previous.clone();
    current.tree.show_hidden = true;
    current.content.word_wrap = !Config::default().content.word_wrap;

    save_changes(&previous, &current, &path).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(
        saved.starts_with("# header\n[tree]\nwidth = 30\n"),
        "{saved}"
    );
    assert!(saved.contains("show_hidden = true"), "{saved}");
    assert!(saved.contains("[content]"), "{saved}");
    assert!(
        !saved.contains("line_numbers"),
        "defaults must not be dumped: {saved}"
    );
    let reloaded = load_from(&saved);
    assert!(reloaded.tree.show_hidden);
    assert_eq!(reloaded.content.word_wrap, current.content.word_wrap);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn save_changes_creates_a_missing_file_and_refuses_to_clobber_invalid_toml() {
    let dir = save_dir("missing");
    let path = dir.join("mantis.toml");
    let previous = Config::default();
    let mut current = previous.clone();
    current.tree.width = 50;
    assert!(save_changes(&previous, &current, &path).unwrap());
    assert_eq!(
        load_from(&fs::read_to_string(&path).unwrap()).tree.width,
        50
    );

    fs::write(&path, "[tree\nwidth = ").unwrap();
    assert!(save_changes(&previous, &current, &path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "[tree\nwidth = ");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn save_changes_preserves_the_checked_in_project_config() {
    let original = include_str!("../../mantis.toml");
    let dir = save_dir("project");
    let path = dir.join("mantis.toml");
    fs::write(&path, original).unwrap();
    let previous = load_from(original);
    let mut current = previous.clone();
    current.git.status = !previous.git.status;

    save_changes(&previous, &current, &path).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    let changed: Vec<_> = original
        .lines()
        .zip(saved.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(saved.lines().count(), original.lines().count(), "{saved}");
    assert_eq!(changed.len(), 1, "exactly one line may change: {changed:?}");
    assert!(changed[0].1.contains("status"), "{changed:?}");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn tests_never_resolve_the_real_config_directory() {
    let _guard = CONFIG_HOME_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = config_dir().expect("a config dir");
    assert!(
        dir.starts_with(std::env::temp_dir()),
        "tests must not write the user's config: {dir:?}"
    );
}

// -- configs written while the plugin system existed ------------------------------

/// Loads `text` as a project-local `mantis.toml` and returns the config.
fn load_text(tag: &str, text: &str) -> Config {
    let dir = scratch_dir(tag);
    fs::write(dir.join("mantis.toml"), text).unwrap();
    let (config, _path, error) = load(&dir);
    fs::remove_dir_all(&dir).ok();
    assert_eq!(error, None, "the old config loads without a warning");
    config
}

#[test]
fn an_enabled_iconize_plugin_still_turns_icons_on() {
    // The plugin used to enable icons by itself, and old configs spell out
    // `icons = false` because the old saver wrote every key.
    let config = load_text(
        "old_iconize_on",
        "[tree]\nicons = false\n\n[plugins.iconize]\nenabled = true\nkind = \"process\"\npath = \"iconize\"\n",
    );
    assert!(config.tree.icons);
}

#[test]
fn a_disabled_or_missing_iconize_plugin_leaves_icons_alone() {
    let off = load_text("old_iconize_off", "[plugins.iconize]\nenabled = false\n");
    assert!(
        !off.tree.icons,
        "disabled plugin: icons stay at the default"
    );
    let none = load_text("old_iconize_none", "[plugins.markdown]\nenabled = true\n");
    assert!(!none.tree.icons, "other plugins say nothing about icons");
    let explicit = load_text(
        "old_iconize_explicit",
        "[tree]\nicons = true\n\n[plugins.iconize]\nenabled = false\n",
    );
    assert!(
        explicit.tree.icons,
        "an explicit tree.icons = true stays on"
    );
}

#[test]
fn a_malformed_plugins_table_never_resets_the_rest_of_the_config() {
    // A typed field here could fail the whole parse, and a failed parse falls
    // back to every default.
    for (tag, plugins) in [
        ("plugins_int", "plugins = 3\n"),
        ("plugins_list", "plugins = [1, 2]\n"),
        ("iconize_str", "[plugins]\niconize = \"yes\"\n"),
        ("enabled_str", "[plugins.iconize]\nenabled = \"yes\"\n"),
    ] {
        let text = format!("{plugins}\n[tree]\nwidth = 31\n");
        // `plugins = 3` must come before any table, so put it first.
        let config = load_text(tag, &text);
        assert_eq!(config.tree.width, 31, "{tag}: the other settings survive");
        assert!(!config.tree.icons, "{tag}: nothing enabled icons");
    }
}

#[test]
fn a_full_old_config_keeps_its_settings_and_gets_icons() {
    let config = load_text(
        "old_full",
        r#"[git]
ignore_gitignore = true
show_deleted = false
show_ignored = false
show_untracked = true
status = true

[git.diff]
mode = "all"
side_by_side = true

[plugins.dockerfile]
enabled = true
events = []
extensions = ["dockerfile"]
kind = "syntax"
path = "syntaxes/dockerfile.sublime-syntax"
syntax_file = "syntaxes/dockerfile.sublime-syntax"

[plugins.git-plugin]
enabled = true
events = []
extensions = []
kind = "process"
path = "mantis-plugin-git-plugin"

[plugins.iconize]
enabled = true
events = []
extensions = []
kind = "process"
path = "iconize"

[plugins.typescript]
enabled = true
events = []
extensions = ["ts", "tsx", "mts", "cts", "jsx"]
kind = "syntax"
path = "syntaxes/typescript.sublime-syntax"
syntax_file = "syntaxes/typescript.sublime-syntax"

[theme]
name = "synthwave84"

[tree]
icons = false
indent_guides = true
independent_scroll = false
show_hidden = true
width = 22
"#,
    );
    assert!(config.tree.icons, "the iconize plugin was on");
    assert_eq!(config.tree.width, 22);
    assert!(config.tree.show_hidden);
    assert!(config.git.diff.side_by_side);
    assert!(config.git.ignore_gitignore);
    assert_eq!(config.theme.name.as_deref(), Some("synthwave84"));
}

#[test]
fn the_migration_is_not_written_back_as_a_plugins_table() {
    let config = load_text("old_not_written", "[plugins.iconize]\nenabled = true\n");
    let saved = toml::to_string(&config).unwrap();
    assert!(!saved.contains("plugins"), "{saved}");
    assert!(saved.contains("icons = true"), "{saved}");
}

// -- notices: deprecated settings and key clashes ---------------------------------

#[test]
fn a_current_config_has_no_notices() {
    let config = load_text("notices_none", "[tree]\nwidth = 30\nicons = true\n");
    assert_eq!(config.notices, Vec::<Notice>::new());
}

#[test]
fn an_old_config_gets_a_notice_per_deprecated_setting() {
    let config = load_text(
        "notices_old",
        "show_hidden = true\n\n[plugins.iconize]\nenabled = true\n",
    );
    assert_eq!(config.notices.len(), 2, "{:?}", config.notices);
    let headlines: Vec<&str> = config.notices.iter().map(|n| n.headline.as_str()).collect();
    assert!(
        headlines.contains(&"`plugins` is deprecated"),
        "{headlines:?}"
    );
    assert!(
        headlines.contains(&"`show_hidden` is deprecated"),
        "{headlines:?}"
    );
    assert!(
        config.tree.icons && config.tree.show_hidden,
        "and they still apply"
    );
}

#[test]
fn a_key_bound_twice_in_the_config_gets_a_notice() {
    let config = load_text("notices_clash", "[keys]\ntoggle_wrap = [\"content:b\"]\n");
    assert_eq!(config.notices.len(), 1, "{:?}", config.notices);
    let headline = &config.notices[0].headline;
    assert!(
        headline.contains("`blame_line`") && headline.contains("`toggle_wrap`"),
        "{headline}"
    );
}

#[test]
fn notices_are_never_written_to_a_config_file() {
    let config = load_text("notices_not_saved", "show_hidden = true\n");
    assert!(!config.notices.is_empty());
    let saved = toml::to_string(&config).unwrap();
    assert!(!saved.contains("notices"), "{saved}");
}
