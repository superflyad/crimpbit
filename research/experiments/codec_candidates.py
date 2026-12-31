"""Compare upstream LZ4 and XZ with Zstandard on named-file workflows."""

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

from pigz_benchmark import windows_process_memory


COHORTS = {
    "latency": (("mr", "osdb", "nci"), (("lz4", 1), ("zstd", 1), ("zstd", 3))),
    "archive": (("reymont", "samba", "sao"), (("xz", 3), ("xz", 6), ("zstd", 9), ("zstd", 19))),
}


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def commands(executables, name, level, source, archive):
    if name.startswith("crimpbit-"):
        tool = executables["crimpbit"]
        codec = name.removeprefix("crimpbit-")
        return (
            [tool, "compress", source, "--format", codec, "-l", str(level), "-o", "-"],
            [tool, "decompress", archive, "-o", "-"],
        )
    tool = executables[name]
    if name == "lz4":
        return (
            [tool, "--single-thread", "-q", f"-{level}", "-c", source],
            [tool, "-d", "-q", "-c", archive],
        )
    if name == "xz":
        return (
            [tool, "-T1", "--check=crc64", f"-{level}", "-c", source],
            [tool, "-T1", "-d", "-c", archive],
        )
    return (
        [tool, "--single-thread", "-q", "--check", f"-{level}", "-c", source],
        [tool, "-d", "-q", "-c", archive],
    )


def sample(command, read_memory, destination=None):
    start = perf_counter()
    context = destination.open("wb") if destination else nullcontext(subprocess.DEVNULL)
    with context as output:
        with subprocess.Popen(command, stdout=output, stderr=subprocess.PIPE) as process:
            _, stderr = process.communicate()
            elapsed = perf_counter() - start
            if process.returncode:
                raise subprocess.CalledProcessError(process.returncode, command, stderr=stderr)
            return {"seconds": elapsed, **read_memory(process)}


def measure(executables, source, scratch, profiles, repeats, read_memory):
    expected = digest(source)
    archive = scratch / "encoded"
    decoded = scratch / "decoded"
    rng = random.Random(20261231)
    order = list(profiles)
    results = {}
    for repeat in range(repeats + 1):
        rng.shuffle(order)
        for name, level in order:
            label = f"{name}-{level}"
            encode, decode = commands(executables, name, level, source, archive)
            encode_sample = sample(encode, read_memory, archive)
            decode_sample = sample(decode, read_memory, decoded)
            sink_sample = sample(decode, read_memory)
            if digest(decoded) != expected:
                raise ValueError(f"{label} did not reproduce {source.name}")
            size = archive.stat().st_size
            if not repeat:
                results[label] = {"bytes": size, "samples": []}
            else:
                if size != results[label]["bytes"]:
                    raise ValueError(f"{label} produced a different frame size")
                results[label]["samples"].append({
                    "encode": encode_sample,
                    "decode_file": decode_sample,
                    "decode_sink": sink_sample,
                })
            decoded.unlink()
            archive.unlink()
    for row in results.values():
        row["medians"] = {
            operation: {
                key: median(s[operation][key] for s in row["samples"])
                for key in row["samples"][0][operation]
            }
            for operation in row["samples"][0]
        }
    return {"input_bytes": source.stat().st_size, "sha256": expected, "profiles": results}


def version(path):
    result = subprocess.run([path, "--version"], capture_output=True, text=True, check=True)
    return (result.stdout or result.stderr).strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lz4", type=Path, required=True)
    parser.add_argument("--xz", type=Path, required=True)
    parser.add_argument("--zstd", type=Path, required=True)
    parser.add_argument("--crimpbit", type=Path, help="include Crimpbit codec comparisons")
    parser.add_argument("--silesia", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--repeats", type=int, default=3)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")
    executables = {"lz4": args.lz4, "xz": args.xz, "zstd": args.zstd}
    integration_profiles = {
        "latency": (("crimpbit-lz4", 1), ("crimpbit-zstd", 1)),
        "archive": (("crimpbit-xz", 6), ("crimpbit-zstd", 19)),
    }
    if args.crimpbit:
        executables["crimpbit"] = args.crimpbit
    read_memory = windows_process_memory()
    cohorts = {}
    with TemporaryDirectory(prefix="crimpbit-codec-candidates-") as temporary:
        scratch = Path(temporary)
        for cohort, (files, profiles) in COHORTS.items():
            cohorts[cohort] = {}
            if args.crimpbit:
                profiles = profiles + integration_profiles[cohort]
            for name in files:
                cohorts[cohort][name] = measure(
                    executables, args.silesia / name, scratch, profiles, args.repeats, read_memory
                )
                print(f"Completed {cohort} samples for {name}", flush=True)
    args.output.write_text(
        json.dumps({
            "environment": {
                "platform": platform.platform(),
                "tools": {name: {"version": version(path), "sha256": digest(path)}
                          for name, path in executables.items()},
            },
            "repeats": args.repeats,
            "cohorts": cohorts,
        }, indent=2) + "\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    main()
