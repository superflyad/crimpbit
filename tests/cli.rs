use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};

use flate2::bufread::GzDecoder;

// Independent gzip fixtures generated with Python's standard library.
const FIRST_MEMBER: &[u8] = b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x02\xff\x4b\xcb\x2c\x2a\x2e\x51\
    \xc8\x4d\xcd\x4d\x4a\x2d\xe2\x02\x00\xa7\xf4\x85\x0a\x0d\x00\x00\x00";
const SECOND_MEMBER: &[u8] = b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x02\xff\x2b\x4e\x4d\xce\xcf\x4b\
    \x51\xc8\x4d\xcd\x4d\x4a\x2d\xe2\x02\x00\x36\x18\x4b\x0e\x0e\x00\x00\x00";

// Independent Zstandard fixtures generated with Python's standard library and checksums enabled.
const FIRST_FRAME: &[u8] =
    b"\x28\xb5\x2f\xfd\x24\x11\x89\x00\x00first zstd frame\n\x91\x63\x4d\xb1";
const SECOND_FRAME: &[u8] =
    b"\x28\xb5\x2f\xfd\x24\x12\x91\x00\x00second zstd frame\n\xf9\xf6\xf8\xe7";
const EMPTY_FRAME: &[u8] = b"\x28\xb5\x2f\xfd\x24\x00\x01\x00\x00\x99\xe9\xd8\x51";
// Checksummed test streams from the native LZ4 1.12.0 and XZ 5.8.5 CLIs.
const LZ4_FRAME: &[u8] = b"\x04\x22\x4d\x18\x64\x40\xa7\x10\x00\x00\x80first LZ4 frame\n\
    \x00\x00\x00\x00\x8b\x7f\x14\x0d";
const XZ_STREAM: &[u8] = b"\xfd\x37\x7a\x58\x5a\x00\x00\x04\xe6\xd6\xb4\x46\x02\x00\x21\x01\
    \x0c\x00\x00\x00\x8f\x98\x41\x9c\x01\x00\x0carchive test\n\x00\x00\x00\x00\x14\xd9\x9c\
    \x36\x28\x2d\xab\x5b\x00\x01\x25\x0d\x71\x19\xc4\xb6\x1f\xb6\xf3\x7d\x01\x00\x00\x00\
    \x00\x04\x59\x5a";
const SKIPPABLE: &[u8] = b"\x50\x2a\x4d\x18\x03\x00\x00\x00tag";

fn run(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_crimpbit"))
        .current_dir(directory)
        .args(arguments)
        .output()
        .expect("could not run crimpbit")
}

fn run_with_stdin(directory: &Path, arguments: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_crimpbit"))
        .current_dir(directory)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("could not run crimpbit");
    let mut stdin = child.stdin.take().unwrap();
    std::thread::scope(|scope| {
        let write = scope.spawn(move || stdin.write_all(input));
        let output = child.wait_with_output().unwrap();
        if let Err(error) = write.join().unwrap() {
            assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        }
        output
    })
}

fn assert_success(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn round_trips_a_binary_file_and_keeps_the_source() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let original = [0, 1, 127, 128, 255].repeat(32_768);
    fs::write(directory.join("source file.bin"), &original).unwrap();

    assert_success(run(directory, &["compress", "source file.bin"]));
    assert_success(run(
        directory,
        &[
            "decompress",
            "source file.bin.gz",
            "--output",
            "restored.bin",
        ],
    ));

    assert_eq!(fs::read(directory.join("restored.bin")).unwrap(), original);
    assert_eq!(
        fs::read(directory.join("source file.bin")).unwrap(),
        original
    );
}

#[test]
fn decompresses_multiple_members_from_another_gzip_tool() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    fs::write(
        directory.join("combined.GZ"),
        [FIRST_MEMBER, SECOND_MEMBER].concat(),
    )
    .unwrap();

    assert_success(run(directory, &["decompress", "combined.GZ"]));

    assert_eq!(
        fs::read(directory.join("combined")).unwrap(),
        b"first member\nsecond member\n"
    );
}

