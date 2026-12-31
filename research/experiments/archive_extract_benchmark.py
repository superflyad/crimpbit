"""Measure Crimpbit extraction builds against identical archive bytes."""

import argparse
import json
import os
from pathlib import Path
import platform
import random
import shutil
from statistics import median
import subprocess
from tempfile import TemporaryDirectory

from archive_benchmark import FORMAT_OPTIONS, inventory, measure, prepare
from pigz_benchmark import file_digest


def trial(scratch, archive, expected, binaries, repeats, label):
    rng = random.Random(20270101)
    cases = list(binaries)
    samples = {case: [] for case in cases}
    output = scratch / "expanded"
    for iteration in range(repeats + 1):
        rng.shuffle(cases)
        for case in cases:
            command = [binaries[case], "extract", archive, "-o", output]
            sample = measure(command, scratch / "time.txt")
            if inventory(output) != expected:
                raise RuntimeError(f"{case} restored a different tree for {label}")
            shutil.rmtree(output)
            if iteration:
                samples[case].append(sample)
        print(f"{label}: {iteration}/{repeats}", flush=True)
    return {
        "archive_bytes": archive.stat().st_size,
        "archive_sha256": file_digest(archive),
        "builds": {
            case: {
                "medians": {key: median(sample[key] for sample in rows) for key in rows[0]},
                "samples": rows,
            }
            for case, rows in samples.items()
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, action="append", type=Path)
    parser.add_argument("--silesia", required=True, type=Path)
    parser.add_argument("--loghub", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--formats", choices=FORMAT_OPTIONS, nargs="+", default=["tar", "zstd", "zip"])
    parser.add_argument("--repeats", type=int, default=5)
    parser.add_argument("--empty-directories", type=int, default=0, help="also test a raw tar of N empty directories")
    args = parser.parse_args()
    binaries = {binary.stem: binary.resolve(strict=True) for binary in args.binary}
    if len(binaries) != len(args.binary) or len(binaries) < 2:
        parser.error("supply at least two binaries with distinct names")
    if args.repeats < 1:
        parser.error("--repeats must be positive")
    if args.empty_directories < 0:
        parser.error("--empty-directories must be nonnegative")
    baseline = next(iter(binaries.values()))
    result = {
        "platform": platform.platform(),
        "processor": platform.processor(),
        "cpu_count": os.cpu_count(),
        "python": platform.python_version(),
        "repeats": args.repeats,
        "synthetic_empty_directories": args.empty_directories,
        "binaries_sha256": {case: file_digest(binary) for case, binary in binaries.items()},
        "workloads": {},
    }
    with TemporaryDirectory(prefix="crimpbit-extract-bench-") as temporary:
        scratch = Path(temporary)
        workloads = [(source, args.formats) for source in prepare(scratch, args.silesia, args.loghub)]
        if args.empty_directories:
            flat = scratch / "empty-directories"
            flat.mkdir()
            for index in range(args.empty_directories):
                (flat / f"dir-{index:06d}").mkdir()
            workloads.append((flat, ("tar",)))
        for source, selected_formats in workloads:
            expected = inventory(source)
            formats = {}
            for fmt in selected_formats:
                archive = scratch / f"{source.name}.{fmt}"
                subprocess.run(
                    [baseline, "pack", source, "-o", archive, "--format", fmt],
                    check=True, stdout=subprocess.DEVNULL,
                )
                formats[fmt] = trial(
                    scratch, archive, expected, binaries, args.repeats, f"{source.name} {fmt}",
                )
            result["workloads"][source.name] = formats
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
