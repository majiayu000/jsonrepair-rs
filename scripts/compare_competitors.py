#!/usr/bin/env python3
"""Generate a parity report against optional JSON repair competitors."""

from __future__ import annotations

import argparse
import datetime as dt
import json
import re
import shutil
import subprocess
import sys
from dataclasses import dataclass
from decimal import Decimal, InvalidOperation
from pathlib import Path
from typing import Callable

from local_cli import build_local_cli, prebuilt_local_cli
from report_args import TIMEOUT_RANGE, timeout_seconds


ROOT = Path(__file__).resolve().parents[1]
CORPUS_PATH = ROOT / "tests" / "fixtures" / "parity_cases.json"
LOCAL_BIN = prebuilt_local_cli(ROOT)
TARGET_FIELD = "ex" + "pected"
IMPORT_PROBE_TIMEOUT = 20


@dataclass(frozen=True)
class Case:
    name: str
    category: str
    source: str
    input: str
    target: str
    divergence: object


@dataclass(frozen=True)
class Adapter:
    name: str
    description: str
    available: Callable[[], tuple[bool, str]]
    command: Callable[[], list[str]]
    version: Callable[[], str]


@dataclass(frozen=True)
class Result:
    case: Case
    adapter: str
    status: str
    note: str


def main() -> int:
    args = parse_args()
    try:
        cases = load_cases(CORPUS_PATH)
    except ValueError as err:
        print(f"compare_competitors.py: {err}", file=sys.stderr)
        return 2
    adapters = build_adapters(LOCAL_BIN)
    try:
        selected = select_adapters(args.adapters, adapters)
    except ValueError as err:
        print(f"compare_competitors.py: --adapters: {err}", file=sys.stderr)
        return 2
    if not selected:
        print("compare_competitors.py: --adapters requires at least one name", file=sys.stderr)
        return 2

    if args.build_local and "jsonrepair-rs" in selected:
        adapters["jsonrepair-rs"] = local_adapter(build_local_cli(ROOT))

    results: list[Result] = []
    adapter_notes: dict[str, str] = {}

    for name in selected:
        adapter = adapters[name]
        available, reason = adapter.available()
        if not available:
            adapter_notes[name] = f"skipped: {reason}"
            for case in cases:
                results.append(Result(case, name, "skipped", reason))
            continue

        adapter_notes[name] = adapter.version()
        for case in cases:
            results.append(run_case(adapter, case, args.timeout))

    report = render_report(cases, selected, adapter_notes, results)
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(report, encoding="utf-8")
    else:
        print(report)

    failed = any(result.status in {"different", "error"} for result in results)
    return 1 if failed and args.fail_on_difference else 0


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Compare jsonrepair-rs parity fixtures against optional competitors."
    )
    parser.add_argument(
        "--adapters",
        default="jsonrepair-rs,python-json-repair,llm-json",
        help=(
            "comma-separated adapters to run. Available: "
            "jsonrepair-rs, js-jsonrepair, python-json-repair, llm-json"
        ),
    )
    parser.add_argument(
        "--output",
        type=Path,
        help="write a Markdown report to this path instead of stdout",
    )
    parser.add_argument(
        "--timeout",
        type=timeout_seconds,
        default=20.0,
        help=f"per-case adapter timeout ({TIMEOUT_RANGE})",
    )
    parser.add_argument(
        "--no-build-local",
        action="store_false",
        dest="build_local",
        help="do not build target/debug/jsonrepair before running the local adapter",
    )
    parser.add_argument(
        "--fail-on-difference",
        action="store_true",
        help="exit non-zero when an available adapter errors or differs",
    )
    return parser.parse_args()


def reject_constant(token: str) -> None:
    raise ValueError(f"invalid JSON constant: {token}")