#[test]
fn zstandard_round_trip_uses_a_checksummed_frame_and_guesses_the_format_from_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let original = b"compressed by Crimpbit\n".repeat(32_768);
    fs::write(directory.join("source"), &original).unwrap();
    assert_success(run(directory, &["compress", "source", "--format", "zstd"]));

    let encoded = fs::read(directory.join("source.zst")).unwrap();
    assert_eq!(&encoded[..4], b"\x28\xb5\x2f\xfd");
    assert_ne!(encoded[4] & 4, 0, "expected a Zstandard frame checksum");
    fs::rename(
        directory.join("source.zst"),
        directory.join("misleading.gz"),
    )
    .unwrap();
    let missing_destination = run(directory, &["decompress", "misleading.gz"]);
    assert!(!missing_destination.status.success());
    assert!(String::from_utf8_lossy(&missing_destination.stderr).contains(".zst extension"));
    assert_success(run(
        directory,
        &["decompress", "misleading.gz", "-o", "restored"],
    ));
    assert_eq!(fs::read(directory.join("restored")).unwrap(), original);
}

#[test]
fn supports_concatenated_zstandard_frames_with_skippable_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let frames = [SKIPPABLE, FIRST_FRAME, SKIPPABLE, SECOND_FRAME].concat();
    fs::write(directory.join("combined.ZST"), &frames).unwrap();
    assert_success(run(directory, &["decompress", "combined.ZST"]));
    let original = b"first zstd frame\nsecond zstd frame\n";
    assert_eq!(fs::read(directory.join("combined")).unwrap(), original);

    let limit = original.len().saturating_sub(1).to_string();
    let overflow = run(
        directory,
        &[
            "decompress",
            "combined.ZST",
            "-o",
            "limited",
            "--max-output-bytes",
            &limit,
        ],
    );
    assert!(!overflow.status.success());
    assert!(String::from_utf8_lossy(&overflow.stderr).contains("decompressed output exceeds"));
    assert!(!directory.join("limited").exists());
}

#[test]
fn lz4_handles_shared_metadata_empty_blocks_and_multiple_frames() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let empty_block = b"\x00\x00\x00\x80";
    let frames = [
        SKIPPABLE,
        &LZ4_FRAME[..7],
        empty_block,
        &LZ4_FRAME[7..],
        SKIPPABLE,
        LZ4_FRAME,
    ]
    .concat();
    fs::write(directory.join("combined.LZ4"), &frames).unwrap();
    assert_success(run(directory, &["decompress", "combined.LZ4"]));
    assert_eq!(
        fs::read(directory.join("combined")).unwrap(),
        b"first LZ4 frame\nfirst LZ4 frame\n"
    );
    fs::write(
        directory.join("cut.lz4"),
        [&LZ4_FRAME[..7], empty_block].concat(),
    )
    .unwrap();
    assert!(!run(directory, &["decompress", "cut.lz4"]).status.success());
    assert!(!directory.join("cut").exists());

    fs::write(directory.join("metadata.lz4"), SKIPPABLE).unwrap();
    assert_success(run(directory, &["decompress", "metadata.lz4"]));
    assert!(fs::read(directory.join("metadata")).unwrap().is_empty());
}

#[test]
fn xz_handles_stream_padding_and_applies_one_budget_across_streams() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let padded = [XZ_STREAM, &[0; 4], XZ_STREAM, &[0; 4]].concat();
    fs::write(directory.join("archive.xz"), &padded).unwrap();
    assert_success(run(
        directory,
        &["decompress", "archive.xz", "--max-output-bytes", "26"],
    ));
    assert_eq!(
        fs::read(directory.join("archive")).unwrap(),
        b"archive test\narchive test\n"
    );
    let limited = run(
        directory,
        &[
            "decompress",
            "archive.xz",
            "-o",
            "limited",
            "--max-output-bytes",
            "25",
        ],
    );
    assert!(!limited.status.success());
    assert!(String::from_utf8_lossy(&limited.stderr).contains("decompressed output exceeds"));
    assert!(!directory.join("limited").exists());
}

#[test]
fn xz_rejects_an_advertised_dictionary_above_the_memory_limit() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let mut frame = XZ_STREAM.to_vec();
    frame[16] = 32; // A 256 MiB LZMA2 dictionary in this fixture's block header.
    let block_crc = crc32fast::hash(&frame[12..20]).to_le_bytes();
    frame[20..24].copy_from_slice(&block_crc);
    fs::write(directory.join("wide.xz"), frame).unwrap();

    let output = run(directory, &["decompress", "wide.xz"]);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .to_lowercase()
            .contains("memory limit")
    );
    assert_eq!(fs::read_dir(directory).unwrap().count(), 1);
}

