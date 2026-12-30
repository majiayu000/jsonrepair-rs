#!/usr/bin/env python3
"""Generate a small latency and throughput report for repair benchmark cases."""

from __future__ import annotations

import argparse
import datetime as dt
import importlib.metadata
import importlib.util
import json
import platform
import shutil
import statistics
import string
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path

from local_cli import build_local_cli, prebuilt_local_cli
from report_args import TIMEOUT_RANGE, timeout_seconds


ROOT = Path(__file__).resolve().parents[1]
LOCAL_BIN = prebuilt_local_cli(ROOT, release=True)


@dataclass(frozen=True)
class Case:
    name: str
    input: str


@dataclass(frozen=True)
class Adapter:
    name: str
    command: list[str]
    available: bool
    note: str


@dataclass(frozen=True)
class Measurement:
    adapter: str
    case: str
    bytes_in: int
    warmups: int
    iterations: int
    median_ms: float
    min_ms: float
    max_ms: float
    throughput_mib_s: float
    status: str
    note: str


def main() -> int:
    args = parse_args()
    cases = build_cases()
    rust_build = "not selected."
    local_bin = LOCAL_BIN
    if "jsonrepair-rs" in args.adapters:
        if args.build_local:
            local_bin = build_local_cli(ROOT, release=True)
            rust_build = "`cargo build --release` completed for this run."
        else:
            rust_build = "`--no-build-local`; binary provenance not verified."
    adapters = [ADAPTER_FACTORIES[name](local_bin) for name in args.adapters]

    measurements: list[Measurement] = []
    for adapter in adapters:
        if not adapter.available:
            for case in cases:
                measurements.append(
                    Measurement(
                        adapter=adapter.name,
                        case=case.name,
                        bytes_in=len(case.input.encode("utf-8")),
                        warmups=0,
                        iterations=0,
                        median_ms=0.0,
                        min_ms=0.0,
                        max_ms=0.0,
                        throughput_mib_s=0.0,
                        status="skipped",
                        note=adapter.note,
                    )
                )
            continue

        for case in cases:
            measurements.append(run_case(adapter, case, args.warmups, args.iterations, args.timeout))

    report = render_report(measurements, args.iterations, rust_build)
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(report, encoding="utf-8")
    else:
        print(report)
    return 0


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Benchmark representative JSON repair inputs through CLI adapters."
    )
    parser.add_argument(
        "--adapters",
        type=adapter_names,
        default="jsonrepair-rs,llm-json",
        help="comma-separated adapters to run. Available: " + ", ".join(ADAPTER_FACTORIES),
    )
    parser.add_argument("--iterations", type=int, default=30, help="measured iterations per adapter/case")
    parser.add_argument("--warmups", type=int, default=3, help="warmup iterations per adapter/case")
    parser.add_argument("--timeout", type=timeout_seconds, default=10.0,
                        help=f"per-iteration adapter timeout ({TIMEOUT_RANGE})")
    parser.add_argument("--output", type=Path, help="write a Markdown report to this path")
    parser.add_argument(
        "--no-build-local",
        action="store_false",
        dest="build_local",
        help="do not build target/release/jsonrepair before running the local adapter",
    )
    args = parser.parse_args()
    if args.iterations < 1:
        parser.error("--iterations must be at least 1")
    if args.warmups < 0:
        parser.error("--warmups must be non-negative")
    return args


def build_cases() -> list[Case]:
    valid_large = "[{}]".format(
        ",".join(
            f'{{"id": {idx}, "name": "item_{idx}", "value": {idx * 10}}}'
            for idx in range(1000)
        )
    )
    broken_large = "[{}]".format(
        ",".join(
            f"{{'id': {idx}, 'name': 'item_{idx}', 'value': {idx * 10},}}"
            for idx in range(1000)
        )
    )
    comments = "{\n" + "".join(
        f'  // comment {idx}\n  "key_{idx}": {idx},\n' for idx in range(100)
    ) + '  "last": true\n}'
    string_escapes = "[" + ",".join([r'"hello\nworld\t\"quoted\""' for _ in range(200)]) + "]"

    return [
        Case("valid_small", r'{"name": "John", "age": 30, "items": [1, 2, 3]}'),
        Case("broken_small", "{'name': 'John', 'age': 30, 'items': [1, 2, 3,]}"),
        Case("valid_large_1k", valid_large),
        Case("broken_large_1k", broken_large),
        Case("nested_100", "[" * 100 + "]" * 100),
        Case("comments_100", comments),
        Case("string_escapes_200", string_escapes),
    ]


