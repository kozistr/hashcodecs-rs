# Performance

`hashcodecs` selects the highest-priority supported implementation at runtime. On x86 and x86-64, Base64 can use AVX-512 VBMI,
AVX2, SSE4.1, or SSSE3; on AArch64 it can use NEON. MurmurHash3 and the long-input XXH3 paths similarly select
available vector backends. Every path has a scalar fallback.

The charts use Windows 10 x64 and Linux (WSL 2) on an Intel Core Ultra 7 265K. They include returned-output
allocation except where a reusable-buffer chart says otherwise. Higher is better.

## Rust

### Base64

![Rust Base64 throughput](benchmarks/base64-rust.svg)

### MurmurHash3

![Rust MurmurHash3 throughput](benchmarks/murmur3-rust.svg)

### XXH3

![Rust XXH3 throughput](benchmarks/xxh3-rust.svg)

## Python

Use free-threaded CPython 3.15.0 with the GIL disabled for all Python comparisons below.

### Base64

![Python Base64 throughput](benchmarks/base64-python.svg)

For ASCII string inputs, compare returned bytes with a reusable output buffer.

![Python Base64 ASCII string throughput](benchmarks/base64-python-str.svg)

The focused lenient benchmark covers MIME whitespace and ignored non-alphabet bytes.

![Lenient Python Base64 throughput](benchmarks/base64-python-lenient.svg)

### MurmurHash3

![Python MurmurHash3 throughput](benchmarks/murmur3-python.svg)

### XXH3

![Python XXH3 throughput](benchmarks/xxh3-python.svg)

## JVM

The JDK 26 comparisons use one-shot byte arrays. The [JVM measurements](benchmarks/jvm.csv) include
throughput, heap allocation per call, and peak resident memory for each process. The JNI bindings call the Rust
core. Base64 uses two fixed-size stack buffers for the input and output blocks.

### Base64

![JVM Base64 throughput](benchmarks/base64-jvm.svg)

### MurmurHash3

![JVM MurmurHash3 throughput](benchmarks/murmur3-jvm.svg)

### XXH3

![JVM XXH3 throughput](benchmarks/xxh3-jvm.svg)

## Reproduce

Benchmarks pin one logical CPU, validate results before timing, and are not run in CI. Run only the relevant group
when comparing a change.

The [benchmark guide](https://github.com/kozistr/hashcodecs-rs/blob/main/BENCHMARK.md) describes the full
methodology, focused modes, and interpretation notes. The corresponding raw values are available in
[results.csv](benchmarks/results.csv).
