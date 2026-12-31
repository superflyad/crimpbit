# LZ4 and XZ adoption evidence

## Question and method

Evaluate LZ4 for latency-sensitive decoding and XZ for long-lived files where stored size can outweigh decode time. Zstandard supplies the baseline for both decisions. The experiment uses the upstream executables on Windows 11 with an Intel Core i7-11700K. The latency cohort is `mr`, `osdb`, and `nci`. The archive cohort is `reymont`, `samba`, and `sao`. All six are unmodified [Silesia files](https://sun.aei.polsl.pl/~sdeor/index.php?page=silesia).

Every configuration includes one warm-up and three timed repeats in shuffled order. Encoding uses a single thread. Each encoded file is decoded to a disk file and to an output sink, with a SHA-256 check of the disk output outside the timing. Use the file numbers for file workflows and the sink numbers to inspect sensitivity to output I/O. Each tool uses its usual checksum implementation. Windows measurements report each process's peak working set and peak commit charge, which include runtime overhead. [Measurement code](experiments/codec_candidates.py), [Windows samples and binary digests](experiments/codec-candidates-windows.json)

## LZ4 for fast decoding

LZ4 level 1 versus Zstandard level 1. Each time is the median for LZ4 / Zstandard in milliseconds.

| Input | LZ4 size change | Decode to file | Decode to sink |
| --- | ---: | ---: | ---: |
| `mr` | +42.18% | 27.20 / 26.58 | 18.10 / 20.97 |
| `osdb` | +40.54% | 25.63 / 26.61 | 17.47 / 19.83 |
| `nci` | +90.60% | 32.55 / 44.59 | 22.50 / 32.36 |

LZ4 reduced sink decode time on all three files and cut named-file decode time on `nci` by about 27%. Its larger frames cost substantially more storage, and the measured LZ4 CLI had a higher peak working set than the Zstandard CLI. The two smaller inputs showed similar median file decode times.

**Decision.** Add LZ4 as an explicit format for interoperability and decode-sensitive workloads. Keep the size and memory trade-offs visible. Measure Crimpbit's own LZ4 implementation before recommending a default or making a speed claim.

## XZ for smaller long-lived files

XZ preset 6 versus Zstandard level 19. Each time is the median for XZ / Zstandard in milliseconds.

| Input | XZ size change | Encode | Decode to file |
| --- | ---: | ---: | ---: |
| `reymont` | −2.24% | 2,758 / 2,474 | 72.10 / 27.34 |
| `samba` | −2.80% | 4,069 / 5,871 | 155.30 / 40.32 |
| `sao` | −11.71% | 1,679 / 1,376 | 133.25 / 32.15 |

XZ saved bytes on all three inputs against the strong Zstandard preset. Decode times were about 2.6–4.1 times as long. The lower-effort XZ and Zstandard presets in the raw table give additional comparisons at much different encode-time budgets.

**Decision.** Add XZ as an explicit archival choice with a decoder memory limit. Record size and time together. Recheck the savings against modern, unseen workloads before claiming a general space advantage.

## Reproduce

Use the [LZ4 1.12.0](https://github.com/lz4/lz4/releases/tag/v1.12.0), [XZ Utils 5.8.5](https://github.com/tukaani-project/xz/releases/tag/v5.8.5), and [Zstandard 1.6.0](https://github.com/meta/zstd/releases/tag/v1.6.0) Windows builds. The release ZIP digests used for LZ4 and XZ were `afd1c07c5ee0affedcd5b5e91f77b896797daaaac259480205bdbb7199179496` and `af1b1e7a2fab7bece9ea8d3d65e8d944de572db079253ed0ce356fa95b2e4264`, respectively.

```powershell
$data = "../crimpbit-research-data"
python -B research/experiments/codec_candidates.py --lz4 "$data/tools/lz4.exe" --xz "$data/tools/xz.exe" --zstd "$data/tools/zstd.exe" --silesia "$data/silesia" --output "$data/codec-candidates.json"
```

These first results compare upstream Windows tools and establish the format decisions.

## Crimpbit integration

LZ4 emits 256 KiB blocks with a content checksum through bundled liblz4 1.10.0. An initial Rust decoder rejected a valid empty uncompressed block that the upstream CLI accepted. The current adapter uses liblz4's streaming frame API, preserves unconsumed bytes across frames, and keeps the empty-block case in the regression suite. Detection skips leading shared metadata until the first codec-specific frame. [LZ4 format](https://github.com/lz4/lz4/blob/v1.12.0/doc/lz4_Frame_format.md), [decoder](../src/lz4_stream.rs)

XZ uses bundled liblzma 5.8.5, emits CRC64, and uses a 128 MiB decoder memory limit. Tests cover concatenated streams and standard stream padding. Both formats use the same decoded-byte budget and named-file publication rules as gzip and Zstandard. [XZ specification](https://tukaani.org/xz/xz-file-format.txt), [codec source](../src/codec.rs), [regression cases](../tests/cli.rs)

The five-profile interoperability experiment round-tripped serial gzip, parallel gzip, Zstandard, LZ4, and XZ through both Crimpbit and the respective upstream executables. It exercised decoded-byte limits, silent verification, truncated input, and staging cleanup. The [raw pipe results](experiments/codec-pipelines-windows.json) include the tested binary digest. To reproduce this extension of the [pipeline experiment](pipelines.md#reproduce), add the `--lz4` and `--xz` executable paths.

### Integration measurements

A second Windows run included the Crimpbit CLI beside the native references. All processes wrote via stdout to the same kind of harness-opened output. The measurements include process startup and reads from warm local files. The size changes below use two presets within Crimpbit, and all times are median file-decode milliseconds.

| Input | Comparison | Crimpbit size difference | Crimpbit decode, candidate / Zstandard | Upstream candidate decode |
| --- | --- | ---: | ---: | ---: |
| `mr` | LZ4 1 vs Zstd 1 | +42.58% | 48.83 / 57.37 | 26.42 |
| `osdb` | LZ4 1 vs Zstd 1 | +40.95% | 49.03 / 43.73 | 24.12 |
| `nci` | LZ4 1 vs Zstd 1 | +94.32% | 89.04 / 102.28 | 33.44 |
| `reymont` | XZ 6 vs Zstd 19 | −2.24% | 76.45 / 41.78 | 55.38 |
| `samba` | XZ 6 vs Zstd 19 | −2.80% | 205.08 / 75.96 | 152.02 |
| `sao` | XZ 6 vs Zstd 19 | −11.71% | 211.65 / 42.54 | 140.57 |

Crimpbit matched the upstream XZ archive sizes on all three archive inputs. In this run, the Crimpbit LZ4 process peaked at roughly 5.5–5.6 MiB of working set for a file decode. The upstream LZ4 process used 13.1–18.9 MiB and completed sooner. Those are whole-process observations from different integrations and frame layouts. Both speed and output size matter when choosing LZ4. XZ remains useful when the measured storage savings justify the additional decode costs. [Integration samples, encode times, and peak counters](experiments/codec-integration-windows.json)

To reproduce, rerun the candidate benchmark with `--crimpbit target/release/crimpbit.exe` and write to a separate output file. The four output formats and the shared file policy are implemented locally. The performance evidence in this report comes from Windows.
