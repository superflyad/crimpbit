"""Prototype a parallel, history-seeded DEFLATE gzip member using zlib."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import gzip
import hashlib
import io
import json
from pathlib import Path
import platform
import random
from statistics import median
import struct
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter
import zlib


WINDOW = 32 << 10
HEADER = b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\xff"


def parallel_member(raw, chunk_bytes, workers, keep_history):
    view = memoryview(raw)
    starts = range(0, max(1, len(raw)), chunk_bytes)

    def encode_chunk(start):
        end = min(start + chunk_bytes, len(raw))
        if keep_history and start:
            history = view[max(0, start - WINDOW) : start]
            encoder = zlib.compressobj(level=6, wbits=-15, zdict=history)
        else:
            encoder = zlib.compressobj(level=6, wbits=-15)
        flush_mode = zlib.Z_FINISH if end == len(raw) else zlib.Z_SYNC_FLUSH
        return encoder.compress(view[start:end]) + encoder.flush(flush_mode)

    stream = io.BytesIO()
    stream.write(HEADER)
    with ThreadPoolExecutor(max_workers=workers) as executor:
        for part in executor.map(encode_chunk, starts, buffersize=2 * workers):
            stream.write(part)
    stream.write(struct.pack("<II", zlib.crc32(raw), len(raw) & 0xFFFFFFFF))
    return stream.getvalue()


def configurations(payload):
    variants = {"zlib-ng-serial": lambda: gzip.compress(payload, compresslevel=6, mtime=0)}
    for chunk_kib in (128, 1024):
        for workers in (1, 2, 4, 8):
            variants[f"history-{chunk_kib}k-{workers}w"] = (
                lambda chunk=chunk_kib, count=workers: parallel_member(payload, chunk << 10, count, True)
            )
        variants[f"reset-{chunk_kib}k-4w"] = (
            lambda chunk=chunk_kib: parallel_member(payload, chunk << 10, 4, False)
        )
    return variants


def sample_case(payload, variants, repeats, crimpbit, scratch):
    rng = random.Random(20261230)
    choices = list(variants.items())
    times = {label: [] for label in variants}
    sizes = {}
    encoded = scratch / "parallel.gz"
    restored = scratch / "restored"
    for repetition in range(repeats + 1):
        rng.shuffle(choices)
        for label, compress in choices:
            start = perf_counter()
            member = compress()
            duration = perf_counter() - start
            if gzip.decompress(member) != payload:
                raise ValueError(f"reference decompression failed for {label}")
            if repetition == 0:
                encoded.write_bytes(member)
                subprocess.run(
                    [crimpbit, "decompress", encoded, "-o", restored],
                    check=True,
                    capture_output=True,
                )
                if restored.read_bytes() != payload:
                    raise ValueError(f"Crimpbit disagreed for {label}")
                restored.unlink()
                sizes[label] = len(member)
            elif len(member) != sizes[label]:
                raise ValueError(f"frame size changed for {label}")
            else:
                times[label].append(duration)
    return {
        label: {"bytes": sizes[label], "median_seconds": median(samples), "samples_seconds": samples}
        for label, samples in times.items()
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crimpbit", type=Path, required=True)
    parser.add_argument("--silesia", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--repeats", type=int, default=5)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")
    for raw in (b"", b"A", b"AB" * (1 << 18)):
        if gzip.decompress(parallel_member(raw, 128 << 10, 2, True)) != raw:
            raise ValueError("small round-trip check failed")

    results = {}
    with TemporaryDirectory(prefix="crimpbit-parallel-") as temporary:
        for name in ("mozilla", "xml"):
            payload = (args.silesia / name).read_bytes()
            results[name] = {
                "input_bytes": len(payload),
                "sha256": hashlib.sha256(payload).hexdigest(),
                "settings": sample_case(
                    payload, configurations(payload), args.repeats, args.crimpbit.resolve(), Path(temporary)
                ),
            }
            print(f"Parallel compression samples complete for {name}", flush=True)
    document = {
        "platform": platform.platform(),
        "python": platform.python_version(),
        "python_zlib": zlib.ZLIB_RUNTIME_VERSION,
        "repeats": args.repeats,
        "datasets": results,
    }
    args.output.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
