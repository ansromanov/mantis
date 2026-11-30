#!/usr/bin/env python3
"""Fail a large pull request that does not link an issue.

The owner's rule: every large pull request is tied to an issue, and an agent opens
the issue itself (during analysis, when it finds an unrelated problem, for a request
made in chat, or right before the pull request when none exists).

Large means more than LINES changed lines (added + deleted) or more than FILES changed
files; lockfiles do not count toward the lines. An issue is linked by a closing or
reference keyword in the title or body: `Closes #12`, `Fixes owner/repo#12`,
`Refs #12`, `Part of #12`, or one of those keywords before an issue URL.

Usage: require-issue.py BASE   (for example origin/main; run from the repository root)
Environment: PR_TEXT (title and body) and PR_AUTHOR (login; Dependabot is exempt).
"""

from __future__ import annotations

import os
import re
import subprocess
import sys

LINES = 200
FILES = 10
LOCKFILES = re.compile(
    r"(^|/)(Cargo\.lock|package-lock\.json|pnpm-lock\.yaml|yarn\.lock|poetry\.lock|uv\.lock|go\.sum|flake\.lock)$"
)
EXEMPT_AUTHORS = {"dependabot[bot]", "app/dependabot"}
LINK = re.compile(
    r"\b(close[sd]?|fix(?:e[sd])?|resolve[sd]?|refs?|part\s+of)\b\s*:?\s+"
    r"(#\d+\b|[\w.-]+/[\w.-]+#\d+\b|https?://\S+/issues/\d+\b)",
    re.I,
)

Change = tuple[int | None, int | None, str]


def check(changes: list[Change], pr_text: str, author: str) -> tuple[bool, str]:
    """(passes, explanation) for one pull request."""
    if author in EXEMPT_AUTHORS:
        return True, f"[require-issue] {author} is exempt"
    lines = sum((added or 0) + (deleted or 0) for added, deleted, path in changes if not LOCKFILES.search(path))
    files = len(changes)
    if lines <= LINES and files <= FILES:
        return True, f"[require-issue] small change ({lines} lines, {files} files): no issue needed"
    match = LINK.search(pr_text)
    if match:
        return True, f"[require-issue] large change linked to an issue: {match.group(0)}"
    return False, (
        f"[require-issue] large change ({lines} lines, {files} files; limits {LINES} lines, {FILES} files)"
        " without a linked issue.\nOpen an issue that says what and why, then put `Closes #<number>`"
        " in the pull request description."
    )


def changes_since(base: str) -> list[Change]:
    out = subprocess.run(
        ["git", "diff", "--numstat", f"{base}...HEAD"], capture_output=True, text=True, check=True
    ).stdout
    result: list[Change] = []
    for row in out.splitlines():
        added, deleted, path = row.split("\t", 2)
        result.append((None if added == "-" else int(added), None if deleted == "-" else int(deleted), path))
    return result


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    ok, message = check(changes_since(sys.argv[1]), os.environ.get("PR_TEXT", ""), os.environ.get("PR_AUTHOR", ""))
    print(message)
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