#[test]
fn decoded_byte_limit_is_exact_and_still_checks_integrity_in_both_formats() {
    for (filename, encoded, expected) in [
        ("source.gz", FIRST_MEMBER, b"first member\n".as_slice()),
        ("source.zst", FIRST_FRAME, b"first zstd frame\n".as_slice()),
        ("empty.zst", EMPTY_FRAME, b"".as_slice()),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let directory = temp.path();
        fs::write(directory.join(filename), encoded).unwrap();
        let limit = expected.len().to_string();
        assert_success(run(
            directory,
            &[
                "decompress",
                filename,
                "-o",
                "exact",
                "--max-output-bytes",
                &limit,
            ],
        ));
        assert_eq!(fs::read(directory.join("exact")).unwrap(), expected);

        let mut corrupt = encoded.to_vec();
        let checksum_byte = if filename.ends_with(".gz") { 8 } else { 1 };
        let position = corrupt.len() - checksum_byte;
        corrupt[position] ^= 1;
        fs::write(directory.join(filename), corrupt).unwrap();
        let failure = run(
            directory,
            &[
                "decompress",
                filename,
                "-o",
                "corrupt",
                "--max-output-bytes",
                &limit,
            ],
        );
        assert!(!failure.status.success());
        assert!(!directory.join("corrupt").exists());
        assert_eq!(fs::read_dir(directory).unwrap().count(), 2);
    }
}

#[test]
fn rejects_zstandard_windows_above_the_decoder_limit() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    // An empty final block in a frame that advertises a 256 MiB window.
    let frame = b"\x28\xb5\x2f\xfd\x00\x90\x01\x00\x00";
    fs::write(directory.join("wide.zst"), frame).unwrap();

    let output = run(directory, &["decompress", "wide.zst"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("too much memory"));
    assert_eq!(fs::read_dir(directory).unwrap().count(), 1);
}

#[test]
fn rejects_gzip_only_worker_settings_for_zstandard() {
    let directory = tempfile::tempdir().unwrap();
    let output = run(
        directory.path(),
        &["compress", "missing", "--format", "zstd", "--threads", "2"],
    );
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("--threads is available only with gzip")
    );
}

#[test]
fn compresses_and_decompresses_binary_pipes_without_status_text() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let original = (0..=255_u8).collect::<Vec<_>>().repeat(2048);
    fs::write(directory.join("source"), &original).unwrap();
    for format in ["gzip", "zstd", "lz4", "xz"] {
        let piped = run_with_stdin(directory, &["compress", "-", "--format", format], &original);
        let named = run(
            directory,
            &["compress", "source", "--format", format, "-o", "-"],
        );
        assert!(piped.status.success(), "{:?}", piped.stderr);
        assert!(named.status.success(), "{:?}", named.stderr);

        for stream in [piped.stdout, named.stdout] {
            let restored = run_with_stdin(directory, &["decompress", "-"], &stream);
            assert!(restored.status.success(), "{:?}", restored.stderr);
            assert_eq!(restored.stdout, original);
        }
    }
    assert_eq!(fs::read_dir(directory).unwrap().count(), 1);
}

#[test]
fn verifies_files_and_stdin_without_creating_output() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    for (encoded, length) in [
        (FIRST_MEMBER, "13"),
        (FIRST_FRAME, "17"),
        (LZ4_FRAME, "16"),
        (XZ_STREAM, "13"),
    ] {
        fs::write(directory.join("payload.stream"), encoded).unwrap();
        for verified in [
            run(
                directory,
                &["verify", "payload.stream", "--max-output-bytes", length],
            ),
            run_with_stdin(
                directory,
                &["verify", "-", "--max-output-bytes", length],
                encoded,
            ),
        ] {
            assert!(verified.status.success(), "{:?}", verified.stderr);
            assert!(verified.stdout.is_empty());
        }
        let truncated = run_with_stdin(directory, &["verify", "-"], &encoded[..encoded.len() - 1]);
        assert!(!truncated.status.success());
        assert!(truncated.stdout.is_empty());
        let over_limit = run_with_stdin(
            directory,
            &["verify", "-", "--max-output-bytes", "0"],
            encoded,
        );
        assert!(!over_limit.status.success());
        assert!(
            String::from_utf8_lossy(&over_limit.stderr).contains("decompressed output exceeds")
        );
    }
    assert_eq!(fs::read_dir(directory).unwrap().count(), 1);
}

