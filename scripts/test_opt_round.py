"""Run the optimization gate against synthetic Criterion artifacts without Rust."""
from contextlib import contextmanager
import json
import os
import shutil
import subprocess
import sys
import textwrap
import tempfile
import time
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
        cargo.write_text("#!" + sys.executable + "\n" + textwrap.dedent("""\
            import json, os, shutil, sys
            from pathlib import Path
            if sys.argv[1] == "metadata":
                print(json.dumps({"target_directory":
                    os.environ.get("FAKE_CARGO_TARGET", str(Path.cwd() / "target"))}))
            elif sys.argv[1] == "bench" and "--baseline" in sys.argv:
                print("synthetic benchmark progress")
                src = Path(os.environ["FAKE_ESTIMATES"])
                count = src / "pass-count"
                current = int(count.read_text()) + 1 if count.exists() else 1
                count.write_text(str(current))
                for path in src.glob("*/change/estimates.json"):
                    relative = path.relative_to(src)
                    if (current == int(os.environ.get("OMIT_PASS", "0"))
                            and relative.parts[0] == "valid_small"):
                        continue
                    dest = Path(os.environ["CRITERION_HOME"]) / relative
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(path, dest)
            """), encoding="utf-8")
        cargo.chmod(0o755)
        self.fixtures = self.root / "fixtures"
        self.env = dict(os.environ, PATH=str(bindir) + os.pathsep + os.environ["PATH"],
                        FAKE_ESTIMATES=str(self.fixtures))
        for name in ("CRITERION_HOME", "CARGO_TARGET_DIR", "FAKE_CARGO_TARGET", "OMIT_PASS"):
            self.env.pop(name, None)
        self.estimates = []
        for name in BENCHMARKS:
            path = self.fixtures / name / "change" / "estimates.json"
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps(estimate()), encoding="utf-8")
            self.estimates.append(path)

    def gate(self, *options, env=None):
        return subprocess.run(
            ["bash", str(self.script), "--baseline", "fixture", "--skip-checks",
             "--no-save-report", "--reruns-on-regression", "0", *options],
            env=self.env if env is None else env, capture_output=True, text=True, timeout=20,
        )

    def test_scratch_directories_cannot_supply_a_baseline(self):
        active = self.root / "criterion"
        bench = active / BENCHMARKS[-1]
        for name in ("new", "change"):
            (bench / name).mkdir(parents=True)
            (bench / name / "estimates.json").write_bytes(b"old estimate")
        aliases = ("new", "change", "./new", "change/", str(bench / "new"))
        for baseline in aliases:
            with self.subTest(baseline=baseline):
                run = self.gate("--baseline", baseline, "--save-report",
                                env={**self.env, "CRITERION_HOME": str(active)})
                self.assertEqual(run.returncode, 1, (run.stdout, run.stderr))
                self.assertIn("--baseline must name a saved baseline", run.stderr)
                self.assertFalse((self.fixtures / "pass-count").exists())
                self.assertFalse((self.root / ".omx").exists())
        for name in ("new", "change"):
            self.assertEqual((bench / name / "estimates.json").read_bytes(), b"old estimate")

    def test_gate_reads_active_criterion_estimates_not_stale_default(self):
        # Stale estimates say every benchmark improved. The active output
        # directory contains unchanged estimates, so strict mode must fail.
        for path in self.estimates:
            stale = self.root / "target/criterion" / path.relative_to(self.fixtures)
            stale.parent.mkdir(parents=True)
            stale.write_text(json.dumps(estimate(-0.2, -0.3, -0.1)), encoding="utf-8")
        locations = (
            {"CRITERION_HOME": "criterion run", "CARGO_TARGET_DIR": "other"},
            {"CARGO_TARGET_DIR": "target run"},
            {"FAKE_CARGO_TARGET": str(self.root / "configured target")},
        )
        for settings in locations:
            with self.subTest(settings=settings):
                run = self.gate("--require-all-improved", env={**self.env, **settings})
                self.assertEqual(run.returncode, 2, (run.stdout, run.stderr))
                self.assertIn("unchanged: 7", run.stdout)

    def test_zero_padded_rerun_counts_use_decimal(self):
        # Omit one estimate on the last requested pass. The gate must reach
        # that pass, so neither an arithmetic error nor octal voting can pass.
        for path in self.estimates:
            path.write_text(json.dumps(estimate(0.2, 0.1, 0.3)), encoding="utf-8")
        for raw, final_pass in (("08", 9), ("010", 11)):
            with self.subTest(raw=raw):
                count = self.fixtures / "pass-count"
                if count.exists():
                    count.unlink()
                run = self.gate("--reruns-on-regression", raw,
                                env={**self.env, "OMIT_PASS": str(final_pass)})
                self.assertEqual(run.returncode, 3, (run.stdout, run.stderr))
                self.assertIn(f"Baseline Comparison pass {final_pass} ", run.stdout)
                self.assertEqual(count.read_text(), str(final_pass))
                self.assertNotIn("gate     :", run.stdout)

    def test_prior_estimate_cannot_fill_a_gap_in_any_pass(self):
        # Even a successful benchmark command may no longer emit an expected
        # case. Old data in the active directory is not a current measurement.
        for stage, omit, reruns in (("primary", 1, 0), ("rerun", 2, 1), ("control", 2, 0)):
            with self.subTest(stage=stage):
                count = self.fixtures / "pass-count"
                if count.exists():
                    count.unlink()
                data = json.dumps(estimate(0.2, 0.1, 0.3) if omit == 2
                                  else estimate(-0.2, -0.3, -0.1))
                for path in self.estimates:
                    path.write_text(data, encoding="utf-8")
                active = self.root / stage
                stale = active / "valid_small/change/estimates.json"
                stale.parent.mkdir(parents=True)
                stale.write_text(data, encoding="utf-8")
                run = self.gate("--require-all-improved", "--reruns-on-regression", str(reruns),
                                env={**self.env, "CRITERION_HOME": str(active), "OMIT_PASS": str(omit)})
                self.assertEqual(run.returncode, 3, (run.stdout, run.stderr))
                self.assertIn("valid_small/change/estimates.json", run.stderr)
                self.assertNotIn("gate     :", run.stdout)
                self.assertEqual(stale.read_text(encoding="utf-8"), data)

    @contextmanager
    def paused_gate(self, env):
        # Pause the benchmark after the gate has staged its Criterion directory.
        slow_bin = self.root / "paused-bin"
        slow_bin.mkdir()
        cargo = slow_bin / "cargo"
        cargo.write_text(
            '#!/bin/sh\n: > "$STARTED"\n'
            'while [ ! -f "$RELEASE" ]; do sleep 0.05; done\n'
            'exec "$REAL_CARGO" "$@"\n', encoding="utf-8",
        )
        cargo.chmod(0o755)
        started, release = self.root / "started", self.root / "release"
        paused = {**env, "PATH": str(slow_bin) + os.pathsep + env["PATH"],
                  "REAL_CARGO": str(self.root / "bin/cargo"),
                  "STARTED": str(started), "RELEASE": str(release)}
        with subprocess.Popen(
            ["bash", str(self.script), "--baseline", "fixture", "--skip-checks", "--no-save-report"],
            env=paused, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        ) as owner:
            try:
                deadline = time.monotonic() + 5
                while not started.exists() and owner.poll() is None and time.monotonic() < deadline:
                    time.sleep(0.02)
                self.assertTrue(started.exists(), "first comparison never reached Cargo")
                yield owner, release
            finally:
                release.touch()
                owner.communicate(timeout=15)

    def test_overlapping_gates_cannot_supply_each_others_missing_estimates(self):
        # Without exclusion, a second run leaves a valid_small row behind and
        # the incomplete producer incorrectly passes using the other run's data.
        shared = {**self.env, "CRITERION_HOME": str(self.root / "shared criterion")}
        partial = self.root / "incomplete fixtures"
        shutil.copytree(self.fixtures, partial)
        (partial / "valid_small/change/estimates.json").unlink()
        with self.paused_gate({**shared, "FAKE_ESTIMATES": str(partial)}) as (first, release):
            overlap = self.gate(env=shared)
            independent = self.gate(env={**self.env, "CRITERION_HOME": str(self.root / "other")})
            release.touch()
            stdout, stderr = first.communicate(timeout=15)
        self.assertEqual((overlap.returncode, first.returncode), (4, 3),
                         (overlap.stdout, overlap.stderr, stdout, stderr))
        self.assertIn("in use", overlap.stderr)
        self.assertNotIn("gate     :", overlap.stdout)
        self.assertIn("valid_small/change/estimates.json", stderr)
        self.assertEqual(independent.returncode, 0, (independent.stdout, independent.stderr))
        retry = self.gate(env=shared)
        self.assertEqual(retry.returncode, 0, (retry.stdout, retry.stderr))

    @unittest.skipUnless(os.name == "posix", "requires POSIX process signals")
    def test_terminating_only_gate_process_preserves_reservation_until_benchmark_stops(self):
        shared = {**self.env, "CRITERION_HOME": str(self.root / "criterion")}
        with self.paused_gate(shared) as (owner, release):
            owner.terminate()
            overlap = self.gate(env=shared)
            release.touch()
            owner.communicate(timeout=15)
        self.assertEqual(overlap.returncode, 4, (overlap.stdout, overlap.stderr))
        self.assertEqual(owner.returncode, 143)
        self.assertEqual(self.gate(env=shared).returncode, 0)

    def test_failed_benchmark_keeps_previous_estimates_and_named_baseline(self):
        active = self.root / "previous run"
        bench = active / "valid_small"
        for kind in ("change", "fixture"):
            path = bench / kind / "estimates.json"
            path.parent.mkdir(parents=True)
            path.write_text(kind, encoding="utf-8")
        (self.root / "bin/cargo").write_text("#!/bin/sh\nexit 17\n", encoding="utf-8")
        run = self.gate(env={**self.env, "CRITERION_HOME": str(active)})
        self.assertEqual(run.returncode, 17, (run.stdout, run.stderr))
        self.assertNotIn("gate     :", run.stdout)
        for kind in ("change", "fixture"):
            self.assertEqual((bench / kind / "estimates.json").read_text(encoding="utf-8"), kind)
        self.assertEqual(list(active.glob(".opt-round.*")), [])

    def test_partial_refresh_restores_previous_set_on_cargo_or_artifact_failure(self):
        for cargo_status, expected in ((17, 17), (0, 3)):
            with self.subTest(cargo_status=cargo_status):
                active = self.root / f"previous-{cargo_status}"
                # One case has old evidence; another is being emitted for the first time.
                old = active / "valid_small/change/estimates.json"
                baseline = active / "valid_small/fixture/estimates.json"
                new = active / "broken_small/change/estimates.json"
                for path in (old, baseline):
                    path.parent.mkdir(parents=True)
                    path.write_bytes(b"old evidence\n")
                (self.root / "bin/cargo").write_text(
                    '#!/bin/sh\n'
                    'for bench in valid_small broken_small; do\n'
                    '  dir="$CRITERION_HOME/$bench/change"\n'
                    '  mkdir -p "$dir"\n'
                    '  echo partial > "$dir/estimates.json"\n'
                    'done\n'
                    f'exit {cargo_status}\n', encoding="utf-8",
                )
                run = self.gate(env={**self.env, "CRITERION_HOME": str(active)})
                self.assertEqual(run.returncode, expected, (run.stdout, run.stderr))
                self.assertNotIn("gate     :", run.stdout)
                self.assertEqual(old.read_bytes(), b"old evidence\n")
                self.assertFalse(new.exists())
                self.assertEqual(baseline.read_bytes(), b"old evidence\n")
                self.assertEqual(list(active.glob(".opt-round.*")), [])

    def test_invalid_complete_refresh_restores_the_previous_estimate_set(self):
        # Cargo emits all seven files and exits successfully. The last one is
        # present, but its interval is unusable; the whole pass must roll back.
        active = self.root / "invalid complete pass"
        previous = {}
        for index, fixture in enumerate(self.estimates):
            if index % 2 == 0:
                saved = active / fixture.relative_to(self.fixtures)
                saved.parent.mkdir(parents=True)
                previous[saved] = (json.dumps(estimate(index / 100, -0.1, 0.1)) + "\n").encode()
                saved.write_bytes(previous[saved])
        self.estimates[-1].write_text(json.dumps(estimate(lower=1, upper=-1)), encoding="utf-8")

        run = self.gate("--save-report", env={**self.env, "CRITERION_HOME": str(active)})
        self.assertEqual(run.returncode, 3, (run.stdout, run.stderr))
        self.assertIn("invalid Criterion change estimates", run.stderr)
        self.assertIn("synthetic benchmark progress", run.stdout)
        self.assertNotIn("gate     :", run.stdout)
        self.assertEqual({p: p.read_bytes() for p in active.glob("*/change/estimates.json")},
                         previous)
        self.assertEqual(list(active.glob(".opt-round.*")), [])
        self.assertEqual(list((self.root / ".omx/reports").glob("*.md")), [])

    def test_successful_refresh_keeps_all_new_estimates(self):
        active = self.root / "complete"
        for name in BENCHMARKS:
            path = active / name / "change/estimates.json"
            path.parent.mkdir(parents=True)
            path.write_bytes(b"old evidence\n")
        run = self.gate(env={**self.env, "CRITERION_HOME": str(active)})
        self.assertEqual(run.returncode, 0, (run.stdout, run.stderr))
        for fixture in self.estimates:
            self.assertEqual((active / fixture.relative_to(self.fixtures)).read_bytes(),
                             fixture.read_bytes())
        self.assertEqual(list(active.glob(".opt-round.*")), [])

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

    def test_same_second_reports_preserve_each_verdict(self):
        # Separate Criterion directories are supported. Their reports still
        # share one output directory and timestamps have one-second precision.
        date = self.root / "bin/date"
        date.write_text("#!/bin/sh\necho 20261226-120000\n", encoding="utf-8")
        date.chmod(0o755)
        reports = []
        for name, options, code in (("first", (), 0), ("second", ("--require-all-improved",), 2)):
            run = self.gate("--save-report", *options,
                            env={**self.env, "CRITERION_HOME": str(self.root / name)})
            self.assertEqual(run.returncode, code, (run.stdout, run.stderr))
            line = next(line for line in run.stdout.splitlines() if "Report written: " in line)
            reports.append(Path(line.split("Report written: ", 1)[1]))
        self.assertNotEqual(*reports)
        for path, verdict in zip(reports, ("PASS", "FAIL")):
            self.assertIn(f"- Gate: **{verdict}**", path.read_text(encoding="utf-8"))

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
