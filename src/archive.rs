use std::collections::{HashMap, hash_map};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions, ReadDir};
use std::io::{self, BufRead, BufReader, BufWriter, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use clap::ValueEnum;
use file_id::FileId;
use tar::{Archive, Builder, Entry, EntryType, Header};

use crate::codec::{self, Format};
use crate::{is_stdio, output_parent};

mod zip_archive;

const TAR_BLOCK: usize = 512;
const MAX_TAR_METADATA: u64 = 64 * 1024;
const EXTRACT_BUFFER_SIZE: usize = 64 * 1024;

#[derive(Clone, Copy, ValueEnum)]
pub enum PackFormat {
    Tar,
    Zip,
    Gzip,
    Zstd,
    Lz4,
    Xz,
}

impl PackFormat {
    pub fn from_output(path: &Path) -> Self {
        let ext = path.extension().and_then(|ext| ext.to_str());
        match ext.map(str::to_ascii_lowercase).as_deref() {
            Some("tar") => Self::Tar,
            Some("zip") => Self::Zip,
            Some("zst" | "tzst") => Self::Zstd,
            Some("lz4") => Self::Lz4,
            Some("xz" | "txz") => Self::Xz,
            _ => Self::Gzip,
        }
    }

    fn codec(self) -> Option<Format> {
        match self {
            Self::Tar | Self::Zip => None,
            Self::Gzip => Some(Format::Gzip),
            Self::Zstd => Some(Format::Zstd),
            Self::Lz4 => Some(Format::Lz4),
            Self::Xz => Some(Format::Xz),
        }
    }
}

pub fn pack(
    source: &Path,
    output: &mut dyn Write,
    temporary_path: Option<&Path>,
    format: PackFormat,
    level: Option<u32>,
) -> Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    ensure!(
        metadata.is_dir() && !is_link(&metadata),
        "archive source must be a directory"
    );
    let root = source.canonicalize()?;
    let excluded = temporary_path.map(Path::canonicalize).transpose()?;
    let entries = SourceEntries::new(&root, excluded.as_deref())?;
    if matches!(format, PackFormat::Zip) {
        zip_archive::write_zip(entries, output, level)
    } else if let Some(codec) = format.codec() {
        let level = codec.compression_level(level)?;
        codec.encode(output, level, |writer| write_tar(entries, writer))
    } else {
        ensure!(level.is_none(), "--level requires a compressed archive");
        write_tar(entries, output)
    }
}

struct SourceEntries<'a> {
    root: &'a Path,
    excluded: Option<&'a Path>,
    directories: Vec<ReadDir>,
}

struct SourceEntry {
    name: String,
    path: PathBuf,
    metadata: fs::Metadata,
}

impl<'a> SourceEntries<'a> {
    fn new(root: &'a Path, excluded: Option<&'a Path>) -> io::Result<Self> {
        Ok(Self {
            root,
            excluded,
            directories: vec![fs::read_dir(root)?],
        })
    }

