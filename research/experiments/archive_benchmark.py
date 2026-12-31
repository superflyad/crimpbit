"""Compare Crimpbit and libarchive on directory workloads with verified cross-extraction."""

import argparse
from contextlib import nullcontext
import hashlib
import json
import os
import platform
import random
import re
import shutil
from pathlib import Path
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter

from pigz_benchmark import file_digest, windows_process_memory


FORMAT_OPTIONS = {
    "tar": [],
    "gzip": ["-z", "--options", "gzip:compression-level=6"],
    "zstd": ["--zstd", "--options", "zstd:compression-level=3"],
    "lz4": ["--lz4", "--options", "lz4:compression-level=1"],
    "xz": ["-J", "--options", "xz:compression-level=6"],
    "zip": ["--format", "zip", "--options", "zip:compression-level=6"],
}
MIXED_FILES = ("dickens", "mozilla", "ooffice", "x-ray", "xml")


def prepare(root, silesia, loghub):
    mixed = root / "mixed-content"
    for name in MIXED_FILES:
        directory = mixed / name[0]
        directory.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(silesia / name, directory / name)
    (mixed / "empty").mkdir()

    logs = root / "small-log-files"
    for source in sorted(loghub.glob("*_2k.log")):
        dataset = source.stem.split("_", 1)[0]
        lines = source.read_bytes().splitlines(keepends=True)
        for start in range(0, len(lines), 4):
            group = lines[start : start + 4]
            path = logs / dataset / f"batch-{start // 256:02d}" / f"{start:04d}.log"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"".join(group))
    if not logs.is_dir():
        raise RuntimeError(f"no *_2k.log inputs in {loghub}")
    return mixed, logs


def inventory(root):
    return {
        item.relative_to(root).as_posix(): (
            (item.stat().st_size, file_digest(item)) if item.is_file() else None
        )
        for item in root.rglob("*")
    }


def measure(command, timer_path, *, destination=None):
    if sys.platform == "linux":
        command = ["/usr/bin/time", "-f", "%M", "-o", timer_path, "--", *command]
    elif sys.platform == "darwin":
        command = ["/usr/bin/time", "-l", *command]
    env = dict(os.environ, LC_ALL="C")
    start = perf_counter()
    context = destination.open("wb") if destination else nullcontext(subprocess.DEVNULL)
    with context as output:
        with subprocess.Popen(command, stdout=output, stderr=subprocess.PIPE, env=env) as proc:
            _, stderr = proc.communicate()
            seconds = perf_counter() - start
            if proc.returncode:
                raise RuntimeError(f"{command!r} returned {proc.returncode}: {stderr.decode(errors='replace')}")
            memory = windows_process_memory()(proc)
    if sys.platform == "linux":
        memory["peak_working_set_bytes"] = int(timer_path.read_text().strip()) * 1024
    elif sys.platform == "darwin":
        match = re.search(rb"(?m)^\s*(\d+)\s+maximum resident set size", stderr)
        if match is None:
            raise RuntimeError(f"macOS time did not report peak RSS for {command!r}")
        memory["peak_working_set_bytes"] = int(match.group(1))
    return {"seconds": seconds, **memory}


def pack(tool, args, source, archive, codec):
    if tool == "crimpbit":
        return [args.crimpbit, "pack", source, "-o", archive, "--format", codec]
    tar_format = [] if codec == "zip" else ["--format", args.reference_tar_format]
    return [args.bsdtar, "-cf", archive, *tar_format, *FORMAT_OPTIONS[codec], "-C", source, "."]


def extract(tool, args, archive, output):
    if tool == "crimpbit":
        return [args.crimpbit, "extract", archive, "-o", output]
    output.mkdir()
    return [args.bsdtar, "-xf", archive, "-C", output]


def summary(samples):
    return {key: median(row[key] for row in samples) for key in samples[0]}


