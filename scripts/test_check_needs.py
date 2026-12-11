"""Tests for scripts/check-needs.py, the fail-closed check behind the `CI passed` job."""
import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("check_needs", Path(__file__).parent / "check-needs.py")
check_needs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check_needs)


def needs(**results):
    return {name: {"result": result} for name, result in results.items()}


class BadJobsTests(unittest.TestCase):
    def test_all_green_passes(self):
        self.assertEqual(check_needs.bad_jobs(needs(a="success", b="success"), ()), [])

    def test_a_failure_or_cancellation_fails(self):
        self.assertEqual(check_needs.bad_jobs(needs(a="success", b="failure"), ()), ["b"])
        self.assertEqual(check_needs.bad_jobs(needs(a="cancelled"), ()), ["a"])

    def test_skipped_is_allowed_only_for_listed_jobs_on_a_push(self):
        n = needs(a="success", pr_only="skipped", other="skipped")
        self.assertEqual(check_needs.bad_jobs(n, ("pr_only",), "push"), ["other"])

    def test_nothing_may_be_skipped_on_a_pull_request(self):
        n = needs(a="success", pr_only="skipped")
        self.assertEqual(check_needs.bad_jobs(n, ("pr_only",), "pull_request"), ["pr_only"])

    def test_no_needed_jobs_fails(self):
        self.assertNotEqual(check_needs.bad_jobs({}, ()), [])


if __name__ == "__main__":
    unittest.main()
