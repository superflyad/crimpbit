"""Cross-check Crimpbit directory archives with Python and upstream LZ4."""

import argparse
import gzip
import lzma
from pathlib import Path
import subprocess
import tarfile
from tempfile import TemporaryDirectory
import zipfile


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


def check_tar(root, source, crimpbit, lz4, zstd_path):
    if zstd_path:
        decode_zstd = lambda data: run([zstd_path, "-q", "-d", "-c", "-"], input=data)
        encode_zstd = lambda data: run([zstd_path, "-q", "-c", "-"], input=data)
    else:
        from compression import zstd
        decode_zstd = zstd.decompress
        encode_zstd = zstd.compress
    expected = inventory(source)
    compact = {
        "tar": (lambda data: data, lambda data: data),
        "gzip": (gzip.compress, gzip.decompress),
        "zstd": (encode_zstd, decode_zstd),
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


def check_zip(root, source, crimpbit):
    expected = inventory(source)
    cases = 0
    for level in (0, 6):
        path = root / f"packed-{level}.zip"
        path.write_bytes(run([crimpbit, "pack", source, "-o", "-", "--format", "zip", "-l", str(level)]))
        destination = root / f"python-zip-{level}"
        with zipfile.ZipFile(path) as archive:
            assert archive.testzip() is None
            archive.extractall(destination)
        assert inventory(destination) == expected
        cases += 1

    for method in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED):
        path = root / f"external-{method}.zip"
        with zipfile.ZipFile(path, "w", compression=method) as archive:
            for name in expected:
                archive.write(source / name, name)
        listing = run([crimpbit, "list", path]).decode().splitlines()
        assert {line.split("\t", 2)[2] for line in listing} == expected.keys()
        destination = root / f"crimpbit-zip-{method}"
        run([crimpbit, "extract", path, "-o", destination])
        assert inventory(destination) == expected
        cases += 1
    # A small fixture can exercise a ZIP64 local header without a multi-GiB file.
    path = root / "forced-zip64.zip"
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        with archive.open("zip64-entry", "w", force_zip64=True) as entry:
            entry.write(b"ZIP64 entry")
    destination = root / "crimpbit-forced-zip64"
    run([crimpbit, "extract", path, "-o", destination])
    assert inventory(destination) == {"zip64-entry": b"ZIP64 entry"}
    return cases + 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crimpbit", required=True, type=Path)
    parser.add_argument("--lz4", required=True, type=Path)
    parser.add_argument("--zstd", type=Path, help="Reference zstd CLI, or use Python 3.14's compression.zstd")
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
        zstd_path = args.zstd.resolve() if args.zstd else None
        count = check_tar(root, source, args.crimpbit.resolve(), args.lz4.resolve(), zstd_path)
        print(f"Passed {count} independent tar interoperability cases.")
        count = check_zip(root, source, args.crimpbit.resolve())
        print(f"Passed {count} independent ZIP interoperability cases.")


if __name__ == "__main__":
    main()

