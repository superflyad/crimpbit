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
| ZIP archives | In progress | Group files and directories with a ZIP central directory and independent entry checksums. |

The [codec research](research/implementations.md) records the reasons for these choices and the workloads that could change their order.

## Common workflows

1. **Multiple formats through one CLI.** Explicit format selection, stream detection, no-clobber file output, and decoded-byte limits work for all four codecs. The [first format milestone](research/format-foundation.md) records the compatibility tests and benchmark.
2. **Files and pipelines.** All four formats support binary stdin/stdout and a `verify` command. Decoded-byte budgets work across those entry points. The [pipeline report](research/pipelines.md) records cross-tool checks and late-error behavior.
3. **Files, directories, and archives.** Pack, list, and extract work for raw and compressed tar. The [archive design and validation record](research/archive-design.md) tracks ZIP, wider interoperability, and measurement.
4. **Practical choices and repeatable results.** Measure compression and decompression time, output size, and peak memory across representative workloads. Compare against native builds of established tools on each platform. Describe presets in terms of measured trade-offs.

## Codec decisions

The [LZ4 and XZ comparison](research/codec-candidates.md) records where each format earned its place and what it cost. Both use the common file and pipeline workflows. The reference comparisons and the integration measurements inform preset choices.

Shared dictionaries for small records and reversible transforms for typed data remain workload-specific experiments. Their [benchmark results](research/experiments.md#4-combinations-with-measurable-mechanisms) include cases where they helped and cases where they hurt.
