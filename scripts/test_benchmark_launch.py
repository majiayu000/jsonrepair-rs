"""The benchmark CLI keeps other measurements when an adapter cannot start."""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


@unittest.skipUnless(os.name == "posix", "uses executable shell fixtures")
class AdapterLaunchTests(unittest.TestCase):
    def test_relative_path_keeps_the_adapter_found_in_the_calling_directory(self):
        with tempfile.TemporaryDirectory() as temporary:
            caller = Path(temporary)
            root = caller / "project"
            scripts = root / "scripts"
            scripts.mkdir(parents=True)
            for name in ("benchmark_report.py", "local_cli.py", "report_args.py"):
                shutil.copyfile(Path(__file__).with_name(name), scripts / name)
            adapter = caller / "bin" / "llm_json"
            adapter.parent.mkdir()
            adapter.write_text("#!/bin/sh\nprintf '{}\\n'\n", encoding="utf-8")
            adapter.chmod(0o755)

            for shadow in (False, True):
                if shadow:
                    decoy = root / "bin" / "llm_json"
                    decoy.parent.mkdir()
                    decoy.write_text("#!/bin/sh\necho 'wrong adapter' >&2; exit 7\n", encoding="utf-8")
                    decoy.chmod(0o755)
                with self.subTest(project_has_decoy=shadow):
                    run = subprocess.run(
                        [sys.executable, str(scripts / "benchmark_report.py"), "--adapters",
                         "llm-json", "--warmups", "0", "--iterations", "1"],
                        cwd=caller, env={**os.environ, "PATH": "bin"},
                        capture_output=True, text=True, timeout=20,
                    )
                    self.assertEqual(run.returncode, 0, run.stderr)
                    self.assertEqual(run.stdout.count("| ok |"), 7, run.stdout)
                    self.assertNotIn("| error |", run.stdout)

    def test_unlaunchable_prebuilt_adapter_does_not_discard_the_report(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            scripts = root / "scripts"
            scripts.mkdir()
            for name in ("benchmark_report.py", "local_cli.py", "report_args.py"):
                shutil.copyfile(Path(__file__).with_name(name), scripts / name)
            local = root / "target" / "release" / "jsonrepair"
            local.parent.mkdir(parents=True)
            # The other adapter must still run and contribute real timing rows.
            other = root / "llm_json"
            other.write_text("#!/bin/sh\ncat >/dev/null\nprintf '{}'\n", encoding="utf-8")
            other.chmod(0o755)
            env = dict(os.environ, PATH=str(root) + os.pathsep + os.environ["PATH"])
            output = root / "report.md"

            for mode in (0o644, 0o755):
                # A present file may lack execute permission, or its shebang may
                # still point to an interpreter that no longer exists.
                local.write_text("#!" + str(root / "missing-interpreter") + "\n", encoding="utf-8")
                local.chmod(mode)
                output.write_text("old report", encoding="utf-8")
                with self.subTest(mode=oct(mode)):
                    run = subprocess.run(
                        [sys.executable, str(scripts / "benchmark_report.py"), "--no-build-local",
                         "--adapters", "jsonrepair-rs,llm-json", "--iterations", "1",
                         "--warmups", "0", "--output", str(output)],
                        env=env, capture_output=True, text=True, timeout=20,
                    )
                    self.assertEqual(run.returncode, 0, run.stderr)
                    body = output.read_text(encoding="utf-8")
                    self.assertEqual(body.count("| error | could not start adapter:"), 7, body)
                    self.assertEqual(body.count("| ok |"), 7, body)
                    self.assertNotIn("`jsonrepair-rs` /", body.split("## Current Hotspots")[1])


if __name__ == "__main__":
    unittest.main()
