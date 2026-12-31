# Release review

The release evidence records the source revision, locked build, reference tools, input fingerprints, and retained benchmark samples. [Roadmap](../ROADMAP.md), [macOS workflow](../.github/workflows/macos-evidence.yml)

| Roadmap requirement | Current evidence |
| --- | --- |
| Standard file codecs | gzip, Zstandard, LZ4, and XZ use the same stream detection and file workflow. The upstream pipeline checks cover serial gzip, parallel gzip, Zstandard, LZ4, and XZ in both directions. The parallel gzip study also uses pigz and GNU gzip as independent readers. [Pipeline report](pipelines.md), [pigz comparison](parallel-gzip-pigz.md) |
| Integrity and output handling | The pipeline checks exercise an exact decoded-byte budget, failure at a smaller budget, and late truncation. The CLI suite covers source retention, checksum and trailer failures, standard concatenation, named output cleanup, and decoder memory limits where configured. [Pipeline report](pipelines.md), [CLI regression tests](../tests/cli.rs) |
| Codec adoption choices | LZ4 and XZ are explicit choices. Measurements cover Silesia, GeoJSON, WebAssembly, and Parquet on Windows and Ubuntu under WSL2. The report gives the size, decode time, and process memory trade-offs for each workload. Shared dictionaries and typed transforms have workload-specific experiment results. [Codec decisions](codec-candidates.md), [Pipeline combinations](experiments.md#4-combinations-with-measurable-mechanisms) |
| Directory archives | Raw tar, compressed tar, and ZIP support pack, list, and extract. Tests cover path collisions, late errors, size budgets, CRC checks, and competing publishers. The >4 GiB check covers ZIP64 and tar+Zstandard with independent readers. [Archive validation](archive-design.md) |
| Reproducible size, speed, and resource comparisons | The release run retains three trials for each archive format, workload, and tool combination. It checks restored file content and directory structure and verifies both directions with libarchive. The focused experiments record the extraction and codec trade-offs separately. [Archive measurements](archive-benchmarks.md), [Codec measurements](codec-candidates.md) |

## Windows and Ubuntu evidence

Both builds used Rust 1.101.0. The archive runs used the same pinned input files and produced the same two workload inventory fingerprints across platforms. Each platform retained 72 trials across six archive formats, two workloads, two tools, and three repetitions. Each trial measured a pack and an extraction and checked the restored tree.

| Environment | Rust tests | Codec pipeline profiles | Independent archive cases | Retained benchmark trials |
| --- | ---: | ---: | ---: | ---: |
| [Windows 11 AMD64](experiments/release-audit-2c9dcae/windows/) | 25 | 5 | 25 | 72 |
| [Ubuntu 24.04.5 x86-64 under WSL2](experiments/release-audit-2c9dcae/linux-wsl/) | 25 | 5 | 25 | 72 |

On the mixed-content tree, packing tar+LZ4 took 181 ms and 6.2 MiB of peak working set for Crimpbit on Windows and 219 ms and 20.7 MiB for libarchive. Under WSL2, Crimpbit used 146 ms and 4.1 MiB of peak resident memory and libarchive used 150 ms and 15.8 MiB. These are three-trial medians on the measured host. The raw reports include extraction results, archive sizes, and the comparisons on the small-file workload. [Windows benchmark](experiments/release-audit-2c9dcae/windows/archive-benchmark.json), [WSL2 benchmark](experiments/release-audit-2c9dcae/linux-wsl/archive-benchmark.json)

An isolated Windows install using `cargo install --locked --path .` also passed a Zstandard file round trip and verified the stream at its exact decoded-byte limit.

## Native macOS evidence

Both native macOS jobs passed. The revisions in the table use the same Rust source, tests, locked dependencies, and evidence scripts as the Windows and Ubuntu builds at `2c9dcae`. Both Mac runs matched the pinned corpus hashes and workload inventories from those builds. The checker binds each artifact to the checkout revision, runner architecture, and executable fingerprint. [Apple Silicon job](https://github.com/superflyad/crimpbit/actions/runs/52973563034/job/164015165158), [Intel job](https://github.com/superflyad/crimpbit/actions/runs/52977482327/job/164028249511), [Evidence checker](experiments/check_release_evidence.py)

| Environment | Tested revision | Rust tests | Codec pipeline profiles | Independent archive cases | Retained benchmark trials |
| --- | --- | ---: | ---: | ---: | ---: |
| [Apple Silicon, macOS 15.8.3](experiments/release-audit-d8609f3/macos-arm64/) | `d8609f3` | 25 | 5 | 25 | 72 |
| [Intel, macOS 15.8.3](experiments/release-audit-06dc4a6/macos-x86_64/) | `06dc4a6` | 25 | 5 | 25 | 72 |

These mixed-content tar+LZ4 medians give the pack time, peak resident memory, and archive size for each tool. The raw reports include all six formats, both workloads, and extraction results. Each comparison uses the reference build on that runner. [Apple Silicon benchmark](experiments/release-audit-d8609f3/macos-arm64/archive-benchmark.json), [Intel benchmark](experiments/release-audit-06dc4a6/macos-x86_64/archive-benchmark.json)

| Runner | Crimpbit | libarchive |
| --- | ---: | ---: |
| Apple Silicon | 172 ms, 3.1 MiB, 46,821,793 B | 183 ms, 14.3 MiB, 46,678,100 B |
| Intel | 288 ms, 1.9 MiB, 46,821,796 B | 286 ms, 13.5 MiB, 46,678,252 B |

The first attempt passed on Apple Silicon. Intel timed out while Homebrew compiled CMake from source, before running the tests. The second attempt used pinned conda-forge binaries for Intel and retained Homebrew for Apple Silicon. GitHub canceled both additional Apple Silicon jobs before assignment because of runner capacity. [First run](https://github.com/superflyad/crimpbit/actions/runs/52973563034), [Runner capacity result](https://github.com/superflyad/crimpbit/actions/runs/52977482327/job/164035788505), [macOS workflow](../.github/workflows/macos-evidence.yml)
