# AGENTS.md — mantis

> Canonical instructions for this repo, read by Claude Code and opencode
> (`.agent/` is symlinked as `.claude/` and `.opencode/`). Keep this file short:
> it deliberately has **no file tree and no symbol index** — they rot. Use
> `ls`/`grep` and the `//!` module docs at the top of every source file instead.

A fast terminal file-tree viewer built with ratatui: browse a filesystem, preview
files with syntax highlighting (`syntect`), fuzzy-search files and content, browse
git history/diff/blame (via the `git` CLI), switch themes — mouse and keyboard.

Single crate: library in `src/lib.rs`, binary in `src/main.rs`.

## Architecture in one page

- `app/` — the `App` state struct, key/mouse dispatch, file loading, per-frame `tick`.
- `ui/` — ratatui drawing. Each `draw_*` records its `Rect`/scroll offset on `App`
  for mouse hit-testing (always account for scroll offsets in click math).
- `tree.rs` — flat `Vec<TreeNode>` with explicit `depth`; expansion in a `HashSet`.
- `virtual_file.rs` — lazily indexed (mmap above a size threshold) large-file access.
- `app/content_query.rs` — one `line_count()` / `line_text(n)` abstraction over raw
  file, pretty-printed JSON, rendered markdown, etc.
- `git/` — shells out to `git` with graceful fallback; no libgit2.
- `actions.rs` — single registry of actions feeding the command palette, keymap, help.
- `theme.rs` / `themes/` — semantic color roles, not literal colors.

Conventions worth knowing:

1. **Sync event loop.** `crossterm` poll with a 16 ms timeout; no async runtime.
   The loop redraws at full rate only while input is recent; when idle it redraws only
   when `App::tick()` returns `true` (plus a 1 s heartbeat). Anything that changes the
   screen without input must make `tick()` report it.
2. **Overlay chain.** Key, mouse and draw dispatch all walk the same ordered list of
   overlays before falling through to tree/content. Keep the three in the same order.
3. **Fuzzy-filterable pickers** share a shape (query, items, filtered+scored, selected).
4. **No alt-modified keybindings** — Alt is unreliable across terminals. Use Ctrl,
   Shift (via char case) or unmodified keys only.
5. **Keybindings go through `Keymap`**, remappable in `mantis.toml` `[keys]`.

## Rust guidelines

- 4-space indent, 100-char lines, snake_case / PascalCase, imports grouped
  std → external → local, no wildcard imports (except `use super::*;` in tests).
- Doc comments on public items; every non-test file under `src/` opens with a short
  `//!` block saying what the module does. Update it when behaviour changes.
- **Errors:** `anyhow` only in `main` and `App::new`; file/git errors degrade to a
  status-bar message. No `unwrap`/`expect` in production paths. Don't `let _ =` away
  failures the user expects to see (config save, clipboard, external launch).
- **Per-frame work scales with what is visible**, not total data. Cache by revision.
- **A same-file reload must preserve view state** (scroll, cursor, selection); reset
  only on a genuine content switch.
- **One method per behaviour** — share helpers rather than copy-pasting near-duplicates;
  build the shared primitive when a second consumer is foreseeable.
- Index with `.get(i)` unless the bound is provable. Clamp selection after rebuilds.
- Add a `benches/performance.rs` case for new per-frame or large-input hot paths.
- **Production Rust files stay at or below 800 lines**, enforced by CI
  (`scripts/check-file-size.py`, `just file-size`). Split into a module directory
  (`src/app/`, `src/search/pickers/`) before a file reaches the limit. `*_test.rs`
  companions have no hard limit, but split them alongside the code they test.

## Testing

Every feature and fix starts with a failing test: write the test, run it and see it fail, then change the
code until it passes. CI (`scripts/require-tests.py`) fails a pull request that changes production code
without changing a test; for a change that cannot have one (a pure move, a comment), write
`[skip-tests: <reason>]` in the pull request description.

Tests are co-located in a sibling `_test.rs` (`src/foo.rs` → `src/foo_test.rs`), wired
with `#[cfg(test)] #[path = "foo_test.rs"] mod tests;`; the test file starts with
`use super::*;`. Black-box tests live in `tests/`. Test behaviour through public entry
points (`handle_key`, `handle_mouse`, parsers) rather than poking `App` fields, and use
`tempfile` for temp dirs. Add or update tests with every behaviour change; for pure
paint code say why it is untestable.

## Dev flow

```
just check     # fmt --check, clippy -D warnings, lib tests — same gate as CI
just test      # cargo test
just run PATH  # run the viewer
```

- CI (`.github/workflows/ci.yml`) runs fmt, clippy, the full test suite and an e2e smoke
  test on every PR and push to `main`.
- Commit messages follow Conventional Commits (`feat:`, `fix:`, `refactor:`, `ci:`…);
  the release workflow derives the next version from them with `git-cliff`.
- Releases come from the release pull request `chore(release): vX.Y.Z`, refreshed daily and on demand
  (see `RELEASING.md`); only the owner merges it. The version lives in `Cargo.toml` and is bumped by
  that pull request only — never in feature PRs.
- A large pull request (more than 200 changed lines without lockfiles, or more than 10 files) links an issue:
  `Closes #N`. Open the issue yourself when there is none, and also for a problem you find during other
  work or a request made in chat. CI checks it (`scripts/require-issue.py`); Dependabot is exempt.
- Describe what changed and why.
- Open the pull request first, without auto-merge: `gh pr create --title "fix: what changed" --body-file body.md`.
  Run `/code-review` on it and fix the confirmed findings and push. Then mark the review done with a
  comment that names the current head:
  `gh pr comment <url> --body "<!-- code-review: done --> head $(git rev-parse HEAD): findings fixed"` (run from the branch's checkout, after the push).
  Only then turn auto-merge on: `gh pr merge --auto --squash`. If a session ends before that, the scheduled
  `rearm` job (`dependabot-automerge.yml`, from `ansromanov/ci-workflows`) arms a pull request whose owner's marker
  names its current head, or merges it at once when it is already mergeable; a new commit voids the marker.
  To hold a marked pull request, convert it to a draft (turning auto-merge off is not enough). Then handle the review-bot threads (`gh-pr-threads wait|list|resolve`) and follow
  `gh pr checks --watch`. Never merge by hand or with `--admin`. Small tasks of one subsystem go into one pull
  request (`Closes #A`, `Closes #B`). Dependabot's pull requests get auto-merge from
  `dependabot-automerge.yml`; the same workflow arms a marked pull request as the owner (`RELEASE_TOKEN`).
- The review is the author's own `/code-review` and the marker comment above; there is no review-bot check in
  CI (the Kilo bot is not installed for this owner).
- User-visible changes update the matching page in `docs/src/`.
