"""Locate executables reported by Cargo instead of guessing their target directory."""
import json
import subprocess
import sys
from pathlib import Path


def prebuilt_local_cli(root: Path, *, release: bool = False) -> Path:
    """Default Cargo target path when the report was asked not to build."""
    name = "jsonrepair.exe" if sys.platform == "win32" else "jsonrepair"
    return root / "target" / ("release" if release else "debug") / name


def build_executable(root: Path, kind: str, name: str, *, release: bool = False,
                     locked: bool = False) -> Path:
    command = ["cargo", "build", "--quiet", f"--{kind}", name,
               "--message-format=json-render-diagnostics"]
    if release:
        command.append("--release")
    if locked:
        command.append("--locked")
    build = subprocess.run(command, cwd=root, check=True, stdout=subprocess.PIPE, encoding="utf-8")
    # Cargo writes one JSON message per LF. Unicode line separators can be
    # literal characters inside valid JSON strings (for example source paths).
    executables = set()
    for line in build.stdout.split("\n"):
        if not line.startswith("{"):
            continue
        message = json.loads(line)
        target = message.get("target", {})
        if (message.get("reason") == "compiler-artifact"
                and target.get("name") == name
                and target.get("kind") == [kind]
                and message.get("executable")):
            executables.add(Path(message["executable"]))
    if len(executables) > 1:
        raise SystemExit(f"Cargo reported multiple executables for the {name} {kind} target; "
                         "configure a single runnable Cargo build target")
    if executables:
        return executables.pop()
    raise SystemExit(f"Cargo did not report an executable for the {name} {kind} target")


def build_local_cli(root: Path, *, release: bool = False) -> Path:
    return build_executable(root, "bin", "jsonrepair", release=release)
