use std::fs;
use std::path::Path;
use std::process::{Command, Output};

// Independent gzip fixtures generated with Python's standard library.
const FIRST_MEMBER: &[u8] = b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x02\xff\x4b\xcb\x2c\x2a\x2e\x51\
    \xc8\x4d\xcd\x4d\x4a\x2d\xe2\x02\x00\xa7\xf4\x85\x0a\x0d\x00\x00\x00";
const SECOND_MEMBER: &[u8] = b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x02\xff\x2b\x4e\x4d\xce\xcf\x4b\
    \x51\xc8\x4d\xcd\x4d\x4a\x2d\xe2\x02\x00\x36\x18\x4b\x0e\x0e\x00\x00\x00";

fn run(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_crimpbit"))
        .current_dir(directory)
        .args(arguments)
        .output()
        .expect("could not run crimpbit")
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
