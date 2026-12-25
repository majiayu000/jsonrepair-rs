"""Report configuration errors must not be recorded as adapter failures."""
import io
import unittest
from contextlib import redirect_stderr
from unittest.mock import patch

import benchmark_report
import compare_competitors


REPORTS = (
    (benchmark_report, "build_cases", 10.0),
    (compare_competitors, "load_cases", 20.0),
)


class ReportTimeoutTests(unittest.TestCase):
    def test_invalid_timeout_fails_before_loading_cases_or_running_commands(self):
        for report, case_setup, _ in REPORTS:
            for raw in ("0", "-1", "NaN", "inf", "-inf", "1e309", "2147484", "1e100"):
                with self.subTest(script=report.__name__, timeout=raw):
                    err = io.StringIO()
                    with patch("sys.argv", [report.__name__, f"--timeout={raw}"]), \
                            patch.object(report, case_setup, side_effect=AssertionError("loaded cases")), \
                            patch.object(report.subprocess, "run", side_effect=AssertionError("ran command")), \
                            redirect_stderr(err), self.assertRaises(SystemExit) as failure:
                        report.main()
                    self.assertEqual(failure.exception.code, 2)
                    self.assertIn("--timeout", err.getvalue())

    def test_valid_timeouts_and_existing_defaults(self):
        for report, _, default in REPORTS:
            for flags, expected in (([], default), (["--timeout", "0.5"], 0.5),
                                    (["--timeout", "2147483"], 2147483.0)):
                with self.subTest(script=report.__name__, flags=flags), \
                        patch("sys.argv", [report.__name__, *flags]):
                    self.assertEqual(report.parse_args().timeout, expected)
