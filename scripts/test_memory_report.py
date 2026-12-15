"""The memory experiment must not time results that failed its warmup."""

import io
import json
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch


class WarmupTests(unittest.TestCase):
    def test_rejects_bad_warmup_before_timing_even_when_optimized(self):
        script = Path(__file__).with_name("memory_report.py")
        for optimization in (0, 1, 2):
            for output in (b'{"plan":"wrong"}', b'{"plan":'):
                with self.subTest(optimization=optimization, output=output):
                    env = {"__name__": "memory_report", "__file__": str(script)}
                    exec(compile(script.read_text(encoding="utf-8"), str(script), "exec",
                                 optimize=optimization), env)
                    timer = Mock(side_effect=AssertionError("started timing a bad warmup"))
                    env.update(
                        command=lambda *args: "mock",
                        platform=SimpleNamespace(system=lambda: "Darwin",
                                                 machine=lambda: "mock",
                                                 python_version=lambda: "mock"),
                        subprocess=SimpleNamespace(check_output=lambda cmd: output, run=timer, PIPE=-1),
                        math=SimpleNamespace(ceil=lambda n: 1),
                        open=lambda *args: io.BytesIO(),
                    )
                    with patch("sys.argv", [str(script), "--output", "fixture"]), \
                            patch.object(Path, "read_bytes", return_value=b"probe"), \
                            patch.object(Path, "mkdir"), patch.object(Path, "write_bytes"):
                        with self.assertRaises((AssertionError, ValueError)) as caught:
                            env["main"]()
                    if output.endswith(b"}"):
                        self.assertEqual(caught.exception.args, (("public-heading", "string"),))
                    else:
                        self.assertIsInstance(caught.exception, json.JSONDecodeError)
                    timer.assert_not_called()


if __name__ == "__main__":
    unittest.main()