def load_cases(path: Path) -> list[Case]:
    def unique_fields(pairs: list[tuple[str, object]]) -> dict[str, object]:
        fields: dict[str, object] = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError(f"duplicate parity corpus field {key!r} in {path}")
            fields[key] = value
        return fields

    try:
        data = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_fields)
    except RecursionError as err:
        raise ValueError(f"parity corpus nesting exceeds parser limit in {path}") from err
    if not isinstance(data, dict):
        raise ValueError(f"parity corpus must be an object in {path}")
    version = data.get("schema_version")
    if type(version) is not int or version != 1:
        raise ValueError(f"unsupported corpus schema_version in {path}")

    raw_cases = data.get("cases")
    if not isinstance(raw_cases, list) or not raw_cases:
        raise ValueError(f"parity corpus must contain a non-empty cases array in {path}")

    cases = []
    names = set()
    for index, raw in enumerate(raw_cases, 1):
        if not isinstance(raw, dict):
            raise ValueError(f"parity case #{index} must be an object in {path}")
        for field in ("name", "category", "source", "input"):
            if not isinstance(raw.get(field), str):
                raise ValueError(f"parity case #{index} requires a string field {field!r} in {path}")
        name = raw["name"]
        if name in names:
            raise ValueError(f"duplicate parity case name {name!r} in {path}")
        names.add(name)
        divergence = raw.get("divergence")
        if divergence is not None and (
            not isinstance(divergence, dict)
            or not all(isinstance(divergence.get(key), str) for key in ("name", "reason"))
        ):
            raise ValueError(
                f"parity case {name!r} divergence must be null or an object "
                f"with string name and reason in {path}"
            )
        target = raw.get(TARGET_FIELD)
        if not isinstance(target, str):
            raise ValueError(f"parity case {name!r} requires an expected JSON string in {path}")
        # The CLI transports input and writes Markdown as strict UTF-8.
        # The JSON decoder also accepts escaped, unpaired UTF-16 surrogates.
        for field in ("name", "category", "source", "input", TARGET_FIELD):
            try:
                raw[field].encode("utf-8")
            except UnicodeEncodeError as err:
                raise ValueError(
                    f"parity case #{index} field {field!r} is not encodable as UTF-8 in {path}"
                ) from err
        try:
            # Validate the oracle before an adapter can earn an exact match.
            # Syntax does not depend on native integer size or float precision.
            json.loads(target, parse_int=str, parse_float=str, parse_constant=reject_constant)
        except RecursionError as err:
            raise ValueError(
                f"parity case {name!r} expected JSON nesting exceeds parser limit in {path}"
            ) from err
        except ValueError as err:
            raise ValueError(f"invalid expected JSON for parity case {name!r} in {path}: {err}") from err
        cases.append(
            Case(
                name=name,
                category=raw["category"],
                source=raw["source"],
                input=raw["input"],
                target=target,
                divergence=divergence,
            )
        )
    return cases


def local_adapter(binary: Path) -> Adapter:
    return Adapter(
        name="jsonrepair-rs",
        description="local Rust CLI from this repository",
        available=lambda: command_exists(str(binary)),
        command=lambda: [str(binary)],
        version=lambda: command_version([str(binary), "--version"]),
    )


def build_adapters(local_bin: Path) -> dict[str, Adapter]:
    python = sys.executable
    return {
        "jsonrepair-rs": local_adapter(local_bin),
        "js-jsonrepair": Adapter(
            name="js-jsonrepair",
            description="josdejong/jsonrepair via npx",
            available=lambda: command_exists("npx"),
            command=lambda: ["npx", "--yes", "jsonrepair"],
            version=lambda: command_version(["npx", "--yes", "jsonrepair", "--version"]),
        ),
        "python-json-repair": Adapter(
            name="python-json-repair",
            description="mangiucugna/json_repair Python package",
            available=lambda: python_package_available(python, "json_repair"),
            command=lambda: [
                python,
                "-c",
                (
                    "import sys; "
                    "from json_repair import repair_json; "
                    "value = sys.stdin.buffer.read().decode('utf-8'); "
                    "sys.stdout.buffer.write(repair_json(value).encode('utf-8'))"
                ),
            ],
            version=lambda: python_package_version(python),
        ),
        "llm-json": Adapter(
            name="llm-json",
            description="oramasearch/llm_json Rust CLI",
            available=lambda: command_exists("llm_json"),
            command=lambda: ["llm_json"],
            version=lambda: command_version(["llm_json", "--version"]),
        ),
    }


