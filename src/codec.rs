use std::io::{self, BufRead, Cursor, Read, Write};

use anyhow::{Context, Result, bail, ensure};
use clap::ValueEnum;
use flate2::Compression;
use flate2::bufread::MultiGzDecoder;
use flate2::write::GzEncoder;
use liblzma::stream::{CONCATENATED, Check, Stream};
use lz4::{BlockSize, ContentChecksum, EncoderBuilder};

use crate::lz4_stream::Decoder as Lz4Decoder;

const XZ_DECODE_MEMORY: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Gzip,
    Zstd,
    Lz4,
    Xz,
}

impl Format {
    fn detect(header: [u8; 4]) -> Result<Self> {
        match header {
            [0x1f, 0x8b, ..] => Ok(Self::Gzip),
            [0x28, 0xb5, 0x2f, 0xfd] => Ok(Self::Zstd),
            [0x04, 0x22, 0x4d, 0x18] => Ok(Self::Lz4),
            [0xfd, b'7', b'z', b'X'] => Ok(Self::Xz),
            _ => bail!("input format is unrecognized (supported: gzip, Zstandard, LZ4, XZ)"),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Gzip => "gz",
            Self::Zstd => "zst",
            Self::Lz4 => "lz4",
            Self::Xz => "xz",
        }
    }

    pub fn compression_level(self, requested: Option<u32>) -> Result<u32> {
        let (name, default, minimum, maximum) = match self {
            Self::Gzip => ("gzip", 6, 0, 9),
            Self::Zstd => ("Zstandard", 3, 1, 19),
            Self::Lz4 => {
                ensure!(requested.unwrap_or(1) == 1, "LZ4 supports the fast level 1");
                return Ok(1);
            }
            Self::Xz => ("XZ", 6, 0, 9),
        };
        let level = requested.unwrap_or(default);
        ensure!(
            (minimum..=maximum).contains(&level),
            "{name} compression level must be between {minimum} and {maximum}"
        );
        Ok(level)
    }

    pub fn compress(self, mut input: impl Read, output: impl Write, level: u32) -> Result<()> {
        self.encode(output, level, |encoder| {
            io::copy(&mut input, encoder).context("could not compress input")?;
            Ok(())
        })
    }

    pub fn encode(
        self,
        output: impl Write,
        level: u32,
        write: impl FnOnce(&mut dyn Write) -> Result<()>,
    ) -> Result<()> {
        match self {
            Self::Gzip => {
                let mut encoder = GzEncoder::new(output, Compression::new(level));
                write(&mut encoder)?;
                encoder.finish().context("could not finish gzip stream")?;
            }
            Self::Zstd => {
                let mut encoder = zstd::stream::write::Encoder::new(output, level as i32)
                    .context("could not start Zstandard encoder")?;
                encoder.include_checksum(true)?;
                write(&mut encoder)?;
                encoder
                    .finish()
                    .context("could not finish Zstandard stream")?;
            }
            Self::Lz4 => {
                let mut encoder = EncoderBuilder::new()
                    .block_size(BlockSize::Max256KB)
                    .checksum(ContentChecksum::ChecksumEnabled)
                    .build(output)
                    .context("could not start LZ4 encoder")?;
                write(&mut encoder)?;
                encoder.finish().1.context("could not finish LZ4 stream")?;
            }
            Self::Xz => {
                let stream = Stream::new_easy_encoder(level, Check::Crc64)
                    .context("could not start XZ encoder")?;
                let mut encoder = liblzma::write::XzEncoder::new_stream(output, stream);
                write(&mut encoder)?;
                encoder.finish().context("could not finish XZ stream")?;
            }
        }
        Ok(())
    }

    fn decoder<'a>(self, input: impl BufRead + 'a) -> Result<Box<dyn Read + 'a>> {
        match self {
            Self::Gzip => Ok(Box::new(MultiGzDecoder::new(input))),
            Self::Zstd => {
                let mut decoder = zstd::stream::read::Decoder::with_buffer(input)
                    .context("could not start Zstandard decoder")?;
                // Match libzstd's default streaming decoder limit (128 MiB).
                decoder.window_log_max(27)?;
                Ok(Box::new(decoder))
            }
            Self::Lz4 => Ok(Box::new(Lz4Decoder::new(input)?)),
            Self::Xz => {
                let stream = Stream::new_stream_decoder(XZ_DECODE_MEMORY, CONCATENATED)
                    .context("could not start XZ decoder")?;
                Ok(Box::new(liblzma::bufread::XzDecoder::new_stream(
                    input, stream,
                )))
            }
        }
    }
}

pub fn has_stream_header(header: [u8; 4]) -> bool {
    is_skippable(header) || Format::detect(header).is_ok()
}

fn is_skippable(header: [u8; 4]) -> bool {
    matches!(header, [0x50..=0x5f, 0x2a, 0x4d, 0x18])
}

pub fn open_decoder<'a>(
    mut input: impl BufRead + 'a,
    metadata_only_format: Format,
) -> Result<(Format, Box<dyn Read + 'a>)> {
    let mut skipped_metadata = false;
    while !input.fill_buf()?.is_empty() {
        let mut header = [0; 4];
        input
            .read_exact(&mut header)
            .context("could not read a stream header")?;
        if is_skippable(header) {
            // Zstandard and LZ4 share this metadata header. Find the first data frame.
            let mut length = [0; 4];
            input.read_exact(&mut length)?;
            skip_metadata(&mut input, u32::from_le_bytes(length))?;
            skipped_metadata = true;
            continue;
        }
        let format = Format::detect(header)?;
        ensure!(
            !skipped_metadata || matches!(format, Format::Zstd | Format::Lz4),
            "skippable metadata must precede a Zstandard or LZ4 frame"
        );
        return Ok((format, format.decoder(Cursor::new(header).chain(input))?));
    }
    if skipped_metadata {
        return Ok((metadata_only_format, Box::new(io::empty())));
    }
    bail!("input contains no compressed stream")
}

fn skip_metadata(input: &mut impl Read, length: u32) -> io::Result<()> {
    let length = u64::from(length);
    if io::copy(&mut input.take(length), &mut io::sink())? != length {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "truncated skippable frame",
        ));
    }
    Ok(())
}

pub fn copy_decoded(decoded: impl Read, mut output: impl Write, limit: Option<u64>) -> Result<()> {
    io::copy(&mut limit_decoded(decoded, limit), &mut output)?;
    Ok(())
}

pub fn limit_decoded(input: impl Read, limit: Option<u64>) -> impl Read {
    DecodedLimit {
        input,
        budget: limit.map(|limit| (limit, limit)),
    }
}

struct DecodedLimit<R> {
    input: R,
    budget: Option<(u64, u64)>,
}

impl<R: Read> Read for DecodedLimit<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some((limit, remaining)) = &mut self.budget else {
            return self.input.read(buf);
        };
        if buf.is_empty() {
            return Ok(0);
        }
        if *remaining == 0 {
            // Distinguish exact length from overflow and check the stream trailer.
            return match self.input.read(&mut [0])? {
                0 => Ok(0),
                _ => Err(io::Error::other(format!(
                    "decompressed output exceeds the {limit}-byte limit"
                ))),
            };
        }
        let len = usize::try_from(*remaining)
            .unwrap_or(usize::MAX)
            .min(buf.len());
        let n = self.input.read(&mut buf[..len])?;
        *remaining -= n as u64;
        Ok(n)
    }
}
