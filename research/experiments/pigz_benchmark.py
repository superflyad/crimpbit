"""Measure Crimpbit and pigz file-to-file compression and verify gzip round trips."""

import argparse
from contextlib import nullcontext
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import platform
import random
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter
import zlib


DATASETS = ("mozilla", "dickens", "xml", "x-ray")
WORKERS = (1, 2, 4, 8)
BLOCK_SIZES = (128, 1024)
LEVEL = 6
MIB = 1 << 20


class WindowsMemoryCounters(ctypes.Structure):
    _fields_ = [
        ("size", wintypes.DWORD),
        ("page_fault_count", wintypes.DWORD),
        ("peak_working_set", ctypes.c_size_t),
        ("working_set", ctypes.c_size_t),
        ("peak_paged_pool", ctypes.c_size_t),
        ("paged_pool", ctypes.c_size_t),
        ("peak_nonpaged_pool", ctypes.c_size_t),
        ("nonpaged_pool", ctypes.c_size_t),
        ("commit", ctypes.c_size_t),
        ("peak_commit", ctypes.c_size_t),
    ]


def windows_process_memory():
    if sys.platform != "win32":
        return lambda process: {}
    get_counters = ctypes.WinDLL("psapi", use_last_error=True).GetProcessMemoryInfo
    get_counters.argtypes = (wintypes.HANDLE, ctypes.POINTER(WindowsMemoryCounters), wintypes.DWORD)
    get_counters.restype = wintypes.BOOL

    def read(process):
        # CPython keeps the Windows process handle open after wait in this context.
        counters = WindowsMemoryCounters()
        counters.size = ctypes.sizeof(counters)
        if not get_counters(int(process._handle), ctypes.byref(counters), counters.size):
            raise ctypes.WinError(ctypes.get_last_error())
        return {
            "peak_working_set_bytes": counters.peak_working_set,
            "peak_commit_bytes": counters.peak_commit,
        }

    return read


def file_digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def single_member_digest(path):
    """Verify one gzip member, including its trailer, and hash bounded decoded chunks."""
    decoder = zlib.decompressobj(wbits=31)
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(64 << 10), b""):
            if decoder.eof:
                raise ValueError(f"additional gzip data in {path}")
            while chunk:
                decoded = decoder.decompress(chunk, 256 << 10)
                digest.update(decoded)
                if decoder.unused_data:
                    raise ValueError(f"additional gzip data in {path}")
                chunk = decoder.unconsumed_tail
        while not decoder.eof:
            decoded = decoder.decompress(b"", 256 << 10)
            if not decoded:
                break
            digest.update(decoded)
    if not decoder.eof:
        raise ValueError(f"incomplete gzip member in {path}")
    return digest.hexdigest()


def compressor_command(tool, args, source, destination, workers, block_kib):
    if tool == "pigz":
        return [
            args.pigz, "-n", "-c", f"-{LEVEL}", "-p", str(workers), "-b", str(block_kib), source,
        ], True
    command = [args.crimpbit, "compress", source, "-o", destination, "-l", str(LEVEL)]
    if workers:
        command += ["--threads", str(workers), "--block-size-kib", str(block_kib)]
    return command, False


def compress_once(command, writes_stdout, destination, read_memory):
    start = perf_counter()
    file_output = destination.open("wb") if writes_stdout else nullcontext(subprocess.DEVNULL)
    with file_output as stdout:
        with subprocess.Popen(command, stdout=stdout, stderr=subprocess.PIPE) as process:
            _, stderr = process.communicate()
            finished = perf_counter()
            if process.returncode:
                raise subprocess.CalledProcessError(process.returncode, command, stderr=stderr)
            memory = read_memory(process)
    return {"seconds": finished - start, **memory}


def verify_independent(tool, args, archive, scratch, expected):
    destination = scratch / "independent.raw"
    if tool == "pigz":
        subprocess.run(
            [args.crimpbit, "decompress", archive, "-o", destination],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
        )
        readers = ["crimpbit"]
        if file_digest(destination) != expected:
            raise ValueError("Crimpbit disagreed with the source hash")
        destination.unlink()
    else:
        commands = {"pigz": [args.pigz, "-d", "-p", "1", "-c", archive]}
        if args.gnu_gzip:
            commands["gnu-gzip"] = [args.gnu_gzip, "-d", "-c", archive]
        for reader, command in commands.items():
            with destination.open("wb") as output:
                subprocess.run(command, check=True, stdout=output, stderr=subprocess.PIPE)
            if file_digest(destination) != expected:
                raise ValueError(f"{reader} disagreed with the source hash")
        destination.unlink()
        readers = list(commands)
    return readers


