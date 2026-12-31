"""Cross-check Crimpbit directory archives with Python and upstream LZ4."""

import argparse
import gzip
import lzma
from pathlib import Path
import subprocess
import tarfile
from tempfile import TemporaryDirectory

from compression import zstd


def run(command, **kwargs):
    result = subprocess.run(command, capture_output=True, **kwargs)
    if result.returncode:
        raise RuntimeError(f"{command!r}: {result.stderr.decode(errors='replace')}")
    return result.stdout


def inventory(root):
    return {
        item.relative_to(root).as_posix(): item.read_bytes() if item.is_file() else None
        for item in root.rglob("*")
    }


def check_tar(root, source, crimpbit, lz4):
    expected = inventory(source)
    compact = {
        "tar": (lambda data: data, lambda data: data),
        "gzip": (gzip.compress, gzip.decompress),
        "zstd": (zstd.compress, zstd.decompress),
        "lz4": (
            lambda data: run([lz4, "-q", "-c", "-"], input=data),
            lambda data: run([lz4, "-q", "-d", "-c", "-"], input=data),
        ),
        "xz": (lzma.compress, lzma.decompress),
    }
    cases = 0
    decoded = root / "decoded.tar"
    for codec, (_, decode) in compact.items():
        payload = run([crimpbit, "pack", source, "-o", "-", "--format", codec])
        decoded.write_bytes(decode(payload))
        destination = root / f"python-{codec}"
        with tarfile.open(decoded) as archive:
            archive.extractall(destination, filter="data")
        assert inventory(destination) == expected, codec
        cases += 1

    for tar_format in (tarfile.USTAR_FORMAT, tarfile.GNU_FORMAT, tarfile.PAX_FORMAT):
        external = root / "external.tar"
        with tarfile.open(external, "w", format=tar_format) as archive:
            archive.add(source, arcname=".")
        for codec, (encode, _) in compact.items():
            payload = encode(external.read_bytes())
            destination = root / f"crimpbit-{tar_format}-{codec}"
            listing = run([crimpbit, "list", "-"], input=payload).decode().splitlines()
            assert {line.split("\t", 2)[2] for line in listing} == expected.keys(), codec
            run([crimpbit, "extract", "-", "-o", destination], input=payload)
            assert inventory(destination) == expected, (tar_format, codec)
            cases += 1
    return cases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crimpbit", required=True, type=Path)
    parser.add_argument("--lz4", required=True, type=Path)
    args = parser.parse_args()
    with TemporaryDirectory(prefix="crimpbit-archive-checks-") as temporary:
        root = Path(temporary)
        source = root / "source"
        nested = source / ("segment-" * 11)
        nested = nested / ("deep-" * 9)
        nested.mkdir(parents=True)
        (source / "empty").mkdir()
        (source / "empty.bin").touch()
        (nested / "café.bin").write_bytes(bytes(range(256)) * 4096)
        count = check_tar(root, source, args.crimpbit.resolve(), args.lz4.resolve())
        print(f"Passed {count} independent tar interoperability cases.")


if __name__ == "__main__":
    main()

