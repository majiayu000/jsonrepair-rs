"""Run the optimization gate against synthetic Criterion artifacts without Rust."""
import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path


SCRIPT = Path(__file__).with_name("opt_round.sh")
BENCHMARKS = (
    "valid_small", "broken_small", "valid_large_1k", "broken_large_1k",
    "nested_100", "comments_100", "string_escapes_200",
)


def estimate(point=0, lower=-0.02, upper=0.02):
    return {"mean": {"point_estimate": point, "confidence_interval": {
        "lower_bound": lower, "upper_bound": upper,
    }}}


@unittest.skipUnless(shutil.which("bash") and shutil.which("jq"), "requires bash and jq")
class OptimizationGateTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.script = self.root / "scripts" / SCRIPT.name
        self.script.parent.mkdir()
        shutil.copyfile(SCRIPT, self.script)

        # Keep the actual shell, jq, and awk gate; only replace cargo bench.
        bindir = self.root / "bin"
        bindir.mkdir()
        cargo = bindir / "cargo"
        cargo.write_text(
            '#!/bin/sh\nif [ "$1" = metadata ]; then\n'
            '  jq -n --arg dir "${FAKE_CARGO_TARGET:-$PWD/target}" \'{target_directory:$dir}\'\n'
            'fi\n', encoding="utf-8",
        )
        cargo.chmod(0o755)
        self.env = dict(os.environ, PATH=str(bindir) + os.pathsep + os.environ["PATH"])
        for name in ("CRITERION_HOME", "CARGO_TARGET_DIR", "FAKE_CARGO_TARGET"):
            self.env.pop(name, None)
        self.estimates = []
        for name in BENCHMARKS:
            path = self.root / "target" / "criterion" / name / "change" / "estimates.json"
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps(estimate()), encoding="utf-8")
            self.estimates.append(path)

    def gate(self, *options, env=None):
        return subprocess.run(
            ["bash", str(self.script), "--baseline", "fixture", "--skip-checks",
             "--no-save-report", "--reruns-on-regression", "0", *options],
            env=self.env if env is None else env, capture_output=True, text=True, timeout=20,
        )

    def test_gate_reads_active_criterion_estimates_not_stale_default(self):
        # Stale estimates say every benchmark improved. The active output
        # directory contains unchanged estimates, so strict mode must fail.
        for path in self.estimates:
            path.write_text(json.dumps(estimate(-0.2, -0.3, -0.1)), encoding="utf-8")
        locations = (
            ({"CRITERION_HOME": "criterion run", "CARGO_TARGET_DIR": "other"}, "criterion run"),
            ({"CARGO_TARGET_DIR": "target run"}, "target run/criterion"),
            ({"FAKE_CARGO_TARGET": str(self.root / "configured target")}, "configured target/criterion"),
        )
        for settings, active in locations:
            with self.subTest(settings=settings):
                for path in self.estimates:
                    dest = self.root / active / path.relative_to(self.root / "target/criterion")
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.write_text(json.dumps(estimate()), encoding="utf-8")
                run = self.gate("--require-all-improved", env={**self.env, **settings})
                self.assertEqual(run.returncode, 2, (run.stdout, run.stderr))
                self.assertIn("unchanged: 7", run.stdout)

    def test_unresolved_target_directory_does_not_fall_back_to_stale_estimates(self):
        (self.root / "bin/cargo").write_text("#!/bin/sh\nexit 1\n", encoding="utf-8")
        run = self.gate("--save-report")
        self.assertEqual(run.returncode, 3, (run.stdout, run.stderr))
        self.assertIn("target directory", run.stderr)
        self.assertNotIn("gate     :", run.stdout)
        self.assertFalse((self.root / ".omx").exists())

    def test_no_save_does_not_create_report_directories(self):
        result = self.gate()
        self.assertEqual(result.returncode, 0, (result.stdout, result.stderr))
        self.assertFalse((self.root / ".omx").exists())

    def test_no_save_ignores_an_unusable_report_path(self):
        marker = self.root / ".omx"
        marker.write_text("occupied", encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 0, (result.stdout, result.stderr))
        self.assertIn("gate     : PASS", result.stdout)
        self.assertEqual(marker.read_text(encoding="utf-8"), "occupied")

    def test_save_still_writes_the_report(self):
        result = self.gate("--save-report")
        self.assertEqual(result.returncode, 0, (result.stdout, result.stderr))
        reports = list((self.root / ".omx" / "reports").glob("opt-round-*.md"))
        self.assertEqual(len(reports), 1)
        self.assertIn("- Gate: **PASS**", reports[0].read_text(encoding="utf-8"))

    def test_invalid_epsilon_stops_before_benchmark_or_verdict(self):
        # These intervals are all regressions. A nonnumeric epsilon must not
        # silently turn them into a passing report through awk coercion.
        for path in self.estimates:
            path.write_text(json.dumps(estimate(0.2, 0.1, 0.3)), encoding="utf-8")
        for value in ("oops", "", "-0.01", "nan", "inf", "-inf", "1e999"):
            with self.subTest(value=value):
                run = self.gate("--save-report", "--eps", value)
                self.assertEqual(run.returncode, 1, (run.stdout, run.stderr))
                self.assertIn("--eps", run.stderr)
                self.assertNotIn("Running", run.stdout)
                self.assertNotIn("gate     :", run.stdout)
                self.assertFalse((self.root / ".omx").exists())

    def test_finite_epsilon_sets_the_strict_improvement_threshold(self):
        for path in self.estimates:
            path.write_text(json.dumps(estimate(-0.2, -0.3, -0.1)), encoding="utf-8")
        for value, code in (("0", 0), ("5e-2", 0), (".4", 2)):
            with self.subTest(value=value):
                run = self.gate("--require-all-improved", "--eps", value)
                self.assertEqual(run.returncode, code, (run.stdout, run.stderr))

    def test_invalid_estimates_stop_before_gate_verdict(self):
        missing = estimate()
        del missing["mean"]["point_estimate"]
        for raw in (
            json.dumps(missing), json.dumps(estimate(None)), json.dumps(estimate("0")),
            json.dumps(estimate(lower=False)), json.dumps(estimate(upper="0.02")),
            json.dumps(estimate(lower=0.02, upper=-0.02)), "{", "",
            json.dumps(estimate()) + "\n" + json.dumps(estimate()),
        ):
            with self.subTest(raw=raw):
                self.estimates[0].write_text(raw, encoding="utf-8")
                run = self.gate()
                self.assertEqual(run.returncode, 3, (run.stdout, run.stderr))
                self.assertIn("valid_small/change/estimates.json", run.stderr)
                self.assertNotIn("gate     :", run.stdout)

    def test_valid_intervals_keep_the_normal_and_strict_verdicts(self):
        self.assertEqual(self.gate().returncode, 0)
        self.assertEqual(self.gate("--require-all-improved").returncode, 2)
        for path in self.estimates:
            path.write_text(json.dumps(estimate(-0.2, -0.3, -0.1)), encoding="utf-8")
        run = self.gate("--require-all-improved")
        self.assertEqual(run.returncode, 0, (run.stdout, run.stderr))
        self.assertIn("improved : 7", run.stdout)


if __name__ == "__main__":
    unittest.main()