#[test]
fn pipe_failures_report_errors_and_respect_the_output_budget() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let original = b"validated prefix\n".repeat(32_768);
    for format in ["gzip", "zstd", "lz4", "xz"] {
        let encoded = run_with_stdin(directory, &["compress", "-", "--format", format], &original);
        assert!(encoded.status.success(), "{:?}", encoded.stderr);
        let cap = 65_536;
        let limited = run_with_stdin(
            directory,
            &["decompress", "-", "--max-output-bytes", &cap.to_string()],
            &encoded.stdout,
        );
        assert!(!limited.status.success());
        assert!(limited.stdout.len() <= cap);
        assert!(original.starts_with(&limited.stdout));
        assert!(String::from_utf8_lossy(&limited.stderr).contains("decompressed output exceeds"));

        let mut corrupt = encoded.stdout;
        let checksum_byte = if format == "gzip" { 8 } else { 1 };
        let checksum_position = corrupt.len() - checksum_byte;
        corrupt[checksum_position] ^= 1;
        let partial = run_with_stdin(directory, &["decompress", "-"], &corrupt);
        assert!(!partial.status.success());
        assert!(!partial.stdout.is_empty());
        assert!(original.starts_with(&partial.stdout));
        let failed_file = run_with_stdin(directory, &["decompress", "-", "-o", "failed"], &corrupt);
        assert!(!failed_file.status.success());
        assert_eq!(fs::read_dir(directory).unwrap().count(), 0);
    }
}

#[test]
fn refuses_to_replace_an_existing_destination() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    fs::write(directory.join("source.gz"), FIRST_MEMBER).unwrap();
    fs::write(directory.join("existing"), b"keep this").unwrap();

    for command in ["compress", "decompress"] {
        let output = run(directory, &[command, "source.gz", "-o", "existing"]);
        assert!(!output.status.success());
        assert_eq!(fs::read(directory.join("existing")).unwrap(), b"keep this");
    }
}

#[test]
fn removes_temporary_output_after_a_gzip_checksum_error() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let mut corrupt = FIRST_MEMBER.to_vec();
    let checksum_offset = corrupt.len() - 8;
    corrupt[checksum_offset] ^= 1;
    fs::write(directory.join("corrupt.gz"), corrupt).unwrap();

    let output = run(directory, &["decompress", "corrupt.gz"]);

    assert!(!output.status.success());
    assert!(!directory.join("corrupt").exists());
    assert_eq!(fs::read_dir(directory).unwrap().count(), 1);
}

#[test]
fn parallel_chunks_form_one_gzip_member_at_block_boundaries() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let block_size = 32 * 1024;
    let mut state = 0x863d_0421_u32;
    let history: Vec<u8> = (0..block_size)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect();
    // Each repeated 16 KiB region is within the history window across chunk boundaries.
    let input = [history.as_slice(), &history[block_size / 2..].repeat(8)].concat();
    for (size, level) in [
        (0, "6"),
        (block_size - 1, "0"),
        (block_size, "6"),
        (block_size + 1, "9"),
        (input.len() - 1, "6"),
    ] {
        let original = &input[..size];
        fs::write(directory.join("source"), original).unwrap();
        assert_success(run(
            directory,
            &[
                "compress",
                "source",
                "--threads",
                "3",
                "--block-size-kib",
                "32",
                "--level",
                level,
            ],
        ));

        let gzip = fs::read(directory.join("source.gz")).unwrap();
        let mut decoder = GzDecoder::new(gzip.as_slice());
        let mut restored = Vec::new();
        decoder.read_to_end(&mut restored).unwrap();
        assert_eq!(restored, original);
        assert!(
            decoder.into_inner().is_empty(),
            "found bytes after the first gzip member"
        );
        if size == input.len() - 1 {
            assert!(
                gzip.len() < block_size + 2048,
                "cross-chunk history was lost"
            );
        }
        fs::remove_file(directory.join("source.gz")).unwrap();
    }
}

