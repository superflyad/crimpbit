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
- Validate entry paths before writing. Interpret archive paths component by component and reject entries that can escape the staging directory or resolve to filesystem devices. Keep links and special files out of the first extraction contract. Detect file and directory conflicts through exclusive creation inside the stage.
- Put a private staging directory beside the final destination so publication need not cross filesystems. Use a rename that fails atomically when the destination already exists. The current stable Rust toolchain has no stable directory no-replace API. The `renamore` wrapper exposes the required operation on Linux, macOS, and Windows. Test directory moves and collisions before adopting it. [Rust API status](https://doc.rust-lang.org/std/fs/fn.rename_noreplace.html), [renamore platform behavior](https://docs.rs/renamore/0.3.2/renamore/fn.rename_exclusive.html)
- Count decoded archive bytes against the selected budget, including headers and padding. Finish reading the compression stream after parsing the tar end marker so checksum or frame errors can prevent publication. Report the practical disk requirements of a staged extraction separately from the codec's memory use.

A local Windows probe of `renamore 0.3.2` moved a staged tree with a nested file into a new destination. An attempted move onto an existing directory returned `AlreadyExists` and preserved both trees. The next check belongs in the archive integration tests on each supported platform.

## Evidence to collect

1. Cross-test archive contents and names in both directions with independent tar tools. Include files, empty directories, UTF-8 names, large entries, and nested trees.
2. Test path and type validation, duplicate destinations, write failures, late corruption, and exact decoded-byte limits. Check that existing destinations and files outside the staging tree are preserved.
3. Test no-clobber directory publication on each supported platform. Measure archive size, pack and extract time, and resource use for representative directory workloads.
4. Compare ZIP against established ZIP tools on the same cases. Its existing central directory and per-entry checksums need their own validation, along with a decision about seekable input.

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
