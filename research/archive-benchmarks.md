# Directory archive benchmarks

The archive commands use standard containers over existing codecs. These measurements test the file workflow around them, including input traversal, tar or ZIP framing, and writing a newly extracted directory. The original comparison uses Crimpbit source commit `f98a466`, built in release mode with Rust 1.101.0, and the operating system's libarchive `bsdtar`.

## Method

- The mixed-content tree contains five Silesia files drawn from text, XML, an executable distribution, office data, and medical imagery. The small-file tree divides the HDFS and Spark Loghub samples into four-line chunks. The first tree emphasizes codec work and the second emphasizes per-entry I/O and compression history. Use the [corpus download record](experiments.md#scope-and-reproducibility) for the data sources.
- The harness runs one warmup and three retained trials for each tool, format, and workload. A fixed seed shuffles the order within each round. It records file-to-file wall-clock time, archive size, and each command's peak working set or maximum resident set size. It verifies the restored file names, directory names, and SHA-256 content hashes for every sample. The warmup additionally extracts each tool's output with the other tool.
- The settings are gzip 6, Zstandard 3, LZ4 fast level 1, XZ 6, and Deflate ZIP 6. Libarchive writes PAX tar and Crimpbit writes GNU tar. Paths, metadata records, block settings, and enumeration order can differ. Timing includes the product's usual output handling. The libarchive extraction target is created before timing, while Crimpbit's time includes staging and exclusive directory publication.
- The Windows run uses an Intel Core i7-11700K, Windows 11 build 26300, and inbox libarchive 3.8.9. Ubuntu 24.04.5 runs under WSL2 on the same machine, with source and working files on the guest ext4 filesystem, libarchive 3.7.2, and Linux kernel 6.6.87.2. Windows working set and Linux maximum RSS are recorded within each platform. The two environments use different filesystem and library builds.
- The Windows inbox libarchive delegates LZ4 to an external executable. Its pack invocation stalled with upstream LZ4 1.12.0, so the inbox-tool timing series omits LZ4. A separate Windows trial used MSYS2's native UCRT libarchive 3.8.12 package with LZ4 1.12.0 linked and measured both trees. [MSYS2 libarchive package](https://packages.msys2.org/packages/mingw-w64-ucrt-x86_64-libarchive)

```sh
cargo build --release --locked
python research/experiments/archive_benchmark.py --crimpbit path/to/crimpbit \
  --bsdtar path/to/bsdtar --silesia path/to/silesia --loghub path/to/loghub \
  --output path/to/archive-results.json
```

The harness defaults to five formats on Windows and six elsewhere. Use `--formats` to select a subset that your libarchive build supports. Select `--reference-tar-format gnutar` to compare GNU tar headers on both sides.

## Release verification on macOS

The [macOS release evidence workflow](../.github/workflows/macos-evidence.yml) runs on Apple Silicon and Intel runners when the validation branch is pushed. It uses Rust 1.101.0 and native builds of libarchive, GNU gzip, LZ4, XZ, and Zstandard. Apple Silicon uses Homebrew. Intel uses pinned conda-forge packages because the initial Intel run spent its time budget compiling the latest Homebrew build dependencies. Each platform runs the formatting, lint, test, and release build checks, then runs 25 independent archive interoperability cases and five upstream pipeline profiles. The benchmark covers both directory workloads and all six archive formats, with bidirectional cross-extraction.

The [release evidence driver](experiments/release_evidence.py) downloads the three pinned corpus inputs or verifies them in the supplied cache. The workflow retains the Rust test log, toolchain and revision metadata, interoperability results, and full archive samples. Before upload, it checks the source revision and runner architecture, ties both measurements to the same executable fingerprint, and requires all fixtures, interoperability outcomes, and retained samples. The [evidence checker](experiments/check_release_evidence.py) also reads downloaded result directories. Each archive measurement requires a process memory reading on macOS. BSD time reports the maximum resident set size in bytes. [Homebrew libarchive](https://formulae.brew.sh/formula/libarchive), [conda-forge libarchive](https://anaconda.org/conda-forge/libarchive), [Apple time source](https://github.com/apple-oss-distributions/shell_cmds/blob/main/time/time.c)

## Results

Pairs are Crimpbit / bsdtar. The mixed-content tree contains 81,384,638 bytes in 5 files and 5 directories. The small-log tree contains 484,116 bytes in 1,000 files and 18 directories. The raw data include the source-tree digest, binary fingerprint, tool versions, and all retained samples.

### Windows

| Workload | Format | Output bytes | Pack ms | Extract ms | Peak pack MiB | Peak extract MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| mixed-content | Tar | 81,391,616 / 81,403,392 | 170 / 122 | 171 / 95 | 5.7 / 6.5 | 5.8 / 6.6 |
| mixed-content | Tar+gzip | 32,821,848 / 32,782,792 | 3,169 / 2,199 | 425 / 209 | 5.9 / 6.7 | 5.9 / 6.6 |
| mixed-content | Tar+Zstd | 31,917,942 / 31,916,861 | 556 / 481 | 298 / 191 | 8.8 / 9.9 | 7.8 / 8.6 |
| mixed-content | Tar+XZ | 23,706,052 / 23,699,660 | 25,553 / 24,203 | 1,051 / 991 | 98.4 / 99.5 | 13.4 / 14.1 |
| mixed-content | ZIP | 32,822,501 / 32,779,924 | 2,596 / 2,545 | 337 / 217 | 6.0 / 6.7 | 6.0 / 6.7 |
| small-log-files | Tar | 1,288,192 / 2,332,160 | 137 / 214 | 653 / 501 | 5.7 / 6.5 | 5.8 / 6.6 |
| small-log-files | Tar+gzip | 90,279 / 113,430 | 147 / 238 | 700 / 503 | 5.9 / 6.5 | 5.9 / 6.6 |
| small-log-files | Tar+Zstd | 87,431 / 101,536 | 133 / 209 | 660 / 508 | 7.5 / 9.1 | 6.7 / 8.4 |
| small-log-files | Tar+XZ | 68,364 / 80,380 | 274 / 496 | 631 / 516 | 25.9 / 35.7 | 6.6 / 8.4 |
| small-log-files | ZIP | 364,854 / 425,735 | 152 / 299 | 656 / 514 | 6.2 / 6.6 | 6.0 / 6.7 |

Windows Crimpbit packing was 36–49% faster on the small-log tree at the displayed defaults. Libarchive extracted both trees faster in every measured Windows comparison. On mixed content it also packed faster across these formats. Crimpbit used a lower peak working set in every measured Windows pair. These times describe the whole command paths, which have different extraction and metadata policies. [Windows raw measurements](experiments/archive-windows.json)

The raw small-log tar archives differ by about 1 MiB. A structural probe showed that Windows libarchive emitted a PAX header with access, change, and modification timestamps for both a sample root and file. Crimpbit used GNU tar headers, and libarchive's GNU tar writer emitted no PAX timestamp headers. ZIP also had metadata differences. Python reported 24 more extra-field bytes in the libarchive ZIP central-directory entry for the same sample file. That entry included Unix owner and extended timestamp records. Archive size reflects these decisions alongside codec settings.

### Windows control with GNU tar on both sides

The control ran the same small-log tree and changed libarchive's container writer from PAX to GNU tar. Reproduce it by adding `--reference-tar-format gnutar --workloads small-log-files --formats tar gzip zstd xz`.

| Workload | Format | Output bytes | Pack ms | Extract ms | Peak pack MiB | Peak extract MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| small-log-files | Tar | 1,288,192 / 1,288,704 | 132 / 214 | 633 / 505 | 5.8 / 6.5 | 5.8 / 6.6 |
| small-log-files | Tar+gzip | 90,271 / 92,573 | 143 / 228 | 612 / 507 | 5.9 / 6.5 | 5.9 / 6.6 |
| small-log-files | Tar+Zstd | 87,374 / 88,256 | 133 / 212 | 652 / 515 | 7.6 / 8.1 | 6.7 / 7.5 |
| small-log-files | Tar+XZ | 68,320 / 68,648 | 281 / 439 | 643 / 541 | 25.9 / 26.5 | 6.6 / 7.4 |

Raw tar size differed by one 512-byte header in this control. The gzip size gap fell from about 20% to about 2.5%. Crimpbit still packed these four cases 36–38% faster and libarchive still extracted each faster. The timestamp metadata explains much of the original size difference, while the small-tree packing time advantage persisted with both writers using GNU tar. Exact byte totals can vary with source timestamps and access order. [Windows GNU tar control samples](experiments/archive-windows-gnu-control.json)

### Windows LZ4 with a linked libarchive build

| Workload | Format | Output bytes | Pack ms | Extract ms | Peak pack MiB | Peak extract MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| mixed-content | Tar+LZ4 | 46,821,936 / 46,677,130 | 177 / 217 | 201 / 110 | 5.9 / 20.7 | 6.0 / 16.5 |
| small-log-files | Tar+LZ4 | 147,649 / 183,973 | 123 / 270 | 590 / 548 | 6.0 / 10.7 | 5.8 / 10.9 |

Crimpbit packed the mixed-content tree in 177 ms with a 5.9 MiB peak working set. The linked libarchive build took 217 ms and 20.7 MiB. Its extraction was faster on both trees. The libarchive and Crimpbit packers use different LZ4 frame and block settings, so these are comparisons of the archive tools as configured. [Windows LZ4 raw measurements](experiments/archive-windows-lz4.json)


### Ubuntu under WSL2

| Workload | Format | Output bytes | Pack ms | Extract ms | Peak pack MiB | Peak extract MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| mixed-content | Tar | 81,391,616 / 81,403,392 | 35 / 35 | 39 / 32 | 3.1 / 6.5 | 3.4 / 6.5 |
| mixed-content | Tar+gzip | 32,824,785 / 32,794,951 | 2,489 / 2,114 | 210 / 236 | 3.6 / 6.9 | 3.5 / 6.8 |
| mixed-content | Tar+Zstd | 31,912,269 / 32,057,997 | 331 / 335 | 106 / 87 | 6.9 / 9.8 | 6.0 / 9.0 |
| mixed-content | Tar+LZ4 | 46,819,942 / 46,838,063 | 144 / 144 | 79 / 75 | 4.1 / 15.8 | 4.0 / 14.0 |
| mixed-content | Tar+XZ | 23,703,800 / 23,691,632 | 20,393 / 22,954 | 657 / 1,017 | 96.5 / 99.4 | 11.5 / 14.4 |
| mixed-content | ZIP | 32,822,501 / 32,792,928 | 2,443 / 2,125 | 205 / 238 | 3.8 / 6.5 | 3.4 / 6.5 |
| small-log-files | Tar | 1,288,192 / 2,332,160 | 7 / 16 | 19 / 25 | 3.2 / 6.6 | 3.4 / 6.5 |
| small-log-files | Tar+gzip | 92,985 / 116,334 | 15 / 24 | 19 / 25 | 3.6 / 6.9 | 3.5 / 6.8 |
| small-log-files | Tar+Zstd | 92,376 / 105,758 | 9 / 28 | 21 / 24 | 5.5 / 9.4 | 4.9 / 8.9 |
| small-log-files | Tar+LZ4 | 154,822 / 184,851 | 12 / 24 | 21 / 28 | 3.8 / 8.4 | 3.9 / 8.6 |
| small-log-files | Tar+XZ | 70,392 / 80,360 | 153 / 241 | 30 / 31 | 23.9 / 35.6 | 4.6 / 8.6 |
| small-log-files | ZIP | 364,854 / 433,887 | 23 / 23 | 28 / 33 | 4.1 / 6.6 | 3.5 / 6.5 |

The source-tree digests matched Windows for both workloads. On mixed content, tar+LZ4 packed in 144 ms in both tools at the displayed precision. Crimpbit used 4.1 MiB peak RSS for the pack, versus libarchive's 15.8 MiB. Libarchive unpacked that archive in 75 ms and Crimpbit in 79 ms. Mixed-content extraction was faster in Crimpbit for gzip, XZ, and ZIP. Crimpbit extracted every small-log archive faster in this environment. [Linux under WSL2 raw measurements](experiments/archive-linux-wsl.json)

## Extraction changes measured on Windows

The earlier comparison identified Windows extraction as an area to improve. The follow-up held archive bytes fixed and shuffled four Crimpbit builds in every round. The baseline was `a68fbd3`. The first variant buffered each file writer at 64 KiB and explicitly flushed it. The second reused the last staging directory already created. The fourth build combined both changes, as implemented by `96f8ae0`. Each row shows the median of five retained trials after a warmup. The harness verified file contents and directory structure after every extraction. [Raw variant results](experiments/archive-extract-variants-windows.json)

| Workload | Format | Baseline ms | Buffered ms | Directory reuse ms | Both ms |
| --- | --- | ---: | ---: | ---: | ---: |
| mixed-content | tar | 158 | 91 | 158 | 87 |
| mixed-content | zstd | 262 | 188 | 219 | 194 |
| mixed-content | zip | 352 | 260 | 362 | 277 |
| small-log-files | tar | 673 | 671 | 424 | 422 |
| small-log-files | zstd | 648 | 670 | 409 | 400 |
| small-log-files | zip | 678 | 683 | 453 | 456 |

Buffering provided most of the improvement on mixed content. Directory reuse provided most of the gain on the 1,000-file tree. The combined implementation reduced median elapsed time by 21–45% across the six cases. Its median peak working set changed by less than 0.1 MiB. The writer flush and archive validation still precede the exclusive directory rename.

Build the baseline and current revisions in separate checkouts and give their executables distinct names. Pass both to the [extraction benchmark driver](experiments/archive_extract_benchmark.py) with the same `--silesia`, `--loghub`, and `--output` paths used by the archive benchmark. To isolate each change, apply only its corresponding edit from `96f8ae0` to the baseline. The driver records the input archive and binary hashes.

A second run compared `96f8ae0` directly with Windows inbox libarchive on the same two workloads. Pairs are Crimpbit / bsdtar. Each tool extracted its own archives in the timed rounds. The warmup also checked both cross-extraction directions. [Windows follow-up results](experiments/archive-optimized-windows.json)

| Workload | Format | Extract ms | Peak extract MiB |
| --- | --- | ---: | ---: |
| mixed-content | tar | 94 / 97 | 5.8 / 6.6 |
| mixed-content | zstd | 167 / 160 | 7.9 / 8.6 |
| mixed-content | zip | 271 / 205 | 5.9 / 6.7 |
| small-log-files | tar | 395 / 514 | 5.8 / 6.6 |
| small-log-files | zstd | 416 / 529 | 6.7 / 8.4 |
| small-log-files | zip | 462 / 545 | 6.0 / 6.8 |

Crimpbit reduced median extraction time by 15–23% on the small-log tree across all three formats. Mixed-content tar and tar+Zstandard were close, and libarchive retained an advantage on mixed-content ZIP. Crimpbit used less peak process memory in all six comparisons.

### Tuning small-file writes on Linux under WSL2

The initial Linux comparison found that buffering every file added about 4 ms to the small-log raw-tar extraction, even with directory reuse. A second comparison tested `a68fbd3`, `96f8ae0`, and `09af9ec` on identical archives in shuffled order. The last build bypasses the buffer for files smaller than 64 KiB. Each row is the median of nine retained trials. [Initial Linux samples](experiments/archive-extract-linux-wsl.json), [Size-aware Linux samples](experiments/archive-extract-adaptive-linux-wsl.json)

| Workload | Format | Baseline ms | All files buffered ms | Size-aware buffering ms |
| --- | --- | ---: | ---: | ---: |
| mixed-content | tar | 35.2 | 35.8 | 32.8 |
| mixed-content | zstd | 99.9 | 96.4 | 96.2 |
| mixed-content | zip | 205.3 | 206.6 | 206.1 |
| small-log-files | tar | 15.9 | 19.3 | 14.4 |
| small-log-files | zstd | 18.5 | 17.4 | 15.5 |
| small-log-files | zip | 25.5 | 26.8 | 22.1 |

Size-aware buffering reduced the small-log medians by 10–17% compared with the baseline. It improved mixed-content tar and tar+Zstandard by a few milliseconds. Mixed-content ZIP remained within 1 ms of the baseline. The current binary passed 24 Rust tests, 25 independent archive checks, and five codec pipeline profiles on both Windows and Ubuntu under WSL2.

### Size-aware Windows follow-up

The Windows comparison was repeated with `09af9ec` using three retained trials per case. Pairs are Crimpbit / bsdtar. [Current Windows samples](experiments/archive-size-aware-windows.json)

| Workload | Format | Extract ms | Peak extract MiB |
| --- | --- | ---: | ---: |
| mixed-content | tar | 94 / 94 | 5.8 / 6.6 |
| mixed-content | zstd | 163 / 162 | 7.9 / 8.6 |
| mixed-content | zip | 268 / 195 | 6.0 / 6.7 |
| small-log-files | tar | 394 / 511 | 5.8 / 6.6 |
| small-log-files | zstd | 417 / 524 | 6.6 / 8.4 |
| small-log-files | zip | 453 / 550 | 6.0 / 6.7 |

The current build extracted the Windows small-log tree 18–23% faster than libarchive in these three formats. The two mixed-content tar variants ran within 2 ms of libarchive, and libarchive remained faster on mixed-content ZIP.

## Cost of detecting directory aliases

The directory spelling regression exposed a silent merge on Windows. The benchmark compares baseline `8ba1140`, an initial filesystem identity variant `cf7b9e9`, and the exclusive-directory index in `9afd00b`. Each build extracts the same archive bytes. The normal directory workloads are joined by a synthetic raw tar containing 10,000 empty directories, which isolates the overhead of recording directory spellings. All files and directories are checked after each extraction. [Directory validation](archive-design.md#directory-names-on-the-destination-filesystem)

The tests used three retained rounds per case after a warmup. Peak memory is working set on Windows and maximum RSS in Ubuntu under WSL2.

| Platform and build | 10,000-directory tar extraction | Peak memory |
| --- | ---: | ---: |
| Windows, baseline | 2.83 s | 5.78 MiB |
| Windows, identity lookup | 3.58 s | 6.81 MiB |
| Windows, directory index | 2.63 s | 7.27 MiB |
| Ubuntu under WSL2, baseline | 0.90 s | 3.25 MiB |
| Ubuntu under WSL2, directory index | 0.92 s | 3.25 MiB |

The directory index dropped the Windows directory-heavy median from 3.58 seconds with identity lookups to 2.63 seconds. It used about 1.5 MiB more peak working set than the baseline without the collision check. The Ubuntu directory-heavy result changed from 0.90 to 0.92 seconds. The ordinary file workloads varied in both directions, with the largest positive Windows time change at about 16% on mixed-content tar+Zstandard. [Windows samples](experiments/archive-directory-alias-windows.json), [Linux under WSL2 samples](experiments/archive-directory-alias-linux-wsl.json)

Add `--empty-directories 10000 --repeats 3` to the [extraction benchmark](experiments/archive_extract_benchmark.py) to repeat the directory-heavy case.

## Practical choices

- **Fast packing with limited process memory.** Tar+LZ4 was the quickest compressed Crimpbit format for the mixed-content tree in the Linux run. Tar+Zstd reduced that archive by roughly one-third at about 2.3 times the pack time. The Windows and WSL2 comparisons both showed lower Crimpbit peak process memory for each measured pair. Mixed-content tar+LZ4 peak pack memory was roughly one-quarter to one-third of the reference on both platforms.
- **Small artifacts for distribution.** On mixed content, tar+XZ saved roughly 26% over tar+Zstd on both platforms. Crimpbit spent 20–26 seconds packing XZ and 0.33–0.56 seconds packing Zstd, with XZ peak pack memory near 97–98 MiB. This sets a concrete speed and resource cost for choosing the smaller artifact.
- **Groups of short, similar files.** On Windows, Crimpbit tar+gzip produced 90,279 bytes from the log tree and Deflate ZIP produced 364,854 bytes. Both used level 6 Deflate. Tar puts the file data into a single compression stream, while ZIP starts per-entry compression separately and records per-entry metadata. Choose ZIP where individual file indexing or existing ZIP tools matter.
- **Bounded extraction and publication.** One command family applies portable path validation, a decoded-byte budget, and no-clobber directory publication to all supported archives. The compatibility checks and the competing-extraction test establish those behaviors separately from throughput. [Archive validation](archive-design.md)

The Windows and WSL2 measurements use one physical host. The native Apple Silicon and Intel results use GitHub-hosted runners and cover the same two workloads. [Release review](release-review.md#native-macos-evidence)
