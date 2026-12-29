"""Cargo's newline-delimited JSON may contain Unicode line separators in strings."""
import json
import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

import local_cli


class CargoMessageBoundaryTests(unittest.TestCase):
    def test_unicode_separators_remain_inside_cargo_messages(self):
        for separator in ("\u0085", "\u2028", "\u2029"):
            with self.subTest(separator=ascii(separator)):
                exe = "target/release/json" + separator + "repair"
                messages = [{"reason": "compiler-message", "message": {"rendered": "a" + separator + "b"}},
                            {"reason": "compiler-artifact", "target": {"name": "jsonrepair", "kind": ["bin"]},
                             "executable": exe}]
                stream = "\n".join(json.dumps(msg, ensure_ascii=False) for msg in messages) + "\n"
                build = subprocess.CompletedProcess([], 0, stdout=stream)
                with patch.object(local_cli.subprocess, "run", return_value=build):
                    self.assertEqual(local_cli.build_local_cli(Path("."), release=True), Path(exe))
