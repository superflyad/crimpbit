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