#[test]
fn tar_directory_workflows_round_trip_every_codec_and_skip_live_output() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let source = directory.join("source");
    let long = "long-name-".repeat(12);
    let nested = format!("nested/{long}");
    let name = format!("{nested}/café.bin");
    let data = [0, 1, 128, 255].repeat(8192);
    fs::create_dir_all(source.join(&nested)).unwrap();
    fs::create_dir(source.join("empty")).unwrap();
    fs::write(source.join(&name), &data).unwrap();

    for suffix in ["tar", "tar.gz", "tar.zst", "tar.lz4", "tar.xz"] {
        let output = format!("source/archive.{suffix}");
        assert_success(run(directory, &["pack", "source", "-o", &output]));
        let listing = run(directory, &["list", &output]);
        assert!(listing.status.success(), "{:?}", listing.stderr);
        let listing = String::from_utf8(listing.stdout).unwrap();
        assert!(
            listing
                .lines()
                .any(|line| line == format!("file\t32768\t{name}"))
        );
        assert!(listing.lines().any(|line| line == "dir\t0\tempty"));
        assert_eq!(listing.lines().count(), 4, "{listing}");

        let archive = fs::read(directory.join(&output)).unwrap();
        assert_success(run_with_stdin(
            directory,
            &["extract", "-", "-o", "restored"],
            &archive,
        ));
        assert_eq!(
            fs::read(directory.join("restored").join(&name)).unwrap(),
            data
        );
        assert_eq!(
            fs::read_dir(directory.join("restored/empty"))
                .unwrap()
                .count(),
            0
        );
        fs::remove_dir_all(directory.join("restored")).unwrap();
        fs::remove_file(directory.join(&output)).unwrap();
    }
}

#[test]
fn tar_byte_budget_and_late_checks_precede_directory_publication() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    fs::create_dir(directory.join("source")).unwrap();
    fs::write(directory.join("source/hello"), b"archive test").unwrap();

    let raw = run(directory, &["pack", "source", "-o", "-", "--format", "tar"]);
    assert!(raw.status.success(), "{:?}", raw.stderr);
    assert_eq!(raw.stdout.len(), 2048);
    let short = (raw.stdout.len() - 1).to_string();
    let exact = raw.stdout.len().to_string();

    for format in ["gzip", "zstd", "lz4", "xz"] {
        let archive = run(
            directory,
            &["pack", "source", "-o", "-", "--format", format],
        );
        assert!(archive.status.success(), "{:?}", archive.stderr);
        let archive = archive.stdout;
        assert_success(run_with_stdin(
            directory,
            &[
                "extract",
                "-",
                "-o",
                "restored",
                "--max-output-bytes",
                &exact,
            ],
            &archive,
        ));
        assert_eq!(
            fs::read(directory.join("restored/hello")).unwrap(),
            b"archive test"
        );

        let existing = run_with_stdin(directory, &["extract", "-", "-o", "restored"], &archive);
        assert!(!existing.status.success());
        assert_eq!(
            fs::read(directory.join("restored/hello")).unwrap(),
            b"archive test"
        );
        fs::remove_dir_all(directory.join("restored")).unwrap();

        let limited = run_with_stdin(
            directory,
            &[
                "extract",
                "-",
                "-o",
                "restored",
                "--max-output-bytes",
                &short,
            ],
            &archive,
        );
        assert!(!limited.status.success());
        assert!(String::from_utf8_lossy(&limited.stderr).contains("exceeds the 2047-byte limit"));
        let truncated = &archive[..archive.len() - 1];
        assert!(
            !run_with_stdin(directory, &["extract", "-", "-o", "restored"], truncated)
                .status
                .success()
        );
        assert!(!directory.join("restored").exists());
    }

    let truncated = &raw.stdout[..raw.stdout.len() - 512];
    assert!(
        !run_with_stdin(directory, &["extract", "-", "-o", "restored"], truncated)
            .status
            .success()
    );
    let mut trailing = raw.stdout;
    trailing.extend([1; 512]);
    assert!(
        !run_with_stdin(directory, &["extract", "-", "-o", "restored"], &trailing)
            .status
            .success()
    );
    assert_eq!(fs::read_dir(directory).unwrap().count(), 1);
}