    fn next_entry(&mut self) -> Result<Option<SourceEntry>> {
        while let Some(directory) = self.directories.last_mut() {
            let Some(entry) = directory.next() else {
                self.directories.pop();
                continue;
            };
            let entry = entry?;
            let path = entry.path();
            if self.excluded.is_some_and(|excluded| excluded == path) {
                continue;
            }
            let metadata = entry.metadata()?;
            ensure!(
                !is_link(&metadata) && (metadata.is_file() || metadata.is_dir()),
                "unsupported source entry {}",
                path.display()
            );
            let relative = path.strip_prefix(self.root)?;
            let mut name = String::new();
            for component in relative.components() {
                let part = component
                    .as_os_str()
                    .to_str()
                    .context("source path is not UTF-8")?;
                validate_component(part)?;
                if !name.is_empty() {
                    name.push('/');
                }
                name.push_str(part);
            }
            ensure!(
                name.len() < MAX_TAR_METADATA as usize,
                "archive path is too long"
            );
            if metadata.is_dir() {
                self.directories.push(fs::read_dir(&path)?);
            }
            return Ok(Some(SourceEntry {
                name,
                path,
                metadata,
            }));
        }
        Ok(None)
    }
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn write_tar(mut entries: SourceEntries<'_>, output: &mut dyn Write) -> Result<()> {
    let mut tar = Builder::new(output);
    while let Some(entry) = entries.next_entry()? {
        let mut header = Header::new_gnu();
        header.set_metadata(&entry.metadata);
        if entry.metadata.is_dir() {
            header.set_entry_type(EntryType::Directory);
            header.set_size(0);
            tar.append_data(&mut header, &entry.name, io::empty())?;
        } else {
            let file = File::open(&entry.path)
                .with_context(|| format!("could not open {}", entry.path.display()))?;
            header.set_entry_type(EntryType::Regular);
            header.set_size(entry.metadata.len());
            let mut data = file.take(entry.metadata.len());
            tar.append_data(&mut header, &entry.name, &mut data)?;
            ensure!(
                data.limit() == 0,
                "source file shrank while reading {}",
                entry.path.display()
            );
        }
    }
    tar.finish().context("could not finish tar archive")
}

pub fn list(input: &Path, output: &mut dyn Write, limit: Option<u64>) -> Result<()> {
    read_archive(input, limit, |name, directory, size, data| {
        if directory {
            writeln!(output, "dir\t{size}\t{name}")?;
        } else {
            consume_entry(data, size, &mut io::sink())?;
            writeln!(output, "file\t{size}\t{name}")?;
        }
        Ok(())
    })
}

pub fn extract(input: &Path, destination: &Path, limit: Option<u64>) -> Result<()> {
    stage_tree(destination, |root| {
        let mut directories = ExtractionDirectories {
            root,
            last: PathBuf::new(),
            names: HashMap::new(),
        };
        read_archive(input, limit, |name, directory, size, data| {
            write_entry(&mut directories, name, directory, size, data)
        })
    })
}

fn stage_tree(destination: &Path, extract: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    ensure!(
        destination.file_name().is_some(),
        "invalid extraction destination"
    );
    let parent = output_parent(destination);
    let mut stage = tempfile::Builder::new();
    stage.prefix(".crimpbit-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        stage.permissions(fs::Permissions::from_mode(0o700));
    }
    let stage = stage
        .tempdir_in(parent)
        .with_context(|| format!("could not stage extraction in {}", parent.display()))?;
    let tree = stage.path().join("tree");
    fs::create_dir(&tree)?;
    extract(&tree)?;
    renamore::rename_exclusive(&tree, destination).with_context(|| {
        format!(
            "could not create extraction destination {}",
            destination.display()
        )
    })?;
    Ok(())
}

struct ExtractionDirectories<'a> {
    root: &'a Path,
    last: PathBuf,
    names: HashMap<FileId, Box<OsStr>>,
}

impl ExtractionDirectories<'_> {
    fn ensure(&mut self, directory: &Path) -> Result<()> {
        if directory == self.last {
            return Ok(());
        }

        let mut path = self.root.to_path_buf();
        let mut last_components = self.last.components();
        let mut known_prefix = true;
        for component in directory.components() {
            let name = component.as_os_str();
            path.push(name);
            if known_prefix && last_components.next() == Some(component) {
                continue;
            }
            known_prefix = false;

            match fs::create_dir(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let metadata = path.symlink_metadata()?;
                    ensure!(
                        metadata.is_dir() && !is_link(&metadata),
                        "archive directory conflicts with an existing entry"
                    );
                }
                Err(error) => return Err(error.into()),
            }

            // The filesystem supplies the identity, including any case or normalization aliases.
            // The parent has already been checked, so only this component's spelling is needed.
            let id = file_id::get_file_id(&path).with_context(|| {
                format!("could not identify staging directory {}", path.display())
            })?;
            match self.names.entry(id) {
                hash_map::Entry::Vacant(entry) => {
                    entry.insert(name.into());
                }
                hash_map::Entry::Occupied(entry) => ensure!(
                    entry.get().as_ref() == name,
                    "archive directory names {:?} and {name:?} identify the same directory",
                    entry.get()
                ),
            }
        }

        directory.clone_into(&mut self.last);
        Ok(())
    }
}

