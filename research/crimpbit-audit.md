# Crimpbit 0.1.0 research audit

This audit examines commit `2782707` and the Windows release binary produced with its locked dependencies. It distinguishes format requirements, observed behavior, and improvements worth validating.

## Product boundary

Crimpbit's distinctive behavior today is in the CLI. It processes one file, chooses a destination name, streams via buffered I/O, preserves the source, and calls `persist_noclobber` after successful processing and a flush. The active DEFLATE implementation is `miniz_oxide 0.9.1` through `flate2 1.2.0`. Confirm the dependency features with `cargo tree --locked -e features -i miniz_oxide`. Other backends can appear in the lockfile without participating in this build. A description such as “streaming gzip CLI written in Rust” matches the implementation. Claims of a new codec or a comparative lead would require different evidence. [Application source](../src/main.rs), [manifest](../Cargo.toml), [flate2 1.2.0 backend documentation](https://docs.rs/flate2/1.2.0/flate2/#implementation)

The gzip member contains a header, a compressed DEFLATE payload, and a trailer with a CRC-32 and the uncompressed size **modulo \(2^{32}\)**. Concatenated gzip members each have their own trailer. For method 8, the decoder resets compression history between members. The stored size is useful for integrity checks and cannot serve as a global decoded-size limit. Gzip permits optional name, comment, extra fields, and header CRC. The CLI derives output names itself. It does not need to interpret archived filenames as destinations. [RFC 1952, section 2.3](https://www.rfc-editor.org/rfc/rfc1952.html#section-2.3)

## Observed behavior

The research harness compares Crimpbit, GNU gzip 1.14 invoked with `-dc`, and the CPython 3.14.4 `gzip.decompress` API. It verifies that successful decodes return the expected bytes. The fixture set uses small, bounded inputs. This is differential behavior testing rather than a complete conformance suite. [Full fixture outcomes](experiments/windows-baseline.json), [fixture generation and checking](experiments/baseline.py)

| Case | Crimpbit | GNU gzip | CPython |
| --- | --- | --- | --- |
| Valid empty gzip member | Accepts | Accepts | Accepts |
| Zero-byte input with no gzip member | Rejects | Rejects | Returns empty bytes |
| Single member, concatenated members, and valid optional fields including header CRC | Accepts | Accepts | Accepts |
| Incorrect optional header CRC | Rejects | Rejects | Accepts this fixture |
| Unknown compression method | Rejects | Rejects | Rejects |
| Reserved header flag set | Rejects | Rejects | Accepts this fixture |
| Four zero padding bytes after valid member | Rejects | Accepts | Accepts |
| Nonzero bytes after a valid member | Rejects | Emits decoded bytes and exits with warning status 2 | Rejects |
| Incorrect payload CRC, incorrect ISIZE, or truncated last trailer | Rejects without a destination | Rejects, but the version and stdout contract tested could already emit decoded bytes | Rejects |

The RFC requires decoders to reject nonzero reserved flag bits and does not define padding bytes between or after gzip members. It allows a minimal decoder to skip checks that robust decoders can perform. A valid empty member is different from an empty file. The tests show a practical compatibility decision on zero padding. Strict rejection avoids treating trailing data as acceptable. Tolerating documented zero padding would improve interoperability with some GNU gzip inputs. If a compatibility mode is considered, define exactly which trailing bytes it accepts and test partial next members separately. [RFC 1952, member layout and compliance](https://www.rfc-editor.org/rfc/rfc1952.html#section-2.3.1.2), [GNU gzip manual](https://www.gnu.org/software/gzip/manual/gzip.html)

The GNU stdout path and Crimpbit's file path make different promises. A valid decoder can produce bytes before it can validate a later checksum. Crimpbit can delay destination publication because it writes a temporary file. An eventual stdout mode would expose bytes as they are decoded or need additional buffering or spooling with documented costs. It cannot retroactively withdraw bytes consumed by a pipe.

## Evidence gaps and engineering tests

| Area | Evidence now | How to test the next claim |
| --- | --- | --- |
| Streaming memory and output budgets | Buffered transforms and bounded DEFLATE history. In the locked flate2 source, NUL-terminated header fields are limited to 65,535 bytes per field. The CLI supplies no decoded-output quota. | Measure process memory and disk usage with several legitimate file sizes. Evaluate an optional decoded-byte limit with exact boundary tests and failure cleanup. Keep any limit based on actual emitted bytes. |
| Framing and compatibility | Four checked-in CLI tests plus the research cases. A hand-built witness decoded a legal 32,768-byte match. | Cover stored/fixed/dynamic/empty blocks, overlapping copies, short and full distance references, optional headers, footer rollover, and concatenated empty or truncated members. Check valid outputs independently across encoders and implementations. |
| Destination safety | The two output commands refuse replacement in tests. Checksum failure does not leave the destination and removes the temporary file in the Windows test. | Test two concurrent writers to one destination, destination collisions under case folding, links where supported, failed writes, and long or unusual names. Verify cleanup independently of exit status. |
| Crash semantics | The call flushes the user-space output before persistence. It does not request a file or directory durability sync. Upstream documents limits on atomicity of no-clobber persistence across platforms. | Distinguish visibility during normal writes from recovery after process or platform interruption. Add stronger durability only when a product workload needs and can test it. |
| Metadata and repeatability | Gzip fields are handled by the library and the CLI round-trips bytes. Gzip-encoded bytes can differ among valid encoders. | Define whether timestamp, file permissions, and ownership are preserved. Test stable bytes across builds only if a reproducible-encoding policy is desired. |
| Cross-platform behavior | GitHub CI is configured for Windows, Linux, and macOS. This research executed on Windows. | Run hosted or local validation on the other platforms before general performance claims. Record filesystem behavior separately from format interoperability. |
| Preset wording | Crimpbit provides levels 0–9 and defaults to 6. The controlled fixture encodes to 9,207 bytes at level 6 and 9,208 at level 9. | The help now describes level 9 as highest effort. Test any future default against an explicit workload and time budget. |

[Current CLI tests](../tests/cli.rs), [64 KiB metadata cap in flate2 parser](https://docs.rs/flate2/1.2.0/src/flate2/gz/mod.rs.html), [tempfile persistence semantics](https://docs.rs/tempfile/3.27.0/tempfile/struct.NamedTempFile.html#method.persist_noclobber), [CI configuration](../.github/workflows/ci.yml), [measurements](experiments.md)

## What to change first if the evidence holds

1. Keep standard gzip compatible and continue strengthening its evidence. Make output policies, resource limits, and performance measurement explicit before promoting this as a replacement for an established tool.
2. Measure native gzip backends and parallel gzip under matched file and memory contracts. Test against ordinary gzip decoders. Choose based on actual user pressure for latency, throughput, size, or deployment simplicity.
3. Evaluate an explicit Zstandard path and a shared-dictionary small-object mode separately. Define dictionary identity, how readers obtain dictionaries, and what to do under schema shift. Keep ordinary standard readers viable where possible.
4. Pursue typed transforms as their own contract if representative files and access patterns justify it. Require a known schema for reversibility. Test transform selection, metadata cost, decoding, and query or computation time.

No current result establishes a universal best compressor or demonstrates that a custom container is needed. This is enough evidence to prioritize specific experiments and to state exactly what the present product does.
