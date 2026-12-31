# Crimpbit roadmap

Crimpbit aims to be one general-purpose compression tool for Windows, macOS, and Linux. The user should be able to choose a format and a workflow without relearning how the tool handles files, errors, or resource limits.

## Format support

| Format | Status | Role |
| --- | --- | --- |
| gzip (`.gz`) | Available | Compatibility with existing tools and data. Includes streaming and opt-in parallel compression. |
| Zstandard (`.zst`) | Planned first | A second interoperable format to establish the common CLI and test speed, size, and memory trade-offs. |
| LZ4 (`.lz4`) | Candidate | A fast-decoding option for workloads where latency matters. |
| XZ (`.xz`) | Candidate | A size-oriented option for workloads that can spend more time compressing. |
| ZIP and tar-based archives | Planned workflow | Group files and directories with well-defined path and metadata behavior. Evaluate the archive format and compression method together. |

The [codec research](research/implementations.md) records the reasons for these choices and the workloads that could change their order.

## Common workflows

1. **Multiple formats through one CLI.** Add explicit format selection for compression and detect a known stream header during decompression. Keep the current gzip commands working. Test each format in both directions with an independent tool.
2. **Files and pipelines.** Reuse source preservation and no-clobber output for file jobs. Design stdin and stdout behavior explicitly, including how decompression errors are reported when output has already reached a pipe. Provide integrity verification that works without creating a destination file.
3. **Files, directories, and archives.** Define how to pack, list, and extract multiple entries. Specify destination boundaries, path handling, metadata, and how to proceed when a destination already exists.
4. **Practical choices and repeatable results.** Measure compression and decompression time, output size, and peak memory across representative workloads. Compare against native builds of established tools on each platform. Describe presets in terms of measured trade-offs.

## First milestone after gzip

Implement streaming Zstandard compression and decompression behind the same file handling used by gzip. Verify both formats with independent readers and test that existing gzip jobs keep their behavior. Use the second implementation to identify which parts of the CLI truly belong in shared code.

Shared dictionaries for small records and reversible transforms for typed data remain workload-specific experiments. Their [benchmark results](research/experiments.md#4-combinations-with-measurable-mechanisms) include cases where they helped and cases where they hurt.