#[test]
fn tar_rejects_unsafe_paths_and_conflicting_entries_without_leaving_a_tree() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();

    for paths in [
        vec!["../outside"],
        vec!["/absolute"],
        vec!["drive:relative"],
        vec![r"back\slash"],
        vec!["parent/NUL.txt"],
        vec!["same", "./same"],
        vec!["same", "same/child"],
    ] {
        let mut tar = tar::Builder::new(Vec::new());
        for path in paths {
            let mut header = tar::Header::new_gnu();
            header.as_mut_bytes()[..path.len()].copy_from_slice(path.as_bytes());
            header.set_entry_type(tar::EntryType::Regular);
            header.set_size(0);
            header.set_cksum();
            tar.append(&header, io::empty()).unwrap();
        }
        let bytes = tar.into_inner().unwrap();
        let result = run_with_stdin(directory, &["extract", "-", "-o", "restored"], &bytes);
        assert!(!result.status.success());
        assert_eq!(fs::read_dir(directory).unwrap().count(), 0);
    }

    let mut tar = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Symlink);
    header.set_size(0);
    tar.append_link(&mut header, "link", "../outside").unwrap();
    assert!(
        !run_with_stdin(
            directory,
            &["extract", "-", "-o", "restored"],
            &tar.into_inner().unwrap()
        )
        .status
        .success()
    );
    assert_eq!(fs::read_dir(directory).unwrap().count(), 0);
}

#[test]
fn zip_workflow_checks_payload_budget_and_crc_before_publishing() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let source = directory.join("source");
    fs::create_dir_all(source.join("empty")).unwrap();
    fs::write(source.join("café.txt"), b"ZIP payload to validate").unwrap();
    fs::write(source.join("another"), b"123").unwrap();
    fs::write(source.join("blank"), []).unwrap();

    let archive = "source/archive.zip";
    assert_success(run(
        directory,
        &["pack", "source", "-o", archive, "--level", "0"],
    ));
    let listing = run(directory, &["list", archive]);
    assert!(listing.status.success(), "{:?}", listing.stderr);
    let listing = String::from_utf8(listing.stdout).unwrap();
    assert!(listing.lines().any(|line| line == "file\t23\tcafé.txt"));
    assert_eq!(listing.lines().count(), 4, "{listing}");
    assert_success(run(
        directory,
        &[
            "extract",
            archive,
            "-o",
            "restored",
            "--max-output-bytes",
            "26",
        ],
    ));
    assert!(directory.join("restored/empty").is_dir());
    assert_eq!(
        fs::read(directory.join("restored/café.txt")).unwrap(),
        b"ZIP payload to validate"
    );

    for (output, budget) in [("restored", "26"), ("too-small", "25")] {
        assert!(
            !run(
                directory,
                &[
                    "extract",
                    archive,
                    "-o",
                    output,
                    "--max-output-bytes",
                    budget
                ]
            )
            .status
            .success()
        );
    }
    assert!(!directory.join("too-small").exists());
    assert_eq!(
        fs::read(directory.join("restored/another")).unwrap(),
        b"123"
    );

    let mut data = fs::read(directory.join(archive)).unwrap();
    let piped = run_with_stdin(directory, &["list", "-"], &data);
    assert!(!piped.status.success());
    assert!(String::from_utf8_lossy(&piped.stderr).contains("ZIP requires a named archive file"));
    let payload = b"ZIP payload to validate";
    let offset = data
        .windows(payload.len())
        .position(|bytes| bytes == payload)
        .unwrap();
    data[offset] ^= 1;
    fs::write(directory.join("corrupt.zip"), data).unwrap();
    assert!(!run(directory, &["list", "corrupt.zip"]).status.success());
    assert!(
        !run(directory, &["extract", "corrupt.zip", "-o", "corrupt"])
            .status
            .success()
    );
    assert!(!directory.join("corrupt").exists());
    assert_eq!(fs::read_dir(directory).unwrap().count(), 3);
}

#[test]
fn zip_rejects_unsupported_entries_and_accepts_an_empty_archive() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    fs::create_dir(directory.join("empty-source")).unwrap();
    assert_success(run(directory, &["pack", "empty-source", "-o", "empty.zip"]));
    assert!(run(directory, &["list", "empty.zip"]).stdout.is_empty());
    assert_success(run(
        directory,
        &[
            "extract",
            "empty.zip",
            "-o",
            "restored",
            "--max-output-bytes",
            "0",
        ],
    ));
    assert_eq!(fs::read_dir(directory.join("restored")).unwrap().count(), 0);

    let file = fs::File::create(directory.join("link.zip")).unwrap();
    let mut archive = zip::ZipWriter::new(file);
    archive
        .add_symlink(
            "some-link",
            "../other",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    archive.finish().unwrap();
    assert!(
        !run(directory, &["extract", "link.zip", "-o", "unsupported"])
            .status
            .success()
    );
    assert!(!directory.join("unsupported").exists());
}

