"""Check benchmark build selection and provenance without executing adapters."""

import io
import unittest
from contextlib import redirect_stdout
from types import SimpleNamespace
from unittest.mock import MagicMock, patch

import benchmark_report as report


class BenchmarkBuildTests(unittest.TestCase):
    def run_report(self, raw, build=True, prior=False):
        argv = ["benchmark_report.py", "--adapters", raw, "--iterations", "1", "--warmups", "0"]
        if not build:
            argv.append("--no-build-local")
        calls = []
        local = MagicMock()
        local.__str__.return_value = "synthetic-cli"
        local.exists.side_effect = lambda: prior or "cargo" in calls

        def build_cli(root, *, release):
            self.assertEqual((root, release), (report.ROOT, True))
            calls.append("cargo")
            return local

        def spawn(cmd, **kwargs):
            calls.append(cmd[0])
            return SimpleNamespace(stdout=b"{}", stderr=b"", returncode=0)

        out = io.StringIO()
        with patch.object(report.sys, "argv", argv), \
                patch.object(report, "LOCAL_BIN", local), \
                patch.object(report, "build_local_cli", side_effect=build_cli), \
                patch.object(report, "build_cases", return_value=[report.Case("demo", "{}")]), \
                patch.object(report.shutil, "which", return_value=None), \
                patch.object(report, "python_repair_version", return_value="mock"), \
                patch.object(report, "rust_version", return_value="mock"), \
                patch.object(report.platform, "platform", return_value="mock"), \
                patch.object(report.platform, "processor", return_value="mock"), \
                patch.object(report.subprocess, "run", side_effect=spawn), redirect_stdout(out):
            self.assertEqual(report.main(), 0)
        return calls, out.getvalue()

    def test_whitespace_does_not_skip_build_or_reuse_old_binary(self):
        for prior in (True, False):
            calls, body = self.run_report("llm-json, jsonrepair-rs ", prior=prior)
            self.assertEqual(calls, ["cargo", "synthetic-cli"])
            self.assertIn("| ok |", body)
            self.assertIn("Rust adapter: `cargo build --release` completed for this run.", body)

    def test_prebuilt_and_unselected_reports_do_not_claim_a_build(self):
        calls, body = self.run_report("jsonrepair-rs", build=False, prior=True)
        self.assertEqual(calls, ["synthetic-cli"])
        self.assertIn("Rust adapter: `--no-build-local`; binary provenance not verified.", body)
        calls, body = self.run_report("llm-json")
        self.assertEqual(calls, [])
        self.assertIn("Rust adapter: not selected.", body)


if __name__ == "__main__":
    unittest.main()