def measure_source(args, source, scratch, configurations, repeats, read_memory):
    rng = random.Random(20261230)
    expected = file_digest(source)
    destination = scratch / "trial.gz"
    result = {
        label: {"tool": tool, "workers": workers, "block_kib": block_kib, "samples": []}
        for label, tool, workers, block_kib in configurations
    }
    for iteration in range(repeats + 1):
        rng.shuffle(configurations)
        for label, tool, workers, block_kib in configurations:
            command, writes_stdout = compressor_command(tool, args, source, destination, workers, block_kib)
            sample = compress_once(command, writes_stdout, destination, read_memory)
            if single_member_digest(destination) != expected:
                raise ValueError(f"{label} did not round trip {source.name}")
            size = destination.stat().st_size
            row = result[label]
            if iteration == 0:
                row["bytes"] = size
                row["independent_readers"] = verify_independent(tool, args, destination, scratch, expected)
            else:
                if size != row["bytes"]:
                    raise ValueError(f"{label} produced different output sizes across samples")
                row["samples"].append(sample)
            destination.unlink()

    for row in result.values():
        row["median_seconds"] = median(sample["seconds"] for sample in row["samples"])
        for field in ("peak_working_set_bytes", "peak_commit_bytes"):
            if field in row["samples"][0]:
                row[f"median_{field}"] = median(sample[field] for sample in row["samples"])
    return {"input_bytes": source.stat().st_size, "sha256": expected, "configurations": result}


def measure_memory_scaling(args, scratch, read_memory):
    data = random.Random(20261230).randbytes(MIB)
    result = {}
    for mib in (32, 512):
        source = scratch / f"pseudo-random-{mib}mib"
        with source.open("wb") as stream:
            for _ in range(mib):
                stream.write(data)
        settings = [(f"{tool}-8w-1024k", tool, 8, 1024) for tool in ("crimpbit", "pigz")]
        result[source.name] = measure_source(args, source, scratch, settings, 3, read_memory)
        source.unlink()
        print(f"Memory scaling samples complete for {mib} MiB", flush=True)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crimpbit", type=Path, required=True)
    parser.add_argument("--pigz", type=Path, required=True)
    parser.add_argument("--gnu-gzip", type=Path)
    parser.add_argument("--pigz-provenance", type=Path)
    parser.add_argument("--silesia", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--scratch-parent", type=Path)
    parser.add_argument("--repeats", type=int, default=7)
    parser.add_argument("--dataset", choices=DATASETS, action="append", help="only benchmark this Silesia file")
    parser.add_argument("--skip-memory-scaling", action="store_true")
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")
    args.crimpbit = args.crimpbit.resolve()
    args.pigz = args.pigz.resolve()
    if args.gnu_gzip:
        args.gnu_gzip = args.gnu_gzip.resolve()

    read_memory = windows_process_memory()
    configurations = [("crimpbit-serial", "crimpbit", None, None)] + [
        (f"{tool}-{workers}w-{block}k", tool, workers, block)
        for tool in ("crimpbit", "pigz") for workers in WORKERS for block in BLOCK_SIZES
    ]
    with TemporaryDirectory(prefix="crimpbit-pigz-", dir=args.scratch_parent) as temporary:
        scratch = Path(temporary)
        datasets = {}
        for name in args.dataset or DATASETS:
            datasets[name] = measure_source(args, args.silesia / name, scratch, configurations.copy(), args.repeats, read_memory)
            print(f"Timing and compatibility checks complete for {name}", flush=True)
        memory = {} if args.skip_memory_scaling else measure_memory_scaling(args, scratch, read_memory)
    environment = {
        "platform": platform.platform(),
        "machine": platform.machine(),
        "logical_cpus": os.cpu_count(),
        "python": platform.python_version(),
        "python_zlib": zlib.ZLIB_RUNTIME_VERSION,
        "crimpbit_version": subprocess.check_output([args.crimpbit, "--version"], text=True).strip(),
        "crimpbit_binary_sha256": file_digest(args.crimpbit),
        "pigz_version": subprocess.check_output([args.pigz, "--version"], text=True).strip(),
        "pigz_binary_sha256": file_digest(args.pigz),
        "gnu_gzip_version": subprocess.check_output([args.gnu_gzip, "--version"], text=True).splitlines()[0] if args.gnu_gzip else None,
    }
    checkout = Path(__file__).resolve().parents[2]
    if (checkout / ".git").exists():
        environment["benchmark_git_revision"] = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=checkout, text=True
        ).strip()
    if args.pigz_provenance:
        environment["pigz_packages"] = json.loads(args.pigz_provenance.read_text(encoding="utf-8"))
    args.output.write_text(
        json.dumps({
            "environment": environment,
            "level": LEVEL,
            "repeats": args.repeats,
            "datasets": datasets,
            "memory_scaling": memory,
        }, indent=2) + "\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    main()
