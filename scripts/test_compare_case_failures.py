"""A failed adapter case must remain visible without aborting the comparison."""

import io
import subprocess
import unittest
from contextlib import redirect_stdout
from unittest.mock import patch

import compare_competitors as report


class CaseFailureGateTests(unittest.TestCase):
    def test_case_failure_keeps_later_rows_and_only_fails_the_requested_gate(self):
        cases = [report.Case(name, "demo", "synthetic", name, "{}", None)
                 for name in ("first", "second")]
        adapter = report.Adapter("fixture", "synthetic", lambda: (True, ""),
                                 lambda: ["fixture"], lambda: "test")
        failures = (
            (subprocess.TimeoutExpired(["fixture"], 0.25), "timed out after 0.25s"),
            (FileNotFoundError("synthetic launch failure"), "synthetic launch failure"),
        )
        for failure, note in failures:
            for gate in (False, True):
                args = ["compare_competitors.py", "--adapters", "fixture", "--timeout", "0.25"]
                if gate:
                    args.append("--fail-on-difference")
                out = io.StringIO()
                success = subprocess.CompletedProcess(["fixture"], 0, stdout=b"{}", stderr=b"")
                with self.subTest(failure=type(failure).__name__, gate=gate), \
                        patch.object(report.sys, "argv", args), \
                        patch.object(report, "load_cases", return_value=cases), \
                        patch.object(report, "build_adapters", return_value={"fixture": adapter}), \
                        patch.object(report.subprocess, "run", side_effect=[failure, success]) as run, \
                        redirect_stdout(out):
                    self.assertEqual(report.main(), 1 if gate else 0)
                    self.assertEqual([(call.kwargs["input"], call.kwargs["timeout"])
                                      for call in run.call_args_list],
                                     [(b"first", 0.25), (b"second", 0.25)])
                    body = out.getvalue()
                    self.assertIn("| `fixture` | 1 | 0 | 0 | 1 | 0 |", body)
                    self.assertIn(f"| `first` | `demo` | `synthetic` | error<br>{note} |", body)
                    self.assertIn("| `second` | `demo` | `synthetic` | exact |", body)


class CaseTableTests(unittest.TestCase):
    def test_fixture_labels_keep_results_in_their_own_rows_and_columns(self):
        cases = [report.Case("A|B", "multi\r\nline", "`src`", "", "{}", None),
                 report.Case("next", "ordinary", "ref", "", "[]", None)]
        results = [report.Result(c, "fixture", status, "")
                   for c, status in zip(cases, ("different", "exact"))]
        output = report.render_report(cases, ["fixture"], {"fixture": "test"}, results)
        table = output.split("## Cases\n\n")[1].split("\n\n", 1)[0].splitlines()
        self.assertEqual(table[2:], [
            r"| `A\|B` | `multi`<br>`line` | `` `src` `` | different |",
            "| `next` | `ordinary` | `ref` | exact |",
        ])
