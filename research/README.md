# Crimpbit compression research

This is the pre-publication research record for Crimpbit. It combines academic foundations, review of open-source implementations, reproducible measurements, counterexamples, and a study plan. Workloads extend from a single gzip file to typed arrays, individually readable records, and reference-dependent compression.

| Read | Focus |
| --- | --- |
| [Compression foundations](foundations.md) | Source coding, entropy coders, dictionary and context methods, transforms, rate–distortion, and domain-specific compression |
| [Implementation review](implementations.md) | How leading open-source tools work, what can be reused, and how to choose a language or backend |
| [Experiments and results](experiments.md) | Full Silesia size matrix, CLI and library timing, gzip behavior, shared dictionaries, typed transforms, and parallel compression |
| [Bounded parallel gzip versus pigz](parallel-gzip-pigz.md) | Native prototype, gzip interoperability, file-to-file timing, and measured memory scaling |
| [Gzip and Zstandard foundation](format-foundation.md) | Shared CLI, decoded-byte budgets, upstream codec comparisons, and criteria for additional formats |
| [Pipelines and integrity verification](pipelines.md) | Upstream pipe interoperability, decoded-byte caps, and late-error handling |
| [LZ4 and XZ adoption evidence](codec-candidates.md) | Upstream latency and archival comparisons, resource costs, and format decisions |
| [Directory archives](archive-design.md) | Compressed tar and ZIP, extraction boundaries, and interoperability evidence |
| [Archive benchmarks](archive-benchmarks.md) | Archive size, throughput, and process memory against libarchive on directory trees |
| [Release review](release-review.md) | Roadmap evidence, reproducible same-revision results, and native platform validation |
| [Crimpbit audit](crimpbit-audit.md) | The actual gzip and filesystem contract, evidence gaps, and tests that could change the conclusions |
| [Study plan](study-plan.md) | Graduate-level readings, derivations, implementation exercises, and reproducibility milestones |

## Current direction

- **Keep gzip as the interoperability baseline.** Better parsers and parallel implementations can change speed and size while preserving the wire format. Evaluate them in the actual CLI, with equivalent file and memory contracts.
- **Evaluate Zstandard as a separate option.** It reduced the full Silesia byte total at the tested settings. The faster preset lost on four individual files, and small independent frames changed the ranking on XML.
- **Use shared dictionaries for a defined workload.** They materially helped the same-schema JSON and HDFS record trials. They regressed on shifted data, and ordinary batching won on size where it was allowed.
- **Try typed transforms only with an explicit data contract.** Delta and shuffle paid off on a controlled counter, while another fixture favored a different pipeline. The measurements justify a real-data investigation.
- **Choose the language at the application and codec boundaries.** A Rust front end, C codec backend, and Python research harness can coexist. The measurements compare concrete implementations, so a language rewrite needs its own justification.

The [experiment report](experiments.md) records exact sizes, timing boundaries, verification methods, and limits. The [source audit](crimpbit-audit.md) records compatibility questions that deserve a decision before making stronger public claims.