#[test]
fn competing_archive_extractions_publish_exactly_one_complete_tree() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    for source in ["first", "second"] {
        let path = directory.join(source);
        fs::create_dir(&path).unwrap();
        fs::write(path.join(format!("{source}.txt")), source).unwrap();
        fs::write(path.join("shared.txt"), source.repeat(8192)).unwrap();
        assert_success(run(
            directory,
            &["pack", source, "-o", &format!("{source}.tar.gz")],
        ));
    }

    let (first_won, second_won) = std::thread::scope(|scope| {
        let first = scope.spawn(|| run(directory, &["extract", "first.tar.gz", "-o", "restored"]));
        let second =
            scope.spawn(|| run(directory, &["extract", "second.tar.gz", "-o", "restored"]));
        (
            first.join().unwrap().status.success(),
            second.join().unwrap().status.success(),
        )
    });
    assert_ne!(first_won, second_won);
    let (winner, loser) = if first_won {
        ("first", "second")
    } else {
        ("second", "first")
    };
    let restored = directory.join("restored");
    assert_eq!(
        fs::read(restored.join(format!("{winner}.txt"))).unwrap(),
        winner.as_bytes()
    );
    assert_eq!(
        fs::read(restored.join("shared.txt")).unwrap(),
        winner.repeat(8192).as_bytes()
    );
    assert!(!restored.join(format!("{loser}.txt")).exists());
    assert_eq!(fs::read_dir(directory).unwrap().count(), 5);
}

#[test]
fn archive_extraction_revisits_directories_and_flushes_file_writes() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path();
    let large = b"buffered file data\n".repeat(8192);
    let entries = [
        ("nested/branch/first", large.as_slice()),
        ("other/middle", b"middle".as_slice()),
        ("nested/branch/last", b"last".as_slice()),
    ];

    let mut tar = tar::Builder::new(Vec::new());
    let file = fs::File::create(directory.join("ordered.zip")).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    for (name, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        tar.append_data(&mut header, name, data).unwrap();

        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    fs::write(directory.join("ordered.tar"), tar.into_inner().unwrap()).unwrap();
    zip.finish().unwrap();

    for archive in ["ordered.tar", "ordered.zip"] {
        assert_success(run(directory, &["extract", archive, "-o", "restored"]));
        let restored = directory.join("restored");
        for (name, data) in entries {
            assert_eq!(fs::read(restored.join(name)).unwrap(), data);
        }
        fs::remove_dir_all(restored).unwrap();
    }
}

#[test]
fn archive_extraction_preserves_distinct_directories_or_rejects_filesystem_aliases() {
    let temp = tempfile::tempdir().unwrap();
    for (index, (first, second)) in [("Photos", "photos"), ("Café", "Cafe\u{301}")]
        .into_iter()
        .enumerate()
    {
        let work = temp.path().join(index.to_string());
        let probe = work.join("probe");
        fs::create_dir_all(probe.join(first)).unwrap();
        let aliases = probe.join(second).is_dir();

        let entries = [
            (format!("{first}/summer/one.txt"), b"summer".as_slice()),
            ("other/entry.txt".to_owned(), b"other".as_slice()),
            (format!("{second}/winter/two.txt"), b"winter".as_slice()),
        ];
        let mut tar = tar::Builder::new(Vec::new());
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in &entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            tar.append_data(&mut header, name, *data).unwrap();
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        fs::write(work.join("archive.tar"), tar.into_inner().unwrap()).unwrap();
        fs::write(work.join("archive.zip"), zip.finish().unwrap().into_inner()).unwrap();

        for (archive, target) in [
            ("archive.tar", "restored-tar"),
            ("archive.zip", "restored-zip"),
        ] {
            let output = run(&work, &["extract", archive, "-o", target]);
            let destination = work.join(target);
            if aliases {
                assert!(!output.status.success());
                assert!(
                    String::from_utf8_lossy(&output.stderr)
                        .contains("collides with an existing staging entry")
                );
                assert!(!destination.exists());
            } else {
                assert_success(output);
                for (name, data) in &entries {
                    assert_eq!(fs::read(destination.join(name)).unwrap(), *data);
                }
            }
            assert!(fs::read_dir(&work).unwrap().all(|entry| {
                !entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".crimpbit-")
            }));
        }
    }
}
