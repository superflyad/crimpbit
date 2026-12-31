use std::fs::File;
use std::io::{BufReader, BufWriter, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use tempfile::NamedTempFile;

use crate::codec::Format;

mod codec;
mod parallel;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Compress a file to gzip or Zstandard.
    Compress {
        /// File to compress.
        input: PathBuf,
        /// Destination path. Defaults to the input path with the format extension appended.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Output format.
        #[arg(long, value_enum, default_value = "gzip")]
        format: Format,
        /// Compression level. Gzip 0–9 (default 6), Zstandard 1–19 (default 3).
        #[arg(short, long)]
        level: Option<u32>,
        /// Enable experimental parallel gzip with this many workers.
        #[arg(short = 'p', long, value_parser = clap::value_parser!(u16).range(1..=32))]
        threads: Option<u16>,
        /// Parallel chunk size in KiB, from 32 to 4096 (default 128).
        #[arg(long, requires = "threads", value_parser = clap::value_parser!(u16).range(32..=4096))]
        block_size_kib: Option<u16>,
    },
    /// Decompress a gzip or Zstandard file, detected by its header.
    Decompress {
        /// File to decompress.
        input: PathBuf,
        /// Destination path. Defaults to the input path with its matching extension removed.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Fail if decoding would exceed this many bytes. Zero allows an empty output.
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
            let mut source = open_input(&input)?;
            let mut header = [0; 4];
            source.read_exact(&mut header).with_context(|| {
                format!(
                    "could not read a gzip or Zstandard header from {}",
                    input.display()
                )
            })?;
            let format = Format::detect(header)
                .with_context(|| format!("could not identify {}", input.display()))?;
            let output = match output {
                Some(path) => path,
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
                let source = Cursor::new(header).chain(source);
                format.decompress(source, output, max_output_bytes)
            })
        }
    }
}

fn open_input(input_path: &Path) -> Result<BufReader<File>> {
    File::open(input_path)
        .map(BufReader::new)
        .with_context(|| format!("could not open input {}", input_path.display()))
}

fn write_output(
    input_path: &Path,
    output_path: &Path,
    transform: impl FnOnce(&mut BufWriter<&mut File>) -> Result<()>,
) -> Result<()> {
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