def llm_json_adapter(_: Path) -> Adapter:
    # run_case changes cwd to ROOT. Keep the executable selected from the
    # caller's PATH even when its entry is relative.
    found = shutil.which("llm_json")
    return Adapter("llm-json", [str(Path(found).absolute())] if found else ["llm_json"],
                   found is not None, "llm_json not found on PATH")


ADAPTER_FACTORIES = {
    "jsonrepair-rs": lambda local_bin: Adapter(
        name="jsonrepair-rs",
        command=[str(local_bin)],
        available=local_bin.exists(),
        # POSIX paths can contain newlines or undecodable bytes (surrogateescape).
        note=f"{str(local_bin)!r} does not exist",
    ),
    "llm-json": llm_json_adapter,
    "python-json-repair": lambda _: Adapter(
        name="python-json-repair",
        command=[sys.executable, "-m", "json_repair"],
        available=importlib.util.find_spec("json_repair") is not None,
        note="install with python3 -m pip install json-repair",
    ),
}


def adapter_names(raw: str) -> list[str]:
    names = list(dict.fromkeys(part.strip() for part in raw.split(",") if part.strip()))
    if not names:
        raise argparse.ArgumentTypeError("at least one adapter name is required")
    unknown = sorted(set(names) - ADAPTER_FACTORIES.keys())
    if unknown:
        raise argparse.ArgumentTypeError(f"unknown adapter(s): {', '.join(unknown)}")
    return names


def reject_non_json_constant(token: str) -> None:
    raise ValueError(f"invalid JSON constant: {token}")


def run_case(adapter: Adapter, case: Case, warmups: int, iterations: int, timeout: float) -> Measurement:
    times: list[float] = []
    note = ""
    for index in range(warmups + iterations):
        started = time.perf_counter()
        try:
            proc = subprocess.run(
                adapter.command,
                cwd=ROOT,
                input=case.input.encode("utf-8"),
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                timeout=timeout,
            )
        except subprocess.TimeoutExpired:
            return empty_measurement(adapter, case, iterations, "error", f"timed out after {timeout:g}s")
        except OSError as err:
            return empty_measurement(adapter, case, iterations, "error", f"could not start adapter: {err}")

        elapsed_ms = (time.perf_counter() - started) * 1000
        if proc.returncode != 0:
            diagnostic = (proc.stderr.decode("utf-8", errors="replace").strip()
                          or proc.stdout.decode("utf-8", errors="replace").strip())
            return empty_measurement(
                adapter,
                case,
                iterations,
                "error",
                diagnostic.splitlines()[0] if diagnostic else f"adapter exited with status {proc.returncode}",
            )
        try:
            # Validate syntax only. Numeric conversion adds host-specific limits
            # and Python accepts bare NaN/Infinity unless explicitly rejected.
            json.loads(proc.stdout.decode("utf-8"), parse_int=str, parse_float=str,
                       parse_constant=reject_non_json_constant)
        except UnicodeDecodeError:
            return empty_measurement(adapter, case, iterations, "error", "output is not valid UTF-8")
        except RecursionError:
            # The host decoder cannot decide validity at this nesting depth.
            return empty_measurement(adapter, case, iterations, "error",
                                     "output exceeds JSON validator nesting limit")
        except ValueError:
            return empty_measurement(adapter, case, iterations, "error", "output is not valid JSON")
        if index >= warmups:
            times.append(elapsed_ms)

    median_ms = statistics.median(times)
    mib = len(case.input.encode("utf-8")) / (1024 * 1024)
    throughput = mib / (median_ms / 1000) if median_ms > 0 else 0.0
    return Measurement(
        adapter=adapter.name,
        case=case.name,
        bytes_in=len(case.input.encode("utf-8")),
        warmups=warmups,
        iterations=iterations,
        median_ms=median_ms,
        min_ms=min(times),
        max_ms=max(times),
        throughput_mib_s=throughput,
        status="ok",
        note=note,
    )


def empty_measurement(
    adapter: Adapter, case: Case, iterations: int, status: str, note: str
) -> Measurement:
    return Measurement(
        adapter=adapter.name,
        case=case.name,
        bytes_in=len(case.input.encode("utf-8")),
        warmups=0,
        iterations=iterations,
        median_ms=0.0,
        min_ms=0.0,
        max_ms=0.0,
        throughput_mib_s=0.0,
        status=status,
        note=note,
    )


