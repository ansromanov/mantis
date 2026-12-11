#!/usr/bin/env bash
# Writes the release version X.Y.Z into Cargo.toml and the mantis entry of Cargo.lock;
# scripts/release-pr.sh calls it.
set -euo pipefail
v="${1:?usage: set-version.sh X.Y.Z}"
if [[ ! "$v" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "set-version.sh needs a SemVer version, got: $v" >&2
  exit 2
fi
# Only the first line starting with `version = ` is the package version.
perl -0pi -e 's/^version = "[^"]+"/version = "'"$v"'"/m' Cargo.toml
perl -0pi -e 's/(name = "mantis"\nversion = ")[^"]+"/${1}'"$v"'"/' Cargo.lock
