"""Tests for scripts/docs-only.py, which lets docs-only PRs skip build and tests."""
import importlib.util
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("docs_only", Path(__file__).parent / "docs-only.py")
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)
docs_only = mod.docs_only


class DocsOnlyTests(unittest.TestCase):
    def test_markdown_and_docs_are_documentation(self):
        self.assertTrue(docs_only(["AGENTS.md"]))
        self.assertTrue(docs_only(["docs/src/usage.md", "media/demo.gif", "LICENSE", "a/b/NOTES.md"]))

    def test_any_code_or_config_change_runs_the_tests(self):
        self.assertFalse(docs_only(["AGENTS.md", "src/main.rs"]))
        self.assertFalse(docs_only(["mantis.toml"]))
        self.assertFalse(docs_only(["release-info.toml"]))
        self.assertFalse(docs_only([".github/workflows/ci.yml"]))
        self.assertFalse(docs_only(["scripts/docs-only.py"]))

    def test_names_that_only_look_like_docs_are_code(self):
        self.assertFalse(docs_only(["src/docs/mod.rs"]))
        self.assertFalse(docs_only(["LICENSE.rs"]))
        self.assertFalse(docs_only(["notes.md.rs"]))

    def test_an_empty_diff_runs_the_tests(self):
        self.assertFalse(docs_only([]))


if __name__ == "__main__":
    unittest.main()