def select_adapters(raw: str, adapters: dict[str, Adapter]) -> list[str]:
    selected = [name.strip() for name in raw.split(",") if name.strip()]
    unknown = sorted(set(selected) - set(adapters))
    if unknown:
        raise ValueError(f"unknown adapter(s): {', '.join(unknown)}")
    # Summary rows and case cells both use adapter names as unique keys.
    return list(dict.fromkeys(selected))


def command_exists(command: str) -> tuple[bool, str]:
    if Path(command).is_absolute() or "/" in command:
        if not Path(command).is_file():
            return False, f"{command} is not an executable file"
        if shutil.which(command) is None:
            return False, f"{command} is not executable"
        return True, ""
    return (shutil.which(command) is not None, f"{command} not found on PATH")


def python_package_available(python: str, package: str) -> tuple[bool, str]:
    code = f"import {package}"
    # Importability depends only on the exit status. An optional package can
    # emit arbitrary diagnostics or stall while loading its dependencies.
    try:
        proc = subprocess.run(
            [python, "-c", code], cwd=ROOT, stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL, timeout=IMPORT_PROBE_TIMEOUT,
        )
    except subprocess.TimeoutExpired:
        return False, f"Python package {package} import timed out after {IMPORT_PROBE_TIMEOUT:g}s"
    except OSError as err:
        return False, f"could not start Python package probe: {err}"
    if proc.returncode == 0:
        return True, ""
    return False, f"Python package {package} is not importable"


def python_package_version(python: str) -> str:
    code = (
        "import importlib.metadata; "
        "print('json-repair ' + importlib.metadata.version('json-repair'))"
    )
    return command_version([python, "-c", code])


def command_version(command: list[str]) -> str:
    try:
        proc = subprocess.run(
            command,
            cwd=ROOT,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=20,
        )
    except (OSError, subprocess.TimeoutExpired) as err:
        return f"version unavailable: {err}"
    if proc.returncode != 0:
        return f"version unavailable (exit {proc.returncode})"
    # Decode only the stream carrying the version, not unrelated diagnostics.
    raw = proc.stdout.strip() or proc.stderr.strip()
    try:
        output = raw.decode("utf-8").strip()
    except UnicodeDecodeError:
        return "version unavailable"
    return output.splitlines()[0] if output else "version unavailable"


