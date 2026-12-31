"""Test reversible transforms, shared dictionaries, windows, and independent frames."""

import argparse
from compression import zstd
import gzip
import hashlib
import json
import math
from pathlib import Path
import platform
import random
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib


WORD_SIZE = 4
WORD_MASK = (1 << (WORD_SIZE * 8)) - 1


def shuffled(raw):
    return b"".join(raw[offset::WORD_SIZE] for offset in range(WORD_SIZE))


def unshuffled(encoded):
    words = len(encoded) // WORD_SIZE
    raw = bytearray(len(encoded))
    for offset in range(WORD_SIZE):
        raw[offset::WORD_SIZE] = encoded[offset * words : (offset + 1) * words]
    return bytes(raw)


def delta(raw):
    result = bytearray(len(raw))
    previous = 0
    for index, (value,) in enumerate(struct.iter_unpack("<I", raw)):
        struct.pack_into("<I", result, index * WORD_SIZE, (value - previous) & WORD_MASK)
        previous = value
    return bytes(result)


def undelta(encoded):
    result = bytearray(len(encoded))
    previous = 0
    for index, (difference,) in enumerate(struct.iter_unpack("<I", encoded)):
        previous = (previous + difference) & WORD_MASK
        struct.pack_into("<I", result, index * WORD_SIZE, previous)
    return bytes(result)


def pack_words(values):
    return struct.pack(f"<{len(values)}I", *values)


def test_transforms():
    rng = random.Random(601)
    words = 1 << 18
    counter = WORD_MASK - 100
    monotone_values = []
    for _ in range(words):
        counter = (counter + rng.randrange(1, 17)) & WORD_MASK
        monotone_values.append(counter)
    datasets = {
        "counter-with-wrap-and-jitter": pack_words(monotone_values),
        "periodic-sensor-with-noise": pack_words([
            500_000 + (index % 1024) * 5 + rng.randrange(-30, 31) for index in range(words)
        ]),
        "uniform-u32": rng.randbytes(words * WORD_SIZE),
    }
    results = {}
    for name, raw in datasets.items():
        differences = delta(raw)
        variants = {
            "raw": (raw, lambda data: data),
            "byte-shuffle": (shuffled(raw), unshuffled),
            "delta": (differences, undelta),
            "delta-and-byte-shuffle": (shuffled(differences), lambda data: undelta(unshuffled(data))),
        }
        sizes = {}
        for mode, (encoded, undo) in variants.items():
            frame = zstd.compress(encoded, level=3)
            if undo(zstd.decompress(frame)) != raw:
                raise ValueError(f"transform {mode} was not reversible for {name}")
            sizes[mode] = len(frame)
        results[name] = {"input_bytes": len(raw), "zstd_frame_bytes": sizes}
    return results


def records(seed, count, era, alternate_schema=False):
    rng = random.Random(seed)
    output = []
    for index in range(count):
        unique_id = rng.randbytes(8).hex()
        if alternate_schema:
            record = {
                "sensor_id": unique_id,
                "station": rng.choice(["aperture-east", "antenna-south", "receiver-north"]),
                "window": [era + index * 60, era + index * 60 + 59],
                "brightness": [rng.randrange(16_384) for _ in range(12)],
                "calibration": rng.choice(["pending", "applied", "unavailable"]),
            }
        else:
            record = {
                "event_id": unique_id,
                "service": rng.choice(["billing", "indexer", "payments", "gateway"]),
                "environment": rng.choice(["production", "staging"]),
                "timestamp_unix": era + index * 60,
                "status_code": rng.choice([200, 200, 200, 201, 400, 429, 500]),
                "edge_region": rng.choice(["us-central", "eu-west", "ap-south"]),
                "latency_ms": rng.randrange(10, 600),
                "message": rng.choice(["request complete", "attempt retried", "response sent"]),
            }
        output.append(json.dumps(record, separators=(",", ":")).encode("ascii") + b"\n")
    return output


