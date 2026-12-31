# Pipelines and integrity verification

## Workflow

The same stream detector handles a named file and stdin. Crimpbit reads the header once and passes those bytes back to its decoder. The input need not support seeking. Both serial and parallel gzip and the Zstandard encoder can emit a standard stream to stdout. Their binary output contains just the compressed or decoded bytes. Named outputs use the temporary-file path and the existing no-clobber rule. [CLI source](../src/main.rs)

`verify` uses the ordinary decoder with a sink and returns status zero silently after successful decoding. It checks frame structure and any embedded checksums supported by the decoder. For Zstandard, some valid frames omit the content checksum. Verification of those frames covers decoding and structure. The common `--max-output-bytes` option can impose an expansion budget on verification or decompression regardless of format. At the exact limit, Crimpbit checks for additional decoded bytes and errors at the end of the stream. [Shared decoder](../src/codec.rs), [RFC 8878, frame checksum](https://www.rfc-editor.org/rfc/rfc8878.html#section-3.1.1)

## Interoperability and failure checks

The experiment uses a 1 MiB fixture containing all byte values plus a final marker. On Windows it runs serial gzip, parallel gzip with four workers, and Zstandard. Each sends data into a subprocess stdin pipe and captures a separate stdout pipe. GNU gzip 1.14 and the upstream Zstandard 1.6.0 CLI decode Crimpbit's output. Their outputs also round-trip through Crimpbit. The check covers a use case where a script does not know the input format in advance.

Tests check that verification is silent on success, a decoded-byte budget is enforced across both formats, truncated input returns a failure, and a named destination is published only on success. A pipe can carry a correct prefix before a later error. Consumers that require complete validation before using output can use a named destination. [Regression tests](../tests/cli.rs), [pipeline experiment](experiments/pipeline_checks.py), [Windows outcomes](experiments/pipeline-windows.json)

All three configurations decoded 1,048,589 bytes at the exact budget and emitted 1,048,588 bytes before rejecting a budget one byte smaller. When the final archive byte was removed, each stdout decode emitted the full plaintext and still returned failure. The equivalent named-file decode left the destination absent and cleaned up its temporary file. Even receiving the expected byte count is insufficient evidence of a successful pipeline.

The same harness passed all five profiles on Ubuntu 24.04.5 under WSL2 with native GNU gzip, Zstandard, LZ4, and XZ command-line tools. These profiles cover serial and parallel gzip alongside the three other codecs, plus exact limits, truncated pipes, and named output cleanup. [Linux under WSL2 outcomes](experiments/codec-pipelines-linux-wsl.json)

### Reproduce

Use Python, GNU gzip, and the [upstream Zstandard CLI](https://github.com/meta/zstd/releases/tag/v1.6.0).

```powershell
cargo build --release --locked
python -B research/experiments/pipeline_checks.py --crimpbit target/release/crimpbit.exe --gnu-gzip "C:\Program Files\Git\usr\bin\gzip.exe" --zstd "../crimpbit-research-data/tools/zstd.exe" --output "../crimpbit-research-data/pipeline.json"
```

## Practical advantage

One invocation can verify either of Crimpbit's supported formats and enforce the same decoded-byte policy. Both upstream tools can verify and stream their own formats. The workflow advantage here is the combination of automatic detection, a common size limit, and delayed publication for named outputs. These checks measure functional behavior. Throughput comparisons are recorded in the [format foundation benchmark](format-foundation.md).
