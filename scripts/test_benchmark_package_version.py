"""An optional Python package's metadata must not discard timed CLI results."""
import importlib.metadata
import io
import sys
import unittest
import zipfile
from contextlib import redirect_stdout
from unittest.mock import patch

import benchmark_report as report


class PackageVersionTests(unittest.TestCase):
    def test_damaged_metadata_preserves_all_timing_rows(self):
        for metadata, expected in (
            (b"Name: json-repair\nVersion: 1.2\nDescription: \xff\n", "unavailable"),
            (b"Name: json-repair\n", "unavailable"),
            (b"Name: json-repair\nVersion: 1.2\n", "1.2"),
        ):
            with self.subTest(metadata=metadata), zipfile.ZipFile(io.BytesIO(), "w") as archive:
                name = "json_repair-1.2.dist-info"
                archive.writestr(f"{name}/METADATA", metadata)
                dist = importlib.metadata.PathDistribution(zipfile.Path(archive, name + "/"))
                adapter = report.Adapter("llm-json", [sys.executable, "-c",
                                         "import sys; sys.stdin.buffer.read(); print('{}')"], True, "")
                argv = ["benchmark_report.py", "--adapters", "llm-json",
                        "--iterations", "1", "--warmups", "0"]
                output = io.StringIO()
                with patch.object(report.sys, "argv", argv), \
                        patch.dict(report.ADAPTER_FACTORIES, {"llm-json": lambda _: adapter}), \
                        patch.object(importlib.metadata.Distribution, "from_name", return_value=dist), \
                        redirect_stdout(output):
                    self.assertEqual(report.main(), 0)
                self.assertEqual(output.getvalue().count("| ok |"), 7)
                self.assertIn(f"json-repair: `{expected}`", output.getvalue())
