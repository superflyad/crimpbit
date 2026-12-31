# Compression proficiency plan

Use this as a graduate-level study and implementation sequence. The milestones measure what you can derive, implement, verify, and defend. The schedule is a planning estimate of 16 blocks at roughly 8–12 hours each. Spend longer on a block when its checks expose a gap.

## Preparation

Review discrete probability, expectation, conditioning, logarithms, basic algorithms, and integer representation. Work through a bit order exercise in both directions. Implement a bit reader and writer with explicit byte order, test offsets across byte boundaries, and prove what happens when the last byte has padding. If you already know this material, demonstrate it with tests rather than spending time rereading.

Keep a lab notebook. For each experiment record the question, alternative explanations, data provenance, exact command, revision, versions, size, elapsed time, decoding result, and remaining doubt. Write one prediction before running a measurement and one sentence afterward stating how the results could mislead. Keep practice codecs away from production until they have independent conformance evidence.

## Blocks 1–4. Foundations and exact entropy coding

| Block | Work | Evidence of proficiency |
| --- | --- | --- |
| 1. Source coding | Derive entropy, conditional entropy, redundancy, and the pigeonhole bound. Compare IID samples with a balanced Markov chain using order-zero and order-one estimates. | Explain a stream with similar marginal histograms but a very different entropy rate. Reconcile rate estimates with headers and model-learning cost. |
| 2. Prefix codes | Study Kraft's inequality and the greedy proof of Huffman optimality. Implement Huffman lengths, canonical codes, and an independent decoder in a small experimental program. | Verify the example in [foundations](foundations.md#2-start-with-information-theory). Account for the codebook, unused symbols, single-symbol alphabets, and bounded code lengths. |
| 3. Arithmetic coding | Trace arithmetic intervals by hand, then write a fixed-precision range coder with adaptive counts. Study underflow and renormalization. | Predict the ideal bit cost and explain the gap in the emitted stream. Check termination, model initialization, and deterministic synchronization. |
| 4. ANS | Derive a toy rANS bijection and its inverse, then add bounded state and radix renormalization. Sketch what changes in tANS. | Reproduce the worked example and explain the stack order, frequency normalization, table cost, and limits on comparing native throughput. |

