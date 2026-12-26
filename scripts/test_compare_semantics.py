"""The compatibility gate compares JSON values, not Python truthiness or floats."""

import sys
import unittest
from subprocess import CompletedProcess
from unittest.mock import patch

import compare_competitors as report


class JsonParityTests(unittest.TestCase):
    def status(self, target, output):
        adapter = report.Adapter("fixture", "synthetic", lambda: (True, ""),
                                 lambda: ["fixture"], lambda: "fixture")
        case = report.Case("one", "demo", "synthetic", "{}", target, None)
        result = CompletedProcess(args=["fixture"], returncode=0, stdout=output.encode("utf-8"), stderr=b"")
        with patch.object(report.subprocess, "run", return_value=result):
            return report.run_case(adapter, case, 1).status

    def test_different(self):
        for target, output in (
            ('{"flag":true}', '{"flag":1}'),
            ('[{"n":0}]', '[{"n":false}]'),
            ("9007199254740992.0", "9007199254740993.0"),
            ("1e400", "2e400"),
            ("1e400", "Infinity"),
            ('{"a":2}', '{"a":1,"a":2}'),
            ('{"a":1,"a":2}', '{"a":2}'),
            ('[{"a":1,"a":2,"a":3}]', '[{"a":2,"a":1,"a":3}]'),
            ('{"a":[1,2]}', '{"a":1,"a":2}'),
            ("null", "not JSON"),
            ("1", "[1]"),
        ):
            with self.subTest(target=target, output=output):
                self.assertEqual(self.status(target, output), "different")

    def test_formatting_only(self):
        for target, output in (
            ("null", " null\n"),
            ('{"a":1,"b":true}', '{"b": true, "a": 1.0}'),
            ('{"a":1,"b":true,"a":2}', '{"b":true, "a":1.0, "a":2}'),
            ("[0,1e2]", "[-0.0,100]"),
        ):
            with self.subTest(target=target, output=output):
                self.assertEqual(self.status(target, output), "semantic")

    def test_exact_requires_matching_line_endings_on_the_wire(self):
        target = '[\n"café"\n]'
        case = report.Case("one", "demo", "synthetic", target, target, None)
        for newline, expected in (("\n", "exact"), ("\r\n", "semantic"), ("\r", "semantic")):
            # Echo stdin, changing only the bytes used for structural newlines.
            command = [sys.executable, "-c",
                       "import sys; sys.stdout.buffer.write("
                       "sys.stdin.buffer.read().replace(b'\\n', bytes.fromhex(sys.argv[1])))",
                       newline.encode().hex()]
            adapter = report.Adapter("fixture", "synthetic", lambda: (True, ""),
                                     lambda: command, lambda: "fixture")
            with self.subTest(newline=newline):
                self.assertEqual(report.run_case(adapter, case, 5).status, expected)

    def test_invalid_bytes_cannot_match_a_replacement_character(self):
        target = '"�"'
        case = report.Case("one", "demo", "synthetic", "{}", target, None)
        for code, stdout, stderr, status, note in (
            (0, b'"\xff"', b"", "different", "output is not valid UTF-8"),
            (7, b"", b"bad \xff", "error", "bad �"),
        ):
            reply = CompletedProcess(["fixture"], code, stdout=stdout, stderr=stderr)
            adapter = report.Adapter("fixture", "synthetic", lambda: (True, ""),
                                     lambda: ["fixture"], lambda: "fixture")
            with self.subTest(code=code), patch.object(report.subprocess, "run", return_value=reply):
                row = report.run_case(adapter, case, 5)
                self.assertEqual((row.status, row.note), (status, note))

    def test_exact_output(self):
        self.assertEqual(self.status('{"flag":true}', '{"flag":true}'), "exact")


if __name__ == "__main__":
    unittest.main()
