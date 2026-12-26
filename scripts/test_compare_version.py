"""Exercise optional version probes through the comparison CLI."""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


@unittest.skipUnless(os.name == "posix", "uses an executable shell fixture")
class VersionProbeTests(unittest.TestCase):
    def test_optional_version_probe_does_not_decide_case_results(self):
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
                "cases": [dict(name="sample", category="fixture", source="synthetic",
                               input="{}", expected="{}")],
            }), encoding="utf-8")
            adapter = root / "llm_json"
            env = dict(os.environ, PATH=str(root) + os.pathsep + os.environ["PATH"])
            output = root / "report.md"
            for probe, expected, result, code in (
                # A supported probe can write a diagnostic to the unused stream.
                ("printf 'v1.2'; printf '\\377' >&2", "v1.2", "{}", 0),
                ("printf '\\377'", "version unavailable", "{}", 0),
                # A failed probe may print a banner that resembles a version.
                ("printf 'v0.0'; exit 7", "version unavailable (exit 7)", "[]", 1),
                ("printf 'v2.0' >&2", "v2.0", "{}", 0),
            ):
                with self.subTest(probe=probe):
                    adapter.write_text(
                        '#!/bin/sh\nif [ "$1" = "--version" ]; then\n' + probe
                        + "\nelse\ncat >/dev/null\nprintf '%s' '" + result + "'\nfi\n",
                        encoding="utf-8",
                    )
                    adapter.chmod(0o755)
                    output.write_text("old report", encoding="utf-8")
                    run = subprocess.run(
                        [sys.executable, str(scripts / "compare_competitors.py"),
                         "--adapters", "llm-json", "--no-build-local", "--fail-on-difference",
                         "--output", str(output)],
                        env=env, capture_output=True, text=True, timeout=15,
                    )
                    self.assertEqual(run.returncode, code, run.stderr)
                    body = output.read_text(encoding="utf-8")
                    self.assertIn(f"| `llm-json` | {expected} |", body)
                    summary = "1 | 0 | 0" if code == 0 else "0 | 0 | 1"
                    self.assertIn(f"| `llm-json` | {summary} | 0 | 0 |", body)


if __name__ == "__main__":
    unittest.main()
