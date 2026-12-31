"""Exercise both report CLIs with relocated, synthetic Cargo artifacts."""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


@unittest.skipUnless(os.name == "posix", "uses executable shell fixtures")
class CargoArtifactTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.scripts = self.root / "scripts"
        self.scripts.mkdir()
        for source in ("benchmark_report.py", "compare_competitors.py", "local_cli.py", "report_args.py"):
            path = Path(__file__).with_name(source)
            if path.is_file():
                shutil.copy(path, self.scripts)
        corpus = self.root / "tests" / "fixtures" / "parity_cases.json"
        corpus.parent.mkdir(parents=True)
        case = dict(name="demo", category="fixture", source="synthetic",
                    input="{}", expected="{}")
        corpus.write_text(json.dumps(dict(schema_version=1, cases=[case])), encoding="utf-8")
        bindir = self.root / "bin"
        target = self.root / 'shared "target"'
        self.env = dict(os.environ, PATH=str(bindir) + os.pathsep + os.environ["PATH"],
                        CARGO_TARGET_DIR=str(target), FIXTURE_PYTHON=sys.executable)
        for profile in ("debug", "release"):
            self.executable(self.root / "target" / profile / "jsonrepair", "echo stale")
            self.executable(target / profile / "jsonrepair", "printf '{}'")
        # Model Cargo's distinction between quiet human output and JSON artifacts.
        self.executable(bindir / "cargo", """
profile=debug
json=no
for arg in "$@"; do
    case "$arg" in
        --release) profile=release ;;
        --message-format=json*) json=yes ;;
    esac
done
if [ "$json" = yes ]; then
    echo '{"reason":"compiler-artifact","target":{"kind":["lib"],"name":"jsonrepair","src_path":"/café/src/lib.rs"},"executable":null}'
    if [ -z "${MISSING_CLI:-}" ]; then
        path_json=$("$FIXTURE_PYTHON" -c 'import json, sys; print(json.dumps(sys.argv[1]))' "$CARGO_TARGET_DIR/$profile/jsonrepair") || exit 1
        printf '{"reason":"compiler-artifact","target":{"kind":["bin"],"name":"jsonrepair"},"executable":%s}\\n' "$path_json"
    fi
    echo '{"reason":"build-finished","success":true}'
fi
""")

    @staticmethod
    def executable(path, body):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("#!/bin/sh\n" + body + "\n", encoding="utf-8")
        path.chmod(0o755)

    def run_cli(self, script, *args):
        return subprocess.run([sys.executable, str(self.scripts / script), "--adapters",
                               "jsonrepair-rs", *args], env=self.env, capture_output=True,
                              text=True, timeout=20)

    def test_benchmark_measures_the_reported_release_executable(self):
        run = self.run_cli("benchmark_report.py", "--warmups", "0", "--iterations", "1")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(run.stdout.count("| ok |"), 7, run.stdout)

    def test_parity_checks_the_reported_debug_executable(self):
        run = self.run_cli("compare_competitors.py", "--fail-on-difference")
        self.assertEqual(run.returncode, 0, (run.stdout, run.stderr))
        self.assertIn("| `jsonrepair-rs` | 1 | 0 | 0 | 0 | 0 |", run.stdout)

    def test_cargo_json_is_utf8_even_in_the_c_locale(self):
        self.env.update(LC_ALL="C", PYTHONUTF8="0", PYTHONCOERCECLOCALE="0")
        for script, options, row, count in (
            ("benchmark_report.py", ["--warmups", "0", "--iterations", "1"], "| ok |", 7),
            ("compare_competitors.py", ["--fail-on-difference"],
             "| `jsonrepair-rs` | 1 | 0 | 0 | 0 | 0 |", 1),
        ):
            with self.subTest(script=script):
                run = self.run_cli(script, *options)
                self.assertEqual(run.returncode, 0, run.stderr)
                self.assertEqual(run.stdout.count(row), count, run.stdout)

    def test_no_build_uses_windows_exe_for_both_profiles(self):
        # Use runnable synthetic .exe files on POSIX. Simulate only the Windows
        # platform selection while loading each CLI, then run it on the host.
        for profile in ("debug", "release"):
            local = self.root / "target" / profile / "jsonrepair"
            local.rename(local.with_suffix(".exe"))
            self.executable(local.with_suffix(".exe"), "printf '{}'")
        bootstrap = (
            "import os, runpy, sys\n"
            "from unittest.mock import patch\n"
            "script = sys.argv.pop(1)\n"
            "sys.path.insert(0, os.path.dirname(script))\n"
            "runpy.run_path(script)  # Import host dependencies before selecting a filename.\n"
            "with patch.object(sys, 'platform', 'win32'):\n"
            "    main = runpy.run_path(script)['main']\n"
            "raise SystemExit(main())\n"
        )
        for script, options, row, count in (
            ("benchmark_report.py", ["--warmups", "0", "--iterations", "1"], "| ok |", 7),
            ("compare_competitors.py", ["--fail-on-difference"],
             "| `jsonrepair-rs` | 1 | 0 | 0 | 0 | 0 |", 1),
        ):
            with self.subTest(script=script):
                run = subprocess.run(
                    [sys.executable, "-c", bootstrap, str(self.scripts / script),
                     "--adapters", "jsonrepair-rs", "--no-build-local", *options],
                    env=self.env, capture_output=True, text=True, timeout=20,
                )
                self.assertEqual(run.returncode, 0, (run.stdout, run.stderr))
                self.assertEqual(run.stdout.count(row), count, run.stdout)

    def test_missing_artifact_fails_instead_of_reusing_the_old_binary(self):
        self.env["MISSING_CLI"] = "1"
        for script in ("benchmark_report.py", "compare_competitors.py"):
            with self.subTest(script=script):
                run = self.run_cli(script)
                self.assertNotEqual(run.returncode, 0)
                self.assertIn("Cargo did not report an executable", run.stderr)
