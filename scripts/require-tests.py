#!/usr/bin/env python3
"""Fail a pull request that changes production code without changing a test.

Development starts with a failing test, so a pull request that changes production
code must also add or change a test: a changed test file, or added test lines
(`#[test]`, `def test_`, an assertion) in a file with inline tests.

Usage: require-tests.py BASE   (for example origin/main; run from the repository root)

Escape hatch for changes that cannot have a test (a pure move, a comment): put
`[skip-tests: <reason>]` in the pull request title or body (passed in PR_TEXT) or in
a commit message since BASE.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys

ROOTS = ("src",)
SUFFIXES = (".rs",)
TEST_FILE = re.compile(
    r"(^|/)tests?/|_test\.(rs|py)$|(^|/)tests?\.rs$|(^|/)test_[^/]*\.py$|(^|/)tests?_[^/]*\.py$"
)
TEST_LINE = re.compile(r"^\+\s*(#\[(tokio::)?test\b|def test_|fn test_|(debug_)?assert(?![a-z])|self\.assert(?![a-z]))")
SKIP = "[skip-tests:"


def git(*args: str) -> str:
    return subprocess.run(["git", *args], capture_output=True, text=True, check=True).stdout


def production(path: str) -> bool:
    return (
        path.endswith(SUFFIXES)
        and any(path == root or path.startswith(root.rstrip("/") + "/") for root in ROOTS)
        and not TEST_FILE.search(path)
    )


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    base = sys.argv[1]
    changed = [p for p in git("diff", "--name-only", "--diff-filter=AM", f"{base}...HEAD").split("\n") if p]
    code = [p for p in changed if production(p)]
    if not code:
        print("[require-tests] no production code changed")
        return 0
    if any(TEST_FILE.search(p) for p in changed):
        print("[require-tests] production code and tests changed together")
        return 0
    added = git("diff", "--unified=0", f"{base}...HEAD", "--", *code).split("\n")
    if any(TEST_LINE.match(line) for line in added):
        print("[require-tests] the change adds test lines next to the code")
        return 0
    text = os.environ.get("PR_TEXT", "") + "\n" + git("log", "--format=%B", f"{base}..HEAD")
    if SKIP in text:
        reason = text[text.index(SKIP) + len(SKIP):].split("]", 1)[0].strip()
        print(f"[require-tests] skipped: {reason or 'no reason given'}")
        return 0
    print("[require-tests] production code changed without a test:")
    for path in code:
        print(f"  {path}")
    print(
        "Start with a failing test for the change. If it cannot have one, say why with"
        " [skip-tests: <reason>] in the pull request description."
    )
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