def escape_note_cell(note: str) -> str:
    """Keep diagnostic text literal and on one physical Markdown table row."""
    # Display control characters and undecodable path bytes as visible escapes.
    note = note.encode("utf-8", errors="backslashreplace").decode("utf-8")
    note = note.replace("\r", r"\r").replace("\n", r"\n")
    # Backslashes preceding punctuation are themselves Markdown escapes.
    # A backslash before a letter (as in a path's repr) can stay untouched.
    markup = "`*_~[]<>|&"
    return "".join(
        "\\" + char if char in markup or (
            char == "\\" and index + 1 < len(note) and note[index + 1] in string.punctuation
        ) else char
        for index, char in enumerate(note)
    )


def render_report(measurements: list[Measurement], iterations: int, rust_build: str) -> str:
    lines = [
        "# Benchmark Metrics Report",
        "",
        f"Generated: {dt.datetime.now(dt.timezone.utc).date().isoformat()}",
        "",
        "This report times representative repair inputs through CLI adapters. It is intended",
        "for local comparison and trend inspection, not as a stable CI gate.",
        "Each invocation starts a new process; results include Python interpreter and Rust CLI startup,",
        "stdin/stdout, repair, and JSON serialization. They are not library-call timings.",
        "Adapters can choose different valid repairs; this report checks JSON validity, not semantic parity.",
        "System load, CPU time, and peak memory were not measured.",
        "",
        f"Platform: `{platform.platform()}`; CPU: `{platform.processor() or platform.machine()}`; Python: `{platform.python_version()}`; json-repair: `{python_repair_version()}`",
        f"Rust: `{rust_version()}`",
        f"Rust adapter: {rust_build}",
        "",
        f"Requested iterations per adapter/case: `{iterations}`",
        "",
        "| Adapter | Case | Input bytes | Median ms | Min ms | Max ms | Throughput MiB/s | Status | Note |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | --- | --- |",
    ]
    for item in measurements:
        if item.status == "ok":
            metrics = (f"{item.median_ms:.3f}", f"{item.min_ms:.3f}",
                       f"{item.max_ms:.3f}", f"{item.throughput_mib_s:.2f}")
        else:
            metrics = ("N/A",) * 4
        cells = (item.adapter, item.case, str(item.bytes_in), *metrics,
                 item.status, escape_note_cell(item.note))
        lines.append("| " + " | ".join(cells) + " |")

    successful = [item for item in measurements if item.status == "ok"]
    if successful:
        slowest = sorted(successful, key=lambda item: item.median_ms, reverse=True)[:3]
        throughput_cases = [item for item in successful if item.bytes_in >= 1024]
        lowest_throughput = sorted(throughput_cases, key=lambda item: item.throughput_mib_s)[:3]
        lines.extend(["", "## Current Hotspots", ""])
        lines.append("Slowest median latency:")
        for item in slowest:
            lines.append(f"- `{item.adapter}` / `{item.case}`: {item.median_ms:.3f} ms")
        lines.append("")
        lines.append("Lowest throughput among inputs >= 1 KiB:")
        for item in lowest_throughput:
            lines.append(
                f"- `{item.adapter}` / `{item.case}`: {item.throughput_mib_s:.2f} MiB/s"
            )

    return "\n".join(lines) + "\n"


def python_repair_version() -> str:
    try:
        version = importlib.metadata.version("json-repair")
    except importlib.metadata.PackageNotFoundError:
        return "not installed"
    except (OSError, ValueError, KeyError):
        # Optional package metadata must not discard completed timings.
        return "unavailable"
    return (version or "").strip() or "unavailable"


def rust_version() -> str:
    try:
        # This is optional metadata collected after the timed cases. Ignore
        # unrelated diagnostics, and do not wait indefinitely for a toolchain.
        result = subprocess.run(["rustc", "--version"], cwd=ROOT, stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, check=True, timeout=5)
        version = result.stdout.decode("utf-8").strip()
        return version.splitlines()[0] if version else "unavailable"
    except (OSError, subprocess.SubprocessError, UnicodeDecodeError):
        return "unavailable"


if __name__ == "__main__":
    raise SystemExit(main())
