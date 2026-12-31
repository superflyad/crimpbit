"""Measure file sizes, time representative CLI runs, and probe gzip interoperability."""

import argparse
import bz2
from compression import zstd
import gzip
import hashlib
import json
import lzma
from pathlib import Path
import platform
import random
import statistics
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter
import zlib


SILESIA = (
    "dickens", "mozilla", "mr", "nci", "ooffice", "osdb", "reymont",
    "samba", "sao", "webster", "x-ray", "xml",
)
LEVELS = (1, 6, 9)


def run_gzip(program, mode, source, destination, level=None):
    """Run a file-to-file CLI operation with either tool."""
    executable, kind = program
    if kind == "crimpbit":
        args = [executable, mode, source, "-o", destination]
        if level is not None:
            args += ["-l", str(level)]
        subprocess.run(args, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    else:
        if mode == "compress":
            args = [executable, "-n", "-c", f"-{level}", source]
        else:
            args = [executable, "-d", "-c", source]
        with destination.open("wb") as output:
            subprocess.run(args, check=True, stdout=output, stderr=subprocess.PIPE)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def make_inputs(silesia, scratch):
    rng = random.Random(20261230)
    extra = {
        "empty": b"",
        "tiny-ascii": b"compression\n",
        "uniform-1mib": rng.randbytes(1 << 20),
        "repeated-1mib": (b"Crimpbit lossless research data.\n" * (1 << 16))[: 1 << 20],
    }
    inputs = {f"silesia/{name}": silesia / name for name in SILESIA}
    for name, payload in extra.items():
        path = scratch / name
        path.write_bytes(payload)
        inputs[f"synthetic/{name}"] = path
    return inputs


def measure_sizes(inputs, programs, scratch):
    compressed = scratch / "size-test.gz"
    result = {}
    for name, path in inputs.items():
        payload = path.read_bytes()
        size = {}
        for program in programs:
            for level in LEVELS:
                run_gzip(program, "compress", path, compressed, level)
                archive = compressed.read_bytes()
                if gzip.decompress(archive) != payload:
                    raise ValueError(f"{program[1]}-{level} did not round trip {name}")
                size[f"{program[1]}-{level}"] = len(archive)
                compressed.unlink()
        references = (
            ("zstd-3", zstd.compress(payload, level=3), zstd.decompress),
            ("zstd-9", zstd.compress(payload, level=9), zstd.decompress),
            ("bzip2-9", bz2.compress(payload, compresslevel=9), bz2.decompress),
            ("xz-3", lzma.compress(payload, preset=3), lzma.decompress),
        )
        for label, archive, decompress in references:
            if decompress(archive) != payload:
                raise ValueError(f"{label} did not round trip {name}")
            size[label] = len(archive)
        result[name] = {
            "bytes": len(payload),
            "sha256": hashlib.sha256(payload).hexdigest(),
            "compressed_bytes": size,
        }
        print(f"Size matrix complete for {name}", file=sys.stderr, flush=True)
    return result


def measure_cli(inputs, programs, scratch, repeats):
    rng = random.Random(20261230)
    measurements = {}
    for name in ("silesia/dickens", "silesia/xml"):
        source = inputs[name]
        source_hash = digest(source)
        gzip_file = scratch / "timed.gz"
        restored = scratch / "timed.raw"
        configurations = [(program, level) for program in programs for level in LEVELS]
        samples = {
            f"{program[1]}-{level}": {"compress": [], "decompress": []}
            for program, level in configurations
        }
        for repetition in range(repeats + 1):
            rng.shuffle(configurations)
            for program, level in configurations:
                times = samples[f"{program[1]}-{level}"]
                start = perf_counter()
                run_gzip(program, "compress", source, gzip_file, level)
                compressed_at = perf_counter()
                run_gzip(program, "decompress", gzip_file, restored)
                ended = perf_counter()
                if digest(restored) != source_hash:
                    raise ValueError(f"timed round trip failed for {name}")
                if repetition:
                    times["compress"].append(compressed_at - start)
                    times["decompress"].append(ended - compressed_at)
                gzip_file.unlink()
                restored.unlink()
        measurements[name] = {
            label: {
                mode: {"median_seconds": statistics.median(values), "samples_seconds": values}
                for mode, values in modes.items()
            }
            for label, modes in samples.items()
        }
        print(f"Timing complete for {name}", file=sys.stderr, flush=True)
    return measurements


def probe_interoperability(programs, scratch):
    payload = b"bounded gzip conformance sample\n" * 8
    member = gzip.compress(payload, mtime=0)
    optional = (
        b"\x1f\x8b\x08\x1e\x00\x00\x00\x00\x00\xff"
        b"\x04\x00CB\x00\x00"
        b"sample.txt\x00"
        b"test comment\x00"
    )
    header_crc = struct.pack("<H", zlib.crc32(optional) & 0xFFFF)
    fixtures = {
        "valid-empty-member": (gzip.compress(b"", mtime=0), b""),
        "empty-file-no-member": (b"", b""),
        "single-member": (member, payload),
        "member-sequence": (member + member, payload * 2),
        "optional-fields-and-header-crc": (optional + header_crc + member[10:], payload),
        "incorrect-header-crc": (optional + bytes([header_crc[0] ^ 1, header_crc[1]]) + member[10:], payload),
        "unknown-method": (member[:2] + b"\x07" + member[3:], payload),
        "reserved-flag": (member[:3] + b"\x20" + member[4:], payload),
        "trailing-zero-padding": (member + bytes(4), payload),
        "trailing-nonzero-bytes": (member + b"extra", payload),
        "truncated-trailer": (member[:-3], payload),
        "incorrect-crc32": (member[:-8] + bytes([member[-8] ^ 1]) + member[-7:], payload),
        "incorrect-isize": (member[:-1] + bytes([member[-1] ^ 1]), payload),
        "truncated-second-member": (member + member[:-3], payload * 2),
    }
    results = {}
    for name, (file_data, expected) in fixtures.items():
        source = scratch / "interop.gz"
        source.write_bytes(file_data)
        observed = {}
        for program in programs:
            target = scratch / f"{program[1]}.raw"
            try:
                run_gzip(program, "decompress", source, target)
            except subprocess.CalledProcessError as error:
                observed[program[1]] = {
                    "status": error.returncode,
                    "output_written": target.exists(),
                    "output_bytes": target.stat().st_size if target.exists() else 0,
                }
            else:
                if target.read_bytes() != expected:
                    raise ValueError(f"{program[1]} returned different bytes for {name}")
                observed[program[1]] = {"status": 0, "output_written": True, "output_bytes": len(expected)}
            target.unlink(missing_ok=True)
        try:
            data = gzip.decompress(file_data)
        except (EOFError, OSError, zlib.error):
            observed["python"] = {"accepted": False}
        else:
            if data != expected:
                raise ValueError(f"Python returned different bytes for {name}")
            observed["python"] = {"accepted": True, "output_bytes": len(data)}
        results[name] = observed
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crimpbit", type=Path, required=True)
    parser.add_argument("--gnu-gzip", type=Path, required=True)
    parser.add_argument("--silesia", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--repeats", type=int, default=7)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")

    programs = [(args.crimpbit.resolve(), "crimpbit"), (args.gnu_gzip.resolve(), "gnu-gzip")]
    with TemporaryDirectory(prefix="crimpbit-baseline-") as temporary:
        scratch = Path(temporary)
        inputs = make_inputs(args.silesia.resolve(), scratch)
        interoperability = probe_interoperability(programs, scratch)
        cli_timing = measure_cli(inputs, programs, scratch, args.repeats)
        sizes = measure_sizes(inputs, programs, scratch)

    results = {
        "environment": {
            "platform": platform.platform(),
            "python": platform.python_version(),
            "python_zlib": zlib.ZLIB_RUNTIME_VERSION,
            "python_zstd": zstd.zstd_version,
            "gzip_version": subprocess.check_output([programs[1][0], "--version"], text=True).splitlines()[0],
            "crimpbit_version": subprocess.check_output([programs[0][0], "--version"], text=True).strip(),
            "crimpbit_binary_sha256": digest(programs[0][0]),
        },
        "timing_repeats": args.repeats,
        "sizes": sizes,
        "cli_timing": cli_timing,
        "interoperability": interoperability,
    }
    args.output.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
