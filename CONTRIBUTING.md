# Contributing to mantis

`mantis` is a fast terminal file-tree viewer built with [ratatui](https://ratatui.rs).
Conventions (architecture, code style, testing layout) live in [AGENTS.md](AGENTS.md);
this page is just the quick start.

## Setup

- Stable Rust via [rustup](https://rustup.rs) (with `rustfmt` and `clippy`). The minimum supported
  Rust version is declared as `rust-version` in `Cargo.toml` and checked by the `msrv` CI job;
  raise it deliberately, in its own change.
- `git` on your `PATH` (diff, blame and history shell out to it).
- Optional: [`just`](https://github.com/casey/just) and
  [`pre-commit`](https://pre-commit.com) (`just setup` installs the hook, which only
  runs formatting and file-hygiene checks).

```sh
git clone https://github.com/ansromanov/mantis.git
cd mantis
just build        # or: cargo build
just run .        # or: cargo run -- .
```

Per OS:

- **Linux:** install Rust with rustup and a C linker (`build-essential` on Debian/Ubuntu,
  `base-devel` on Arch). `just` is in most package managers (or `cargo install just`).
- **macOS:** `xcode-select --install`, then rustup. `brew install just pre-commit` is optional.
  `just release` re-signs the binary with an ad-hoc signature.
- **Windows:** rustup with the MSVC toolchain (Visual Studio Build Tools, "Desktop development
  with C++") and Git for Windows. Run `just` recipes from Git Bash, or use plain `cargo` commands
  from PowerShell: `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`.
  The Python-based checks (`scripts/*.py`) need Python 3.

## Tests

```sh
just fast-test        # cargo test --lib: quick, deterministic
just test             # full cargo test
just test-e2e         # integration tests + whole-binary TUI smoke test (needs python3)
```

Tests sit next to the code in `*_test.rs` files; write the failing test first (see *Testing*
in [AGENTS.md](AGENTS.md)). Coverage is measured by CI with `cargo-llvm-cov`
(`.github/workflows/coverage.yml`, informational only); locally:
`cargo install cargo-llvm-cov && cargo llvm-cov --summary-only`.

## Benchmarks

Criterion benches live in `benches/performance.rs`. Run `cargo bench` locally. CI runs them
only on manual dispatch (`.github/workflows/bench.yml`) and as part of releases. Add a case
when you add a per-frame or large-input hot path.

## Before you open a PR

```sh
just check        # fmt --check, 800-line file limit, clippy -D warnings, lib tests (same gate as CI)
```

CI additionally runs the full test suite and an end-to-end smoke test
(`python3 scripts/ci-e2e.py`).

## Fuzzing

The ANSI and CSV parsers have `cargo-fuzz` targets in `fuzz/` (`ansi`, `csv_table`). They need
nightly Rust and `cargo install cargo-fuzz`:

```sh
cargo +nightly fuzz run ansi -- -max_total_time=60
cargo +nightly fuzz run csv_table -- -max_total_time=60
```

CI runs them for 60 s on pull requests touching `src/ansi.rs`, `src/csv_table.rs` or `fuzz/`, and
for 10 min each week (`.github/workflows/fuzz.yml`; not a required check). A panic, hang or huge
allocation is a bug: open an issue, add the failing input as a regression test next to the
parser, then fix it. Seed inputs live in `fuzz/corpus/<target>/seed-*`.

## Pull requests

- Open an issue first for anything bigger than a small fix (a pull request over 200 changed
  lines or 10 files must link one with `Closes #N`; CI checks it).
- Use Conventional Commit messages (`feat:`, `fix:`, `refactor:`, …); release notes and
  versions are generated from them.
- Add or update tests next to the code you change (see *Testing* in AGENTS.md).
- Update the relevant page in `docs/src/` for user-visible changes.
- Don't bump the version; the release workflow does that.
- Pull request titles also follow Conventional Commits; PRs are squash-merged.
- CI must be green. Maintainers merge; contributors don't need to worry about merge mechanics.

## Releases

Releases are cut by the maintainer through the manual `Release` workflow
(`.github/workflows/release.yml`, run on demand): it picks the SemVer bump from Conventional
Commits, builds binaries for Linux, macOS and Windows, publishes the GitHub release and
updates Homebrew and the AUR package (`aur.yml`). Only the maintainer publishes releases, so
don't edit `CHANGELOG.md` or versions in a pull request.

## Good first issues

Look for the [`good first issue`](https://github.com/ansromanov/mantis/labels/good%20first%20issue)
and [`help wanted`](https://github.com/ansromanov/mantis/labels/help%20wanted) labels. If you
want to take one, comment on it so work isn't duplicated. Documentation fixes, new themes in
`themes/` and extra tests are always welcome.

## Forges

Where mantis talks to a git host (for example links or bug reports), GitHub support comes first
and Gitea second; a feature that only works for one host should say so in its docs.

## Conduct

This project follows the [Contributor Covenant 2.1](CODE_OF_CONDUCT.md). Report problems as described there.
