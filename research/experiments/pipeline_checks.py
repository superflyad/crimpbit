"""Check Crimpbit binary pipes with upstream gzip, Zstandard, LZ4, and XZ."""

import argparse
import hashlib
import json
from pathlib import Path
import platform
import subprocess
from tempfile import TemporaryDirectory


def run(command, data, *, check=True):
    return subprocess.run(command, input=data, capture_output=True, check=check)


def lz4_thread_flags(path):
    help_text = run([path, "--help"], b"")
    return ["--single-thread"] if b"--single-thread" in help_text.stdout + help_text.stderr else []


def check_pipeline(crimpbit, encode_reference, decode_reference, options, source, scratch):
    encoded = run([crimpbit, "compress", "-", *options], source).stdout
    assert run(decode_reference, encoded).stdout == source
    reference = run(encode_reference, source).stdout
    assert run([crimpbit, "decompress", "-"], reference).stdout == source

    size = len(source)
    verified = run([crimpbit, "verify", "-", "--max-output-bytes", str(size)], reference)
    assert verified.stdout == verified.stderr == b""
    too_large = run(
        [crimpbit, "decompress", "-", "--max-output-bytes", str(size - 1)],
        reference,
        check=False,
    )
    assert too_large.returncode and b"decompressed output exceeds" in too_large.stderr
    assert len(too_large.stdout) <= size - 1 and source.startswith(too_large.stdout)

    truncated = reference[:-1]
    failed_verify = run([crimpbit, "verify", "-"], truncated, check=False)
    assert failed_verify.returncode and not failed_verify.stdout
    failed_pipe = run([crimpbit, "decompress", "-"], truncated, check=False)
    assert failed_pipe.returncode and failed_pipe.stdout and source.startswith(failed_pipe.stdout)

    target = scratch / "restored"
    failed_file = run([crimpbit, "decompress", "-", "-o", target], truncated, check=False)
    assert failed_file.returncode and not list(scratch.iterdir())
    run([crimpbit, "decompress", "-", "-o", target], reference)
    assert target.read_bytes() == source
    target.unlink()

    return {
        "crimpbit_encoded_bytes": len(encoded),
        "reference_encoded_bytes": len(reference),
        "bidirectional_pipe_interoperability": True,
        "exact_byte_limit_verified": size,
        "bytes_emitted_before_budget_failure": len(too_large.stdout),
        "bytes_emitted_before_truncation_error": len(failed_pipe.stdout),
        "decoded_file_matching_after_success": True,
        "destination_or_temporary_file_left_after_failure": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crimpbit", type=Path, required=True)
    parser.add_argument("--gnu-gzip", type=Path, required=True)
    parser.add_argument("--zstd", type=Path, required=True)
    parser.add_argument("--lz4", type=Path)
    parser.add_argument("--xz", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    source = bytes(range(256)) * 4096 + b"final marker\n"
    profiles = {
        "gzip": ([args.gnu_gzip, "-n", "-6c"], [args.gnu_gzip, "-dc"], []),
        "parallel-gzip": (
            [args.gnu_gzip, "-n", "-6c"],
            [args.gnu_gzip, "-dc"],
            ["--threads", "4", "--block-size-kib", "32"],
        ),
        "zstandard": (
            [args.zstd, "--single-thread", "-3", "--check", "-q", "-c", "-"],
            [args.zstd, "-d", "-q", "-c", "-"],
            ["--format", "zstd"],
        ),
    }
    if args.lz4:
        thread_flag = lz4_thread_flags(args.lz4)
        profiles["lz4"] = (
            [args.lz4, *thread_flag, "-q", "-1", "-c", "-"],
            [args.lz4, "-d", "-q", "-c", "-"],
            ["--format", "lz4"],
        )
    if args.xz:
        profiles["xz"] = (
            [args.xz, "-T1", "-6", "-c", "-"],
            [args.xz, "-T1", "-d", "-c", "-"],
            ["--format", "xz"],
        )
    with TemporaryDirectory(prefix="crimpbit-pipeline-") as temporary:
        results = {
            name: check_pipeline(args.crimpbit, *commands, source, Path(temporary))
            for name, commands in profiles.items()
        }
    environment = {
        "platform": platform.platform(),
        "crimpbit_sha256": hashlib.sha256(args.crimpbit.read_bytes()).hexdigest(),
        "gnu_gzip_version": subprocess.check_output([args.gnu_gzip, "--version"], text=True).splitlines()[0],
        "zstd_version": subprocess.check_output([args.zstd, "--version"], text=True).splitlines()[0],
    }
    for name, tool in (("lz4", args.lz4), ("xz", args.xz)):
        if tool:
            result = subprocess.run([tool, "--version"], capture_output=True, text=True, check=True)
            environment[f"{name}_version"] = (result.stdout or result.stderr).strip()
    args.output.write_text(
        json.dumps({
            "environment": environment,
            "input_bytes": len(source),
            "input_sha256": hashlib.sha256(source).hexdigest(),
            "profiles": results,
        }, indent=2) + "\n",
        encoding="utf-8",
    )
    print(f"Verified {len(results)} profiles with upstream readers and writers.")


if __name__ == "__main__":
    main()
