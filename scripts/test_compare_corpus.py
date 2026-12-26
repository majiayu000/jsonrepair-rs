"""Exercise parity-corpus validation through the report CLI, without Cargo or pip."""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class ComparisonCorpusTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        scripts = self.root / "scripts"
        scripts.mkdir()
        for name in ("compare_competitors.py", "local_cli.py", "report_args.py"):
            shutil.copyfile(Path(__file__).with_name(name), scripts / name)
        self.script = scripts / "compare_competitors.py"
        self.corpus = self.root / "tests/fixtures/parity_cases.json"
        self.corpus.parent.mkdir(parents=True)
        self.output = self.root / "report.md"
        # A real subprocess echoes each case verbatim; no optional package is needed.
        (self.root / "json_repair.py").write_text(
            "def repair_json(value): return value\n", encoding="utf-8"
        )

    def run_report(self, cases):
        self.corpus.write_text(json.dumps({"schema_version": 1, "cases": cases}), encoding="utf-8")
        self.output.write_text("previous report", encoding="utf-8")
        return subprocess.run(
            [sys.executable, str(self.script), "--adapters", "python-json-repair",
             "--no-build-local", "--fail-on-difference", "--output", str(self.output)],
            cwd=self.root, env={**os.environ, "PYTHONPATH": str(self.root)},
            capture_output=True, text=True, timeout=15,
        )

    @staticmethod
    def case(name, target):
        return dict(name=name, category="test", source="synthetic", input="{}", expected=target)

    def test_empty_corpus_cannot_pass_without_comparing_anything(self):
        run = self.run_report([])
        self.assertEqual(run.returncode, 2, run.stderr)
        self.assertIn("non-empty cases array", run.stderr)
        self.assertEqual(self.output.read_text(encoding="utf-8"), "previous report")

    def test_duplicate_name_cannot_hide_an_earlier_case_result(self):
        run = self.run_report([self.case("sample", "[]"), self.case("sample", "{}")])
        self.assertEqual(run.returncode, 2, run.stderr)
        self.assertIn("duplicate parity case name 'sample'", run.stderr)
        self.assertEqual(self.output.read_text(encoding="utf-8"), "previous report")

    def test_distinct_cases_still_report_their_actual_results(self):
        run = self.run_report([self.case("mismatch", "[]"), self.case("match", "{}")])
        self.assertEqual(run.returncode, 1, run.stderr)
        report = self.output.read_text(encoding="utf-8")
        self.assertIn("| `mismatch` | `test` | `synthetic` | different", report)
        self.assertIn("| `match` | `test` | `synthetic` | exact |", report)
