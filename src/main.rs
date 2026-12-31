use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use flate2::Compression;
use flate2::bufread::MultiGzDecoder;
use flate2::write::GzEncoder;
use tempfile::NamedTempFile;

mod parallel;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Compress a file to gzip format.
    Compress {
        /// File to compress.
        input: PathBuf,
        /// Destination path. Defaults to the input path with .gz appended.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Compression level from 0 (store) to 9 (highest effort).
        #[arg(short, long, default_value_t = 6, value_parser = clap::value_parser!(u32).range(0..=9))]
        level: u32,
        /// Enable experimental parallel gzip with this many workers.
        #[arg(short = 'p', long, value_parser = clap::value_parser!(u16).range(1..=32))]
        threads: Option<u16>,
        /// Parallel chunk size in KiB, from 32 to 4096 (default 128).
        #[arg(long, requires = "threads", value_parser = clap::value_parser!(u16).range(32..=4096))]
        block_size_kib: Option<u16>,
    },
    /// Decompress a gzip file.
    Decompress {
        /// Gzip file to decompress.
        input: PathBuf,
        /// Destination path. Defaults to the input path with .gz removed.
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Compress {
            input,
            output,
            level,
            threads,
            block_size_kib,
        } => {
            let output = output.unwrap_or_else(|| {
                let mut name = input.as_os_str().to_os_string();
                name.push(".gz");
                PathBuf::from(name)
            });

            write_output(&input, &output, |mut input, output| {
                if let Some(threads) = threads {
                    let block_size = usize::from(block_size_kib.unwrap_or(128)) * 1024;
                    return parallel::compress(
                        input,
                        output,
                        level,
                        usize::from(threads),
                        block_size,
                    );
                }
                let mut encoder = GzEncoder::new(output, Compression::new(level));
                io::copy(&mut input, &mut encoder).context("could not compress gzip data")?;
                encoder.finish().context("could not finish gzip stream")?;
                Ok(())
            })
        }
        Command::Decompress { input, output } => {
            let output = match output {
                Some(path) => path,
                None if input
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("gz")) =>
                {
                    input.with_extension("")
                }
                None => anyhow::bail!("specify --output when the input path has no .gz extension"),
            };

            write_output(&input, &output, |input, output| {
                let mut decoder = MultiGzDecoder::new(input);
                io::copy(&mut decoder, output).context("could not decompress gzip data")?;
                Ok(())
            })
        }
    }
}

fn write_output(
    input_path: &Path,
    output_path: &Path,
    transform: impl FnOnce(BufReader<File>, &mut BufWriter<&mut File>) -> Result<()>,
) -> Result<()> {
    let input = File::open(input_path)
        .with_context(|| format!("could not open input {}", input_path.display()))?;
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
        transform(BufReader::new(input), &mut output)
            .with_context(|| format!("could not process {}", input_path.display()))?;
        output
            .flush()
            .with_context(|| format!("could not write output {}", output_path.display()))?;
    }

    // Publish the file only after the entire gzip stream has been processed.
    temp.persist_noclobber(output_path)
        .with_context(|| format!("could not create output {}", output_path.display()))?;
    println!("{}", output_path.display());
    Ok(())
}
