"""Tests for scripts/check-stable.sh, the 1.0 guard of the release workflow."""
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).parent / "check-stable.sh"


def check(version, stable):
    """Runs the guard in a throwaway git repository; stable is None, "" or file content."""
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(["git", "init", "-q"], cwd=tmp, check=True)
        if stable is not None:
            (Path(tmp) / "STABLE").write_text(stable)
        return subprocess.run(
            ["bash", str(SCRIPT), version], cwd=tmp, capture_output=True, text=True
        )


class CheckStableTests(unittest.TestCase):
    def test_a_version_below_one_is_allowed(self):
        self.assertEqual(check("0.22.0", None).returncode, 0)
        self.assertEqual(check("v0.5.0", None).returncode, 0)

    def test_one_point_zero_is_refused_without_stable(self):
        result = check("1.0.0", None)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("STABLE", result.stdout + result.stderr)
        self.assertIn("1.0.0", result.stdout + result.stderr)

    def test_a_later_major_is_refused_without_stable(self):
        self.assertNotEqual(check("2.3.1", None).returncode, 0)

    def test_an_empty_stable_file_does_not_count(self):
        self.assertNotEqual(check("1.0.0", "").returncode, 0)

    def test_a_leading_zero_is_not_read_as_octal(self):
        result = check("08.0.0", None)
        self.assertIn("STABLE", result.stdout + result.stderr)

    def test_a_bad_version_fails_closed(self):
        self.assertNotEqual(check("", "x\n").returncode, 0)
        self.assertNotEqual(check("abc", "x\n").returncode, 0)
        self.assertNotEqual(check("1.0.0-rc1", "x\n").returncode, 0)

    def test_one_point_zero_is_allowed_with_stable(self):
        self.assertEqual(check("1.0.0", "2026-12-05 https://example.com/issues/1\n").returncode, 0)


if __name__ == "__main__":
    unittest.main()