def run_case(adapter: Adapter, case: Case, timeout: float) -> Result:
    try:
        proc = subprocess.run(
            adapter.command(),
            cwd=ROOT,
            # Keep exact output distinct from JSON-equivalent line endings.
            input=case.input.encode("utf-8"),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        return Result(case, adapter.name, "error", f"timed out after {timeout:g}s")
    except OSError as err:
        return Result(case, adapter.name, "error", str(err))

    if proc.returncode != 0:
        diagnostic = (proc.stderr or proc.stdout).decode("utf-8", errors="replace")
        return Result(case, adapter.name, "error", compact(diagnostic))

    try:
        output = proc.stdout.decode("utf-8")
    except UnicodeDecodeError:
        return Result(case, adapter.name, "different", "output is not valid UTF-8")
    if output == case.target:
        return Result(case, adapter.name, "exact", "")

    try:
        if same_json_value(case.target, output):
            return Result(case, adapter.name, "semantic", "valid JSON, formatting differs")
    except RecursionError:
        # Both parsing and recursive equality can hit Python's nesting limit.
        # Do not claim a semantic difference or discard the remaining cases.
        return Result(case, adapter.name, "error", "JSON comparison exceeds nesting limit")

    return Result(case, adapter.name, "different", diff_note(case.target, output))


def same_json_value(target: str, output: str) -> bool:
    def number(token: str) -> tuple[Decimal]:
        # Tag exact decimals so they never compare equal to booleans.
        # No JSON array or object decodes to a tuple.
        return (Decimal(token),)

    def object_members(pairs: list[tuple[str, object]]) -> dict[str, list[object]]:
        # Ordinary dict decoding drops earlier values for a repeated name.
        # Ignore the order of distinct names, but keep every occurrence per name.
        members: dict[str, list[object]] = {}
        for key, value in pairs:
            members.setdefault(key, []).append(value)
        return members

    def decode(value: str) -> object:
        return json.loads(value, parse_int=number, parse_float=number,
                          parse_constant=reject_constant, object_pairs_hook=object_members)

    try:
        return decode(target) == decode(output)
    except (ValueError, InvalidOperation):
        return False


def diff_note(target: str, actual: str) -> str:
    return f"target `{compact(target)}`, got `{compact(actual)}`"


def compact(value: str, limit: int = 90) -> str:
    collapsed = " ".join(value.strip().split())
    if not collapsed:
        return "<empty>"
    if len(collapsed) > limit:
        return collapsed[: limit - 3] + "..."
    return collapsed


def render_report(
    cases: list[Case],
    selected: list[str],
    adapter_notes: dict[str, str],
    results: list[Result],
) -> str:
    by_case = {(result.case.name, result.adapter): result for result in results}
    generated_at = dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat()

    lines = [
        "# Competitor Comparison Report",
        "",
        f"Generated: `{generated_at}`",
        f"Corpus: `{CORPUS_PATH.relative_to(ROOT)}`",
        "",
        "## Adapters",
        "",
        "| Adapter | Version / status |",
        "| --- | --- |",
    ]

    for adapter in selected:
        lines.append(f"| `{adapter}` | {escape_cell(adapter_notes.get(adapter, 'not run'))} |")

    lines.extend(
        [
            "",
            "## Summary",
            "",
            "| Adapter | exact | semantic | different | error | skipped |",
            "| --- | ---: | ---: | ---: | ---: | ---: |",
        ]
    )

    for adapter in selected:
        counts = {status: 0 for status in ["exact", "semantic", "different", "error", "skipped"]}
        for result in results:
            if result.adapter == adapter:
                counts[result.status] += 1
        lines.append(
            f"| `{adapter}` | {counts['exact']} | {counts['semantic']} | "
            f"{counts['different']} | {counts['error']} | {counts['skipped']} |"
        )

    lines.extend(
        [
            "",
            "## Cases",
            "",
            "| Case | Category | Source | " + " | ".join(f"`{name}`" for name in selected) + " |",
            "| --- | --- | --- | " + " | ".join("---" for _ in selected) + " |",
        ]
    )

    for case in cases:
        cells = []
        for adapter in selected:
            result = by_case[(case.name, adapter)]
            cells.append(format_result(result))
        lines.append(
            f"| {case_cell(case.name)} | {case_cell(case.category)} | {case_cell(case.source)} | "
            + " | ".join(cells)
            + " |"
        )

    lines.extend(
        [
            "",
            "## Status Legend",
            "",
            "- `exact`: output matches the corpus target string exactly.",
            "- `semantic`: output parses to the same JSON value but uses different formatting.",
            "- `different`: output differs semantically or cannot be parsed as JSON.",
            "- `error`: adapter execution failed, timed out, or JSON comparison exceeded the nesting limit.",
            "- `skipped`: adapter was requested but its toolchain was unavailable.",
        ]
    )
    return "\n".join(lines) + "\n"


def case_cell(value: str) -> str:
    """Keep every fixture label inside one GitHub Markdown table cell."""
    spans = []
    for line in value.replace("\r\n", "\n").replace("\r", "\n").split("\n"):
        if not line:
            spans.append("")
            continue
        fence = "`" * (1 + max(map(len, re.findall(r"`+", line)), default=0))
        # Padding keeps edge backticks separate from the fence. CommonMark
        # removes exactly one padding space per side except for all-space spans.
        needs_pad = line.startswith(("`", " ")) or line.endswith(("`", " "))
        pad = " " if needs_pad and line.strip(" ") else ""
        spans.append(f"{fence}{pad}{escape_cell(line)}{pad}{fence}")
    return "<br>".join(spans)


def format_result(result: Result) -> str:
    if result.note:
        return f"{result.status}<br>{escape_cell(result.note)}"
    return result.status


def escape_cell(value: str) -> str:
    return value.replace("|", "\\|").replace("\n", "<br>")


if __name__ == "__main__":
    raise SystemExit(main())
