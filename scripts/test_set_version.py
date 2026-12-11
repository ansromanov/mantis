"""Tests for scripts/set-version.sh, which writes the release version into the version files."""
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).parent / "set-version.sh"

CARGO_TOML = '''[package]
name = "mantis"
version = "0.30.0"
edition = "2021"

[dependencies]
serde = { version = "1.0.1" }

[dependencies.other]
version = "0.30.0"
'''
CARGO_LOCK = '''version = 4

[[package]]
name = "other"
version = "0.30.0"

[[package]]
name = "mantis"
version = "0.30.0"
dependencies = ["other"]
'''


def run(version):
    """Runs the script in a throwaway directory and returns (result, Cargo.toml, Cargo.lock)."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "Cargo.toml").write_text(CARGO_TOML)
        (root / "Cargo.lock").write_text(CARGO_LOCK)
        args = ["bash", str(SCRIPT)] + ([version] if version else [])
        result = subprocess.run(args, cwd=tmp, capture_output=True, text=True)
        return result, (root / "Cargo.toml").read_text(), (root / "Cargo.lock").read_text()


class SetVersionTests(unittest.TestCase):
    def test_writes_the_package_version_only(self):
        result, toml, _ = run("0.31.0")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('name = "mantis"\nversion = "0.31.0"', toml)
        self.assertIn('[dependencies.other]\nversion = "0.30.0"', toml)
        self.assertIn('serde = { version = "1.0.1" }', toml)

    def test_updates_the_mantis_entry_in_the_lockfile_only(self):
        _, _, lock = run("0.31.0")
        self.assertIn('name = "mantis"\nversion = "0.31.0"', lock)
        self.assertIn('name = "other"\nversion = "0.30.0"', lock)

    def test_refuses_a_missing_or_malformed_version(self):
        self.assertNotEqual(run(None)[0].returncode, 0)
        self.assertNotEqual(run("v1")[0].returncode, 0)


if __name__ == "__main__":
    unittest.main()
