"""Build the repository's jsonrepair CLI and return the executable Cargo selected."""
import json
import subprocess
from pathlib import Path


def build_local_cli(root: Path, *, release: bool = False) -> Path:
    command = ["cargo", "build", "--quiet", "--bin", "jsonrepair",
               "--message-format=json-render-diagnostics"]
    if release:
        command.append("--release")
    build = subprocess.run(command, cwd=root, check=True, stdout=subprocess.PIPE, text=True)
    for line in build.stdout.splitlines():
        if not line.startswith("{"):
            continue
        message = json.loads(line)
        target = message.get("target", {})
        if (message.get("reason") == "compiler-artifact"
                and target.get("name") == "jsonrepair"
                and target.get("kind") == ["bin"]
                and message.get("executable")):
            return Path(message["executable"])
    raise SystemExit("Cargo did not report an executable for the jsonrepair binary")
