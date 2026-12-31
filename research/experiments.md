# Crimpbit measurement report

## Scope and reproducibility

The product under test is Crimpbit 0.1.0 from source commit `2782707`, built with Rust 1.101.0 and the locked `flate2 1.2.0` / `miniz_oxide 0.9.1` backend. Data were collected on December 30, 2026, on Windows 11 build 26300 on an Intel Core i7-11700K. The comparison tools included Git for Windows' GNU gzip 1.14, CPython 3.14.4, its zlib-ng and Zstandard 1.5.7 implementations, and the additional libraries identified below. The raw results include input digests, binary digests, versions, and per-repeat times. The source data live outside this repository.

The size matrix uses **all 12 Silesia files**, compressed independently, totaling **211,938,580 bytes**. The authors intended broad coverage for a general lossless benchmark, but this corpus has historical and workload selection biases. The study also uses controlled synthetic inputs and two public Loghub samples. No result here covers modern data universally. Canterbury is useful as a historical cross-check and teaching corpus, but its published results are not mixed into the measurements below. [Silesia description](https://sun.aei.polsl.pl/~sdeor/index.php?page=silesia), [Canterbury evaluation paper](https://corpus.canterbury.ac.nz/research/corpus.pdf), [Loghub paper](https://doi.org/10.1109/ISSRE59848.2023.00071)

### Reproduce

1. Build Crimpbit with `cargo build --locked --release`. Use Python 3.14 for the bundled `compression.zstd` module and GNU gzip as an external comparison.
2. Download [the Silesia archive mirror used here](https://mattmahoney.net/dc/silesia.zip), with SHA-256 `7d1dd71bfecda66a0ca30d863ed031809f67ecf12717a60fe72c1cc39e28434e`, and unpack the files into a working data directory.
3. Download [HDFS_2k.log](https://raw.githubusercontent.com/logpai/loghub/dd61d0952749ee7963bde24220d1be5ede023033/HDFS/HDFS_2k.log) and [Spark_2k.log](https://raw.githubusercontent.com/logpai/loghub/dd61d0952749ee7963bde24220d1be5ede023033/Spark/Spark_2k.log) into a separate directory. The [Loghub project](https://github.com/logpai/loghub) describes the sample collections and their usage.
4. For the extra in-memory run, use the [libdeflate 1.27 Windows release](https://github.com/ebiggers/libdeflate/releases/tag/v1.27) and install `Brotli==1.2.1` and `lz4==4.4.5` in a research environment. The LZ4 wheel reports C library 1.9.4. The libdeflate Windows ZIP used here has SHA-256 `f83d4ed8865b7b57bee8400d4039384cd0582ac2d9619ef6751485494fadb045`.

These PowerShell commands assume a research data directory beside the source checkout. Replace the executable suffix on systems that omit it.

```powershell
$researchData = "../crimpbit-research-data"
python -B research/experiments/baseline.py --crimpbit target/release/crimpbit.exe --gnu-gzip "C:\Program Files\Git\usr\bin\gzip.exe" --silesia "$researchData/silesia" --output "$researchData/baseline.json"
python -B research/experiments/combinations.py --crimpbit target/release/crimpbit.exe --xml "$researchData/silesia/xml" --loghub "$researchData/loghub" --output "$researchData/combinations.json"
python -B research/experiments/library_samples.py --libdeflate "$researchData/native/libdeflate.dll" --silesia "$researchData/silesia" --output "$researchData/libraries.json"
python -B research/experiments/parallel_gzip.py --crimpbit target/release/crimpbit.exe --silesia "$researchData/silesia" --output "$researchData/parallel.json"
```

| Experiment | Driver | Raw output |
| --- | --- | --- |
| Gzip conformance probes, corpus sizes, and file-to-file CLI timing | [baseline.py](experiments/baseline.py) | [Windows baseline](experiments/windows-baseline.json) |
| Dictionaries, typed transforms, repeat distance, and independent frames | [combinations.py](experiments/combinations.py) | [Combination results](experiments/combination-results.json) |
| Additional native-backed codecs called in memory | [library_samples.py](experiments/library_samples.py) | [Library results](experiments/library-results.json) |
| History-seeded parallel gzip prototype | [parallel_gzip.py](experiments/parallel_gzip.py) | [Parallel results](experiments/parallel-results.json) |

## 1. Whole-corpus size comparisons

Totals include codec framing, one output per file. The percentage is encoded bytes divided by original bytes, so smaller is better. Every output decoded to the original bytes. Python checked Crimpbit and GNU gzip outputs, while the reference libraries checked their own round trips. Named levels are the respective implementation's settings and have no standardized equivalent effort.

| Encoder and level | Silesia compressed bytes | Percent of original |
| --- | ---: | ---: |
| Crimpbit 1 | 87,599,095 | 41.33% |
| GNU gzip 1 | 77,366,636 | 36.50% |
| Crimpbit 6 | 68,098,911 | 32.13% |
| GNU gzip 6 | 68,227,893 | 32.19% |
| Crimpbit 9 | 67,798,685 | 31.99% |
| GNU gzip 9 | 67,631,918 | 31.91% |
| Zstandard 3 | 66,137,723 | 31.21% |
| Zstandard 9 | 59,081,628 | 27.88% |
| bzip2 9 | 54,506,769 | 25.72% |
| XZ 3 | 55,752,304 | 26.31% |

- Crimpbit-6 and GNU gzip-6 were within 0.2% in aggregate encoded bytes. At level 1 the gap was substantial, with Crimpbit producing about 13.2% more bytes than GNU gzip for the corpus. Faster compression is only attractive if the extra bytes are acceptable.
- Crimpbit-9 encoded about 0.44% fewer corpus bytes than Crimpbit-6. The timing below shows a noticeable additional cost on the two tested files. A deterministic Crimpbit fixture from seed 56 compressed a 79,980-byte input to **9,207 bytes at level 6 and 9,208 at level 9**. GNU gzip-1 also produced fewer bytes on `x-ray` than GNU gzip-9. Preset numbers express an implementation's effort policy.
- Zstd-3 reduced the aggregate by 2.88% relative to Crimpbit-6, with eight wins and four losses. It was larger on `ooffice`, `reymont`, `sao`, and `x-ray`. Zstd-9 was smaller than Crimpbit-6 on all 12 files in this run, at a different effort setting.
- An oracle choosing the smaller of Crimpbit-6 and Zstd-3 on each file yields 65,742,376 bytes. That is only about 0.60% smaller than always using Zstd-3, before selecting or signaling the format. This bound covers this two-preset, per-file choice. It says little about specialized modes with different contracts.
- bzip2-9 gave the smallest aggregate in this table. On the largest file, `mozilla`, XZ-3 was smaller than both bzip2-9 and Zstd-9. The size matrix does not establish a preferred performance preset for bzip2 or XZ.
- The empty file encoded to 20 bytes in gzip. The 12-byte fixture grew to 32 bytes. Every tested codec expanded the seeded uniform 1 MiB fixture. The highly repetitive 1 MiB fixture yielded 3,118 bytes in Crimpbit-6 and 139 bytes in Zstd-3. Synthetic extremes illustrate failure and opportunity, not expected customer distributions.

## 2. File-to-file CLI time

Each configuration had one discarded warm-up and seven timed repetitions. The run order was shuffled with a fixed seed. Timings include process startup and writing output, using local warm-cache files and a temporary directory on Windows. GNU gzip was invoked with `-n -c`, writing to a harness-opened file. Crimpbit creates and publishes its own temporary output. The outputs are comparable payloads but the file contracts and platform runtime layers differ. Every decoded file was verified outside the timed interval.

Median milliseconds, compression / decompression:

| Input | Crimpbit 1 | GNU gzip 1 | Crimpbit 6 | GNU gzip 6 | Crimpbit 9 | GNU gzip 9 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `dickens`, 10,192,446 B | 96.49 / 71.69 | 125.37 / 76.51 | 421.08 / 58.30 | 444.78 / 75.76 | 531.48 / 59.84 | 604.15 / 75.48 |
| `xml`, 5,345,280 B | 34.94 / 30.31 | 51.61 / 46.08 | 92.90 / 27.14 | 90.52 / 41.47 | 131.92 / 26.05 | 149.61 / 47.59 |

XML level-6 compression ranges overlapped substantially (Crimpbit 89.68–96.97 ms, GNU gzip 83.19–103.20 ms). Report these as observations from this machine. The sample does not establish confidence intervals, peak memory, cold-cache throughput, startup behavior at scale, or performance rankings on Linux/macOS. The raw samples retain run-to-run variability.

## 3. Native-backed in-memory samples

This comparison had one warm-up and five recorded shuffled repetitions per configuration on each of `dickens`, `mozilla`, `xml`, and a seeded uniform fixture. Timings exclude file I/O and checking restored bytes. They include Python call overhead, wrapper behavior, allocations, and copies. The libdeflate wrapper reuses native codec contexts and supplies the decoded output size. The Python convenience wrappers have their own context and allocation behavior. LZ4 and Zstd enable content checksums here. Gzip includes its required trailer fields, and Brotli uses its native stream. These runs answer a library-level exploratory question and should not be merged with CLI times or treated as an equivalent-native-API contest. An in-memory C benchmark and a matched streaming test are useful next controls. [lzbench methodology](https://github.com/inikep/lzbench), [libdeflate API](https://github.com/ebiggers/libdeflate/tree/v1.27)

Representative `dickens` results:

| Encoder | Encoded bytes | Compress median | Decompress median |
| --- | ---: | ---: | ---: |
| LZ4 default | 6,430,053 | 23.28 ms | 6.31 ms |
| Zstd 3 | 3,663,508 | 57.46 ms | 15.94 ms |
| Zstd 9 | 3,282,528 | 272.48 ms | 14.93 ms |
| Brotli 5 | 3,381,416 | 260.13 ms | 22.69 ms |
| Python gzip 6 | 3,895,414 | 168.66 ms | 17.54 ms |
| libdeflate gzip 6 | 3,859,454 | 106.69 ms | 11.15 ms |
| libdeflate gzip 9 | 3,810,372 | 192.10 ms | 11.68 ms |

The ranking depends on both data and objective. At these presets, Brotli-5 beat Zstd-9 on encoded size for `mozilla` (16,473,409 versus 16,665,343 bytes) and lost on `dickens` and `xml`. LZ4 used more bytes on the displayed text while decoding quickly. Libdeflate was a promising gzip implementation in this bounded harness and a poor basis for assuming equivalent gains in Crimpbit's streaming CLI without further testing.

## 4. Combinations with measurable mechanisms

### Trained dictionaries and workload shift

Train an 8,192-byte Zstd dictionary on 2,000 synthetic JSON records from a separate seed and epoch, or the first 1,000 HDFS rows in the public sample. Evaluate separate rows in the HDFS sample by file order and Spark rows as a shifted workload. Exact training-row overlap was excluded and the source hashes are recorded. The synthetic evaluation has 800 rows on each of two schemas. Each independent frame round-tripped. The shared total includes one copy of the dictionary. The single-batch column changes the access contract by storing all rows in one frame. None of the figures includes a per-record storage index or an external dictionary catalog.

| Held-out set | Rows | Zstd-3 independent | Zstd-3 independent with dictionary, including 8 KiB | Zstd-3 one batch | Estimated break-even at observed savings |
| --- | ---: | ---: | ---: | ---: | ---: |
| Synthetic, same schema | 800 | 130,567 B | 47,388 B | 19,633 B | 72 rows |
| Synthetic, shifted schema | 800 | 129,306 B | 148,528 B | 45,174 B | No positive savings per row |
| HDFS held-out rows | 1,000 | 132,315 B | 63,271 B | 30,555 B | 107 rows |
| Spark rows with HDFS dictionary | 2,000 | 203,620 B | 212,828 B | 14,072 B | No positive savings per row |

The matching HDFS trial saved **52.2%** versus independent plain Zstd after charging for the dictionary. The shifted Spark trial grew **4.5%**. The break-even counts extrapolate from the average observed saving per row and omit training, metadata, lookup, and rotation costs. Use a dictionary when similar objects must be decoded individually and the dictionary is available to readers. Benchmark batching if individual access is optional. The single-batch results show how misleading it can be to compare only independent frames. [Zstd training and dictionary use](https://github.com/meta/zstd/tree/v1.5.7#the-case-for-small-data-compression), [Loghub research collection](https://github.com/logpai/loghub)

### Reversible typed transforms

Every fixture consists of 262,144 little-endian unsigned 32-bit values. Delta arithmetic uses modulo \(2^{32}\), including a wrap, and the inverse uses the identical reset rule. Byte shuffle groups each byte plane across values. Each treatment uses Zstd-3 and verifies exact reversal. The prototypes assume a known schema and count frame bytes only.

| 1 MiB input | Raw Zstd | Byte shuffle + Zstd | Delta + Zstd | Delta + byte shuffle + Zstd |
| --- | ---: | ---: | ---: | ---: |
| Counter with jitter and wrap | 737,633 B | 275,442 B | 214,813 B | 135,342 B |
| Noisy periodic sensor | 426,112 B | 279,892 B | 306,168 B | 298,257 B |
| Uniform unsigned words | 1,048,609 B | 1,048,609 B | 1,048,609 B | 1,048,609 B |

The strongest counter pipeline saved **81.7%** versus raw Zstd on that synthetic fixture. The sensor favored byte shuffle alone, so the presumed ordering of transforms was already wrong on the next fixture. The uniform result supplies a negative control. This illustrates how a representation exposes structure to a finite model. A reversible bijection cannot change the joint entropy of an entire source. The next tests need real typed data, reset intervals, transform speed, metadata, compatibility with established column stores, and explicit fallback. Byte shuffle is the simpler byte-plane transform used here. Bitshuffle groups bit planes. [Bitshuffle study](https://arxiv.org/abs/1503.00638), [Parquet representation options](https://parquet.apache.org/docs/file-format/data-pages/encodings/)

### Repeat distance and the actual format boundary

A seeded random 8 KiB block is repeated after an otherwise random gap. The distance is measured from the start of the first occurrence to the start of its copy.

| Distance | Original | Python gzip-6 | Zstd-3 |
| ---: | ---: | ---: | ---: |
| 16,384 B | 24,576 B | 16,484 B | 16,407 B |
| 32,768 B | 40,960 B | 40,993 B | 32,791 B |
| 40,960 B | 49,152 B | 49,187 B | 40,983 B |

The Python gzip encoder missed this match at 32,768 bytes. The DEFLATE format permits 32,768 and cannot directly encode a longer distance. A separate hand-built witness uses a stored block to establish 32 KiB of history, followed by a fixed-Huffman block that copies 258 bytes at the legal maximum distance. Both Python and Crimpbit decoded the witness, yielding 33,026 original bytes. The programmed witness distinguishes an encoder's practical search behavior from a decoder's format obligation. [RFC 1951, fixed codes and distances](https://www.rfc-editor.org/rfc/rfc1951.html#section-3.2.5)

### Independent frames and random access

The 5,345,280-byte Silesia XML file was encoded whole, then as separate pieces. Each piece used its own complete gzip member or Zstd frame. Reassembling the independently decoded pieces reproduced the input. The sizes do not include an index, and the run did not time parallel speed.

| Maximum raw bytes per piece | Pieces | gzip-6 total | Zstd-3 total |
| ---: | ---: | ---: | ---: |
| Whole file | 1 | 679,493 B | 635,299 B |
| 1 MiB | 6 | 684,142 B | 652,562 B |
| 256 KiB | 21 | 697,444 B | 731,545 B |
| 32 KiB | 164 | 807,559 B | 866,521 B |

The 32 KiB split cost about 18.8% in gzip and 36.4% in Zstd on this file. At 256 KiB and 32 KiB the size ranking reversed. The gzip counterfactual is independent members. Pigz's normal parallel encoding retains history across jobs, so this experiment cannot predict its ratio or speed. [Pigz source](https://github.com/madler/pigz/blob/v2.8/pigz.c#L218-L289)

## 5. History-seeded parallel gzip prototype

To test the relevant alternative to independent frames, the Python prototype splits the input into jobs and invokes native zlib-ng in worker threads. Each seeded job receives up to 32 KiB of preceding raw bytes as match history. Non-final raw DEFLATE fragments use byte-aligned sync flushes, and the last fragment finishes the member. The program emits fragments in order, then writes the overall CRC-32 and size. Its worker queue is bounded and its API keeps the entire input and output in memory. This is a compatibility and scaling prototype inspired by pigz. [Pigz design notes](https://github.com/madler/pigz/blob/v2.8/pigz.c#L218-L289), [prototype source](experiments/parallel_gzip.py)

Each configuration had one warm-up and five shuffled timed repetitions. Time includes the prototype's worker creation, dispatch, output assembly, and CRC. Decoding and validation occurred outside the timer. Python decoded every generated frame and Crimpbit independently decoded one frame per configuration before the timed repetitions. A separate check decoded XML with GNU gzip in both prototype modes at 128 KiB and 1 MiB. All decoded bytes matched. The serial comparator was CPython's one-shot gzip-6 interface to zlib-ng. Selecting the fastest measured configuration on two files is exploratory and requires a separate holdout for tuning defaults.

| File | Mode | Encoded bytes | Median compression |
| --- | --- | ---: | ---: |
| `mozilla` | Serial gzip-6 | 19,415,664 | 736.78 ms |
| `mozilla` | 1 MiB chunks, 1 worker, history | 19,417,673 | 1,159.93 ms |
| `mozilla` | 1 MiB chunks, 4 workers, history | 19,417,673 | 254.12 ms |
| `mozilla` | 1 MiB chunks, 8 workers, history | 19,417,673 | 141.30 ms |
| `mozilla` | 1 MiB chunks, 4 workers, reset | 19,444,652 | 246.46 ms |
| `xml` | Serial gzip-6 | 679,493 | 40.82 ms |
| `xml` | 128 KiB chunks, 8 workers, history | 679,385 | 23.17 ms |
| `xml` | 128 KiB chunks, 4 workers, reset | 711,956 | 42.01 ms |
| `xml` | 1 MiB chunks, 4 workers, reset | 684,074 | 22.44 ms |

On the 51 MB `mozilla` file, the history-seeded 8-worker prototype compressed **5.21× as fast as the serial baseline in this test** and added **0.010%** to encoded size. The matching one-worker prototype was slower than serial. XML gave a different size/time trade-off, and the fastest shown XML treatment used a reset with larger output. The memory allocation profile, true file-to-file throughput, crossover points, ordering costs under load, and Linux/macOS behavior remain open. A native prototype with streaming I/O and a comparison against pigz are more informative than tuning these numbers further.

## 6. Limits of the evidence

- Exact output equality is tested. Formal conformance to all format cases and randomized cross-decoder agreement remain separate work.
- There is no measured high-percentile service latency, energy, memory scaling, throughput beyond eight workers, network throughput, or fresh run on a second operating system. Differences measured on this machine may change after shared runtime or filesystem factors are controlled.
- The sample settings were selected for variety. They do not trace each implementation's complete Pareto frontier. Comparing the best size entry with the fastest entry answers neither a size-constrained nor a speed-constrained decision.
- Corpora are fixed convenience samples, not a population sample. Generalization needs temporally split and project-level holdouts, large and small objects, tightly packed and already compressed data, and formats known to be common for the intended users.
- The gain from a new feature must pay its software costs: error behavior, package size, resource bounds, cross-platform support, migration, diagnostics, and the testing matrix. The research code is separate from Crimpbit's runtime.
