"""Exercise report output with POSIX paths that aren't printable UTF-8."""
import errno
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


@unittest.skipUnless(os.name == "posix", "uses POSIX byte paths and a shell adapter")
class BenchmarkPathTests(unittest.TestCase):
    def test_unavailable_local_binary_does_not_discard_other_timings(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            adapter = base / "llm_json"
            adapter.write_text("#!/bin/sh\nprintf '{}\\n'\n", encoding="utf-8")
            adapter.chmod(0o755)
            for dirname in (os.fsdecode(b"checkout-\xff"), "line\nbreak", "café"):
                with self.subTest(dirname=dirname):
                    root = base / dirname
                    try:
                        root.mkdir()
                    except OSError as exc:
                        # APFS rejects undecodable byte names. Keep the original
                        # byte-path case wherever supported; otherwise exercise
                        # the same repr escaping with a valid control character.
                        if exc.errno != errno.EILSEQ or dirname != os.fsdecode(b"checkout-\xff"):
                            raise
                        dirname = "checkout-\x01"
                        root = base / dirname
                        root.mkdir()
                    scripts = root / "scripts"
                    scripts.mkdir()
                    for name in ("benchmark_report.py", "report_args.py", "local_cli.py"):
                        shutil.copyfile(Path(__file__).with_name(name), scripts / name)
                    output = base / "report.md"
                    output.write_text("previous report", encoding="utf-8")
                    run = subprocess.run(
                        [sys.executable, str(scripts / "benchmark_report.py"), "--no-build-local",
                         "--adapters", "jsonrepair-rs,llm-json", "--warmups", "0",
                         "--iterations", "1", "--output", str(output)],
                        cwd=base, env={**os.environ, "PATH": str(base)},
                        capture_output=True, timeout=20,
                    )
                    body = output.read_text(encoding="utf-8")
                    self.assertEqual(run.returncode, 0, (run.stderr, len(body)))
                    rows = body.splitlines()
                    skipped = [line for line in rows if line.startswith("| jsonrepair-rs |")]
                    self.assertEqual(len(skipped), 7)
                    for line in skipped:
                        self.assertIn(" | skipped | ", line)
                        self.assertTrue(line.endswith(" does not exist |"), line)
                        self.assertIn(repr(dirname)[1:-1], line)
                    self.assertEqual(sum(line.startswith("| llm-json |") and " | ok |" in line
                                         for line in rows), 7)
