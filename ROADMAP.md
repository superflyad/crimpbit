# Crimpbit roadmap

Crimpbit aims to be one general-purpose compression tool for Windows, macOS, and Linux. The user should be able to choose a format and a workflow without relearning how the tool handles files, errors, or resource limits.

## Format support

| Format | Status | Role |
| --- | --- | --- |
| gzip (`.gz`) | Available | Compatibility with existing tools and data. Includes streaming and opt-in parallel compression. |
| Zstandard (`.zst`) | Available | A second interoperable streaming format, with checksummed output and the same file workflow as gzip. |
| LZ4 (`.lz4`) | Candidate | A fast-decoding option for workloads where latency matters. |
| XZ (`.xz`) | Candidate | A size-oriented option for workloads that can spend more time compressing. |
| ZIP and tar-based archives | Planned workflow | Group files and directories with well-defined path and metadata behavior. Evaluate the archive format and compression method together. |

The [codec research](research/implementations.md) records the reasons for these choices and the workloads that could change their order.

## Common workflows

1. **Multiple formats through one CLI.** Explicit format selection, stream detection, no-clobber file output, and decoded-byte limits work for gzip and Zstandard. The [first format milestone](research/format-foundation.md) records the compatibility tests and benchmark.
2. **Files and pipelines.** Gzip and Zstandard support binary stdin/stdout and a `verify` command. Decoded-byte budgets work across those entry points. The [pipeline report](research/pipelines.md) records cross-tool checks and late-error behavior.
3. **Files, directories, and archives.** Define how to pack, list, and extract multiple entries. Specify destination boundaries, path handling, metadata, and how to proceed when a destination already exists.
4. **Practical choices and repeatable results.** Measure compression and decompression time, output size, and peak memory across representative workloads. Compare against native builds of established tools on each platform. Describe presets in terms of measured trade-offs.

## Deciding which format to add next

For LZ4, measure whether faster decoding or reduced memory use outweighs any size penalty against Zstandard on latency-sensitive data. For XZ, measure whether reduced size pays for additional encode time and decoder memory on archival workloads. Preserve the same file behavior, validate interoperability in both directions, and record failing cases as well as gains. The [measurement plan](research/format-foundation.md#progression-and-decision-criteria) defines those comparisons.

Shared dictionaries for small records and reversible transforms for typed data remain workload-specific experiments. Their [benchmark results](research/experiments.md#4-combinations-with-measurable-mechanisms) include cases where they helped and cases where they hurt.
