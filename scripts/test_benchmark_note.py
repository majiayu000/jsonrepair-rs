"""Benchmark notes are literal single-row Markdown without losing evidence."""

import unittest
from types import SimpleNamespace
from unittest.mock import patch

import benchmark_report as report


class BenchmarkNoteTests(unittest.TestCase):
    def render(self, note):
        adapter = report.Adapter("fixture", ["fixture"], True, "")
        case = report.Case("sample", "{}")
        row = report.empty_measurement(adapter, case, 1, "error", note)
        with patch.object(report, "rust_version", return_value="fixture"), \
                patch.object(report, "python_repair_version", return_value="fixture"):
            return report.render_report([row], 1, "not selected.")

    def test_adapter_diagnostic_is_literal_markdown(self):
        diagnostic = r"cannot read C:\path\|bad `code` **bold** <missing> &copy; [label](target)"
        reply = SimpleNamespace(returncode=7, stdout=b"", stderr=diagnostic.encode("utf-8"))
        adapter = report.Adapter("fixture", ["fixture"], True, "")
        case = report.Case("sample", "{}")
        with patch.object(report.subprocess, "run", return_value=reply):
            row = report.run_case(adapter, case, 0, 1, 5)
        self.assertEqual((row.status, row.note), ("error", diagnostic))
        with patch.object(report, "rust_version", return_value="fixture"), \
                patch.object(report, "python_repair_version", return_value="fixture"):
            body = report.render_report([row], 1, "not selected.")
        expected = r"cannot read C:\path\\\|bad \`code\` \*\*bold\*\* \<missing\> \&copy; \[label\](target)"
        self.assertIn("| fixture | sample | 2 | N/A | N/A | N/A | N/A | error | "
                      + expected + " |", body.splitlines())

    def test_multiline_and_non_utf8_notes_stay_on_one_physical_row(self):
        body = self.render("one\r\ntwo\nthree\udcff")
        body.encode("utf-8")
        rows = [line for line in body.splitlines() if line.startswith("| fixture |")]
        self.assertEqual(rows, [
            r"| fixture | sample | 2 | N/A | N/A | N/A | N/A | error | one\r\ntwo\nthree\udcff |"
        ])

    def test_existing_ascii_and_visible_path_escapes_stay_readable(self):
        for note in ("not installed", r"checkout-\udcff does not exist", r"line\nbreak"):
            with self.subTest(note=note):
                self.assertIn(f" | error | {note} |", self.render(note))


if __name__ == "__main__":
    unittest.main()