[Shannon, 1948](https://people.math.harvard.edu/~ctm/home/text/others/shannon/entropy/entropy.pdf), [Huffman, 1952](https://web.stanford.edu/class/ee398a/handouts/papers/Huffman%20-%20Min%20Redundancy%20Codes%20-%20IRE52.pdf), [Witten, Neal and Cleary, 1987](https://doi.org/10.1145/214762.214771), [Duda, 2013](https://arxiv.org/abs/1311.2540)

## Blocks 5–8. Sequence models and production bitstreams

| Block | Work | Evidence of proficiency |
| --- | --- | --- |
| 5. LZ and parsing | Implement a toy sliding-window parser with greedy and lazy strategies, then a short-input dynamic-programming parser with fixed token weights. Re-read the 1977 and 1978 papers. | Produce an input for which greedy longest match uses more bits than another parse. Explain overlap and the window witness in this repository. |
| 6. Transform and context models | Implement small-scale BWT, its inverse, move-to-front, and run coding. Compare against a zero-order model on reordered text. Read PPM and CTW. | Show where locality rather than a different symbol histogram accounts for the improvement. Record memory and latency differences for different block sizes. |
| 7. DEFLATE and gzip | Walk through an actual member bit by bit. Decode a stored block and a fixed-Huffman block by hand. Extend the experimental reader to dynamic code lengths and verify against external fixtures. | Identify the distinct gzip, zlib, and raw DEFLATE contracts. Explain length/distance, history, flags, CRC, trailer truncation, and concatenation. |
| 8. Zstd, LZ4, Brotli, and XZ | Read the file, frame or bitstream specs before source. Trace the match-selection and entropy stages in the tagged implementations. Build a cross-implementation comparison matrix. | Predict where an uncompressed block, trained dictionary, static dictionary, cheaper literal encoding, or independent frame helps. Document a counterexample for at least two predictions. |

[Ziv and Lempel, 1977](https://pzs.dstu.dp.ua/ComputerGraphics/ic/bibl/ziv_lempel_1977.pdf), [Ziv and Lempel, 1978](https://cs.brynmawr.edu/Courses/cs380/fall2012/LZ_1978_variable-rate.pdf), [Burrows and Wheeler, 1994](https://bitsavers.org/pdf/dec/tech_reports/SRC-RR-124.pdf), [CTW, 1995](https://www.cs.cmu.edu/~aarti/Class/10704_Fall16/CTW.pdf), [DEFLATE](https://www.rfc-editor.org/rfc/rfc1951.html), [gzip](https://www.rfc-editor.org/rfc/rfc1952.html), [Zstandard](https://www.rfc-editor.org/rfc/rfc8878.html), [Brotli](https://www.rfc-editor.org/rfc/rfc7932.html), [XZ](https://tukaani.org/xz/xz-file-format.txt)

## Blocks 9–12. Lossy, structured, and specialized compression

| Block | Work | Evidence of proficiency |
| --- | --- | --- |
| 9. Rate–distortion | Derive the fair-binary Hamming result and study Gaussian squared-error rate–distortion. Explore scalar quantization and equal-rate comparisons. | Give a rate–distortion curve and explain how a different distortion function changes the preferred design. |
| 10. Images, audio, and video | Trace filter or prediction, transforms, quantization, entropy coding, and reconstruction in PNG, JPEG, FLAC, and AV1. Study objective versus perceptual evaluation. | Explain which stage loses information, which properties can be checked exactly, and how to compare systems at matched rates or matched quality. |
| 11. Structured and scientific data | Compare a raw blob codec with Parquet page encodings. Try explicit delta, byte shuffle, and bitshuffle on multiple numerical types. Study bounded-error scientific compression with zfp. | Report storage, encoding/decoding time, and an actual query or numerical error metric. Explain metadata, overflow/wrap, and schema drift. |
| 12. Learned models and advanced reference use | Read learned image compression with a hyperprior. Study shared dictionaries, content-defined chunks, and reference deltas. Account for model and reference side information. | Report all transmitted bytes and model or reference costs. Separate training, tuning, and evaluation. Include at least one shifted cohort and a negative result. |

[Shannon, 1959](https://gwern.net/doc/cs/algorithm/information/1959-shannon.pdf), [JPEG T.81](https://www.itu.int/rec/T-REC-T.81), [PNG](https://www.w3.org/TR/png-3/), [FLAC](https://www.rfc-editor.org/rfc/rfc9639.html), [AV1](https://aomediacodec.github.io/av1-spec/), [Parquet](https://parquet.apache.org/docs/file-format/data-pages/encodings/), [zfp](https://computing.llnl.gov/projects/zfp), [Ballé et al., 2018](https://arxiv.org/abs/1802.01436), [FastCDC](https://www.usenix.org/system/files/conference/atc16/atc16-paper-xia.pdf)

## Blocks 13–16. Evaluate and defend a system

| Block | Work | Evidence of proficiency |
| --- | --- | --- |
| 13. Experimental design | Re-run the repository baselines. Separate native in-memory throughput, single-file CLI performance, and repeated service workloads. Control hardware, affinity, timing boundaries, checksums, versions, and model cost. | Publish an experiment table with raw sizes, timings and uncertainty, output verification, and a description of what was held constant. |
| 14. Data movement and parallelism | Profile allocations, cache behavior, I/O bounds, worker scaling, ordered output, chunk boundaries, and memory use. Compare independent blocks with pigz-style history. | Draw a throughput/size/peak-memory comparison across thread counts. Explain why a faster compressor might make the overall service slower. |
| 15. Crimpbit capstone | Choose one workload such as small individually readable logs or large interoperable gzip files. Write the baseline, constraints, main hypothesis, failure criteria, and evaluation split before tuning. Build the smallest useful prototype in the appropriate language. | On fresh data, beat a strong comparator on the declared objective or explain why the hypothesis failed. Include ordinary decoder interop, fault checks, and costs. |
| 16. Defense and replication | Have another person or a clean environment reproduce the results. Audit the code plus assumptions, then write a short paper with prior art, method, ablations, negative results, and limitations. | Defend what can and cannot be inferred, and name the experiment most likely to change the recommendation. |

[Canterbury evaluation paper](https://corpus.canterbury.ac.nz/research/corpus.pdf), [lzbench methodology](https://github.com/inikep/lzbench), [pigz implementation notes](https://github.com/madler/pigz/blob/v2.8/pigz.c#L218-L289), [Crimpbit experiments](experiments.md)

## Self-check problems

1. **Can every 1,024-bit input become a shorter output?** Count distinct inputs and permitted outputs. A correct proof is independent of any practical compression library.
2. **The histogram is uniform. Must a file be hard to compress?** Construct a sequence with every byte equally frequent and an easy conditional model. Explain why a shuffled version is a different test.
3. **An independent object averages 163 bytes plain and 49 bytes with a shared 8,192-byte dictionary. When does the dictionary pay for itself?** Use a strict inequality \(8192+49n<163n\). Ignoring all other costs, the first winning integer is 72. Then add catalog cost and a shifted workload to the model.
4. **Can a DEFLATE encoder use a 32,768-byte distance?** The format permits it. Re-run the maximum-distance witness. Explain why the observed Python gzip encoding from the repeat experiment does not disprove the format rule.
5. **What broke when a whole XML file was split into 32 KiB frames?** Use the measured frame table. Discuss reset history, model/table learning, overhead, and the access or parallel features that could justify the cost. Separate overall byte differences from cost attribution.
6. **The input grew at a higher level. Is it invalid?** Verify the decoded bytes. Then investigate search, parsing, block choice, and framing. A size-oriented preset can change heuristics, and those heuristics do not promise a monotone per-file output curve.
7. **A checksum fails after the reader has received data. Can the tool guarantee the data was never consumed?** Contrast stdout with delayed file publication. Propose a streaming API contract that describes partial data and error handling.
8. **A lossy codec wins at equal PSNR. What is the next question?** Inspect the rate–distortion curve, quality overlap, the chosen data population, and artifacts relevant to downstream use. A win at one metric and rate cannot settle the full system choice.

## Capstone notebook template

| Item | Record before the run |
| --- | --- |
| Workload and requirement | Data types, object sizes, supported decoders, access pattern, and relevant latency or resource target |
| Comparator | Best plausible established tool with version, preset, and format policy |
| Hypothesis | A concrete change, why it should help, and a workload where it should hurt |
| Metrics | Total encoded bytes, decode equality or distortion, wall time, CPU and peak memory when relevant, and what is timed |
| Decision | An acceptance threshold and a rule for handling regressions across cohorts |
| Reproduction | Inputs and their provenance, exact commands, artifact hashes, and validation steps |

After each run, summarize the observed effect, plausible alternative explanations, what a rerun would change, and the strongest reason to reject your preferred explanation.
