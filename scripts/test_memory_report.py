"""Check the measured probe and the memory experiment's warmup gate."""

import io
import json
import subprocess
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

import memory_report as report


class WarmupTests(unittest.TestCase):
    def test_rejects_bad_warmup_before_timing_even_when_optimized(self):
        script = Path(__file__).with_name("memory_report.py")
        matching = '{"plan":"# Markdown heading"}'
        # Last-value-wins decoding can hide extra probe output, even when the
        # same decoded name is spelled differently in the JSON.
        duplicates = (rb'{"pl\u0061n":"discarded","plan":"# Markdown heading"}',
                      b'{"plan":"# Markdown heading","plan":"# Markdown heading"}')
        for optimization in (0, 1, 2):
            for output in (b'{"plan":"wrong"}', b'{"plan":',
                           matching.encode("utf-16-le"), matching.encode("utf-16-be"),
                           matching.encode("utf-32-le"), matching.encode("utf-32-be"), *duplicates):
                with self.subTest(optimization=optimization, output=output):
                    env = {"__name__": "memory_report", "__file__": str(script)}
                    exec(compile(script.read_text(encoding="utf-8"), str(script), "exec",
                                 optimize=optimization), env)
                    timer = Mock(side_effect=AssertionError("started timing a bad warmup"))
                    env.update(
                        build_executable=lambda *args, **kwargs: Path("fixture-probe"),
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
                    if output == b'{"plan":"wrong"}':
                        self.assertEqual(caught.exception.args, (("public-heading", "string"),))
                    elif output in duplicates:
                        self.assertIsInstance(caught.exception, ValueError)
                        self.assertIn("duplicate object member", str(caught.exception))
                    else:
                        self.assertIsInstance(caught.exception, json.JSONDecodeError)
                    timer.assert_not_called()


class ProbeArtifactTests(unittest.TestCase):
    def test_hash_warmups_and_measurements_use_the_release_example_reported_by_cargo(self):
        self.check_report(lambda *args: "fixture", ["fixture", "fixture"])

    def test_unavailable_load_cannot_discard_measurements(self):
        for start, end in (
            (FileNotFoundError("uptime"), "after"),
            ("before", subprocess.CalledProcessError(1, ["uptime"])),
            (UnicodeError("bad load text"), FileNotFoundError("uptime")),
        ):
            with self.subTest(start=start, end=end):
                load = Mock(side_effect=[start, end])

                def command(*args):
                    return load() if args == ("uptime",) else "fixture"

                expected = [v if isinstance(v, str) else None for v in (start, end)]
                self.check_report(command, expected)
                self.assertEqual(load.call_count, 2)

    def check_report(self, command, expected_load):
        # A stale probe may still exist under the old default target path.
        root = Path.cwd().resolve()
        chosen = root / "custom target" / "release" / "examples" / "memory_probe"
        stale = root / "target" / "release" / "examples" / "memory_probe"
        example = {"reason": "compiler-artifact", "target": {"name": "memory_probe",
                   "kind": ["example"]}, "executable": str(chosen)}
        decoy = {**example, "target": {"name": "memory_probe", "kind": ["bin"]},
                 "executable": str(stale)}
        builds, hashes, warmups, measurements, inputs, artifacts = [], [], [], [], {}, {}

        def run(args, **kwargs):
            if args[0] == "cargo":
                builds.append((args, kwargs["cwd"]))
                return SimpleNamespace(stdout="\n".join(map(json.dumps, (decoy, example))))
            self.assertEqual(args[:2], ["/usr/bin/time", "-lp"])
            measurements.append(args[2])
            return SimpleNamespace(stderr="real 0.01\n100 maximum resident set size\n")

        def warmup(args):
            warmups.append(args[0])
            raw = inputs[Path(args[2])].decode()
            if raw.startswith('{"query":'):
                expected = {"query": raw[len('{"query":"'):]}
            else:
                key, value = raw[:-2].split(": ", 1)
                expected = {key[2:-1]: value.replace(r"\n", "\n")}
            return json.dumps(expected).encode()

        def read_probe(path):
            hashes.append(path)
            return b"chosen probe" if path == chosen else b"stale probe"

        with patch.object(report, "ROOT", root), \
                patch("sys.argv", ["memory_report.py", "--output", "fixture"]), \
                patch.object(report.platform, "system", return_value="Darwin"), \
                patch.object(report, "command", side_effect=command), \
                patch.object(report.math, "ceil", return_value=1), \
                patch.object(report.subprocess, "run", side_effect=run), \
                patch.object(report.subprocess, "check_output", side_effect=warmup), \
                patch.object(Path, "read_bytes", read_probe), patch.object(Path, "mkdir"), \
                patch.object(Path, "write_bytes", lambda p, data: inputs.update({p: data})), \
                patch.object(Path, "write_text", lambda p, data: artifacts.update({p.name: data})), \
                patch.object(report, "open", lambda *a: io.BytesIO(), create=True), \
                patch("builtins.print"):
            report.main()
        self.assertEqual(len(builds), 1)
        args, cwd = builds[0]
        self.assertEqual(cwd, root)
        self.assertEqual(args[args.index("--example") + 1], "memory_probe")
        self.assertIn("--locked", args)
        self.assertIn("--release", args)
        self.assertIn("--message-format=json-render-diagnostics", args)
        self.assertEqual(hashes, [chosen])
        self.assertEqual(warmups, [str(chosen)] * 18)
        self.assertEqual(measurements, [str(chosen)] * 54)
        self.assertEqual(len(json.loads(artifacts["results.json"])), 54)
        self.assertIn("public-heading", artifacts["table.md"])
        metadata = json.loads(artifacts["metadata.json"])
        self.assertEqual([metadata["load_at_start"], metadata["load_at_end"]], expected_load)
        self.assertEqual(metadata["binary_sha256"],
                         report.hashlib.sha256(b"chosen probe").hexdigest())


if __name__ == "__main__":
    unittest.main()
