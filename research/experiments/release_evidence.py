"""Collect codec interoperability and directory benchmark evidence for a release checkout."""

import argparse
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from urllib.request import urlopen
from zipfile import ZipFile

from archive_benchmark import FORMAT_OPTIONS, MIXED_FILES
from pigz_benchmark import file_digest


HERE = Path(__file__).resolve().parent
LOGHUB = (
    "https://raw.githubusercontent.com/logpai/loghub/"
    "dd61d0952749ee7963bde24220d1be5ede023033"
)
CORPORA = {
    "silesia.zip": (
        "https://mattmahoney.net/dc/silesia.zip",
        "7d1dd71bfecda66a0ca30d863ed031809f67ecf12717a60fe72c1cc39e28434e",
    ),
    "HDFS_2k.log": (
        f"{LOGHUB}/HDFS/HDFS_2k.log",
        "7c967000980c086ed55fa6544ba4f05fe66d44622795e890c68caf8bbb635035",
    ),
    "Spark_2k.log": (
        f"{LOGHUB}/Spark/Spark_2k.log",
        "2e8b9a37fc5c238253e0b8e18a8bd5e489671def91767ae1192d28c8e1f95901",
    ),
}


def verified_corpus(cache, name, sources=CORPORA):
    url, checksum = sources[name]
    path = cache / name
    if not path.exists():
        with TemporaryDirectory(prefix="download-", dir=cache) as scratch:
            pending = Path(scratch) / name
            with urlopen(url, timeout=120) as source, pending.open("wb") as destination:
                shutil.copyfileobj(source, destination)
            if file_digest(pending) != checksum:
                raise ValueError(f"downloaded corpus checksum mismatch for {name}")
            pending.replace(path)
    if file_digest(path) != checksum:
        raise ValueError(f"cached corpus checksum mismatch for {path}")
    return path


def prepare_corpora(cache, scratch):
    cache.mkdir(parents=True, exist_ok=True)
    silesia = scratch / "silesia"
    loghub = scratch / "loghub"
    silesia.mkdir()
    loghub.mkdir()
    with ZipFile(verified_corpus(cache, "silesia.zip")) as archive:
        for name in MIXED_FILES:
            with archive.open(name) as source, (silesia / name).open("wb") as destination:
                shutil.copyfileobj(source, destination)
    for name in ("HDFS_2k.log", "Spark_2k.log"):
        shutil.copyfile(verified_corpus(cache, name), loghub / name)
    return silesia, loghub


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("crimpbit", "bsdtar", "gnu-gzip", "lz4", "xz", "zstd", "corpus-cache", "output"):
        parser.add_argument(f"--{option}", required=True, type=Path)
    parser.add_argument("--repeats", type=int, default=3)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")
    args.output.mkdir(parents=True)

    revision = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=HERE, text=True,
    ).strip()
    metadata = {
        "commit": revision,
        "platform": platform.platform(),
        "system": platform.system(),
        "machine": platform.machine(),
        "cpu_count": os.cpu_count(),
        "python": platform.python_version(),
        "crimpbit_sha256": file_digest(args.crimpbit),
        "corpus_sha256": {name: checksum for name, (_, checksum) in CORPORA.items()},
    }
    (args.output / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    rustc = subprocess.check_output(["rustc", "--version", "--verbose"])
    (args.output / "rustc.txt").write_bytes(rustc)

    codec_args = ["--crimpbit", args.crimpbit, "--lz4", args.lz4, "--zstd", args.zstd]
    archive_checks = subprocess.check_output(
        [sys.executable, "-B", HERE / "archive_checks.py", *codec_args],
        text=True,
    )
    print(archive_checks, end="", flush=True)
    (args.output / "archive-checks.txt").write_text(archive_checks, encoding="utf-8")
    subprocess.run(
        [
            sys.executable, "-B", HERE / "pipeline_checks.py", *codec_args,
            "--gnu-gzip", args.gnu_gzip, "--xz", args.xz,
            "--output", args.output / "codec-pipelines.json",
        ],
        check=True,
    )
    with TemporaryDirectory(prefix="crimpbit-evidence-") as temporary:
        silesia, loghub = prepare_corpora(args.corpus_cache, Path(temporary))
        subprocess.run(
            [
                sys.executable, "-B", HERE / "archive_benchmark.py",
                "--crimpbit", args.crimpbit, "--bsdtar", args.bsdtar,
                "--silesia", silesia, "--loghub", loghub, "--repeats", str(args.repeats),
                "--formats", *FORMAT_OPTIONS, "--output", args.output / "archive-benchmark.json",
            ],
            check=True,
        )


if __name__ == "__main__":
    main()
