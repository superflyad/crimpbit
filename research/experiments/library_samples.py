"""Compare in-memory codecs with comparable framed inputs and outputs in Python."""

import argparse
from compression import zstd
import ctypes
import gzip
import hashlib
import json
from pathlib import Path
import platform
import random
from statistics import median
import time
import zlib

import brotli
import lz4
import lz4.frame


class LibdeflateGzip:
    def __init__(self, library_path, level):
        self.library = ctypes.CDLL(str(library_path))
        pointer = ctypes.c_void_p
        size = ctypes.c_size_t
        api = {
            "alloc_compressor": ([ctypes.c_int], pointer),
            "free_compressor": ([pointer], None),
            "alloc_decompressor": ([], pointer),
            "free_decompressor": ([pointer], None),
            "gzip_compress_bound": ([pointer, size], size),
            "gzip_compress": ([pointer, pointer, size, pointer, size], size),
            "gzip_decompress": (
                [pointer, pointer, size, pointer, size, ctypes.POINTER(size)],
                ctypes.c_int,
            ),
        }
        for method, (arguments, result) in api.items():
            function = getattr(self.library, f"libdeflate_{method}")
            function.argtypes = arguments
            function.restype = result
            setattr(self, method, function)
        self.compressor = self.alloc_compressor(level)
        self.decompressor = self.alloc_decompressor()
        if self.compressor is None or self.decompressor is None:
            self.close()
            raise MemoryError("libdeflate could not create codec contexts")

    def compress(self, data):
        capacity = self.gzip_compress_bound(self.compressor, len(data))
        output = ctypes.create_string_buffer(capacity)
        written = self.gzip_compress(self.compressor, ctypes.c_char_p(data), len(data), output, capacity)
        if not written:
            raise RuntimeError("libdeflate did not compress the input")
        return ctypes.string_at(output, written)

    def decompress(self, frame, size):
        output = ctypes.create_string_buffer(size)
        written = ctypes.c_size_t()
        status = self.gzip_decompress(
            self.decompressor, ctypes.c_char_p(frame), len(frame), output, size, ctypes.byref(written)
        )
        if status != 0 or written.value != size:
            raise RuntimeError(f"libdeflate did not decompress the frame, status {status}")
        return ctypes.string_at(output, written.value)

    def close(self):
        self.free_compressor(self.compressor)
        self.free_decompressor(self.decompressor)


def sample_corpus(silesia):
    files = {name: (silesia / name).read_bytes() for name in ("dickens", "mozilla", "xml")}
    files["uniform-1mib"] = random.Random(20261230).randbytes(1 << 20)
    return files


def measure(payload, codecs, repeats):
    rng = random.Random(20261230)
    ordered = list(codecs.items())
    samples = {label: {"compress": [], "decompress": []} for label in codecs}
    sizes = {}
    for repetition in range(repeats + 1):
        rng.shuffle(ordered)
        for label, (compress, decompress) in ordered:
            start = time.perf_counter_ns()
            frame = compress(payload)
            compressed_at = time.perf_counter_ns()
            restored = decompress(frame)
            ended = time.perf_counter_ns()
            if restored != payload:
                raise ValueError(f"{label} did not round trip")
            if label in sizes and sizes[label] != len(frame):
                raise ValueError(f"{label} produced inconsistent output length")
            sizes[label] = len(frame)
            if repetition:
                samples[label]["compress"].append((compressed_at - start) / 1e9)
                samples[label]["decompress"].append((ended - compressed_at) / 1e9)
            del frame, restored
    return {
        label: {
            "compressed_bytes": sizes[label],
            **{
                mode: {"samples_seconds": times, "median_seconds": median(times)}
                for mode, times in samples[label].items()
            },
        }
        for label in codecs
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--libdeflate", type=Path, required=True)
    parser.add_argument("--silesia", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--repeats", type=int, default=5)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")

    backends = {level: LibdeflateGzip(args.libdeflate.resolve(), level) for level in (1, 6, 9)}
    results = {}
    try:
        for name, payload in sample_corpus(args.silesia).items():
            codecs = {
                "lz4-0": (
                    lambda data: lz4.frame.compress(data, content_checksum=True),
                    lz4.frame.decompress,
                ),
                "zstd-3": (
                    lambda data: zstd.compress(data, options={
                        zstd.CompressionParameter.compression_level: 3,
                        zstd.CompressionParameter.checksum_flag: 1,
                    }),
                    zstd.decompress,
                ),
                "zstd-9": (
                    lambda data: zstd.compress(data, options={
                        zstd.CompressionParameter.compression_level: 9,
                        zstd.CompressionParameter.checksum_flag: 1,
                    }),
                    zstd.decompress,
                ),
                "brotli-5": (lambda data: brotli.compress(data, quality=5), brotli.decompress),
            }
            for level, backend in backends.items():
                codecs[f"python-gzip-{level}"] = (
                    lambda data, level=level: gzip.compress(data, compresslevel=level, mtime=0),
                    gzip.decompress,
                )
                codecs[f"libdeflate-{level}"] = (
                    backend.compress,
                    lambda frame, backend=backend: backend.decompress(frame, len(payload)),
                )
            results[name] = {
                "bytes": len(payload),
                "sha256": hashlib.sha256(payload).hexdigest(),
                "codecs": measure(payload, codecs, args.repeats),
            }
            print(f"In-memory matrix complete for {name}", flush=True)
    finally:
        for backend in backends.values():
            backend.close()

    metadata = {
        "platform": platform.platform(),
        "python": platform.python_version(),
        "python_zlib": zlib.ZLIB_RUNTIME_VERSION,
        "zstd": zstd.zstd_version,
        "brotli_package": brotli.__version__,
        "lz4_package": lz4.__version__,
        "lz4_library": lz4.library_version_string(),
        "libdeflate_binary_sha256": hashlib.sha256(args.libdeflate.read_bytes()).hexdigest(),
        "repeats": args.repeats,
    }
    args.output.write_text(json.dumps({"environment": metadata, "datasets": results}, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