def workload(args, source, scratch):
    expected = inventory(source)
    cases = [(codec, tool) for codec in args.formats for tool in ("crimpbit", "bsdtar")]
    rng = random.Random(20261231)
    samples = {case: {"pack": [], "extract": [], "archive_bytes": []} for case in cases}
    cross_extracted = set()
    archive = scratch / "test.archive"
    output = scratch / "extracted"
    timer = scratch / "time.txt"
    for iteration in range(args.repeats + 1):
        rng.shuffle(cases)
        for codec, tool in cases:
            packed = measure(pack(tool, args, source, archive, codec), timer)
            size = archive.stat().st_size
            unpacked = measure(extract(tool, args, archive, output), timer)
            if inventory(output) != expected:
                raise RuntimeError(f"{tool} {codec} restored a different directory")
            shutil.rmtree(output)
            if iteration == 0:
                other = "bsdtar" if tool == "crimpbit" else "crimpbit"
                try:
                    measure(extract(other, args, archive, output), timer)
                except RuntimeError as error:
                    raise RuntimeError(f"{other} could not extract {tool} {codec}") from error
                if inventory(output) != expected:
                    raise RuntimeError(f"{other} restored a different directory from {tool} {codec}")
                shutil.rmtree(output)
                cross_extracted.add((codec, tool))
            archive.unlink()
            if iteration:
                case = samples[codec, tool]
                case["pack"].append(packed)
                case["extract"].append(unpacked)
                case["archive_bytes"].append(size)
            print(f"{source.name}: {iteration}/{args.repeats} {codec} {tool}", file=sys.stderr)

    results = {}
    for (codec, tool), case in sorted(samples.items()):
        results.setdefault(codec, {})[tool] = {
            "pack": summary(case["pack"]),
            "extract": summary(case["extract"]),
            "median_archive_bytes": median(case["archive_bytes"]),
            "cross_extraction_verified": (codec, tool) in cross_extracted,
            "samples": case,
        }
    encoded_inventory = json.dumps(expected, sort_keys=True, separators=(",", ":")).encode()
    return {
        "files": sum(value is not None for value in expected.values()),
        "dirs": sum(value is None for value in expected.values()),
        "raw_bytes": sum(value[0] for value in expected.values() if value is not None),
        "inventory_sha256": hashlib.sha256(encoded_inventory).hexdigest(),
        "results": results,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crimpbit", required=True, type=Path)
    parser.add_argument("--bsdtar", required=True, type=Path, help="Path to an archive-enabled bsdtar executable")
    parser.add_argument("--silesia", required=True, type=Path)
    parser.add_argument("--loghub", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--repeats", default=3, type=int)
    defaults = list(FORMAT_OPTIONS)
    if sys.platform == "win32":
        # Windows' inbox libarchive can delegate LZ4 to an external process.
        defaults.remove("lz4")
    parser.add_argument("--formats", nargs="+", default=defaults, choices=FORMAT_OPTIONS)
    parser.add_argument("--reference-tar-format", choices=("pax", "gnutar"), default="pax")
    parser.add_argument("--workloads", nargs="+", choices=("mixed-content", "small-log-files"),
                        default=["mixed-content", "small-log-files"])
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be at least 1")
    args.crimpbit = args.crimpbit.resolve()
    args.bsdtar = args.bsdtar.resolve()

    def version(binary):
        return subprocess.check_output([binary, "--version"], text=True).strip()

    with TemporaryDirectory(prefix="crimpbit-archive-bench-") as directory:
        root = Path(directory)
        result = {
            "platform": platform.platform(),
            "processor": platform.processor(),
            "python": platform.python_version(),
            "crimpbit": version(args.crimpbit),
            "crimpbit_sha256": file_digest(args.crimpbit),
            "bsdtar": version(args.bsdtar),
            "retained_repeats": args.repeats,
            "formats": args.formats,
            "reference_tar_format": args.reference_tar_format,
            "workloads": {
                source.name: workload(args, source, root)
                for source in prepare(root, args.silesia, args.loghub)
                if source.name in args.workloads
            },
        }
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
