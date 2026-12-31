"""Exercise parity-corpus validation through the report CLI, without Cargo or pip."""
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest.mock import patch

import compare_competitors as report


class DuplicateCorpusFieldTests(unittest.TestCase):
    CASE = '{"name":"demo","category":"fixture","source":"fixture","input":"{}","expected":"{}"}'

    def test_duplicate_fields_are_rejected_before_adapters_run(self):
        cases = (
            ('{"schema_version":1,"cases":[],"cases":[' + self.CASE + ']}', "cases"),
            ('{"schema_version":1,"cases":['
             + self.CASE.replace('"expected":"{}"', '"expected":"[]","expected":"{}"') + ']}',
             "expected"),
        )
        for corpus, key in cases:
            err = io.StringIO()
            with self.subTest(key=key), patch.object(Path, "read_text", return_value=corpus), \
                    patch.object(sys, "argv", ["compare_competitors.py", "--no-build-local"]), \
                    patch.object(report, "build_adapters") as build, redirect_stderr(err):
                code = report.main()
                self.assertEqual(code, 2)
                self.assertIn(f"duplicate parity corpus field {key!r}", err.getvalue())
                build.assert_not_called()

    def test_repeated_members_inside_the_target_remain_allowed(self):
        target = '{"a":1,"a":2}'
        case = json.loads(self.CASE)
        case["expected"] = target
        raw = json.dumps({"schema_version": 1, "cases": [case]})
        with patch.object(Path, "read_text", return_value=raw):
            self.assertEqual(report.load_cases(Path("fixture.json"))[0].target, target)


class RecursionGateTests(unittest.TestCase):
    def test_recursion_during_corpus_parse_is_a_preflight_error(self):
        corpus = json.dumps({"schema_version": 1, "cases": [
            dict(name="fixture", category="demo", source="synthetic", input="{}", expected="{}"),
        ]})
        decode = json.loads
        for fail_call, diagnostic in (
            (1, "parity corpus nesting exceeds parser limit"),
            (2, "expected JSON nesting exceeds parser limit"),
        ):
            calls = 0

            def load(*args, **kwargs):
                nonlocal calls
                calls += 1
                if calls == fail_call:
                    raise RecursionError("synthetic nesting limit")
                return decode(*args, **kwargs)

            err = io.StringIO()
            with (
                self.subTest(fail_call=fail_call),
                patch.object(Path, "read_text", return_value=corpus),
                patch.object(report.json, "loads", side_effect=load),
                patch.object(sys, "argv", ["compare_competitors.py", "--no-build-local"]),
                patch.object(report, "build_adapters") as build,
                redirect_stderr(err),
            ):
                self.assertEqual(report.main(), 2)
                self.assertIn(diagnostic, err.getvalue())
                build.assert_not_called()

    def test_recursion_during_comparison_is_an_explicit_error(self):
        case = report.Case("fixture", "demo", "synthetic", "{}", "{}", None)
        adapter = report.Adapter("fixture", "synthetic", lambda: (True, ""),
                                 lambda: ["fixture"], lambda: "test")
        reply = subprocess.CompletedProcess(["fixture"], 0, stdout=b"[]", stderr=b"")
        with (
            patch.object(report.subprocess, "run", return_value=reply),
            patch.object(report, "same_json_value", side_effect=RecursionError("synthetic nesting limit")),
        ):
            result = report.run_case(adapter, case, 1)
        self.assertEqual((result.status, result.note),
                         ("error", "JSON comparison exceeds nesting limit"))


class ComparisonCorpusTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        scripts = self.root / "scripts"
        scripts.mkdir()
        for name in ("compare_competitors.py", "local_cli.py", "report_args.py"):
            shutil.copyfile(Path(__file__).with_name(name), scripts / name)
        self.script = scripts / "compare_competitors.py"
        self.corpus = self.root / "tests/fixtures/parity_cases.json"
        self.corpus.parent.mkdir(parents=True)
        self.output = self.root / "report.md"
        # A real subprocess echoes each case verbatim; no optional package is needed.
        (self.root / "json_repair.py").write_text(
            "def repair_json(value): return value\n", encoding="utf-8"
        )

    def run_report(self, cases, *, env=None):
        self.corpus.write_text(json.dumps({"schema_version": 1, "cases": cases}), encoding="utf-8")
        self.output.write_text("previous report", encoding="utf-8")
        return subprocess.run(
            [sys.executable, str(self.script), "--adapters", "python-json-repair",
             "--no-build-local", "--fail-on-difference", "--output", str(self.output)],
            cwd=self.root, env={**os.environ, "PYTHONPATH": str(self.root), **(env or {})},
            capture_output=True, text=True, timeout=15,
        )

    @staticmethod
    def case(name, target):
        return dict(name=name, category="test", source="synthetic", input="{}", expected=target)

    def test_unpaired_surrogates_cannot_truncate_an_existing_report(self):
        for field in ("name", "category", "source", "input", "expected"):
            with self.subTest(field=field):
                case = self.case("bad-text", "{}")
                case[field] = '"\ud800"' if field == "expected" else "broken\ud800"
                run = self.run_report([case])
                self.assertEqual(run.returncode, 2, run.stderr)
                self.assertIn(f"field {field!r} is not encodable as UTF-8", run.stderr)
                self.assertEqual(self.output.read_text(encoding="utf-8"), "previous report")

    def test_paired_escapes_round_trip_as_utf8(self):
        case = self.case("emoji", '"🦀"')
        case.update(category="🦀", input=case["expected"])
        run = self.run_report([case])
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("| `emoji` | `🦀` | `synthetic` | exact |",
                      self.output.read_text(encoding="utf-8"))

    def test_empty_corpus_cannot_pass_without_comparing_anything(self):
        run = self.run_report([])
        self.assertEqual(run.returncode, 2, run.stderr)
        self.assertIn("non-empty cases array", run.stderr)
        self.assertEqual(self.output.read_text(encoding="utf-8"), "previous report")

    def test_duplicate_name_cannot_hide_an_earlier_case_result(self):
        run = self.run_report([self.case("sample", "[]"), self.case("sample", "{}")])
        self.assertEqual(run.returncode, 2, run.stderr)
        self.assertIn("duplicate parity case name 'sample'", run.stderr)
        self.assertEqual(self.output.read_text(encoding="utf-8"), "previous report")

    def test_invalid_oracle_cannot_match_an_adapter_verbatim(self):
        for target in ('{"broken":}', '{"x":[NaN]}', "Infinity", "-Infinity"):
            with self.subTest(target=target):
                case = self.case("broken-oracle", target)
                case["input"] = target  # the echo adapter would match it exactly
                run = self.run_report([case])
                self.assertEqual(run.returncode, 2, run.stderr)
                self.assertIn("invalid expected JSON for parity case 'broken-oracle'", run.stderr)
                self.assertEqual(self.output.read_text(encoding="utf-8"), "previous report")

    def test_missing_or_non_string_oracle_is_a_corpus_error(self):
        for case in (self.case("wrong-type", {}), self.case("wrong-type", None),
                     {k: v for k, v in self.case("wrong-type", "").items() if k != "expected"}):
            with self.subTest(case=case):
                run = self.run_report([case])
                self.assertEqual(run.returncode, 2, run.stderr)
                self.assertIn("parity case 'wrong-type' requires an expected JSON string", run.stderr)
                self.assertEqual(self.output.read_text(encoding="utf-8"), "previous report")

    def test_valid_numeric_syntax_and_quoted_constants_can_match(self):
        target = '["NaN","Infinity",1e400,' + "9" * 5000 + "]"
        case = self.case("valid-oracle", target)
        case["input"] = target
        run = self.run_report([case])
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("| `valid-oracle` | `test` | `synthetic` | exact |",
                      self.output.read_text(encoding="utf-8"))

    def test_distinct_cases_still_report_their_actual_results(self):
        run = self.run_report([self.case("mismatch", "[]"), self.case("match", "{}")])
        self.assertEqual(run.returncode, 1, run.stderr)
        report = self.output.read_text(encoding="utf-8")
        self.assertIn("| `mismatch` | `test` | `synthetic` | different", report)
        self.assertIn("| `match` | `test` | `synthetic` | exact |", report)

    def test_deep_adapter_output_keeps_the_following_case(self):
        case = self.case("deep-output", "{}")
        case["input"] = "[" * 10000 + "0" + "]" * 10000
        run = self.run_report([case, self.case("next", "{}")])
        self.assertEqual(run.returncode, 1, run.stderr)
        self.assertNotIn("Traceback", run.stderr)
        body = self.output.read_text(encoding="utf-8")
        # On interpreters that can decode this input it is simply different;
        # on those that hit a nesting limit the report must record an error.
        self.assertRegex(body, r"\| `deep-output` \| `test` \| `synthetic` \| "
                              r"(?:different<br>|error<br>JSON comparison exceeds nesting limit)")
        self.assertIn("| `next` | `test` | `synthetic` | exact |", body)

    def test_deep_object_equality_keeps_the_following_case(self):
        target = '{"a":' * 5000 + "0" + "}" * 5000
        try:
            json.loads(target, parse_int=str, parse_float=str)
        except RecursionError:
            self.skipTest("this interpreter cannot decode the test oracle")
        case = self.case("deep-equality", target)
        case["input"] = target + "\n"
        run = self.run_report([case, self.case("next", "{}")])
        self.assertIn(run.returncode, (0, 1), run.stderr)
        self.assertNotIn("Traceback", run.stderr)
        body = self.output.read_text(encoding="utf-8")
        status = "semantic<br>valid JSON, formatting differs" if run.returncode == 0 else (
            "error<br>JSON comparison exceeds nesting limit")
        self.assertIn(f"| `deep-equality` | `test` | `synthetic` | {status} |", body)
        self.assertIn("| `next` | `test` | `synthetic` | exact |", body)

    def test_overdeep_oracle_keeps_existing_report(self):
        target = "[" * 10000 + "0" + "]" * 10000
        try:
            json.loads(target, parse_int=str, parse_float=str)
        except RecursionError:
            pass
        else:
            self.skipTest("this interpreter can decode the test oracle")
        case = self.case("deep-oracle", target)
        case["input"] = target
        run = self.run_report([case])
        self.assertEqual(run.returncode, 2, run.stderr)
        self.assertIn("expected JSON nesting exceeds parser limit", run.stderr)
        self.assertNotIn("Traceback", run.stderr)
        self.assertEqual(self.output.read_text(encoding="utf-8"), "previous report")

    def test_python_adapter_uses_utf8_regardless_of_stdio_encoding(self):
        # Reserialize instead of echoing bytes: a Latin-1 misdecode of UTF-8
        # would otherwise round-trip unchanged and hide the wrong string value.
        (self.root / "json_repair.py").write_text(
            "import json\n"
            "def repair_json(value): return json.dumps(json.loads(value), ensure_ascii=True)\n",
            encoding="utf-8",
        )
        case = self.case("unicode-value", '"café"')
        case["input"] = case["expected"]
        for encoding in ("ascii", "latin-1"):
            with self.subTest(encoding=encoding):
                run = self.run_report([case], env={"PYTHONIOENCODING": encoding})
                self.assertEqual(run.returncode, 0, run.stderr)
                self.assertIn("| `python-json-repair` | 0 | 1 | 0 | 0 | 0 |",
                              self.output.read_text(encoding="utf-8"))

    def test_python_adapter_emits_utf8_for_unicode_results(self):
        # ASCII input works in either environment. The repair result contains
        # literal Unicode, which must still leave the adapter as UTF-8.
        (self.root / "json_repair.py").write_text(
            "import json\n"
            "def repair_json(value): return json.dumps(json.loads(value), ensure_ascii=False)\n",
            encoding="utf-8",
        )
        case = self.case("unicode-output", '"café"')
        case["input"] = json.dumps("café", ensure_ascii=True)
        for encoding in ("ascii", "latin-1"):
            with self.subTest(encoding=encoding):
                run = self.run_report([case], env={"PYTHONIOENCODING": encoding})
                self.assertEqual(run.returncode, 0, run.stderr)
                self.assertIn("| `python-json-repair` | 1 | 0 | 0 | 0 | 0 |",
                              self.output.read_text(encoding="utf-8"))


