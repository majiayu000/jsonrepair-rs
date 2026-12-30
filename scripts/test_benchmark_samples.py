"""Check measured sample counts without running a build or any adapter."""

import io
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from types import SimpleNamespace
from unittest.mock import patch

import benchmark_report as report


class BenchmarkSampleTests(unittest.TestCase):
    def test_invalid_counts_fail_before_work(self):
        for flag, value in (("--warmups", "-1"), ("--iterations", "0"), ("--iterations", "-1")):
            err = io.StringIO()
            with self.subTest(flag=flag, value=value), \
                    patch.object(report.sys, "argv", ["benchmark_report.py", flag, value]), \
                    patch.object(report, "build_cases") as cases, \
                    patch.object(report.subprocess, "run") as run, \
                    redirect_stderr(err):
                with self.assertRaises(SystemExit) as error:
                    report.main()
                self.assertEqual(error.exception.code, 2)
                self.assertIn(flag + " must be", err.getvalue())
                cases.assert_not_called()
                run.assert_not_called()

    def test_nonzero_adapter_exit_is_recorded_even_without_diagnostics(self):
        for stderr, stdout, expected in (
            ("", "", "adapter exited with status 7"),
            (" \n", "\t", "adapter exited with status 7"),
            (" \n", "stdout message\nsecond line", "stdout message"),
            ("stderr message\nsecond line", "stdout message", "stderr message"),
        ):
            reply = SimpleNamespace(returncode=7, stderr=stderr.encode(), stdout=stdout.encode())
            with self.subTest(stderr=stderr, stdout=stdout), \
                    patch.object(report.subprocess, "run", return_value=reply):
                row = report.run_case(report.Adapter("fixture", ["fixture"], True, ""),
                                      report.Case("fixture", "{}"), 0, 1, 10.0)
                self.assertEqual((row.status, row.note), ("error", expected))

    def test_non_utf8_bytes_are_handled_per_stream(self):
        for code, stdout, stderr, status, note in (
            (0, b'{"ok":true}', b"progress\xff", "ok", ""),
            (0, b'"\xff"', b"", "error", "output is not valid UTF-8"),
            (7, b"", b"failed \xff", "error", "failed �"),
            (7, b"failed \xff", b"  ", "error", "failed �"),
        ):
            command = [
                sys.executable, "-c",
                f"import sys; sys.stdout.buffer.write({stdout!r}); "
                f"sys.stderr.buffer.write({stderr!r}); sys.exit({code})",
            ]
            with self.subTest(code=code, stdout=stdout, stderr=stderr):
                row = report.run_case(report.Adapter("fixture", command, True, ""),
                                      report.Case("fixture", "{}"), 0, 1, 5)
                self.assertEqual((row.status, row.note), (status, note))

    def test_only_json_number_syntax_can_produce_a_timing(self):
        for output, expected in (
            ("NaN", "error"),
            ('{"n":[Infinity]}', "error"),
            ("[-Infinity]", "error"),
            ("01", "error"),
            ('["NaN","Infinity","-Infinity",1e400,-0.25]', "ok"),
            ("9" * 5000, "ok"),
        ):
            # Exercise the real process boundary. The adapter emits its argument
            # verbatim; it doesn't parse or format numbers on the test's behalf.
            adapter = report.Adapter(
                "fixture", [sys.executable, "-c", "import sys; print(sys.argv[1])", output],
                True, "",
            )
            with self.subTest(output=output[:40]):
                row = report.run_case(adapter, report.Case("fixture", "{}"), 0, 1, 10.0)
                self.assertEqual(row.status, expected)
                if expected == "error":
                    self.assertEqual(row.note, "output is not valid JSON")

    def test_validator_limit_marks_only_the_unmeasured_case(self):
        # Model a platform-dependent decoder limit without assuming a stack size.
        marker = '"fixture"'
        original_loads = report.json.loads

        def validate(value, **kwargs):
            if value == marker:
                raise RecursionError("fixture validator limit")
            return original_loads(value, **kwargs)

        cases = [report.Case("before", "{}"), report.Case("limited", marker),
                 report.Case("after", "{}")]
        command = [sys.executable, "-c", "import sys; sys.stdout.write(sys.stdin.read())"]
        adapter = report.Adapter("llm-json", command, True, "")
        for warmups in ("0", "1"):
            argv = ["benchmark_report.py", "--adapters", "llm-json",
                    "--warmups", warmups, "--iterations", "1"]
            out = io.StringIO()
            with self.subTest(warmups=warmups), patch.object(sys, "argv", argv), \
                    patch.object(report, "build_cases", return_value=cases), \
                    patch.dict(report.ADAPTER_FACTORIES, {"llm-json": lambda _: adapter}), \
                    patch.object(report.json, "loads", side_effect=validate), redirect_stdout(out):
                self.assertEqual(report.main(), 0)
                rows = [line for line in out.getvalue().splitlines() if line.startswith("| llm-json |")]
                self.assertEqual(len(rows), 3)
                self.assertIn(" | ok | ", rows[0])
                self.assertIn("| N/A | N/A | N/A | N/A | error | output exceeds JSON validator nesting limit |", rows[1])
                self.assertIn(" | ok | ", rows[2])

    def test_cli_row_uses_measured_latencies_and_utf8_input_bytes(self):
        # Warmup: 8 s. Measured: 125, 1000, 250, 500 ms (median: 375 ms).
        ticks = [0, 8, 8, 8.125, 8.125, 9.125, 9.125, 9.375, 9.375, 9.875]
        case = report.Case("unicode", '"' + "é🦀" * 32768 + '"')  # 196610 UTF-8 bytes
        adapter = report.Adapter("llm-json", ["fixture"], True, "")
        reply = SimpleNamespace(returncode=0, stdout=b"{}", stderr=b"")
        args = ["benchmark_report.py", "--adapters", "llm-json", "--warmups", "1",
                "--iterations", "4"]
        out = io.StringIO()
        with patch.object(sys, "argv", args), \
                patch.object(report, "build_cases", return_value=[case]), \
                patch.dict(report.ADAPTER_FACTORIES, {"llm-json": lambda _: adapter}), \
                patch.object(report.time, "perf_counter", side_effect=ticks), \
                patch.object(report.subprocess, "run", return_value=reply) as run, \
                patch.object(report, "rust_version", return_value="fixture"), \
                patch.object(report, "python_repair_version", return_value="fixture"), \
                patch.object(report.platform, "platform", return_value="fixture"), \
                patch.object(report.platform, "processor", return_value="fixture"), redirect_stdout(out):
            self.assertEqual(report.main(), 0)
        self.assertEqual(run.call_count, 5)
        self.assertIn("| llm-json | unicode | 196610 | 375.000 | 125.000 | 1000.000 | 0.50 | ok |  |",
                      out.getvalue().splitlines())

    def test_cli_marks_missing_and_failed_measurements_as_unmeasured(self):
        case = report.Case("fixture", "{}")
        skipped = report.Adapter("llm-json", ["absent"], False, "not installed")
        failed = report.Adapter("jsonrepair-rs", ["fixture"], True, "")
        replies = [SimpleNamespace(returncode=0, stdout=b"{}", stderr=b""),
                   SimpleNamespace(returncode=7, stdout=b"", stderr=b"sample failed")]
        args = ["benchmark_report.py", "--adapters", "llm-json,jsonrepair-rs",
                "--no-build-local", "--warmups", "0", "--iterations", "2"]
        out = io.StringIO()
        with patch.object(sys, "argv", args), \
                patch.object(report, "build_cases", return_value=[case]), \
                patch.dict(report.ADAPTER_FACTORIES, {"llm-json": lambda _: skipped,
                                                      "jsonrepair-rs": lambda _: failed}), \
                patch.object(report.subprocess, "run", side_effect=replies) as run, \
                patch.object(report, "rust_version", return_value="fixture"), \
                patch.object(report, "python_repair_version", return_value="fixture"), \
                patch.object(report.platform, "platform", return_value="fixture"), \
                patch.object(report.platform, "processor", return_value="fixture"), redirect_stdout(out):
            self.assertEqual(report.main(), 0)
        self.assertEqual(run.call_count, 2)
        body = out.getvalue()
        self.assertIn("| llm-json | fixture | 2 | N/A | N/A | N/A | N/A | skipped | not installed |", body)
        self.assertIn("| jsonrepair-rs | fixture | 2 | N/A | N/A | N/A | N/A | error | sample failed |", body)
        self.assertIn("Requested iterations per adapter/case: `2`", body)
        self.assertNotIn("## Current Hotspots", body)

    def test_valid_counts_match_recorded_samples(self):
        for warmups, iterations in ((0, 1), (1, 3), (3, 30)):
            argv = ["benchmark_report.py", "--warmups", str(warmups), "--iterations", str(iterations)]
            reply = SimpleNamespace(returncode=0, stdout=b"{}", stderr=b"")
            with self.subTest(warmups=warmups, iterations=iterations), \
                    patch.object(report.sys, "argv", argv), \
                    patch.object(report.subprocess, "run", return_value=reply) as run, \
                    patch.object(report.statistics, "median", return_value=1.0) as median:
                args = report.parse_args()
                row = report.run_case(
                    report.Adapter("fixture", ["fixture"], True, ""),
                    report.Case("fixture", "{}"), args.warmups, args.iterations, args.timeout,
                )
                self.assertEqual(row.status, "ok")
                self.assertEqual(run.call_count, warmups + iterations)
                self.assertEqual(len(median.call_args[0][0]), iterations)
                self.assertEqual(row.iterations, iterations)


if __name__ == "__main__":
    unittest.main()