def measure_dictionary(train, trials):
    dictionary = zstd.train_dict(train, 8192)
    dictionary_size = len(dictionary.dict_content)
    result = {}
    training_set = set(train)
    for name, held_out in trials.items():
        if training_set.intersection(held_out):
            raise ValueError("training and evaluation records overlap")
        gzip_sizes = []
        plain_sizes = []
        trained_sizes = []
        for raw in held_out:
            gz = gzip.compress(raw, compresslevel=6, mtime=0)
            plain = zstd.compress(raw, level=3)
            trained = zstd.compress(raw, level=3, zstd_dict=dictionary)
            if (
                gzip.decompress(gz) != raw
                or zstd.decompress(plain) != raw
                or zstd.decompress(trained, zstd_dict=dictionary) != raw
            ):
                raise ValueError(f"dictionary round trip failed for {name}")
            gzip_sizes.append(len(gz))
            plain_sizes.append(len(plain))
            trained_sizes.append(len(trained))
        joined = b"".join(held_out)
        joined_frame = zstd.compress(joined, level=3)
        if zstd.decompress(joined_frame) != joined:
            raise ValueError(f"batched round trip failed for {name}")
        saved_per_record = (sum(plain_sizes) - sum(trained_sizes)) / len(held_out)
        result[name] = {
            "records": len(held_out),
            "input_bytes": len(joined),
            "gzip_6_independent_bytes": sum(gzip_sizes),
            "zstd_3_independent_bytes": sum(plain_sizes),
            "zstd_3_shared_dictionary_frames_bytes": sum(trained_sizes),
            "zstd_3_shared_dictionary_total_bytes": sum(trained_sizes) + dictionary_size,
            "zstd_3_whole_batch_bytes": len(joined_frame),
            "break_even_records_at_observed_saving": (
                math.floor(dictionary_size / saved_per_record) + 1 if saved_per_record > 0 else None
            ),
        }
    return {"training_records": len(train), "dictionary_bytes": dictionary_size, "workloads": result}


def test_dictionary():
    return measure_dictionary(
        records(151, 2000, 1_767_225_600),
        {
            "same-schema-held-out": records(369, 800, 1_798_675_200),
            "shifted-schema-held-out": records(474, 800, 1_798_675_200, alternate_schema=True),
        },
    )


def test_log_dictionary(loghub):
    hdfs = (loghub / "HDFS_2k.log").read_bytes()
    spark = (loghub / "Spark_2k.log").read_bytes()
    hdfs_records = hdfs.splitlines(keepends=True)
    spark_records = spark.splitlines(keepends=True)
    train = hdfs_records[:1000]
    training_set = set(train)
    candidates = {"hdfs-later-file-rows": hdfs_records[1000:], "spark-with-hdfs-dictionary": spark_records}
    trials = {name: [record for record in rows if record not in training_set] for name, rows in candidates.items()}
    return {
        "source_sha256": {
            "HDFS_2k.log": hashlib.sha256(hdfs).hexdigest(),
            "Spark_2k.log": hashlib.sha256(spark).hexdigest(),
        },
        "exact_training_rows_excluded": {name: len(rows) - len(trials[name]) for name, rows in candidates.items()},
        **measure_dictionary(train, trials),
    }


def test_window():
    rng = random.Random(502)
    repeated = rng.randbytes(8192)
    gap = rng.randbytes(32 << 10)
    results = {}
    for distance in [16 << 10, 32 << 10, 40 << 10]:
        payload = repeated + gap[: distance - len(repeated)] + repeated
        gz = gzip.compress(payload, compresslevel=6, mtime=0)
        zs = zstd.compress(payload, level=3)
        if gzip.decompress(gz) != payload or zstd.decompress(zs) != payload:
            raise ValueError("window fixture did not round trip")
        results[str(distance)] = {
            "input_bytes": len(payload),
            "copy_bytes": len(repeated),
            "gzip_6_bytes": len(gz),
            "zstd_3_bytes": len(zs),
        }
    return results


