#!/usr/bin/env python3
"""Hold a pull request until the review bot has finished reviewing its head commit.

The owner's rule: a pull request auto-merges only when CI is green and no review comment
is unresolved, including the review bot's. Branch protection requires resolved threads, but
auto-merge does not wait for a review that is still running, so this job waits for it. Once
the check run `Kilo Code Review` of the head commit has completed (any conclusion), the job
passes and the thread-resolution rule decides.

Dependabot pull requests (the bot does not review them) and the generated release pull
request (title `chore(release): vX.Y.Z`) pass at once. Otherwise the job polls the check runs
of the head commit: no `Kilo Code Review` run within APPEAR seconds, or one that has not
completed within FINISH seconds, fails (fail closed); rerunning the job waits again. The job
itself is a check run on the same commit, so runs are matched by exact name.

Usage: wait-for-review.py
Environment: GH_TOKEN, REPO (owner/name), HEAD_SHA (the pull request head, not the merge
commit), PR_AUTHOR (login), PR_TITLE.
"""

from __future__ import annotations

import json
import os
import re
import sys
import time
import urllib.request
from typing import Any, Callable, Dict, List, Tuple

BOT_CHECK = "Kilo Code Review"
APPEAR = 5 * 60
FINISH = 20 * 60
POLL = 15
EXEMPT_AUTHORS = {"dependabot[bot]", "app/dependabot"}
# The release pull request is generated (scripts/release-pr.sh): its title starts with this.
RELEASE_PR = re.compile(r"^chore\(release\): v\d")

# typing aliases, not `X | Y`: CI runners may still run Python 3.9.
Run = Dict[str, Any]
PASS, WAIT, FAIL = "pass", "wait", "fail"


def decide(author: str, title: str, runs: List[Run], elapsed: float) -> Tuple[str, str]:
    """(PASS | WAIT | FAIL, reason) for one pull request, `elapsed` seconds into the wait."""
    if author in EXEMPT_AUTHORS:
        return PASS, f"{author} pull requests are not reviewed by the bot"
    if RELEASE_PR.match(title.lstrip()):
        return PASS, "a generated release pull request is not reviewed by the bot"
    reviews = [run for run in runs if run.get("name") == BOT_CHECK]
    if not reviews:
        if elapsed >= APPEAR:
            return FAIL, f"no `{BOT_CHECK}` check run appeared within {APPEAR // 60} minutes; rerun this job"
        return WAIT, f"waiting for the `{BOT_CHECK}` check run to appear"
    if all(run.get("status") == "completed" for run in reviews):
        return PASS, f"`{BOT_CHECK}` finished; unresolved review threads still block the merge"
    if elapsed >= FINISH:
        return FAIL, f"`{BOT_CHECK}` did not complete within {FINISH // 60} minutes; rerun this job"
    return WAIT, f"waiting for `{BOT_CHECK}` to complete"


PAGE = 100


def collect(fetch_page: Callable[[int], Tuple[List[Run], int]]) -> List[Run]:
    """Every check run: follow `page` until `total_count` runs are read or a page comes back short."""
    runs: List[Run] = []
    page = 1
    while True:
        batch, total = fetch_page(page)
        runs.extend(batch)
        if len(batch) < PAGE or len(runs) >= total:
            return runs
        page += 1


def fetch_runs(repo: str, sha: str, token: str) -> List[Run]:
    def fetch_page(page: int) -> Tuple[List[Run], int]:
        request = urllib.request.Request(
            f"https://api.github.com/repos/{repo}/commits/{sha}/check-runs?per_page={PAGE}&page={page}",
            headers={"Authorization": f"Bearer {token}", "Accept": "application/vnd.github+json"},
        )
        with urllib.request.urlopen(request, timeout=30) as response:
            body = json.load(response)
        return body.get("check_runs", []), body.get("total_count", 0)

    return collect(fetch_page)


def main() -> int:
    env = os.environ
    repo, sha, token = env.get("REPO", ""), env.get("HEAD_SHA", ""), env.get("GH_TOKEN", "")
    author, title = env.get("PR_AUTHOR", ""), env.get("PR_TITLE", "")
    if not (repo and sha and token):
        print(__doc__, file=sys.stderr)
        return 2
    start = time.monotonic()
    runs: List[Run] = []
    last = ""
    while True:
        elapsed = time.monotonic() - start
        try:
            runs = fetch_runs(repo, sha, token)
        except OSError as error:  # a transient API failure counts as "nothing new seen"
            print(f"[wait-for-review] GitHub API error: {error}", file=sys.stderr)
        verdict, reason = decide(author, title, runs, elapsed)
        message = f"[wait-for-review] {reason}"
        if verdict != WAIT or message != last:
            print(f"{message} (after {int(elapsed)}s)", flush=True)
            last = message
        if verdict != WAIT:
            return 0 if verdict == PASS else 1
        time.sleep(POLL)


if __name__ == "__main__":
    raise SystemExit(main())
