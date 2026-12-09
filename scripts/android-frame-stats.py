#!/usr/bin/env python3
"""Summarize presented frames from one Android SurfaceFlinger layer."""

import argparse
import math
from pathlib import Path
from statistics import median

PENDING_PRESENT = (1 << 63) - 1
NS_PER_MS = 1_000_000
NS_PER_SECOND = 1_000_000_000


def read_latency(path: Path) -> tuple[int, set[int]]:
    """Read the display period and actual present times from `--latency` output."""
    with path.open() as capture:
        period = int(capture.readline())
        if period <= 0:
            raise ValueError("refresh period must be positive")
        presented = set()
        for line in capture:
            if not line.strip():
                continue
            _, actual, _ = map(int, line.split())
            if 0 < actual < PENDING_PRESENT:
                presented.add(actual)
    return period, presented


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", nargs="+", type=Path, help="raw --latency output for one layer")
    parser.add_argument("--start-ns", type=int, help="keep frames at or after this monotonic time")
    parser.add_argument("--end-ns", type=int, help="keep frames before this monotonic time")
    args = parser.parse_args()
    if args.start_ns is not None and args.end_ns is not None and args.end_ns <= args.start_ns:
        parser.error("--end-ns must be greater than --start-ns")

    periods = set()
    presented = set()
    for path in args.capture:
        try:
            period, frames = read_latency(path)
        except (OSError, ValueError) as error:
            parser.error(f"{path}: {error}")
        periods.add(period)
        presented.update(frames)

    times = sorted(
        ns for ns in presented
        if (args.start_ns is None or ns >= args.start_ns)
        and (args.end_ns is None or ns < args.end_ns)
    )
    print("Display refresh (Hz):", ", ".join(f"{NS_PER_SECOND / ns:.2f}" for ns in sorted(periods)))
    print(f"Presented frames: {len(times)}")
    if not times:
        return

    print(f"First present (ns): {times[0]}")
    print(f"Last present (ns): {times[-1]}")
    if args.start_ns is not None:
        print(f"Start to first present (ms): {(times[0] - args.start_ns) / NS_PER_MS:.2f}")
    if len(times) == 1:
        return

    intervals = sorted(end - start for start, end in zip(times, times[1:]))
    print(f"Mean FPS: {len(intervals) * NS_PER_SECOND / (times[-1] - times[0]):.2f}")
    print(f"Median frame interval (ms): {median(intervals) / NS_PER_MS:.2f}")
    print(f"P95 frame interval (ms): {intervals[math.ceil(0.95 * len(intervals)) - 1] / NS_PER_MS:.2f}")
    print(f"P99 frame interval (ms): {intervals[math.ceil(0.99 * len(intervals)) - 1] / NS_PER_MS:.2f}")
    print(f"Longest frame interval (ms): {intervals[-1] / NS_PER_MS:.2f}")
    if len(periods) == 1:
        period, = periods
        long_gaps = sum(2 * interval > 3 * period for interval in intervals)
        print(f"Intervals over 1.5 refresh periods: {long_gaps}/{len(intervals)} "
              f"({100 * long_gaps / len(intervals):.2f}%)")


if __name__ == "__main__":
    main()