class CorpusShapeTests(unittest.TestCase):
    def test_invalid_divergence_metadata_cannot_pass_preflight(self):
        case = ComparisonCorpusTests.case("fixture", "{}")
        for value in (False, [], "different", {}, {"name": "expected"},
                      {"reason": "different"}, {"name": 3, "reason": "different"},
                      {"name": "expected", "reason": False}):
            document = {"schema_version": 1, "cases": [{**case, "divergence": value}]}
            err = io.StringIO()
            with self.subTest(value=value), \
                    patch.object(sys, "argv", ["compare_competitors.py", "--fail-on-difference",
                                               "--output", "fixture-report.md"]), \
                    patch.object(Path, "read_text", return_value=json.dumps(document)), \
                    patch.object(report, "build_adapters") as setup, \
                    patch.object(Path, "write_text") as write, redirect_stderr(err):
                self.assertEqual(report.main(), 2)
                self.assertIn("divergence must be null or an object", err.getvalue())
                setup.assert_not_called()
                write.assert_not_called()

    def test_missing_null_and_documented_divergence_are_accepted(self):
        case = ComparisonCorpusTests.case("fixture", "{}")
        valid = {"name": "intentional", "reason": "compatibility", "extra": True}
        for fields in ({}, {"divergence": None}, {"divergence": valid}):
            document = {"schema_version": 1, "cases": [{**case, **fields}]}
            with self.subTest(fields=fields), \
                    patch.object(Path, "read_text", return_value=json.dumps(document)):
                self.assertEqual(report.load_cases(Path("fixture.json"))[0].divergence,
                                 fields.get("divergence"))

    def test_checked_in_corpus_is_reportable(self):
        self.assertTrue(report.load_cases(report.CORPUS_PATH))

    def test_invalid_shapes_fail_before_adapter_setup_or_report_writes(self):
        case = ComparisonCorpusTests.case("fixture", "{}")
        documents = [
            ([], "corpus must be an object"),
            ({"schema_version": True, "cases": [case]}, "unsupported corpus schema_version"),
            ({"schema_version": 1.0, "cases": [case]}, "unsupported corpus schema_version"),
            ({"schema_version": 1, "cases": [case, None]}, "case #2 must be an object"),
        ]
        for field in ("name", "category", "source", "input"):
            missing = {k: v for k, v in case.items() if k != field}
            for invalid in (missing, {**case, field: []}, {**case, field: 5}):
                documents.append(({"schema_version": 1, "cases": [invalid]},
                                  f"case #1 requires a string field {field!r}"))

        for document, diagnostic in documents:
            err = io.StringIO()
            with self.subTest(document=document), \
                    patch("sys.argv", ["compare_competitors.py", "--fail-on-difference",
                                       "--output", "fixture-report.md"]), \
                    patch.object(Path, "read_text", return_value=json.dumps(document)), \
                    patch.object(report, "build_adapters") as setup, \
                    patch.object(Path, "write_text") as write, redirect_stderr(err):
                self.assertEqual(report.main(), 2)
                self.assertIn(diagnostic, err.getvalue())
                setup.assert_not_called()
                write.assert_not_called()