fn write_entry(
    directories: &mut ExtractionDirectories<'_>,
    name: &str,
    directory: bool,
    size: u64,
    data: &mut dyn Read,
) -> Result<()> {
    let path = Path::new(name);
    let parent = if directory {
        path
    } else {
        path.parent().context("entry is missing its parent")?
    };
    directories.ensure(parent)?;
    if !directory {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directories.root.join(path))?;
        if size >= EXTRACT_BUFFER_SIZE as u64 {
            let mut writer = BufWriter::with_capacity(EXTRACT_BUFFER_SIZE, file);
            consume_entry(data, size, &mut writer)?;
            writer.flush()?;
        } else {
            consume_entry(data, size, &mut file)?;
        }
    }
    Ok(())
}

fn consume_entry(data: &mut dyn Read, size: u64, output: &mut dyn Write) -> Result<()> {
    let written = io::copy(data, output)?;
    ensure!(
        written == size,
        "archive entry ended at {written} bytes, expected {size}"
    );
    Ok(())
}

fn read_archive(
    path: &Path,
    limit: Option<u64>,
    entry: impl FnMut(&str, bool, u64, &mut dyn Read) -> Result<()>,
) -> Result<()> {
    let mut prefix = [0; 4];
    if is_stdio(path) {
        let mut input = io::stdin().lock();
        input
            .read_exact(&mut prefix)
            .context("could not read archive header")?;
        ensure!(
            !zip_archive::has_zip_header(prefix),
            "ZIP requires a named archive file for access to its central directory"
        );
        return read_tar(prefix, input, limit, entry);
    }
    let file =
        File::open(path).with_context(|| format!("could not open archive {}", path.display()))?;
    let mut input = BufReader::new(file);
    input
        .read_exact(&mut prefix)
        .context("could not read archive header")?;
    if zip_archive::has_zip_header(prefix) {
        input.rewind()?;
        zip_archive::read_zip(input, limit, entry)
    } else {
        read_tar(prefix, input, limit, entry)
    }
}

fn read_tar(
    prefix: [u8; 4],
    input: impl BufRead,
    limit: Option<u64>,
    mut entry: impl FnMut(&str, bool, u64, &mut dyn Read) -> Result<()>,
) -> Result<()> {
    let input = Cursor::new(prefix).chain(input);
    let decoded: Box<dyn Read + '_> = if codec::has_stream_header(prefix) {
        codec::open_decoder(input, Format::Zstd)?.1
    } else {
        Box::new(input)
    };
    let mut tar = Archive::new(codec::limit_decoded(decoded, limit));
    let mut metadata = TarMetadata::default();
    for item in tar.entries()?.raw(true) {
        let mut item = item?;
        let kind = item.header().entry_type();
        if metadata.read_extension(&mut item, kind)? {
            continue;
        }
        ensure!(
            kind.is_file() || kind.is_dir(),
            "unsupported tar entry type {kind:?}"
        );
        metadata.pending = false;
        let size = item.size();
        ensure!(
            metadata.size.take().is_none_or(|pax_size| pax_size == size),
            "PAX entry size disagrees with tar header"
        );
        let name = metadata
            .name
            .take()
            .unwrap_or_else(|| item.path_bytes().into_owned());
        let name = portable_path(&name)?;
        if kind.is_dir() {
            ensure!(size == 0, "directory has unexpected data");
            // POSIX tar tools often include the root "." entry.
            if name.is_empty() {
                continue;
            }
        } else {
            ensure!(!name.is_empty(), "regular file has an empty archive path");
        }
        entry(&name, kind.is_dir(), size, &mut item)
            .with_context(|| format!("could not process archive entry {name}"))?;
    }
    ensure!(!metadata.pending, "tar ends with unattached metadata");
    read_tar_trailer(tar.into_inner())
}

