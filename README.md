# Crimpbit

[![CI](https://github.com/superflyad/crimpbit/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/superflyad/crimpbit/actions/workflows/ci.yml)

Crimpbit is an open-source project building one compression CLI for Windows, macOS, and Linux. The goal is to support multiple standard formats through consistent commands for everyday files, automation, and larger workloads.

The current build supports standard gzip compression and decompression, with streaming I/O and experimental bounded-memory parallel gzip. The [roadmap](ROADMAP.md) covers additional formats, pipeline support, and archives.

The name pairs **crimp**, a rock-climbing grip used on small edges, with **bit**, a unit of data.

## Quick start

Install Crimpbit from GitHub with a recent stable Rust toolchain.

```sh
cargo install --locked --git https://github.com/superflyad/crimpbit.git
```

Compress a file as gzip, then restore it to a new path.

```sh
crimpbit compress example.txt
crimpbit decompress example.txt.gz --output restored.txt
crimpbit --help
```

By default, compression appends `.gz` and decompression removes it. Use `--output` (`-o`) to choose a destination or decompress a gzip file with a different extension. Set the compression level with `--level` (`-l`) from `0` to `9`. The default is `6`. Higher levels generally trade speed for a smaller file.

Crimpbit streams data, keeps the input file, and refuses to overwrite an existing destination. It makes a decompressed file available only after validating the gzip stream.

### Experimental parallel compression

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

The [research notes](research/README.md) cover compression fundamentals and open-source implementations. The [pigz comparison](research/parallel-gzip-pigz.md) records compatibility, throughput, and memory results, with commands to reproduce them.

## License

Crimpbit is released under the [MIT License](LICENSE).
