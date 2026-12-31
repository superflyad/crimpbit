use std::io::{self, BufRead, Read, Write};

use anyhow::{Context, Result, bail, ensure};
use clap::ValueEnum;
use flate2::Compression;
use flate2::bufread::MultiGzDecoder;
use flate2::write::GzEncoder;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Gzip,
    Zstd,
}

impl Format {
    pub fn detect(header: [u8; 4]) -> Result<Self> {
        match header {
            [0x1f, 0x8b, ..] => Ok(Self::Gzip),
            [0x28, 0xb5, 0x2f, 0xfd] | [0x50..=0x5f, 0x2a, 0x4d, 0x18] => Ok(Self::Zstd),
            _ => bail!("input is neither a gzip nor a Zstandard stream"),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Gzip => "gz",
            Self::Zstd => "zst",
        }
    }

    pub fn compression_level(self, requested: Option<u32>) -> Result<u32> {
        let (name, default, minimum, maximum) = match self {
            Self::Gzip => ("gzip", 6, 0, 9),
            Self::Zstd => ("Zstandard", 3, 1, 19),
        };
        let level = requested.unwrap_or(default);
        ensure!(
            (minimum..=maximum).contains(&level),
            "{name} compression level must be between {minimum} and {maximum}"
        );
        Ok(level)
    }

    pub fn compress(self, mut input: impl Read, output: impl Write, level: u32) -> Result<()> {
        match self {
            Self::Gzip => {
                let mut encoder = GzEncoder::new(output, Compression::new(level));
                io::copy(&mut input, &mut encoder).context("could not compress gzip data")?;
                encoder.finish().context("could not finish gzip stream")?;
            }
            Self::Zstd => {
                let mut encoder = zstd::stream::write::Encoder::new(output, level as i32)
                    .context("could not start Zstandard encoder")?;
                encoder.include_checksum(true)?;
                io::copy(&mut input, &mut encoder).context("could not compress Zstandard data")?;
                encoder
                    .finish()
                    .context("could not finish Zstandard stream")?;
            }
        }
        Ok(())
    }

    pub fn decompress(
        self,
        input: impl BufRead,
        output: impl Write,
        limit: Option<u64>,
    ) -> Result<()> {
        match self {
            Self::Gzip => copy_decoded(MultiGzDecoder::new(input), output, limit),
            Self::Zstd => {
                let mut decoder = zstd::stream::read::Decoder::with_buffer(input)
                    .context("could not start Zstandard decoder")?;
                // Match libzstd's default streaming decoder limit (128 MiB).
                decoder.window_log_max(27)?;
                copy_decoded(decoder, output, limit)
            }
        }
    }
}

fn copy_decoded(mut decoded: impl Read, mut output: impl Write, limit: Option<u64>) -> Result<()> {
    if let Some(limit) = limit {
        io::copy(&mut decoded.by_ref().take(limit), &mut output)?;
        // A further read distinguishes exact length from overflow and checks the trailer at EOF.
        let excess = io::copy(&mut decoded.take(1), &mut io::sink())?;
        ensure!(
            excess == 0,
            "decompressed output exceeds the {limit}-byte limit"
        );
    } else {
        io::copy(&mut decoded, &mut output)?;
    }
    Ok(())
}
