use std::fs::File;
use std::io::{self, Read, Seek, Write};

use anyhow::{Context, Result, ensure};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZIP64_BYTES_THR, ZipArchive, ZipWriter};

use super::{SourceEntries, consume_entry, portable_path};
use crate::codec;

pub(super) fn has_zip_header(prefix: [u8; 4]) -> bool {
    matches!(
        prefix,
        [b'P', b'K', 3, 4] | [b'P', b'K', 5, 6] | [b'P', b'K', 6, 6]
    )
}

pub(super) fn write_zip(
    mut entries: SourceEntries<'_>,
    output: &mut dyn Write,
    level: Option<u32>,
) -> Result<()> {
    let level = level.unwrap_or(6);
    ensure!(level <= 9, "ZIP compression level must be between 0 and 9");
    let files = if level == 0 {
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
    } else {
        SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(i64::from(level)))
    };

    let mut zip = ZipWriter::new_stream(output);
    while let Some(entry) = entries.next_entry()? {
        if entry.metadata.is_dir() {
            zip.add_directory(entry.name, SimpleFileOptions::default())?;
        } else {
            let size = entry.metadata.len();
            // Deflate can add framing overhead even when the input is incompressible.
            let large = size.saturating_add(size / 100).saturating_add(4096) >= ZIP64_BYTES_THR;
            zip.start_file(&entry.name, files.large_file(large))?;
            let file = File::open(&entry.path)
                .with_context(|| format!("could not open {}", entry.path.display()))?;
            consume_entry(&mut file.take(size), size, &mut zip)
                .with_context(|| format!("could not archive {}", entry.path.display()))?;
        }
    }
    zip.finish().context("could not finish ZIP archive")?;
    Ok(())
}

pub(super) fn read_zip(
    input: impl Read + Seek,
    limit: Option<u64>,
    mut entry: impl FnMut(&str, bool, u64, &mut dyn Read) -> Result<()>,
) -> Result<()> {
    let mut zip = ZipArchive::new(input).context("could not read ZIP central directory")?;
    zip.validate_header_consistency()
        .context("could not validate ZIP file headers")?;
    let mut decoded_bytes = 0_u64;
    for index in 0..zip.len() {
        let mut file = zip.by_index(index)?;
        let name = portable_path(file.name()?.as_bytes())?;
        let directory = file.is_dir();
        let size = file.size();
        let mode = file.unix_mode().unwrap_or(0) & 0o170000;
        ensure!(
            mode == 0 || mode == if directory { 0o040000 } else { 0o100000 },
            "unsupported ZIP entry type for {name}"
        );
        ensure!(
            directory || !name.is_empty(),
            "regular file has an empty archive path"
        );
        ensure!(!directory || size == 0, "directory has unexpected data");
        if let Some(limit) = limit {
            decoded_bytes = decoded_bytes
                .checked_add(size)
                .filter(|&total| total <= limit)
                .with_context(|| format!("decompressed output exceeds the {limit}-byte limit"))?;
        }

        // Enforce the declared size while decoding and read through EOF to check CRC.
        let mut decoded = codec::limit_decoded(&mut file, Some(size));
        if directory {
            consume_entry(&mut decoded, 0, &mut io::sink())?;
            if name.is_empty() {
                continue;
            }
        }
        entry(&name, directory, size, &mut decoded)
            .with_context(|| format!("could not process archive entry {name}"))?;
    }
    Ok(())
}
