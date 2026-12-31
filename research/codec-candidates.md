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

## Holdout workloads beyond Silesia

The follow-up uses three published files in different representations. It tests the already integrated Crimpbit codecs on a geographic JSON document, a production WebAssembly binary, and a Parquet analytics file.

| Input | Verified source |
| --- | --- |
| Natural Earth 1:10m countries GeoJSON | Version 5.1.2, source commit `f1890d9f152c896d250a77557a5751a93d494776`. [Natural Earth data](https://github.com/nvkelso/natural-earth-vector/blob/f1890d9f152c896d250a77557a5751a93d494776/geojson/ne_10m_admin_0_countries.geojson), [data terms](https://www.naturalearthdata.com/about/terms-of-use/) |
| DuckDB WebAssembly engine | The `package/dist/duckdb-eh.wasm` member of npm package `@duckdb/duckdb-wasm@1.32.0`. [Package release](https://www.npmjs.com/package/@duckdb/duckdb-wasm/v/1.32.0), [deployment documentation](https://duckdb.org/docs/stable/clients/wasm/deploying_duckdb_wasm) |
| NYC Yellow Taxi, January 2025 | The TLC's published monthly Parquet file. [TLC trip record catalog](https://www.nyc.gov/site/tlc/about/tlc-trip-record-data.page) |

The driver pins the download digests and records each prepared input's SHA-256. It compares LZ4 1 and Zstandard 1 for latency, XZ 6 and Zstandard 19 for stored size, and includes Zstandard 3 as a middle-effort reference. The experiment retains three rounds after a shuffled warmup. Every file decode must reproduce the source SHA-256. The warmup also verifies Crimpbit and native-tool output in both directions for each preset. Peak memory is measured as process working set on Windows and maximum RSS in Ubuntu under WSL2. Timed writes use stdout redirected to a local file, with a separate decode to the output sink.

```sh
python -B research/experiments/codec_holdout.py --crimpbit target/release/crimpbit.exe \
  --lz4 path/to/lz4.exe --xz path/to/xz.exe --zstd path/to/zstd.exe \
  --corpus-cache path/to/holdout-cache --output path/to/holdout-results.json
```

The Windows run used the release built from `09af9ec`, the runtime code present in checkout `a88275e`. All 15 preset and input combinations passed the bidirectional upstream check. The inputs contained 13,287,234, 34,242,586, and 59,158,238 bytes, respectively. DuckDB's `parquet_metadata` reported Zstandard compression for all 80 column chunks in the taxi file. [Raw measurements and binary digests](experiments/codec-holdout-windows.json)

### Windows LZ4 and low-effort Zstandard

| Input | LZ4 / Zstd 1 bytes | Decode to file ms | Decode to sink ms |
| --- | ---: | ---: | ---: |
| GeoJSON | 8,055,349 / 4,803,803 | 47.6 / 51.6 | 22.2 / 30.6 |
| DuckDB Wasm | 11,720,452 / 7,895,997 | 92.1 / 108.8 | 40.8 / 42.8 |
| Taxi Parquet | 59,156,662 / 59,000,523 | 183.9 / 162.4 | 54.2 / 55.1 |

LZ4 produced frames 68% larger than Zstandard on GeoJSON and 48% larger on Wasm. Its median file decode was approximately 8% and 15% faster on those files. The Parquet file produced nearly equal sink times, and LZ4's median file decode took 13% longer. LZ4's file-decode process peaked at 5.8–5.9 MiB of working set on all three inputs. Zstandard level 1 used 6.1–6.2 MiB.

**Decision.** Keep LZ4 explicit for pipelines where the measured decode improvement or frame compatibility justifies the larger output. The Parquet case shows that a sink comparison alone can miss a reversal in the file workflow.

### Windows XZ and high-effort Zstandard

| Input | XZ / Zstd 19 bytes | Encode s | Decode to file ms |
| --- | ---: | ---: | ---: |
| GeoJSON | 2,997,172 / 3,049,656 | 4.64 / 4.93 | 175.2 / 53.1 |
| DuckDB Wasm | 4,959,412 / 5,489,422 | 7.38 / 9.33 | 300.5 / 115.1 |
| Taxi Parquet | 57,700,524 / 57,997,636 | 16.24 / 9.58 | 1424.7 / 177.8 |

XZ saved 1.7% on GeoJSON, 9.7% on Wasm, and 0.5% on Parquet relative to Zstandard 19. Its median file decode took 3.3, 2.6, and 8.0 times as long, respectively. On Parquet, XZ required 16.24 seconds to encode and reduced the original file by 2.5%. Zstandard 19 required 9.58 seconds and reduced it by 2.0%. The XZ encodes peaked at 98.1–98.3 MiB of working set. Zstandard 19 peaked at 94.3–94.5 MiB.

**Decision.** Keep XZ for measured size-sensitive archives. The Wasm reduction was large enough to merit a distinct choice on this fixture. On the Parquet file, the further 297,112-byte reduction over Zstandard 19 came with substantial encode and decode costs. The holdout supports checking a representative sample before recompressing already compressed analytics files.

Zstandard level 3 saved bytes over level 1 on the Wasm file. Its frames were slightly larger on GeoJSON and Parquet. Preset rankings here describe these concrete files and implementations.

### Repeat on Ubuntu under WSL2

The Ubuntu 24.04.5 guest ran the same three inputs from its ext4 filesystem on the same machine. It built Crimpbit from `a88275e` and used native LZ4 1.9.4, XZ 5.4.5, and Zstandard 1.5.5 for the warmup cross-checks. Input SHA-256 digests matched Windows, all 15 preset combinations passed in both directions, and every Crimpbit output size matched the corresponding Windows result. [Ubuntu under WSL2 raw samples](experiments/codec-holdout-linux-wsl.json)

| Input | LZ4 / Zstd 1 file decode ms | LZ4 / Zstd 1 sink decode ms | XZ / Zstd 19 encode s | XZ / Zstd 19 file decode ms |
| --- | ---: | ---: | ---: | ---: |
| GeoJSON | 16.8 / 23.4 | 13.5 / 18.3 | 5.23 / 4.90 | 127.1 / 22.5 |
| DuckDB Wasm | 32.3 / 34.8 | 32.8 / 27.7 | 7.37 / 9.52 | 168.0 / 46.0 |
| Taxi Parquet | 62.4 / 42.0 | 51.6 / 22.3 | 13.08 / 10.71 | 759.0 / 67.8 |

On GeoJSON and Wasm the median file decodes favored LZ4 on both systems. The Wasm sink decode favored Zstandard in Ubuntu. On the Parquet file, LZ4's median file decode took about 49% longer than Zstandard 1 under Ubuntu, alongside the 13% gap on Windows. LZ4 used a lower peak working set or RSS than Zstandard 1 in each measured file decode.

XZ saved the same 530,010 bytes over Zstandard 19 on Wasm and 297,112 bytes on the larger Parquet file. In Ubuntu the Parquet XZ decode took 759 ms versus 68 ms for Zstandard 19. The repeated results support the adoption decisions above. They show why the file representation and intended read workflow belong in the codec choice.