def test_maximum_deflate_distance(crimpbit):
    history = random.Random(811).randbytes(32 << 10)
    expected = history + history[:258]
    # One non-final stored block establishes exactly 32 KiB of history.
    stored = b"\x00" + struct.pack("<HH", len(history), len(history) ^ 0xFFFF) + history
    bits = []

    def emit(value, count, huffman=False):
        order = reversed(range(count)) if huffman else range(count)
        bits.extend((value >> shift) & 1 for shift in order)

    emit(1, 1)                    # BFINAL
    emit(1, 2)                    # BTYPE 01, fixed Huffman
    emit(0xC5, 8, huffman=True)    # symbol 285, length 258
    emit(29, 5, huffman=True)      # distance symbol 29, base 24577
    emit(8191, 13)                # distance = 24577 + 8191
    emit(0, 7, huffman=True)       # symbol 256, end of block
    final = bytearray((len(bits) + 7) // 8)
    for index, bit in enumerate(bits):
        final[index // 8] |= bit << (index % 8)

    header = b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\xff"
    footer = struct.pack("<II", zlib.crc32(expected), len(expected))
    member = header + stored + final + footer
    if gzip.decompress(member) != expected:
        raise ValueError("reference decoder rejected the legal maximum distance")

    with TemporaryDirectory(prefix="crimpbit-max-distance-") as temporary:
        source = Path(temporary) / "maximum.gz"
        output = Path(temporary) / "decoded.bin"
        source.write_bytes(member)
        subprocess.run([crimpbit, "decompress", source, "-o", output], check=True, capture_output=True)
        if output.read_bytes() != expected:
            raise ValueError("Crimpbit failed to decode the legal maximum distance")
    return {
        "distance": len(history),
        "match_length": 258,
        "gzip_bytes": len(member),
        "decoded_bytes": len(expected),
        "python_and_crimpbit_verified": True,
    }


def test_gzip_level_reversal(crimpbit):
    rng = random.Random(56)
    atoms = [bytes(rng.choices(range(24), k=rng.randrange(3, 50))) for _ in range(60)]
    chunks = []
    for _ in range(3200):
        atom = rng.choice(atoms)
        if rng.random() < 0.17:
            index = rng.randrange(len(atom))
            atom = atom[:index] + bytes([rng.randrange(24)]) + atom[index + 1 :]
        chunks.append(atom)
    raw = b"".join(chunks)
    sizes = {}
    with TemporaryDirectory(prefix="crimpbit-gzip-levels-") as temporary:
        source = Path(temporary) / "fixture"
        source.write_bytes(raw)
        for level in (6, 9):
            output = source.with_suffix(f".{level}.gz")
            subprocess.run(
                [crimpbit, "compress", source, "-l", str(level), "-o", output], check=True, capture_output=True
            )
            member = output.read_bytes()
            if gzip.decompress(member) != raw:
                raise ValueError(f"level {level} failed to round trip")
            sizes[str(level)] = len(member)
    return {"seed": 56, "input_bytes": len(raw), "crimpbit_gzip_bytes": sizes}


def test_frames(xml_path):
    data = xml_path.read_bytes()
    result = {}
    codecs = {
        "gzip-6": (lambda raw: gzip.compress(raw, compresslevel=6, mtime=0), gzip.decompress),
        "zstd-3": (lambda raw: zstd.compress(raw, level=3), zstd.decompress),
    }
    for frame_size in [len(data), 1 << 20, 256 << 10, 32 << 10]:
        chunks = [data[offset : offset + frame_size] for offset in range(0, len(data), frame_size)]
        sizes = {}
        for name, (compress, decompress) in codecs.items():
            frames = [compress(chunk) for chunk in chunks]
            if b"".join(map(decompress, frames)) != data:
                raise ValueError(f"independent frames did not round trip for {name}")
            sizes[name] = sum(map(len, frames))
        result[str(frame_size)] = {"frames": len(chunks), "compressed_bytes": sizes}
    return {
        "input_bytes": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
        "frame_sizes": result,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crimpbit", type=Path, required=True)
    parser.add_argument("--xml", type=Path, required=True, help="the xml file from Silesia")
    parser.add_argument("--loghub", type=Path, required=True, help="directory with HDFS_2k.log and Spark_2k.log")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    results = {
        "python": platform.python_version(),
        "python_zlib": zlib.ZLIB_RUNTIME_VERSION,
        "python_zstd": zstd.zstd_version,
        "typed_transforms": test_transforms(),
        "shared_dictionary": test_dictionary(),
        "shared_dictionary_loghub": test_log_dictionary(args.loghub),
        "repeat_distance": test_window(),
        "valid_maximum_deflate_distance": test_maximum_deflate_distance(args.crimpbit.resolve()),
        "gzip_level_reversal_fixture": test_gzip_level_reversal(args.crimpbit.resolve()),
        "independent_frames": test_frames(args.xml),
    }
    args.output.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