fn read_tar_trailer(mut input: impl Read) -> Result<()> {
    // The tar iterator consumes the first zero block. Require the second
    // and drain any record padding so the outer decoder checks its trailer.
    let mut block = [0; TAR_BLOCK];
    input
        .read_exact(&mut block)
        .context("missing tar end-of-archive blocks")?;
    ensure!(
        block.iter().all(|&byte| byte == 0),
        "unexpected data after tar end marker"
    );
    let mut padding = [0; 8 * 1024];
    let mut remainder = 0;
    loop {
        let n = match input.read(&mut padding) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if n == 0 {
            ensure!(remainder == 0, "incomplete tar record padding");
            return Ok(());
        }
        ensure!(
            padding[..n].iter().all(|&byte| byte == 0),
            "unexpected data after tar end marker"
        );
        remainder = (remainder + n) % TAR_BLOCK;
    }
}

#[derive(Default)]
struct TarMetadata {
    pending: bool,
    name: Option<Vec<u8>>,
    size: Option<u64>,
}

impl TarMetadata {
    fn read_extension<R: Read>(
        &mut self,
        item: &mut Entry<'_, R>,
        kind: EntryType,
    ) -> Result<bool> {
        let long_name = kind.is_gnu_longname();
        let local = kind.is_pax_local_extensions();
        let global = kind.is_pax_global_extensions();
        if !(long_name || local || global) {
            return Ok(false);
        }
        ensure!(
            item.size() <= MAX_TAR_METADATA,
            "tar metadata exceeds the 64 KiB limit"
        );
        self.pending |= local || long_name;
        if long_name {
            let mut name = Vec::new();
            item.read_to_end(&mut name)?;
            ensure!(name.last() == Some(&0), "GNU long path lacks a terminator");
            name.pop();
            self.set_name(&name)?;
        } else if let Some(extensions) = item.pax_extensions()? {
            for extension in extensions {
                let extension = extension?;
                let key = extension.key()?;
                ensure!(
                    !key.contains("sparse"),
                    "sparse tar entries are unsupported"
                );
                match key {
                    "path" => {
                        ensure!(local, "global PAX paths are unsupported");
                        self.set_name(extension.value_bytes())?;
                    }
                    "size" => {
                        ensure!(local, "global PAX sizes are unsupported");
                        ensure!(self.size.is_none(), "duplicate PAX size");
                        self.size = Some(extension.value()?.parse()?);
                    }
                    _ => {}
                }
            }
        }
        Ok(true)
    }

    fn set_name(&mut self, name: &[u8]) -> Result<()> {
        ensure!(self.name.is_none(), "duplicate tar entry path metadata");
        self.name = Some(name.to_vec());
        Ok(())
    }
}

fn portable_path(raw: &[u8]) -> Result<String> {
    let name = std::str::from_utf8(raw).context("archive path is not UTF-8")?;
    ensure!(!name.starts_with('/'), "archive path is absolute");
    let mut result = String::new();
    for part in name.split('/').filter(|part| !matches!(*part, "" | ".")) {
        validate_component(part)?;
        if !result.is_empty() {
            result.push('/');
        }
        result.push_str(part);
    }
    Ok(result)
}

fn validate_component(part: &str) -> Result<()> {
    ensure!(
        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && !part
                .chars()
                .any(|ch| ch.is_control() || r#"\:<>"/|?*"#.contains(ch)),
        "invalid archive path component {part:?}"
    );
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ');
    let stem = stem.to_ascii_uppercase();
    let numbered_device = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2"
                    | "3"
                    | "4"
                    | "5"
                    | "6"
                    | "7"
                    | "8"
                    | "9"
                    | "\u{b9}"
                    | "\u{b2}"
                    | "\u{b3}"
            )
        });
    if numbered_device
        || matches!(
            stem.as_str(),
            "CON" | "CONIN$" | "CONOUT$" | "PRN" | "AUX" | "NUL"
        )
    {
        bail!("reserved archive path component {part:?}");
    }
    Ok(())
}
