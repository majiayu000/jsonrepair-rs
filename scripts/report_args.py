"""Shared command-line constraints for the subprocess-based reports."""
import argparse


# poll() uses a signed 32-bit millisecond timeout on Linux. Round down
# to whole seconds so the subprocess backend can safely round up to ms.
MAX_TIMEOUT_SECONDS = (2**31 - 1) // 1000
TIMEOUT_RANGE = f"greater than zero and at most {MAX_TIMEOUT_SECONDS} seconds"


def timeout_seconds(value: str) -> float:
    seconds = float(value)
    if not 0 < seconds <= MAX_TIMEOUT_SECONDS:
        raise argparse.ArgumentTypeError(f"must be {TIMEOUT_RANGE}")
    return seconds
