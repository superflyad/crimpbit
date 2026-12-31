"""Compare Crimpbit presets on pinned geodata, WebAssembly and compressed analytics files."""

import argparse
import json
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
from tempfile import TemporaryDirectory

from codec_candidates import digest, measure, version
from release_evidence import verified_corpus


GEODATA = "ne_10m_admin_0_countries.geojson"
DUCKDB_PACKAGE = "duckdb-wasm-1.32.0.tgz"
TRIPS = "yellow_tripdata_2025-01.parquet"
SOURCES = {
    GEODATA: (
        "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/"
        "f1890d9f152c896d250a77557a5751a93d494776/geojson/ne_10m_admin_0_countries.geojson",
        "239eec57ac17f100a11e2536cffc56752c318b50ae765b0918ff7aab4ce8f255",
    ),
    DUCKDB_PACKAGE: (
        "https://registry.npmjs.org/@duckdb/duckdb-wasm/-/duckdb-wasm-1.32.0.tgz",
        "13c29d80888b795cb493b281685d3d3e1738db2fad50d419e2884c6585789722",
    ),
    TRIPS: (
        "https://d37ci6vzurychx.cloudfront.net/trip-data/yellow_tripdata_2025-01.parquet",
        "9af277e4c0d3f9deb30644da822981e1e7df6af58313170fd3aa8a474485488a",
    ),
}
WASM_MEMBER = "package/dist/duckdb-eh.wasm"
PROFILES = (
    ("crimpbit-lz4", 1), ("crimpbit-zstd", 1), ("crimpbit-zstd", 3),
    ("crimpbit-xz", 6), ("crimpbit-zstd", 19),
)


def prepare(cache, scratch):
    cache.mkdir(parents=True, exist_ok=True)
    geo = verified_corpus(cache, GEODATA, SOURCES)
    trips = verified_corpus(cache, TRIPS, SOURCES)
    bundle = verified_corpus(cache, DUCKDB_PACKAGE, SOURCES)
    wasm = scratch / "duckdb-eh.wasm"
    with tarfile.open(bundle, "r:gz") as package:
        member = package.getmember(WASM_MEMBER)
        if not member.isfile():
            raise ValueError(f"{WASM_MEMBER} is not a regular file")
        with package.extractfile(member) as source, wasm.open("wb") as target:
            shutil.copyfileobj(source, target)
    return geo, wasm, trips


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("crimpbit", "lz4", "xz", "zstd", "corpus-cache", "output"):
        parser.add_argument(f"--{name}", required=True, type=Path)
    parser.add_argument("--repeats", type=int, default=3)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")
    executables = {
        key: getattr(args, key).resolve(strict=True)
        for key in ("crimpbit", "lz4", "xz", "zstd")
    }
    result = {
        "environment": {
            "platform": platform.platform(),
            "processor": platform.processor(),
            "python": platform.python_version(),
            "source_revision": subprocess.check_output(
                ["git", "rev-parse", "HEAD"], cwd=Path(__file__).resolve().parent, text=True,
            ).strip(),
            "tools": {
                name: {"version": version(path), "sha256": digest(path)}
                for name, path in executables.items()
            },
        },
        "sources": SOURCES,
        "wasm_member": WASM_MEMBER,
        "repeats": args.repeats,
        "files": {},
    }
    with TemporaryDirectory(prefix="crimpbit-codec-holdout-") as temporary:
        scratch = Path(temporary)
        for source in prepare(args.corpus_cache, scratch):
            print(f"Measuring {source.name}", flush=True)
            result["files"][source.name] = measure(
                executables, source, scratch, PROFILES, args.repeats, cross_check=True,
            )
            print(f"Verified {source.name}", flush=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
