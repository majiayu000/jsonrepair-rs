"""An optional adapter's import probe cannot cancel the comparison report."""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import compare_competitors as report


class PrebuiltAvailabilityTests(unittest.TestCase):
    def test_prebuilt_directory_is_unavailable(self):
        path = Path(sys.executable).resolve().parent
        self.assertFalse(report.local_adapter(path).available()[0])

    @unittest.skipUnless(os.name == "posix", "POSIX execute permission")
    def test_regular_file_without_execute_permission_is_unavailable(self):
        path = Path(json.__file__).resolve()
        if not path.is_file() or os.access(path, os.X_OK):
            self.skipTest("standard library source is not a non-executable regular file")
        self.assertFalse(report.local_adapter(path).available()[0])

    def test_runnable_prebuilt_is_available(self):
        self.assertTrue(report.local_adapter(Path(sys.executable).resolve()).available()[0])


class ImportProbeTests(unittest.TestCase):
    def test_cli_ignores_binary_import_diagnostics_and_preserves_exit_status(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            scripts = root / "scripts"
            scripts.mkdir()
            for name in ("compare_competitors.py", "local_cli.py", "report_args.py"):
                shutil.copyfile(Path(__file__).with_name(name), scripts / name)
            fixtures = root / "tests" / "fixtures"
            fixtures.mkdir(parents=True)
            (fixtures / "parity_cases.json").write_text(json.dumps({
                "schema_version": 1,
                "cases": [dict(name="fixture", category="demo", source="synthetic",
                               input="{}", expected="{}")],
            }), encoding="utf-8")
            output = root / "report.md"
            env = dict(os.environ, PYTHONPATH=str(root), PYTHONDONTWRITEBYTECODE="1",
                       PYTHONIOENCODING="utf-8", PYTHONUTF8="1")
            for module, summary in (
                ("def repair_json(value): return value", "1 | 0 | 0 | 0 | 0"),
                ("raise ImportError('synthetic')", "0 | 0 | 0 | 0 | 1"),
            ):
                with self.subTest(module=module):
                    (root / "json_repair.py").write_text(
                        "import sys\nsys.stderr.buffer.write(bytes([255]))\n" + module + "\n",
                        encoding="utf-8",
                    )
                    output.write_text("old", encoding="utf-8")
                    run = subprocess.run(
                        [sys.executable, str(scripts / "compare_competitors.py"),
                         "--adapters", "python-json-repair", "--no-build-local",
                         "--fail-on-difference", "--output", str(output)],
                        capture_output=True, env=env, timeout=15,
                    )
                    self.assertEqual(run.returncode, 0, run.stderr)
                    self.assertIn(f"| `python-json-repair` | {summary} |",
                                  output.read_text(encoding="utf-8"))

    def test_slow_import_and_unlaunchable_interpreter_are_unavailable(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "slow_probe.py").write_text("import time\ntime.sleep(30)\n", encoding="utf-8")
            with patch.object(report, "ROOT", root), patch.object(report, "IMPORT_PROBE_TIMEOUT", 0.2):
                ready, reason = report.python_package_available(sys.executable, "slow_probe")
                self.assertFalse(ready)
                self.assertIn("timed out", reason)
                ready, reason = report.python_package_available(str(root / "missing-python"), "slow_probe")
                self.assertFalse(ready)
                self.assertIn("could not start", reason)


if __name__ == "__main__":
    unittest.main()
