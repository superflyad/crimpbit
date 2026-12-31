# Crimpbit roadmap

Crimpbit aims to be one general-purpose compression tool for Windows, macOS, and Linux. The user should be able to choose a format and a workflow without relearning how the tool handles files, errors, or resource limits.

## Format support

| Format | Status | Role |
| --- | --- | --- |
| gzip (`.gz`) | Available | Compatibility with existing tools and data. Includes streaming and opt-in parallel compression. |
| Zstandard (`.zst`) | Available | A second interoperable streaming format, with checksummed output and the same file workflow as gzip. |
| LZ4 (`.lz4`) | Available | An explicit fast-decoding and interoperability option. |
| XZ (`.xz`) | Available | An explicit size-oriented option for long-lived files. |
| Tar archives | Available | Pack, list, and extract raw tar or tar compressed with any of the four codecs. |
| ZIP archives | Available | Pack, list, and extract standard Stored and Deflate ZIP with per-entry CRC checks. |

The [codec research](research/implementations.md) records the reasons for these choices and the workloads that could change their order.

## Common workflows

1. **Multiple formats through one CLI.** Explicit format selection, stream detection, no-clobber file output, and decoded-byte limits work for all four codecs. The [first format milestone](research/format-foundation.md) records the compatibility tests and benchmark.
2. **Files and pipelines.** All four formats support binary stdin/stdout and a `verify` command. Decoded-byte budgets work across those entry points. The [pipeline report](research/pipelines.md) records cross-tool checks and late-error behavior.
3. **Files, directories, and archives.** Pack, list, and extract work for raw and compressed tar and ZIP. The [archive validation record](research/archive-design.md) tracks compatibility and workflow boundaries.
4. **Practical choices and repeatable results.** The [archive benchmark](research/archive-benchmarks.md) measures time, size, and process memory against libarchive on Windows and Linux under WSL2. The codec and parallel gzip reports cover single-file trade-offs. The [release review](research/release-review.md) links the checked Windows and Ubuntu evidence and tracks the remaining native Apple Silicon and Intel validation.

## Codec decisions

The [LZ4 and XZ comparison](research/codec-candidates.md) records where each format earned its place and what it cost. Both use the common file and pipeline workflows. The reference and integration measurements inform preset choices. A [holdout using geodata, WebAssembly, and compressed analytics](research/codec-candidates.md#holdout-workloads-beyond-silesia) tests those choices on three additional file representations in Windows and Ubuntu under WSL2.

Shared dictionaries for small records and reversible transforms for typed data remain workload-specific experiments. Their [benchmark results](research/experiments.md#4-combinations-with-measurable-mechanisms) include cases where they helped and cases where they hurt.
