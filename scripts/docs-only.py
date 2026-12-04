#!/usr/bin/env python3
"""Tell CI whether a pull request changes only documentation.

A docs-only pull request needs no build or test run: the CI jobs keep their
names (so required checks still report) but skip their steps. Documentation is
Markdown anywhere, everything under `docs/` (the mdBook sources, its
`book.toml`, theme and VHS tapes) and `media/` (screenshots, casts), and
`LICENSE`; nothing under those two directories is compiled into the binary.
Everything else counts as code, including `mantis.toml` and
`release-info.toml`, which the binary embeds. A rename or deletion always runs
the tests: the help popup's tests check that the `docs/src` pages it links to
exist.

Usage: docs-only.py BASE   (for example origin/main; run from the repository root)
Prints `docs_only=true|false`; appends the same line to $GITHUB_OUTPUT when set.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys

DOCS = re.compile(r"\.md$|^docs/|^media/|^LICENSE$")


def docs_only(changes: list[tuple[str, str]]) -> bool:
    """True when every change (git status letter, path) adds or modifies
    documentation, and there is at least one."""
    return bool(changes) and all(
        status[:1] in ("A", "M") and DOCS.search(path) for status, path in changes
    )


def changed_paths(base: str) -> list[tuple[str, str]]:
    out = subprocess.run(
        ["git", "diff", "--name-status", f"{base}...HEAD"], capture_output=True, text=True, check=True
    ).stdout
    changes = []
    for line in out.splitlines():
        status, *paths = line.split("\t")
        changes.append((status, paths[-1]))
    return changes


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    line = f"docs_only={'true' if docs_only(changed_paths(sys.argv[1])) else 'false'}"
    print(line)
    output = os.environ.get("GITHUB_OUTPUT")
    if output:
        with open(output, "a", encoding="utf-8") as fh:
            fh.write(line + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
