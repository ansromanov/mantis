# Releasing

Releases are automatic except the decision to publish.

1. Once a day (03:00 UTC) and on demand, `.github/workflows/release-pr.yml` runs
   `scripts/release-pr.sh`; it does not run on every merge, so do not expect a release after each one.
   It takes the next version from the Conventional Commits since the last tag (`feat` bumps the
   minor version, `fix` and `perf` the patch version; while the version is `0.x` a breaking change
   bumps the minor version too), writes it into `Cargo.toml` and `Cargo.lock` with
   `scripts/set-version.sh`, regenerates `CHANGELOG.md` and `release-info.toml` (the app's
   "what's new") with `git-cliff`, and opens or updates the pull request `chore(release): vX.Y.Z`
   on the branch `release/next`; its description is the release notes. With nothing releasable
   since the last tag there is no such pull request.
   To refresh it on demand run `gh workflow run release-pr.yml` (or `just release-pr`; add
   `-f dry_run=true` to print the plan only). Dispatch it only when a release is due (a security
   fix, a broken release, a fix someone is waiting for) and say why.
2. **Only the owner merges that pull request to publish.** `release-tag.yml` tags the merge commit
   `vX.Y.Z`, and the tag starts `.github/workflows/release.yml`.
3. `release.yml` checks that the tag matches `Cargo.toml` and is on `main`, runs the full test
   suite on Linux (and Windows, best-effort), builds the binaries (Linux musl x86_64 and aarch64,
   macOS Apple Silicon and Intel, Windows x86_64), creates the GitHub release with the binaries,
   `SHA256SUMS` and the notes, updates the Homebrew formula (`Formula/mantis.rb`) and publishes
   the AUR package `mantis-bin` (`aur.yml`).

Nobody bumps a version, writes release notes or pushes a tag by hand.

## Re-running a release

If `release.yml` fails, fix the cause and run it again for the same tag from the Actions tab
(`workflow_dispatch`, input `tag`). The other inputs choose what to rebuild: `release_targets`
(`all`, `mac-linux`, `windows`), `test_targets` and `runner` (`github-hosted` or `self-hosted`).
Re-running works for tags made by this flow (older tags lack the scripts it uses).
Windows and macOS binaries are best-effort and can be attached by a later run. If something was
already published, release the next patch version instead. The AUR package can be republished
alone with the `AUR` workflow.

## 1.0

Automation never decides 1.0: a version with major number 1 or more is refused unless the file
`STABLE` (one line: the date and a link to the "Ready for 1.0" issue) exists in the repository
root. Only the owner adds it.

## Secrets

- `RELEASE_TOKEN`: a fine-grained token with contents and pull-request write access. The release
  pull request and the tag are created with it because a pull request or tag pushed with the
  default `GITHUB_TOKEN` starts no workflows.
- `DEPLOY_KEY`: lets the Homebrew formula commit reach `main`.
- `AUR_SSH_PRIVATE_KEY`: the AUR package publish (the job reports and does nothing without it).
