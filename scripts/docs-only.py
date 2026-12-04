#!/usr/bin/env python3
"""Tell CI whether a pull request changes only documentation.

A docs-only pull request needs no build or test run: the CI jobs keep their
names (so required checks still report) but skip their steps. Documentation is
Markdown anywhere, `docs/**`, `media/**` and `LICENSE`. Everything else counts
as code, including `mantis.toml` and `release-info.toml`, which the binary
embeds.

Usage: docs-only.py BASE   (for example origin/main; run from the repository root)
Prints `docs_only=true|false`; appends the same line to $GITHUB_OUTPUT when set.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys

DOCS = re.compile(r"\.md$|^docs/|^media/|^LICENSE$")


def docs_only(paths: list[str]) -> bool:
    """True when every changed path is documentation (and there is at least one)."""
    return bool(paths) and all(DOCS.search(path) for path in paths)


def changed_paths(base: str) -> list[str]:
    out = subprocess.run(
        ["git", "diff", "--name-only", f"{base}...HEAD"], capture_output=True, text=True, check=True
    ).stdout
    return [line for line in out.splitlines() if line]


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
