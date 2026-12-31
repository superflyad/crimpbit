# Directory archive design

The archive milestone adds a way to group, inspect, and restore directory trees. The tar implementation uses the existing streaming encoders. ZIP provides a central directory and independent entry compression.

## Tar workflow

| Command | Behavior |
| --- | --- |
| `pack DIRECTORY -o OUTPUT --format zstd` | Read regular files and directories into a tar stream and compress it with the selected codec. Use a temporary file for named output. Offer stdout for pipelines. |
| `list ARCHIVE` | Report entry paths, types, and sizes. Parse headers and finish the outer decode so callers can check the exit status. |
| `extract ARCHIVE -o DIRECTORY` | Restore the permitted entries inside a newly created staging directory and publish the tree after validation. A destination collision returns an error. |

Format detection belongs to the compressed stream. The archive layer owns entry paths, file types, and metadata. This keeps one compression and output-budget contract across gzip, Zstandard, LZ4, and XZ. Standard tar readers should be able to list and extract the decompressed archive.

## File handling

- Pack archives with names relative to the source root. Exclude the output and any temporary output from the walk. Decide how each input type is represented. Start with regular files and directories.
- Validate entry paths before writing. Interpret archive paths component by component and reject entries that can escape the staging directory or resolve to filesystem devices. Keep links and special files out of the first extraction contract. Create regular files exclusively. Create staging directories exclusively on first use and reuse only previously recorded archive paths.
- Put a private staging directory beside the final destination so publication need not cross filesystems. Use a rename that fails atomically when the destination already exists. The current stable Rust toolchain has no stable directory no-replace API. The `renamore` wrapper exposes the required operation on Linux, macOS, and Windows. Test directory moves and collisions before adopting it. [Rust API status](https://doc.rust-lang.org/std/fs/fn.rename_noreplace.html), [renamore platform behavior](https://docs.rs/renamore/0.3.2/renamore/fn.rename_exclusive.html)
- Count decoded archive bytes against the selected budget, including headers and padding. Finish reading the compression stream after parsing the tar end marker so checksum or frame errors can prevent publication. Staged extraction needs space for the complete restored tree next to the destination. Its final exclusive rename publishes that tree without copying its file data again.

Extraction buffers writes for regular files of at least 64 KiB and flushes each buffer before publication. Smaller files use direct writes. It reuses the last staging directory path while processing adjacent entries.

The archive integration tests passed on Windows and on ext4 in Ubuntu under WSL2. An attempted publish to an existing directory preserved it. Concurrent attempts to publish to the same destination left a complete tree from one caller.

## Directory names on the destination filesystem

The archive may contain different names that a filesystem treats as equivalent. On Windows NTFS, a tar and a ZIP with separate `Photos` and `photos` subtrees previously extracted into a single directory. Crimpbit now records the archive spelling of each directory it creates. An unrecorded component must create a new directory. If the filesystem instead resolves it to an existing entry, extraction fails before publication. Filesystems that distinguish the names keep the subtrees separate. [Windows case behavior](https://learn.microsoft.com/en-us/windows/wsl/case-sensitivity), [APFS filename behavior](https://developer.apple.com/library/archive/documentation/FileManagement/Conceptual/APFS_Guide/FAQ/FAQ.html)

The directory check covers implicit directories created for file paths as well as explicitly listed directories. The index stores each requested component under its parent and reuses the last verified path for adjacent entries. File data continue to stream. The regression test probes how the staging filesystem handles case variants and Unicode normalization variants, then verifies tar and ZIP behavior and cleanup. It passed on Windows NTFS and on ext4 in Ubuntu under WSL2. A separate Windows probe also verified rejection and cleanup when one archive spelling used another directory's NTFS short name.

## Evidence and remaining checks

1. The archive harness checks both directions against independent tar and ZIP readers, with UTF-8 names, long nested paths, an empty file, and empty directories.
2. The CLI suite exercises malformed paths, unsupported types, conflicting entries, truncated streams, CRC corruption, exact output budgets, and two competing extractions.
3. Windows, Ubuntu under WSL2, and native macOS on Apple Silicon and Intel passed the CLI suite and cross-tool checks. [Release review](release-review.md)
4. The benchmark compares archive size, pack and extract time, and process memory on two directory workloads. It verifies file contents and directory structure after each extraction. [Archive measurements](archive-benchmarks.md)

The intended advantage is consistent handling across codecs and archives. A script should be able to set an extraction budget and rely on the same destination policy regardless of format.


## Tar validation on Windows

The CLI tests cover raw tar and tar with gzip, Zstandard, LZ4, or XZ, including stdout and stdin, an output archive inside the source tree, nested paths longer than a GNU header field, Unicode, empty directories, exact decoded-byte budgets, existing destinations, unsupported links, path validation, conflicting entries, and late or truncated trailers. A stage is removed on failure and there is no destination publication when validation fails.

This command reproduced 20 independent interoperability cases on Windows with Python 3.14.4 and upstream LZ4 1.12.0.

```sh
python research/experiments/archive_checks.py --crimpbit path/to/crimpbit --lz4 path/to/lz4
```

Five cases decoded and extracted Crimpbit archives with the reference tools. Fifteen cases started with Python USTAR, GNU, or PAX archives, used each of the four reference codecs plus raw tar, and checked Crimpbit's listing and extracted tree. The fixture includes long UTF-8 paths, one binary file, an empty file, and an empty directory. The outer codec and the parsed tar structure have separate validity checks.

The implementation accepts file data and directory structure. It excludes links, devices, sparse layouts, and numeric ownership or permission restoration. Recognized tar extension bodies are capped at 64 KiB, and Crimpbit checks both tar end blocks and the outer codec trailer before publication. Raw tar has a header checksum and does not include a payload checksum. Compression or extraction assumes the source tree is stable during packing and requires local filesystem support for exclusive rename during publication.


## ZIP decisions and validation

ZIP is the portable exchange option. Crimpbit writes standard Deflate by default and offers Stored with `--level 0`. It reads those two methods, including the standard data-descriptor layout used by non-seeking writers. Packing can stream to stdout. Listing and extraction use a named file so the decoder can validate the central directory and compare it with local headers before decoding. This choice enables duplicate and overlapping-entry checks. The library holds an index in memory, so ZIP metadata memory grows with entry count and names. File contents are streamed. The ZIP decoded-byte cap counts total file payload bytes. Tar counts the entire decoded container. [PKWARE ZIP format specification](https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT), [zip library reader](https://docs.rs/zip/9.10.1/zip/read/struct.ZipArchive.html)

Crimpbit validates path components and file types before staging writes, verifies each file CRC, and checks that decoded sizes agree with the ZIP index. It rejects encrypted archives and unsupported entry methods. A directory-heavy archive can use filesystem space even when its decoded file payload sum is zero. Named ZIP and tar outputs use the same no-clobber publication policy.

The external harness adds five ZIP cases on Windows with Python 3.14.4. Python read and CRC-tested Crimpbit's Stored and Deflate ZIPs produced on stdout. Crimpbit listed and extracted both methods produced by Python and extracted a file with a forced ZIP64 local header. CLI tests also cover an empty archive, two files sharing a ZIP byte budget, rejection of a symlink entry, a damaged Stored payload, and preservation of an existing extraction destination.

## Members larger than 4 GiB

A Windows run on `09af9ec` packed and restored a 4,294,967,809-byte file through ZIP64 and tar+Zstandard. The fixture contains nonzero markers at the beginning, at 2 GiB, across the 4 GiB boundary, and at the end. Python's ZIP reader and Python tarfile with upstream Zstandard independently recovered the same full-file SHA-256 as Crimpbit. Both exact budgets accepted the file. A one-byte-short budget failed and left the destination and staging paths absent. The fixture is sparse and highly compressible. It exercises size fields, integrity, and publication behavior. [Large-member driver](experiments/archive_large_member.py), [Windows result](experiments/archive-large-member-windows.json)

```sh
python research/experiments/archive_large_member.py --crimpbit path/to/crimpbit \
  --zstd path/to/zstd --output path/to/large-member-results.json
```
