"""Tests for scripts/wait-for-review.py, the review-bot-finished gate."""
import importlib.util
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "wait_for_review", Path(__file__).parent / "wait-for-review.py"
)
wfr = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(wfr)
decide = wfr.decide

DONE = {"name": "Kilo Code Review", "status": "completed", "conclusion": "success"}
RUNNING = {"name": "Kilo Code Review", "status": "in_progress", "conclusion": None}
SELF = {"name": "review bot finished", "status": "in_progress", "conclusion": None}
OTHER = {"name": "CI passed", "status": "completed", "conclusion": "success"}


class WaitForReviewTests(unittest.TestCase):
    def test_dependabot_passes_at_once(self):
        self.assertEqual(decide("dependabot[bot]", "chore(deps): bump x", [], 0)[0], "pass")
        self.assertEqual(decide("app/dependabot", "chore(deps): bump x", [], 0)[0], "pass")

    def test_the_release_pr_passes_at_once(self):
        self.assertEqual(decide("owner", "chore(release): v1.2.3", [], 0)[0], "pass")
        self.assertEqual(decide("owner", "chore(release): v0.10.0-rc.1", [], 0)[0], "pass")

    def test_a_similar_title_is_not_the_release_pr(self):
        self.assertEqual(decide("owner", "chore(release): tidy", [], 0)[0], "wait")
        self.assertEqual(decide("owner", "feat: chore(release): v1.2.3", [], 0)[0], "wait")

    def test_waits_while_the_review_has_not_appeared(self):
        self.assertEqual(decide("owner", "feat: x", [OTHER, SELF], 299)[0], "wait")

    def test_fails_when_the_review_never_appears_and_says_which(self):
        verdict, reason = decide("owner", "feat: x", [OTHER, SELF], 300)
        self.assertEqual(verdict, "fail")
        self.assertIn("appear", reason)
        self.assertIn("5 minutes", reason)

    def test_waits_while_the_review_runs(self):
        self.assertEqual(decide("owner", "feat: x", [RUNNING, SELF], 2699)[0], "wait")

    def test_fails_when_the_review_does_not_complete_and_says_which(self):
        verdict, reason = decide("owner", "feat: x", [RUNNING, SELF], 2700)
        self.assertEqual(verdict, "fail")
        self.assertIn("complete", reason)
        self.assertIn("45 minutes", reason)

    def test_passes_when_the_review_completed_with_any_conclusion(self):
        for conclusion in ("success", "failure", "neutral", "cancelled", "timed_out"):
            with self.subTest(conclusion=conclusion):
                run = dict(DONE, conclusion=conclusion)
                self.assertEqual(decide("owner", "feat: x", [run, SELF], 10)[0], "pass")

    def test_does_not_wait_for_itself(self):
        self.assertEqual(decide("owner", "feat: x", [DONE, SELF], 10)[0], "pass")

    def test_every_review_run_must_complete(self):
        self.assertEqual(decide("owner", "feat: x", [DONE, RUNNING], 10)[0], "wait")

    def test_the_name_must_match_exactly(self):
        lookalike = dict(DONE, name="Kilo Code Review (beta)")
        self.assertEqual(decide("owner", "feat: x", [lookalike], 10)[0], "wait")


class CollectTests(unittest.TestCase):
    def pages(self, sizes):
        """A fake API: pages of the given sizes; returns (fetch_page, calls)."""
        total = sum(sizes)
        calls = []

        def fetch(page):
            calls.append(page)
            return [{"name": f"run{page}-{i}"} for i in range(sizes[page - 1])], total

        return fetch, calls

    def test_follows_every_page(self):
        fetch, calls = self.pages([100, 100, 7])
        self.assertEqual(len(wfr.collect(fetch)), 207)
        self.assertEqual(calls, [1, 2, 3])

    def test_stops_after_a_short_page(self):
        fetch, calls = self.pages([3])
        self.assertEqual(len(wfr.collect(fetch)), 3)
        self.assertEqual(calls, [1])

    def test_a_full_last_page_needs_no_extra_request(self):
        fetch, calls = self.pages([100, 100])
        self.assertEqual(len(wfr.collect(fetch)), 200)
        self.assertEqual(calls, [1, 2])


if __name__ == "__main__":
    unittest.main()
