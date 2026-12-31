# Crimpbit

[![CI](https://github.com/superflyad/crimpbit/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/superflyad/crimpbit/actions/workflows/ci.yml)

Crimpbit is an open-source project building one compression CLI for Windows, macOS, and Linux. The goal is to support multiple standard formats through consistent commands for everyday files, automation, and larger workloads.

The current build supports streaming gzip, Zstandard, LZ4, and XZ, with experimental bounded-memory parallel compression for gzip. It also packs, lists, and extracts tar and ZIP directory archives. The [roadmap](ROADMAP.md) tracks format and archive work.

The name pairs **crimp**, a rock-climbing grip used on small edges, with **bit**, a unit of data.

## Quick start

From a Crimpbit checkout, install with a recent stable Rust toolchain and a C compiler for the bundled codec libraries.

```sh
cargo install --locked --path .
```

Compress a file using the default gzip format or select `zstd`, `lz4`, or `xz`. Decompression detects the format from the stream header.

```sh
crimpbit compress example.txt
crimpbit compress example.txt --format zstd
crimpbit decompress example.txt.zst --output restored.txt --max-output-bytes 10485760
crimpbit --help
```

Compression appends the format extension (`.gz`, `.zst`, `.lz4`, or `.xz`). Decompression removes the matching extension. Use `--output` (`-o`) to choose a destination or to decompress a file with a different extension. Gzip and XZ accept 0–9 and default to 6. Zstandard accepts 1–19 and defaults to 3. LZ4 uses its fast level 1.

Crimpbit streams data, keeps the input file, and refuses to overwrite an existing destination. It creates the final destination only after decoding succeeds, including any checksums in the stream. Use `--max-output-bytes` to enforce a decoded-byte budget. A 128 MiB maximum applies to the Zstandard frame window and to liblzma's XZ decoder memory setting.

### Verify files and use shell pipelines

```sh
crimpbit verify example.txt.zst
crimpbit compress example.txt --format zstd -o - | crimpbit verify -
crimpbit decompress - -o restored.txt --max-output-bytes 10485760 < example.txt.zst
```

Use `-` as the input to read stdin. Compress and decompress default to stdout for stdin, and `-o -` selects stdout for a named input. `verify` decodes through the end and checks any embedded checksums. It is silent on success and accepts the same decoded-byte limit as decompression.

A decoder can discover a late error after writing a prefix to stdout. Check Crimpbit's exit status when consuming a pipe. For output that appears at its destination after successful decoding, give Crimpbit a named output path.

### Pack, list, and extract directory archives

```sh
crimpbit pack project -o project.tar.zst
crimpbit pack project -o project.zip
crimpbit list project.tar.zst
crimpbit extract project.tar.zst -o restored --max-output-bytes 104857600
crimpbit pack project -o - --format gzip | crimpbit list -
```

`pack` archives the contents of a directory. Choose raw tar with `.tar`, or use `.tar.gz`, `.tar.zst`, `.tar.lz4`, or `.tar.xz` for compression. Choose `.zip` for standard Deflate ZIP, or add `--level 0` to store its entries without compression. Output defaults to gzip when the filename does not select a format. `list` and `extract` detect the archive from its bytes. They accept tar from stdin and read ZIP from a named file to access the central directory. The decoded-byte limit counts the whole decoded tar stream or the sum of file payload bytes in ZIP.

The archive workflow accepts regular files and directories with portable UTF-8 names. Extraction restores file data and directory structure using default filesystem permissions. If distinct archive directory names identify the same directory on the destination filesystem, extraction reports a collision. It stages the result beside the requested destination, validates the whole stream, and publishes the directory only when that destination is free. Use the exit status to check a streamed listing, which can report entries before a late error.

### Experimental parallel gzip

```sh
crimpbit compress example.txt --threads 4 --block-size-kib 128 --output parallel.gz
```

Passing `--threads` selects the parallel prototype, with 1–32 workers and a default chunk size of 128 KiB. Each worker keeps at most one chunk in flight. The output is a standard gzip member that ordinary gzip readers can decompress. Omitting `--threads` selects the original serial encoder.

## Build and contribute

Build the release binary with `cargo build --release --locked`. Find it at `target/release/crimpbit.exe` on Windows or `target/release/crimpbit` on macOS and Linux.

Issues and pull requests are welcome. For bug reports, include the Crimpbit version, your operating system, and the command that reproduces the issue. Run these checks before opening a pull request.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Research

The [research notes](research/README.md) cover compression fundamentals and open-source implementations. See the [gzip and Zstandard milestone](research/format-foundation.md) for the format comparison, the [pipeline report](research/pipelines.md) for verification and pipe behavior, the [pigz comparison](research/parallel-gzip-pigz.md) for parallel gzip throughput and memory results, or the [archive benchmark](research/archive-benchmarks.md) for directory pack and extract measurements.

## License

Crimpbit is released under the [MIT License](LICENSE).
