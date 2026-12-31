# Bounded parallel gzip and pigz

## Prototype

The experimental Rust implementation reuses Crimpbit's file handling and leaves the original serial encoder available. Run `crimpbit compress input.bin --threads 4 --block-size-kib 128` to select it. The configurable limits are 1–32 workers and 32–4096 KiB per chunk. The default for this mode is 128 KiB. The parallel path uses the safe `zlib-rs 0.6.10` API for raw DEFLATE and the existing serial path still uses `flate2` with `miniz_oxide`. [Command implementation](../src/main.rs), [parallel encoder](../src/parallel.rs), [zlib-rs DEFLATE API](https://docs.rs/zlib-rs/0.6.10/zlib_rs/struct.Deflate.html)

1. The reader fills one reusable input buffer for each worker and copies at most 32 KiB of preceding input into that job's history. The worker resets its own compressor, seeds the match finder, encodes a byte-aligned non-final fragment, and computes a chunk CRC.
2. The writer receives fragments in input order, combines each CRC in the same order, and feeds a worker again only after writing its previous fragment. A slow fragment can delay the next write, but later results cannot build up into an unbounded queue.
3. One gzip header starts the file. The writer appends a final empty DEFLATE block and a single CRC-32 and modulo-\(2^{32}\) ISIZE trailer. The reader already has the history that the encoder used, so it needs no external dictionary or specialized gzip decoder. The application publishes the temporary output only after encoding and flushing succeed. [DEFLATE specification](https://www.rfc-editor.org/rfc/rfc1951.html), [gzip member specification](https://www.rfc-editor.org/rfc/rfc1952.html), [pigz parallel design](https://github.com/madler/pigz/blob/v2.8/pigz.c#L218-L289)

For worker count \(T\) and chunk size \(B\), the raw input, compressed output, and per-job history buffers total at most \(T[B+\operatorname{compress\_bound}(B)+64+32768]\) payload bytes by construction. There is one additional history buffer, one reusable compressor state and thread stack per worker, and fixed buffering and allocator overhead. The worker checks that each sync flush consumed the input and completed within its allotted output buffer. Failure aborts the temporary output. The bound is independent of input file size and grows with worker count and chunk size. [Buffer allocation and status checks](../src/parallel.rs), [zlib flush behavior](https://www.zlib.net/manual.html#Basic)

## Reproduce the comparison

The harness invokes the CLIs through their usual file interfaces. On Windows the tested pigz is Cygwin pigz 2.8 with zlib 1.4, and the Crimpbit executable is native Windows MSVC. The pigz, Cygwin runtime, and zlib package versions, source URLs, and checked SHA-512 package digests are recorded with the raw results. The required pigz executable is separate from the Crimpbit build. [Official pigz distribution](https://www.zlib.net/pigz/), [Cygwin pigz package](https://cygwin.org/cygwin/packages/summary/pigz.html)

Prepare the Silesia data as described in the [earlier measurement report](experiments.md#reproduce). Point the following PowerShell variables at the external data and tools. The pigz provenance file is optional. The harness also runs on POSIX systems with the appropriate executable paths and omits the Windows-only process-memory counters.

```powershell
cargo build --release --locked
$data = "../crimpbit-research-data"
$pigz = "$data/tools/pigz.exe"
$gzip = "C:\Program Files\Git\usr\bin\gzip.exe"
python -B research/experiments/pigz_benchmark.py --crimpbit target/release/crimpbit.exe --pigz $pigz --gnu-gzip $gzip --silesia "$data/silesia" --scratch-parent $data --output "$data/pigz-results.json"
```

For the focused repeat, use the same command with `--dataset mozilla --skip-memory-scaling --repeats 5` and a separate output path.

- All compression uses level 6. The matrix tests 1, 2, 4, and 8 workers at 128 KiB and 1 MiB, plus the original serial Crimpbit encoder. Pigz with `-p 1` uses its serial path, while Crimpbit with `--threads 1` still exercises the prototype pipeline. Level numbers express comparable user choices. The codecs and parsers differ.
- For each Silesia input and configuration, one warm-up precedes seven timed repeats. A fixed seed shuffles configurations each round. Timing includes process startup, reading the file, compression, and writing it to the same scratch volume. Pigz writes to a harness-opened output through stdout. Crimpbit uses its temporary-file and no-clobber publication path. Times exclude validation and use warm local files without forced disk synchronization.
- The harness checks the SHA-256 of every decoded output using the Python zlib backend, with bounded decoded buffers and an end-of-member check that rejects a second member or trailing bytes. On the warm-up it also verifies Crimpbit output using pigz and GNU gzip and verifies pigz output using Crimpbit.
- A separate memory comparison uses 32 and 512 MiB files built by repeating a fixed seeded pseudorandom MiB, with one warm-up and three measured repeats, eight workers, and 1 MiB chunks. The Windows counters record each process's peak resident working set and peak commit charge. The numbers include the executable and runtime overhead. They do not measure the filesystem cache or constitute heap accounting. [Windows process memory counters](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters)

## Results

The benchmark ran December 30, 2026, on Windows 11 build 26300 with an Intel Core i7-11700K (eight physical cores and 16 logical CPUs). Crimpbit was built with Rust 1.101.0 from code revision `9b5af46`. The GNU gzip cross-check used version 1.14 from Git for Windows. The [raw run](experiments/pigz-windows-results.json) records all sizes, per-repeat times, peak memory observations, tool digests, and decoder checks.

### Throughput and output size

The table compares matched **eight-worker** settings and reports median elapsed milliseconds. Size difference is relative to pigz at 128 KiB. Smaller times are better.

| Silesia file | Input bytes | Crimpbit serial | 128 KiB Crimpbit / pigz | 1 MiB Crimpbit / pigz | Speed vs pigz at 128 KiB | Size vs pigz at 128 KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `mozilla` | 51,220,480 | 1,811.0 ms | 127.7 / 292.1 ms | 145.5 / 357.5 ms | 2.29× | +1.75% |
| `dickens` | 10,192,446 | 425.7 ms | 43.9 / 125.1 ms | 51.9 / 158.6 ms | 2.85× | +0.62% |
| `xml` | 5,345,280 | 88.9 ms | 23.2 / 64.0 ms | 28.8 / 78.7 ms | 2.76× | −1.00% |
| `x-ray` | 8,474,240 | 238.4 ms | 41.3 / 93.8 ms | 42.2 / 102.3 ms | 2.27× | +3.90% |

At eight workers, 128 KiB gave the lower measured Crimpbit median on all four files. It did not always minimize archive size, and the fastest configuration is selected from a small corpus. On `dickens`, Crimpbit's 128 KiB pipeline fell from 183.9 ms with one worker to 43.9 ms with eight, a 4.19× speedup with the same backend. Comparison against the original serial Crimpbit also changes the backend and should not be interpreted as worker scaling. The `mozilla` timing samples in the main matrix are noisier than the other files, especially for its slower configurations.

The separate `mozilla` repeat used the same executable digests and input. At eight workers and 128 KiB, medians rose to **195.7 ms for Crimpbit and 340.3 ms for pigz**, a **1.74×** speed difference. At 1 MiB the repeat gave **162.4 ms and 357.3 ms**, respectively. Thus the faster chunk size for Crimpbit on this file flipped between runs, and the original serial Crimpbit median also moved from 1.81 s to 3.80 s. Archive sizes matched across the runs at the same settings. This repeat supports the direction of the measured prototype/pigz difference while showing that its magnitude and the best chunk size are sensitive to the run. [Focused repeat and raw timing samples](experiments/pigz-mozilla-repeat.json)

### Memory scaling and near-incompressible input

At eight workers and 1 MiB chunks, the 16× increase in input size left the prototype's measured peak working set near 24.6 MiB. These columns are medians of per-process peak observations. Timing is included because the margin observed on the four Silesia inputs did not carry over to the larger near-incompressible stream.

| Input | Crimpbit time | pigz time | Crimpbit / pigz peak working set | Crimpbit / pigz peak commit |
| --- | ---: | ---: | ---: | ---: |
| 32 MiB | 0.106 s | 0.156 s | 24.60 / 46.02 MiB | 21.52 / 43.18 MiB |
| 512 MiB | 1.397 s | 1.507 s | 24.57 / 47.09 MiB | 21.50 / 44.30 MiB |

Both tools show roughly constant process memory in this comparison. The prototype's lower measured footprint includes differences in process runtime, codec implementation, and queue design. It does not isolate any one of those factors. With a 512 MiB input its median was about 1.08× as fast as pigz. Time spent moving nearly uncompressed bytes is part of these file-to-file results.

### Compatibility checks

- The main matrix and memory trial generated 560 verified gzip members, including warm-ups, and the focused repeat generated another 102. Each had the expected decoded SHA-256 and no extra member or trailing bytes. Warm-up outputs additionally passed the external cross-decoder checks described above.
- GNU gzip and Python zlib accepted all ten compression levels on a high-entropy input that crossed a 4 MiB prototype chunk boundary. The fixture was generated with Python `random.Random(141).randbytes((4 << 20) + 129)`.
- A sparse input containing 4 GiB of zeros followed by the 18 ASCII bytes `Crimpbit rollover!` produced a 4,243,501-byte gzip member. GNU gzip and pigz accepted the member. Python verified the decoded zeros and marker, and the trailer contained ISIZE 18. This exercises the required modulus past 4 GiB without allocating a file-sized application buffer.
- The checked-in tests cover an empty member, sizes on both sides of a chunk boundary, preservation of cross-chunk history, and shutdown after a simulated write failure. The Windows run passed the parallel worker test and all five CLI tests. [Compatibility tests](../tests/cli.rs), [worker failure test](../src/parallel.rs)

## Native Linux reference on the Mozilla file

Ubuntu 24.04.5 under WSL2 supplied native pigz 2.8 and GNU gzip 1.12. Crimpbit was built from `f98a466`. The experiment used the 51,220,480-byte Silesia Mozilla file and retained three runs per setting after a warmup. Every sample decoded to the source hash. The warmup validated Crimpbit output with pigz and GNU gzip and validated pigz output with Crimpbit. [Native Linux sample results](experiments/pigz-linux-wsl-mozilla.json)

| Workers and block size | Crimpbit median | pigz median | Crimpbit bytes | pigz bytes |
| --- | ---: | ---: | ---: | ---: |
| 4 and 128 KiB | 177 ms | 356 ms | 19,407,878 | 19,073,672 |
| 8 and 128 KiB | 110 ms | 209 ms | 19,407,874 | 19,073,672 |
| 8 and 1 MiB | 99 ms | 219 ms | 19,421,395 | 19,083,743 |

The 8-worker, 1 MiB configuration cut the elapsed time by about 55% and produced a 1.77% larger gzip stream. Crimpbit's serial encoder took 1.55 seconds and produced 19,179,185 bytes. This native-tool sample establishes a throughput and size trade-off on one file. The Windows run remains the source of the memory-scaling measurements.

## What this supports

The prototype meets the bounded-buffer design and emitted standard gzip across the tested readers, settings, and file sizes. On this Windows machine it ran faster than the Cygwin pigz setup at the matched settings shown above. The results compare complete tools with different compression backends, file publication paths, and runtime layers. They do not establish which scheduling algorithm is faster in isolation or establish a native Linux or macOS performance ranking. Keep the mode opt-in while collecting matched native builds on other platforms and adding modern workloads, cold-cache runs, and small-file crossover measurements.
