"""Optional compiler metadata must not discard a CLI timing report."""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import benchmark_report as report


class RustVersionTests(unittest.TestCase):
    @unittest.skipUnless(os.name == "posix", "uses executable shell fixtures")
    def test_optional_rustc_metadata_does_not_discard_timings(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            rustc = root / "rustc"
            adapter = root / "llm_json"
            adapter.write_text("#!/bin/sh\ncat >/dev/null\nprintf '{}'\n", encoding="utf-8")
            adapter.chmod(0o755)
            env = dict(os.environ, PATH=str(root) + os.pathsep + os.environ["PATH"])
            output = root / "benchmark.md"
            for probe, expected in (
                ("pwd -P", str(report.ROOT.resolve())),
                ("printf 'rustc fixture'; printf '\\377' >&2", "rustc fixture"),
                ("printf '\\377'", "unavailable"),
                ("printf '  '", "unavailable"),
                ("printf 'not a version'; exit 7", "unavailable"),
            ):
                with self.subTest(probe=probe):
                    rustc.write_text("#!/bin/sh\n" + probe + "\n", encoding="utf-8")
                    rustc.chmod(0o755)
                    output.write_text("previous report", encoding="utf-8")
                    run = subprocess.run(
                        [sys.executable, report.__file__, "--adapters", "llm-json",
                         "--iterations", "1", "--warmups", "0", "--output", str(output)],
                        cwd=root, env=env, capture_output=True, text=True, timeout=15,
                    )
                    self.assertEqual(run.returncode, 0, run.stderr)
                    body = output.read_text(encoding="utf-8")
                    self.assertIn(f"Rust: `{expected}`", body)
                    self.assertEqual(body.count("| ok |"), 7)

    def test_probe_timeout_is_bounded_and_nonfatal(self):
        with patch.object(report.subprocess, "run",
                          side_effect=subprocess.TimeoutExpired(["rustc", "--version"], 5)) as run:
            self.assertEqual(report.rust_version(), "unavailable")
        self.assertGreater(run.call_args.kwargs["timeout"], 0)


if __name__ == "__main__":
    unittest.main()
