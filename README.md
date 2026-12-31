# Crimpbit

Crimpbit is an open-source command-line tool for streaming gzip compression and decompression, written in Rust.

The name pairs **crimp**, a rock-climbing grip used on small edges, with **bit**, a unit of data.

## Quick start

From the repository directory, install Crimpbit with a recent stable Rust toolchain.

```sh
cargo install --path . --locked
```

Compress a file, then restore it to a new path.

```sh
crimpbit compress example.txt
crimpbit decompress example.txt.gz --output restored.txt
crimpbit --help
```

By default, compression appends `.gz` and decompression removes it. Use `--output` (`-o`) to choose a destination or decompress a gzip file with a different extension. Set the compression level with `--level` (`-l`) from `0` to `9`. The default is `6`. Higher levels generally trade speed for a smaller file.

Crimpbit streams data, keeps the input file, and refuses to overwrite an existing destination. It makes a decompressed file available only after validating the gzip stream.

## Build and contribute

Build the release binary with `cargo build --release --locked`. Find it at `target/release/crimpbit.exe` on Windows or `target/release/crimpbit` on macOS and Linux.

Issues and pull requests are welcome. For bug reports, include the Crimpbit version, your operating system, and the command that reproduces the issue. Run these checks before opening a pull request.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Research

The [research notes](research/README.md) cover compression fundamentals, open-source implementations, and reproducible experiments.

## License

Crimpbit is released under the [MIT License](LICENSE).
