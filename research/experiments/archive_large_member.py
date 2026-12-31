"""Exercise ZIP64 and tar+Zstandard with a real member beyond the 32-bit size boundary."""

import argparse
import hashlib
import json
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory
from zipfile import ZipFile

from archive_benchmark import measure
from pigz_benchmark import file_digest


SIZE = (1 << 32) + 513
MIB = 1024 * 1024
MEMBER = "member.bin"


def make_source(path):
    path.touch()
    sparse = sys.platform != "win32"
    if not sparse:
        result = subprocess.run(
            ["fsutil.exe", "sparse", "setflag", path],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        sparse = result.returncode == 0
    with path.open("r+b") as stream:
        stream.truncate(SIZE)
        for offset in (0, 1 << 31, (1 << 32) - 4, SIZE - 8):
            stream.seek(offset)
            stream.write(b"crimpbit")
    return sparse


def digest_stream(stream):
    size = 0
    digest = hashlib.sha256()
    for chunk in iter(lambda: stream.read(MIB), b""):
        size += len(chunk)
        digest.update(chunk)
    return size, digest.hexdigest()


def check_zip(path):
    with ZipFile(path) as archive:
        item, = archive.infolist()
        assert item.filename == MEMBER and item.file_size == SIZE
        with archive.open(item) as stream:
            return digest_stream(stream)


def check_tar(path, zstd):
    with subprocess.Popen([zstd, "-q", "-d", "-c", path], stdout=subprocess.PIPE) as decoder:
        with tarfile.open(fileobj=decoder.stdout, mode="r|", bufsize=MIB) as archive:
            item = archive.next()
            assert item.name == MEMBER and item.isfile() and item.size == SIZE
            with archive.extractfile(item) as stream:
                result = digest_stream(stream)
            assert archive.next() is None
        for _ in iter(lambda: decoder.stdout.read(MIB), b""):
            pass
        assert decoder.wait() == 0
    return result


def verify(args, scratch):
    source = scratch / "source"
    source.mkdir()
    member = source / MEMBER
    print("Preparing the greater-than-4-GiB test file.", flush=True)
    sparse = make_source(member)
    expected = SIZE, file_digest(member)
    result = {
        "file_bytes": SIZE,
        "file_sha256": expected[1],
        "sparse_source": sparse,
        "platform": platform.platform(),
        "python": platform.python_version(),
        "zstd": subprocess.check_output([args.zstd, "--version"], text=True).strip(),
        "crimpbit": subprocess.check_output([args.crimpbit, "--version"], text=True).strip(),
        "crimpbit_sha256": file_digest(args.crimpbit),
        "archives": {},
    }
    tar_bytes = (SIZE + 511) // 512 * 512 + 3 * 512
    cases = {
        "zip": (SIZE, check_zip, ["--level", "1"]),
        "tar.zst": (tar_bytes, lambda path: check_tar(path, args.zstd), []),
    }
    for suffix, (limit, independent, options) in cases.items():
        archive = scratch / f"large.{suffix}"
        timer = scratch / "time.txt"
        print(f"Packing and independently decoding {suffix}.", flush=True)
        pack = measure([args.crimpbit, "pack", source, "-o", archive, *options], timer)
        assert independent(archive) == expected
        output = scratch / f"exact-{suffix}"
        extract = measure(
            [args.crimpbit, "extract", archive, "-o", output, "--max-output-bytes", str(limit)],
            timer,
        )
        restored = output / MEMBER
        assert restored.stat().st_size == SIZE and file_digest(restored) == expected[1]
        restored.unlink()
        output.rmdir()

        print(f"Checking the one-byte-short {suffix} budget.", flush=True)
        short = scratch / f"short-{suffix}"
        failure = subprocess.run(
            [args.crimpbit, "extract", archive, "-o", short, "--max-output-bytes", str(limit - 1)],
            capture_output=True,
        )
        assert failure.returncode != 0 and b"decompressed output exceeds" in failure.stderr
        assert not short.exists() and not list(scratch.glob(".crimpbit-*"))
        result["archives"][suffix] = {
            "archive_bytes": archive.stat().st_size,
            "pack": pack,
            "extract": extract,
            "exact_limit": limit,
            "independent_and_crimpbit_sha256": expected[1],
            "one_byte_short_left_no_output": True,
        }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crimpbit", type=Path, required=True)
    parser.add_argument("--zstd", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--scratch", type=Path)
    args = parser.parse_args()
    args.crimpbit = args.crimpbit.resolve(strict=True)
    args.zstd = args.zstd.resolve(strict=True)
    with TemporaryDirectory(prefix="crimpbit-large-member-", dir=args.scratch) as temporary:
        scratch = Path(temporary)
        if shutil.disk_usage(scratch).free < 2 * SIZE + 512 * MIB:
            raise RuntimeError("insufficient temporary disk space for the source and restored file")
        result = verify(args, scratch)
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
