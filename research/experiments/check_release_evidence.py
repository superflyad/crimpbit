"""Check a Crimpbit release evidence bundle against its promised coverage."""

import argparse
import json
import math
from pathlib import Path
import re
from statistics import median

from archive_benchmark import FORMAT_OPTIONS
from release_evidence import CORPORA


PIPELINE_BYTES = 1048589
PIPELINE_SHA256 = "6188b42807edbb632e341fed04ee1835dfdd01ef10f7a0fb48e4f577d7d42931"
PROFILES = {"gzip", "parallel-gzip", "zstandard", "lz4", "xz"}
WORKLOADS = {
    "mixed-content": (
        5, 5, 81384638, "af41547f89fbd06cb598af82e96e1239559f9eb4eb57997305ffe45136d42596",
    ),
    "small-log-files": (
        1000, 18, 484116, "3ffd2108f66222db3d5af85f2bb48a641d379f4f03a01648b2d7c6c8ed3763ed",
    ),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def positive_int(value):
    return type(value) is int and value > 0


def check_pipelines(evidence, metadata):
    require(evidence["environment"]["crimpbit_sha256"] == metadata["crimpbit_sha256"], "pipeline binary differs")
    require(evidence["environment"]["platform"] == metadata["platform"], "pipeline platform differs")
    require(
        evidence["input_bytes"] == PIPELINE_BYTES and evidence["input_sha256"] == PIPELINE_SHA256,
        "pipeline fixture differs",
    )
    for codec in ("gnu_gzip", "zstd", "lz4", "xz"):
        require(bool(evidence["environment"][f"{codec}_version"].strip()), f"{codec} reference version is missing")
    require(set(evidence["profiles"]) == PROFILES, "pipeline coverage differs")
    for name, profile in evidence["profiles"].items():
        require(
            profile["bidirectional_pipe_interoperability"] is True
            and profile["decoded_file_matching_after_success"] is True
            and profile["destination_or_temporary_file_left_after_failure"] is False
            and profile["exact_byte_limit_verified"] == PIPELINE_BYTES
            and 0 <= profile["bytes_emitted_before_budget_failure"] < PIPELINE_BYTES
            and 0 < profile["bytes_emitted_before_truncation_error"] <= PIPELINE_BYTES
            and positive_int(profile["crimpbit_encoded_bytes"])
            and positive_int(profile["reference_encoded_bytes"]),
            f"{name} pipeline outcome is incomplete",
        )


def check_benchmark(evidence, metadata, repeats):
    require(evidence["crimpbit_sha256"] == metadata["crimpbit_sha256"], "benchmark binary differs")
    require(evidence["platform"] == metadata["platform"], "benchmark platform differs")
    require(evidence["retained_repeats"] == repeats, "benchmark repeat count differs")
    require(
        set(evidence["formats"]) == set(FORMAT_OPTIONS) and len(evidence["formats"]) == len(FORMAT_OPTIONS),
        "benchmark format coverage differs",
    )
    require(evidence["reference_tar_format"] == "pax", "benchmark reference tar format differs")
    require(bool(evidence["bsdtar"].strip()), "benchmark reference version is missing")
    require(set(evidence["workloads"]) == set(WORKLOADS), "benchmark workload coverage differs")
    for name, workload in evidence["workloads"].items():
        actual = tuple(workload[key] for key in ("files", "dirs", "raw_bytes", "inventory_sha256"))
        require(actual == WORKLOADS[name], f"{name} inventory differs")
        require(set(workload["results"]) == set(FORMAT_OPTIONS), f"{name} format results differ")
        for codec, tools in workload["results"].items():
            require(set(tools) == {"crimpbit", "bsdtar"}, f"{name}/{codec} tools differ")
            for tool, result in tools.items():
                label = f"{name}/{codec}/{tool}"
                samples = result["samples"]
                require(result["cross_extraction_verified"] is True, f"{label} cross-extraction is missing")
                sizes = samples["archive_bytes"]
                require(
                    len(sizes) == repeats and all(positive_int(size) for size in sizes)
                    and result["median_archive_bytes"] == median(sizes),
                    f"{label} archive-size samples differ",
                )
                for phase in ("pack", "extract"):
                    rows = samples[phase]
                    require(len(rows) == repeats, f"{label}/{phase} sample count differs")
                    for row in rows:
                        seconds = row["seconds"]
                        require(
                            type(seconds) in (int, float) and math.isfinite(seconds) and seconds > 0
                            and positive_int(row["peak_working_set_bytes"]),
                            f"{label}/{phase} has an invalid time or memory sample",
                        )
                    for metric in ("seconds", "peak_working_set_bytes"):
                        require(
                            result[phase][metric] == median(row[metric] for row in rows),
                            f"{label}/{phase} median differs for {metric}",
                        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--revision", required=True, help="expected full source commit")
    parser.add_argument("--system", choices=("Windows", "Linux", "Darwin"), required=True)
    parser.add_argument("--machine", required=True, help="expected machine architecture")
    parser.add_argument("--repeats", type=int, default=3)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")

    try:
        metadata = json.loads((args.directory / "metadata.json").read_text(encoding="utf-8"))
        require(metadata["commit"] == args.revision, "source revision differs")
        require(metadata["system"] == args.system, "operating system differs")
        require(metadata["machine"] == args.machine, "machine architecture differs")
        require(re.fullmatch(r"[0-9a-f]{64}", metadata["crimpbit_sha256"]), "binary fingerprint is invalid")
        require(
            metadata["corpus_sha256"] == {name: checksum for name, (_, checksum) in CORPORA.items()},
            "corpus fingerprints differ",
        )
        rustc = (args.directory / "rustc.txt").read_text(encoding="utf-8")
        require(rustc.startswith("rustc ") and "\nhost: " in rustc, "Rust toolchain metadata is missing")
        checks = (args.directory / "archive-checks.txt").read_text(encoding="utf-8").splitlines()
        require(
            checks == [
                "Passed 20 independent tar interoperability cases.",
                "Passed 5 independent ZIP interoperability cases.",
            ],
            "archive interoperability coverage differs",
        )
        check_pipelines(json.loads((args.directory / "codec-pipelines.json").read_text(encoding="utf-8")), metadata)
        check_benchmark(
            json.loads((args.directory / "archive-benchmark.json").read_text(encoding="utf-8")), metadata, args.repeats,
        )
    except (KeyError, OSError, TypeError, ValueError, OverflowError) as error:
        parser.exit(1, f"Evidence check failed: {error}\n")
    trials = len(WORKLOADS) * len(FORMAT_OPTIONS) * 2 * args.repeats
    print(f"Verified {args.system} {args.machine} evidence for {args.revision}: five pipeline profiles, "
          f"25 archive checks, and {trials} benchmark trials.")


if __name__ == "__main__":
    main()
