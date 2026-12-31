"""Benchmark the named-file gzip and Zstandard workflows and verify interoperability."""

import argparse
from contextlib import nullcontext
import hashlib
import json
from pathlib import Path
import platform
import random
from statistics import median
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter


FILES = ("mozilla", "dickens", "xml", "x-ray")
PROFILES = ("crimpbit-gzip", "gnu-gzip", "crimpbit-zstd", "upstream-zstd")


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def run(command, captured_file=None):
    context = captured_file.open("wb") if captured_file else nullcontext(subprocess.DEVNULL)
    with context as output:
        subprocess.run(command, stdout=output, stderr=subprocess.PIPE, check=True)


def encode(args, profile, source, destination):
    if profile == "gnu-gzip":
        run([args.gnu_gzip, "-n", "-6", "-c", source], destination)
    elif profile == "upstream-zstd":
        run(
            [args.zstd, "--single-thread", "-3", "--check", "--no-content-size", "-q", "-c", source],
            destination,
        )
    else:
        codec = profile.removeprefix("crimpbit-")
        level = "6" if codec == "gzip" else "3"
        run([args.crimpbit, "compress", source, "--format", codec, "-l", level, "-o", destination])


def decode(args, profile, source, destination):
    if profile == "gnu-gzip":
        run([args.gnu_gzip, "-dc", source], destination)
    elif profile == "upstream-zstd":
        run([args.zstd, "-d", "-q", "-c", source], destination)
    else:
        run([args.crimpbit, "decompress", source, "-o", destination])


def measure(args, source, work):
    readers = {
        "crimpbit-gzip": "gnu-gzip",
        "gnu-gzip": "crimpbit-gzip",
        "crimpbit-zstd": "upstream-zstd",
        "upstream-zstd": "crimpbit-zstd",
    }
    expected = digest(source)
    # The unknown extension exercises the same magic-based workflow for both formats.
    encoded = work / "encoded.stream"
    decoded = work / "decoded"
    randomizer = random.Random(20261230)
    ordered = list(PROFILES)
    report = {profile: {"samples": []} for profile in PROFILES}
    for repeat in range(args.repeats + 1):
        randomizer.shuffle(ordered)
        for profile in ordered:
            start = perf_counter()
            encode(args, profile, source, encoded)
            encoded_at = perf_counter()
            decode(args, profile, encoded, decoded)
            decoded_at = perf_counter()
            if digest(decoded) != expected:
                raise ValueError(f"{profile} produced different decoded bytes for {source.name}")
            decoded.unlink()
            size = encoded.stat().st_size
            row = report[profile]
            if repeat == 0:
                reader = readers[profile]
                decode(args, reader, encoded, decoded)
                if digest(decoded) != expected:
                    raise ValueError(f"{reader} failed interoperability for {profile}")
                decoded.unlink()
                row.update(compressed_bytes=size, independent_reader=reader)
            else:
                if size != row["compressed_bytes"]:
                    raise ValueError(f"{profile} produced a different frame size")
                row["samples"].append({
                    "encode_seconds": encoded_at - start,
                    "decode_seconds": decoded_at - encoded_at,
                })
            encoded.unlink()
    for row in report.values():
        for key in ("encode_seconds", "decode_seconds"):
            row[f"median_{key}"] = median(sample[key] for sample in row["samples"])
    return {"input_bytes": source.stat().st_size, "sha256": expected, "profiles": report}


def verify_output_budget(args, work):
    source = work / "budget-input"
    source.write_bytes(b"Crimpbit fixed output budget\n" * 20_000)
    size = source.stat().st_size
    expected = digest(source)
    results = {}
    for format_name, reference in [("gzip", "gnu-gzip"), ("zstd", "upstream-zstd")]:
        archive = work / "budget.stream"
        output = work / "budget-output"
        encode(args, reference, source, archive)

        names_before = set(work.iterdir())
        failure = subprocess.run(
            [
                args.crimpbit, "decompress", archive, "-o", output,
                "--max-output-bytes", str(size - 1),
            ],
            capture_output=True,
        )
        if not failure.returncode or b"decompressed output exceeds" not in failure.stderr:
            raise ValueError(f"unexpected output budget result for {format_name}")
        if set(work.iterdir()) != names_before:
            raise ValueError(f"output budget failure left a file for {format_name}")

        run([args.crimpbit, "decompress", archive, "-o", output, "--max-output-bytes", str(size)])
        if digest(output) != expected:
            raise ValueError(f"exact output budget failed for {format_name}")
        results[format_name] = {
            "decoded_bytes": size,
            "accepted_at_limit": size,
            "rejected_at_limit": size - 1,
            "destination_or_temporary_file_left_after_rejection": False,
        }
        output.unlink()
        archive.unlink()
    return results


def version(executable):
    return subprocess.check_output([executable, "--version"], text=True).splitlines()[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crimpbit", type=Path, required=True)
    parser.add_argument("--gnu-gzip", type=Path, required=True)
    parser.add_argument("--zstd", type=Path, required=True)
    parser.add_argument("--silesia", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--repeats", type=int, default=5)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")
    with TemporaryDirectory(prefix="crimpbit-format-foundation-") as temporary:
        work = Path(temporary)
        budget = verify_output_budget(args, work)
        datasets = {}
        for name in FILES:
            datasets[name] = measure(args, args.silesia / name, work)
            print(f"Matched CLI timings and cross-decoding passed for {name}", flush=True)
    report = {
        "environment": {
            "platform": platform.platform(),
            "python": platform.python_version(),
            "crimpbit_version": version(args.crimpbit),
            "crimpbit_sha256": digest(args.crimpbit),
            "gnu_gzip_version": version(args.gnu_gzip),
            "zstd_version": version(args.zstd),
        },
        "repeats": args.repeats,
        "datasets": datasets,
        "output_budget_workflow": budget,
    }
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
