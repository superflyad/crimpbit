# Compression foundations

## 1. Specify what is being compressed

A lossless byte codec must satisfy `decode(encode(x)) = x` for every supported byte sequence, including the empty sequence. A lossless *signal* codec can instead promise exact recovery of samples or pixels. Reconstructing a WAV or PNG file byte for byte also requires its metadata and serialization choices. A lossy codec specifies a reconstruction space, an acceptable distortion, and preferably the downstream decisions that matter.

Keep the source model, representation, coder, format, implementation, and tool separate. A predictor estimates symbol probabilities. A reversible transform changes the representation. An entropy coder emits bits. A format defines what decoders can read. An implementation chooses among legal encodings. The CLI adds policies such as how to name an output and whether to replace it. In Crimpbit, gzip is the wrapper, DEFLATE is its payload format, and `flate2` supplies the implementation boundary. [RFC 1951](https://www.rfc-editor.org/rfc/rfc1951.html), [RFC 1952](https://www.rfc-editor.org/rfc/rfc1952.html)

## 2. Start with information theory

For a finite-alphabet source with distribution \(P\), symbol surprisal in bits is \(-\log_2 P(x)\). Entropy \(H(P)\) is its expectation. For a dependent source, use the joint entropy of sequences or the entropy rate under appropriate assumptions. A byte histogram says nothing about which bytes follow each other. An IID fair bit stream has one bit of entropy per bit. A stream that alternates 0 and 1 after an unknown fair initial bit has the same order-zero histogram and only one bit of uncertainty in the entire sequence.

\[
H(X_1,\dots,X_n) = \sum_{i=1}^n H(X_i\mid X_1,\dots,X_{i-1}).
\]

If an ideal coder uses model \(Q\) on inputs drawn from \(P\), its expected length is \(H(P)+D_{\mathrm{KL}}(P\Vert Q)\), assuming \(Q\) assigns positive mass wherever \(P\) does. Actual files also pay for finite precision, format overhead, and any model or dictionary the decoder needs. Holding out evaluation data matters because estimating \(Q\) on the test set can conceal the cost of learning it. [Shannon, 1948](https://people.math.harvard.edu/~ctm/home/text/others/shannon/entropy/entropy.pdf)

**A counting proof.** There are \(2^n\) inputs of length \(n\) and only \(2^n-1\) strings of length less than \(n\), including the empty string. An injective encoder cannot shrink every input of a fixed size. For \(k\ge1\), at most \(2^{n-k+1}-1\) distinct outputs have length at most \(n-k\). The resulting counting bound says nothing about whether a particular practical codec will shrink a particular input. It is a constraint on all lossless encoders.

**Prefix codes.** If codeword lengths are \(\ell_i\), Kraft's inequality gives \(K=\sum_i 2^{-\ell_i}\le 1\). Define \(q_i=2^{-\ell_i}/K\). Then \(E[\ell]=H(P)+D_{\mathrm{KL}}(P\Vert Q)-\log_2 K\ge H(P)\). Conversely, Shannon lengths \(\lceil-\log_2 p_i\rceil\) satisfy Kraft and yield expected length less than \(H(P)+1\) for a finite alphabet of positive-probability symbols. Huffman coding attains the minimum expected length among binary prefix codes for that alphabet and distribution. The proof exchanges two least probable symbols into deepest sibling leaves, combines them, and applies induction. Canonical Huffman coding preserves lengths and assigns code values by a fixed ordering, so code lengths suffice to reconstruct a table. [Shannon, 1948](https://people.math.harvard.edu/~ctm/home/text/others/shannon/entropy/entropy.pdf), [Huffman, 1952](https://web.stanford.edu/class/ee398a/handouts/papers/Huffman%20-%20Min%20Redundancy%20Codes%20-%20IRE52.pdf)

For probabilities \(1/2,1/4,1/8,1/8\), the prefix code `0,10,110,111` has \(1.75\) bits per symbol and achieves the entropy. For a Bernoulli source with \(P(1)=0.1\), one-symbol binary prefix coding costs one full bit per symbol while entropy is about \(0.469\). Coding non-overlapping IID blocks of \(n\) symbols gives a Huffman bound below \(H(X)+1/n\) bits per symbol, ignoring the cost of transmitting that model or its exponentially large table. This motivates coding a sequence directly with arithmetic coding or ANS.

## 3. Compare entropy coders under the same model

| Coder | Representation | Engineering considerations |
| --- | --- | --- |
| Static or canonical Huffman | One integer-length word for each symbol | Low table lookup cost, but code-length trees and integer rounding can dominate short input. Length limits change the optimization problem. |
| Arithmetic or range coding | Narrow an integer interval in proportion to symbol frequencies and emit stable digits during renormalization | Near fractional-bit cost over sequences. Precision, cumulative-frequency queries, carry handling, decoder order, and termination are part of correctness. |
| rANS and tANS/FSE | Update a finite state using the symbol and its normalized frequency | Stream renormalization, table cost, symbol order, and interleaving affect speed and size. tANS uses table transitions. rANS uses arithmetic and can use reciprocal multiplication. |
| Golomb or Rice | Encode quotient and remainder for an integer under a parameterized code | Useful for small nonnegative residuals with a long tail. Rice uses power-of-two divisors. Sign mapping and partition choice matter. |

Arithmetic coding can use static, adaptive, or externally trained probabilities. Encoder and decoder must update adaptive state in the same order. The cost of the final emitted representation depends on finite precision and how the decoder knows the message length or end symbol. [Witten, Neal and Cleary, 1987](https://doi.org/10.1145/214762.214771), [Rissanen and Langdon, 1979](https://www.bitsavers.org/pdf/ibm/IBM_Journal_of_Research_and_Development/232/ibmrd2302G.pdf)

For a simple unbounded rANS example, let \(M=\sum_s f_s\) and \(c_s=\sum_{t<s}f_t\). Encode symbol \(s\) from state \(x\) as \(y=M\lfloor x/f_s\rfloor+c_s+(x\bmod f_s)\). To decode, find the symbol containing residue \(r=y\bmod M\) in \([c_s,c_s+f_s)\), then recover \(x=f_s\lfloor y/M\rfloor+r-c_s\). The inverse comes directly from division with remainder. With \(M=8\), frequencies \(f_A=5\), \(f_B=3\), and starting state 11, encoding B and then A yields 31 and then 49. Decoding from 49 returns A, then B, and restores 11. Actual codecs bound the state and emit or refill digits. The stack order in this example explains why a straightforward encoder processes input backward for forward decoding. [Duda, 2013](https://arxiv.org/abs/1311.2540)

Rice coding makes sense when the residual distribution supports it. For \(u\ge0\) and parameter \(k\), the usual unary quotient plus \(k\)-bit remainder costs \(\lfloor u/2^k\rfloor+1+k\) bits. Run lengths, bypass modes, or capped escape lengths can win when residuals do not fit the assumed distribution. FLAC uses a reversible prediction stage with residual coding and partition-level parameters. [RFC 9639](https://www.rfc-editor.org/rfc/rfc9639.html)

## 4. Model structure before choosing a coder

### Dictionary methods and parsing

LZ77 uses recent output as a dictionary. A match emits a length and distance. Copying must allow overlap, so a distance of one can extend a run as each newly produced byte becomes available. LZ78 builds a dictionary of parsed phrases, and LZW develops that phrase-dictionary idea. The theorems for universal coding have source and coding assumptions. A finite-window encoder with a specific heuristic can miss real repetition. [Ziv and Lempel, 1977](https://pzs.dstu.dp.ua/ComputerGraphics/ic/bibl/ziv_lempel_1977.pdf), [Ziv and Lempel, 1978](https://cs.brynmawr.edu/Courses/cs380/fall2012/LZ_1978_variable-rate.pdf), [Welch, 1984](https://courses.cs.duke.edu/spring03/cps296.5/papers/welch_1984_technique_for.pdf)

Greedy longest match, lazy parsing, and cost-based parsing can produce different encodings for identical bytes. For fixed token prices, view parse selection as a shortest path over input positions. Literal and match edges consume their decoded lengths, and their weights are their bit prices. With dynamic Huffman coding, those prices can themselves depend on the selected parse and block boundary. Re-estimation or bounded lookahead can improve the result while increasing time and memory. A longer match can cost more than a combination of shorter tokens when distance codes, repeat offsets, or subsequent matches differ.

The DEFLATE format uses backward distances up to 32 KiB and match lengths up to 258 bytes. It offers stored, fixed-Huffman, and dynamic-Huffman blocks. Literal/length and distance trees have separate roles. A block boundary can change coding tables without discarding prior history within the stream. Changing DEFLATE match search cannot extend the format's legal distance. [RFC 1951, sections 2 and 3.2](https://www.rfc-editor.org/rfc/rfc1951.html#section-3.2)

### Transforms and context models

| Family | What it exploits | Where to challenge it |
| --- | --- | --- |
| Run-length coding | Consecutive repeated values | Alternating or high-entropy data can add overhead. |
| Delta, XOR, byte shuffle, and bitshuffle | Correlated values or adjacent bit planes in typed data | Width, endianness, resets, offsets, and metadata are part of the inverse. Similarity can disappear after a schema change. |
| BWT then move-to-front, run coding, and entropy coding | Similar contexts gather symbols together and produce locality or runs | BWT permutes a block and preserves its symbol counts. Improvements come from ordering. Block size determines memory, latency, and compression context. |
| Prediction by partial matching | Conditional frequencies with shorter-context fallbacks | Escape choices, unseen symbols, state size, and update order dominate implementation. |
| Context-tree weighting | A mixture over context trees and parameters under its source assumptions | Binary bounded-context theory does not establish that a production representation has the best latency or memory use. |
| Content-defined chunking and delta files | Reuse across edited files or object versions | Account for reference availability, chunk indexes, reuse hit rate, and repository metadata. |

The Burrows–Wheeler transform can be understood as sorting rotations and retaining the last column plus enough information for inversion. For `banana$` with the marker ordered first, the last column is `annb$aa`. Matching the ranked occurrences of each symbol across the first and last columns yields the LF mapping for inversion. A simple example illustrates the transform, while real implementations avoid materializing the rotation matrix. [Burrows and Wheeler, 1994](https://bitsavers.org/pdf/dec/tech_reports/SRC-RR-124.pdf), [Bentley et al., 1986](https://www.cs.cmu.edu/~sleator/papers/Adaptive-data-compression.htm)

Study model adaptation separately from coding mechanics. PPM can emit an escape and back off to a shorter context. CTW recursively mixes a node's local model with models below it, under a specific source class. A stronger model may produce enough savings to pay its memory and compute costs, and some workloads will reverse that trade. [Cleary and Witten, 1984](https://par.cse.nsysu.edu.tw/resource/paper/2024/241217/Data_Compression_Using_Adaptive_Coding_and_Partial_String_Matching.pdf), [Willems, Shtarkov and Tjalkens, 1995](https://www.cs.cmu.edu/~aarti/Class/10704_Fall16/CTW.pdf)

Content-defined chunking aims to preserve chunk boundaries around local edits so an object store can reuse unchanged chunks. Delta coding needs side information in the form of a reference representation. Both can be layered with a conventional codec. Evaluate the total bytes retained and transferred, plus reference lookup time and indexing overhead. [FastCDC, 2016](https://www.usenix.org/system/files/conference/atc16/atc16-paper-xia.pdf), [VCDIFF, RFC 3284](https://www.rfc-editor.org/rfc/rfc3284.html)

## 5. Distinguish exact recovery from rate–distortion optimization

For a discrete memoryless source with a stipulated distortion function and expected distortion at most \(D\), Shannon's rate–distortion quantity is

\[
R(D)=\min_{P(\hat X\mid X):\ E[d(X,\hat X)]\le D} I(X;\hat X).
\]

For a fair binary source and Hamming error, \(R(D)=1-h_2(D)\) for \(0\le D\le 1/2\), with zero rate thereafter. The converse follows by writing the error bit \(E=X\oplus\hat X\) and bounding \(H(X\mid \hat X)=H(E\mid \hat X)\le H(E)\). A binary symmetric test channel attains the expression. For an IID Gaussian source of variance \(\sigma^2\) under squared error, \(R(D)=\max\{0,\frac12\log_2(\sigma^2/D)\}\) for positive \(D\). These characterize an assumed source and criterion in the asymptotic setting. A real image or video codec works with finite blocks, metadata, and time constraints. [Shannon, 1959](https://gwern.net/doc/cs/algorithm/information/1959-shannon.pdf), [Cover and Thomas, rate–distortion chapter](https://static.ias.edu/pitp/archive/2012files/Cover_and_Thomas_Chptr13.pdf)

Practical encoders choose among modes by considering distortion and estimated bits, often with an objective such as \(D+\lambda R\). A transform can concentrate signal energy, a quantizer introduces approximation, and an entropy coder compresses the resulting symbols. Compare compression at matched quality or across rate–distortion curves. Report what the metric measures, where the curves overlap, and the treatment of clipping, rounding, color format, and timing. A single PSNR value, subjective quality score, or mean error cannot establish quality for every downstream task. [JPEG T.81](https://www.itu.int/rec/T-REC-T.81), [AV1 decoding specification](https://aomediacodec.github.io/av1-spec/), [Bjøntegaard comparison analysis](https://cris.fau.de/publications/317562068/?lang=de_DE)

| Domain | Representative systems | Questions to ask |
| --- | --- | --- |
| Still images | PNG filters plus DEFLATE for exact pixels. Baseline JPEG uses block DCT, quantization, and Huffman coding. | Compare equal pixels in lossless mode. For lossy modes, compare several rates and include visual inspection. Account for metadata separately. |
| Audio signals | FLAC uses prediction and entropy-coded residuals. Perceptual audio formats make different fidelity trade-offs. | Define exact sample recovery or a listening evaluation. Track sample format, channel layout, latency, and total bitrate. |
| Video | AV1 includes inter/intra prediction, transforms, entropy coding, and in-loop filtering. | Control encoder preset, resolution, pixel format, bit depth, frame rate, keyframe policy, and encoding time. |
| Structured columns | Parquet combines schema-aware representations such as dictionary IDs or delta packing with page compression. | Measure projections, filtering, decode throughput, and actual queries alongside storage size. |
| Scientific arrays | zfp offers fixed-rate, fixed-precision, fixed-accuracy, and reversible modes. | Specify array layout and scientific error tolerance. Check extrema, conservation relationships, and downstream solvers as applicable. |
| Learned image codecs | A learned transform, quantized latent values, and a learned entropy model. A hyperprior carries side information. | Include side-stream bits, model availability, inference cost, train/test independence, unseen distributions, and reconstruction behavior. |

[PNG specification](https://www.w3.org/TR/png-3/), [JPEG T.81](https://www.itu.int/rec/T-REC-T.81), [FLAC RFC](https://www.rfc-editor.org/rfc/rfc9639.html), [AV1 specification](https://aomediacodec.github.io/av1-spec/), [Parquet encodings](https://parquet.apache.org/docs/file-format/data-pages/encodings/), [LLNL zfp](https://computing.llnl.gov/projects/zfp), [Ballé et al., 2018](https://arxiv.org/abs/1802.01436)

## 6. Move from derivations to systems

Each added layer has a cost: bit packing, alignment, entropy tables, dictionaries, frame headers, integrity checks, indexes, temporary files, process startup, CPU cache misses, output limits, and potentially synchronization. Streaming input blocks, compression blocks, and independent decoding units are different design choices. A chunk size measured in output bytes can behave differently from a chunk size measured in input bytes. Independent blocks allow concurrency and indexed access while potentially losing cross-block redundancy and incurring per-block overhead. Pigz demonstrates that parallel compression can retain limited history at chunk boundaries, which explains why separately compressing files is an imperfect proxy for parallelizing one stream. [Pigz implementation notes](https://github.com/madler/pigz/blob/v2.8/pigz.c#L218-L289)

Measure the output contract alongside speed and size. Ask whether independent ordinary decoders can read a file, which operating systems are covered, what happens on failed writes, which metadata are preserved, and how much work a decoder can be asked to perform. Several decompression systems are valid solutions to different jobs. The experimental goal is to find a useful Pareto frontier for a declared workload and contract.
