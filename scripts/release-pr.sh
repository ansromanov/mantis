#!/usr/bin/env bash
# Keeps the release pull request up to date. .github/workflows/release-pr.yml runs it once a day
# and on demand. The next version comes from the Conventional Commits since the last tag
# (git-cliff --bumped-version and the [bump] rules in cliff.toml); scripts/set-version.sh writes
# it into Cargo.toml and Cargo.lock, CHANGELOG.md and release-info.toml (shown in the app's
# "what's new") are regenerated, and the result is pushed to the branch release/next with the pull
# request "chore(release): vX.Y.Z" whose description is the release notes. The owner merges that
# pull request to publish; release-tag.yml then tags the merge, and the tag starts release.yml.
# With nothing releasable since the last tag, an open release pull request is closed.
#
# Needs git, git-cliff and gh (GH_TOKEN). DRY_RUN=1 changes nothing remote and prints the plan.
set -euo pipefail

branch=release/next
last=$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2>/dev/null || true)
next=$(git-cliff --offline --bumped-version 2>/dev/null)
next="v${next#v}"
if [[ ! "$next" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "git-cliff gave no SemVer version: $next" >&2
  exit 1
fi
# Automation never decides 1.0 or a later major: a major version >= 1 needs the file STABLE.
scripts/check-stable.sh "$next"

open_pr() {
  [[ -n "${DRY_RUN:-}" ]] && return 0
  gh pr list --head "$branch" --state open --json number --jq '.[0].number // empty'
}

if [[ "$next" == "$last" ]]; then
  echo "Nothing to release since $last."
  pr=$(open_pr)
  if [[ -n "$pr" ]]; then
    gh pr close "$pr" --delete-branch --comment "No feat, fix, perf or breaking change since $last any more."
  fi
  exit 0
fi

git switch --quiet -C "$branch"
scripts/set-version.sh "${next#v}"
git-cliff --offline --tag "$next" --output CHANGELOG.md
# The release page and the app's "what's new" have their own title, so drop the leading heading.
git-cliff --offline --unreleased --tag "$next" --strip header --output /tmp/release-notes.md
sed -i.bak '1{/^## \[/d;}' /tmp/release-notes.md && rm -f /tmp/release-notes.md.bak
notes=$(cat /tmp/release-notes.md)
NOTES="$notes" VERSION="${next#v}" python3 - <<'PY'
import datetime
import os
import pathlib

# A TOML basic multi-line string: escape backslashes first, then any triple quote.
notes = os.environ["NOTES"].replace("\\", "\\\\").replace('"""', '\\"\\"\\"')
version = os.environ["VERSION"]
pathlib.Path("release-info.toml").write_text(
    f'version = "{version}"\n'
    f'date = "{datetime.date.today().isoformat()}"\n'
    f'whats_new = """\n{notes}"""\n'
    f'release_url = "https://github.com/ansromanov/mantis/releases/tag/v{version}"\n'
)
PY
body="Merging this publishes $next. Everything here is generated from the Conventional Commits since ${last:-the start}; it is refreshed daily and on demand, not on every merge.

$notes

[skip-tests: generated release pull request]"

git add Cargo.toml Cargo.lock CHANGELOG.md release-info.toml
git -c user.name="github-actions[bot]" -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
  commit --quiet -m "chore(release): $next"

if [[ -n "${DRY_RUN:-}" ]]; then
  echo "Would push $branch and open or update: chore(release): $next"
  git --no-pager show --stat --oneline HEAD
  printf '%s\n' "$body"
  exit 0
fi

git push --quiet --force origin "$branch"
pr=$(open_pr)
if [[ -n "$pr" ]]; then
  gh pr edit "$pr" --title "chore(release): $next" --body "$body"
else
  gh pr create --base main --head "$branch" --title "chore(release): $next" --body "$body" --label no-issue
fi
