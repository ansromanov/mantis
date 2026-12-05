#!/usr/bin/env bash
# The 1.0 guard of the release workflow: automation never decides 1.0. A version with a major
# number >= 1 is refused unless the file STABLE (one line: date and link to the "Ready for 1.0"
# issue) exists in the repository root and is not empty. See docs/versioning.md in meta-project.
# Usage: scripts/check-stable.sh X.Y.Z   (run inside the repository)
set -euo pipefail

version=${1#v}
major=${version%%.*}
if (( 10#$major >= 1 )) && [[ ! -s "$(git rev-parse --show-toplevel)/STABLE" ]]; then
  echo "::error::Refusing to release v$version: major version >= 1 needs the owner's decision."
  echo "Add a file STABLE (one line: date and link to the 'Ready for 1.0' issue) to the repository root."
  exit 1
fi
