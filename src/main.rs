use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use tempfile::NamedTempFile;

use crate::codec::Format;

mod codec;
mod lz4_stream;
mod parallel;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Compress input to gzip, Zstandard, LZ4, or XZ.
    Compress {
        /// File to compress, or - to read stdin.
        input: PathBuf,
        /// Destination path or - for stdout. Defaults to stdout for stdin, or appends the format extension.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Output format.
        #[arg(long, value_enum, default_value = "gzip")]
        format: Format,
        /// Compression level. Gzip and XZ 0–9 (default 6), Zstandard 1–19 (default 3), LZ4 1.
        #[arg(short, long)]
        level: Option<u32>,
        /// Enable experimental parallel gzip with this many workers.
        #[arg(short = 'p', long, value_parser = clap::value_parser!(u16).range(1..=32))]
        threads: Option<u16>,
        /// Parallel chunk size in KiB, from 32 to 4096 (default 128).
        #[arg(long, requires = "threads", value_parser = clap::value_parser!(u16).range(32..=4096))]
        block_size_kib: Option<u16>,
    },
    /// Decompress input using its stream header to detect the format.
    Decompress {
        /// File to decompress, or - to read stdin.
        input: PathBuf,
        /// Destination path or - for stdout. Defaults to stdout for stdin, or removes the matching extension.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Fail if decoding would exceed this many bytes. Zero allows an empty output.
        #[arg(long)]
        max_output_bytes: Option<u64>,
    },
    /// Decode and check a compressed stream without writing a file.
    Verify {
        /// File to verify, or - to read stdin.
        input: PathBuf,
        /// Fail if decoding would exceed this many bytes.
        #[arg(long)]
        max_output_bytes: Option<u64>,
    },
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Compress {
            input,
            output,
            format,
            level,
            threads,
            block_size_kib,
        } => {
            let level = format.compression_level(level)?;
            ensure!(
                threads.is_none() || format == Format::Gzip,
                "--threads is available only with gzip"
            );
            let output = output.unwrap_or_else(|| {
                if is_stdio(&input) {
                    return input.clone();
                }
                let mut name = input.as_os_str().to_os_string();
                name.push(".");
                name.push(format.extension());
                PathBuf::from(name)
            });

            let source = open_input(&input)?;
            write_output(&input, &output, |output| {
                if let Some(threads) = threads {
                    let block_size = usize::from(block_size_kib.unwrap_or(128)) * 1024;
                    return parallel::compress(
                        source,
                        output,
                        level,
                        usize::from(threads),
                        block_size,
                    );
                }
                format.compress(source, output, level)
            })
        }
        Command::Decompress {
            input,
            output,
            max_output_bytes,
        } => {
            let (format, source) = open_compressed(&input)?;
            let output = match output {
                Some(path) => path,
                None if is_stdio(&input) => input.clone(),
                None if input
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(format.extension())) =>
                {
                    input.with_extension("")
                }
                None => anyhow::bail!(
                    "specify --output when the input path has no .{} extension",
                    format.extension()
                ),
            };

            write_output(&input, &output, |output| {
                codec::copy_decoded(source, output, max_output_bytes)
            })
        }
        Command::Verify {
            input,
            max_output_bytes,
        } => {
            let (_, source) = open_compressed(&input)?;
            codec::copy_decoded(source, io::sink(), max_output_bytes)
                .with_context(|| format!("could not verify {}", input.display()))
        }
    }
}

fn is_stdio(path: &Path) -> bool {
    path.as_os_str() == "-"
}

fn open_input(input_path: &Path) -> Result<Box<dyn BufRead>> {
    if is_stdio(input_path) {
        return Ok(Box::new(io::stdin().lock()));
    }
    let file = File::open(input_path)
        .with_context(|| format!("could not open input {}", input_path.display()))?;
    Ok(Box::new(BufReader::new(file)))
}

fn open_compressed(input_path: &Path) -> Result<(Format, Box<dyn Read>)> {
    // A stream consisting entirely of shared skippable frames has no codec-specific payload.
    let metadata_only_format = if input_path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(Format::Lz4.extension()))
    {
        Format::Lz4
    } else {
        Format::Zstd
    };
    codec::open_decoder(open_input(input_path)?, metadata_only_format).with_context(|| {
        format!(
            "could not open the compressed stream {}",
            input_path.display()
        )
    })
}

fn write_output(
    input_path: &Path,
    output_path: &Path,
    transform: impl FnOnce(&mut dyn Write) -> Result<()>,
) -> Result<()> {
    if is_stdio(output_path) {
        let mut output = BufWriter::new(io::stdout().lock());
        transform(&mut output)
            .with_context(|| format!("could not process {}", input_path.display()))?;
        output.flush().context("could not write stdout")?;
        return Ok(());
    }

    let directory = output_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temp = NamedTempFile::new_in(directory).with_context(|| {
        format!(
            "could not create a temporary file in {}",
            directory.display()
        )
    })?;

    {
        let mut output = BufWriter::new(temp.as_file_mut());
        transform(&mut output)
            .with_context(|| format!("could not process {}", input_path.display()))?;
        output
            .flush()
            .with_context(|| format!("could not write output {}", output_path.display()))?;
    }

    // Publish the destination only after the entire stream has been processed.
    temp.persist_noclobber(output_path)
        .with_context(|| format!("could not create output {}", output_path.display()))?;
    println!("{}", output_path.display());
    Ok(())
}
