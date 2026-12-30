# Benchmarks

The charts compare throughput across libraries and input sizes. See the [benchmark commands](benchmarks/README.md)
to reproduce the measurements.

## Measurement conditions

| Setting | Recorded comparison |
| --- | --- |
| CPU | Intel Core Ultra 7 265K |
| Operating system | Windows 10 x64 and Linux x86-64 (WSL 2) |
| Execution | One thread, pinned to one logical CPU |
| Rust | Criterion, 50 samples per case, release optimization |
| Rust Base64 baselines | base64 0.23.1, base64-turbo 0.6.3 |
| Rust MurmurHash3 baselines | murmur3 0.6.1, murmurs 1.0.5, fastmurmur3 0.2.0, mm3h 0.1.3 |
| Python timing | Median of 15 samples, calibrated to at least 0.2 seconds per sample |
| Python | Free-threaded CPython 3.15.0 (`3.15t`), GIL disabled |
| Python baselines | pybase64 1.5.2, mmh3 5.3.0, xxhash 4.0.1 |
| JVM | Temurin 26.0.2.1, JMH 1.37, one fork per case, 256 MiB heap |
| JVM baselines | JDK Base64, Apache Commons Codec 1.23.0, Guava 33.8.0-jre, hash4j 0.31.0, OpenHFT Zero-Allocation-Hashing 2026.1 |
| Allocation | `mimalloc` for Rust benchmark allocations and Rust allocations in the Python extension |
| XXH3 C baseline | xxHash 0.8.3 through `xxhash-c-sys`, compiled with AVX2 |

Charts report GiB/s (2³⁰ bytes per second). Higher values mean greater throughput. Base64 uses the original binary
payload size for both encoding and decoding. Batch throughput counts the total payload across items. Default
Python Base64 comparisons use immutable `bytes` and strict decoding (`validate=True`).

Cases that return output include result allocation. Cases with reusable output allocate destinations before timing.
The allocating Python Base64 `bytearray` benchmarks each hold one reference to the input.
The harnesses reuse inputs across iterations, so cache residency affects the results. Compare like input types,
sizes, and output models. These measurements describe this host and workload.

The repository's [results.csv](docs/benchmarks/results.csv) supplies the chart values. Focused updates replace the
affected series and retain the other measurements, so the charts combine results from multiple runs.
The Linux measurements use logical CPU 2 and cover the Rust Base64 and MurmurHash3 charts, the pybase64 series,
the Python Base64 encode and ASCII string panels, allocating Python Base64 calls with `bytearray` input, hashcodecs
lenient decoding with the standard alphabet, Python Base64 memoryview and batch charts, the Python XXH3 batch panels,
and the hashcodecs Python XXH3 one-shot panels.
The refreshed hashcodecs Rust XXH3 batch series also use Linux. The Rust Base64, MurmurHash3, and refreshed XXH3
measurements use Rust 1.100.1. The hashcodecs Python Base64 strict decode results for `bytes` inputs use Linux
at all four sizes, with both returned and reusable outputs. Linux measurements also include the mutable 4 KiB and
1 MiB cases, custom lenient 4 KiB inputs, and hashcodecs Python MurmurHash3 one-shot and incremental hashes of
immutable and mutable 4 KiB and 1 MiB inputs.
The other measurements use Windows.

## Base64 results

| API and workload | Charts |
| --- | --- |
| Rust, standard Base64 and Base64 for URLs | [Rust Base64](docs/benchmarks/base64-rust.svg) |
| Python, standard Base64 and Base64 for URLs | [Python Base64](docs/benchmarks/base64-python.svg) |
| Python, reusable `bytearray` output | [Reusable buffers](docs/benchmarks/base64-python-reusable.svg) |
| Python, MIME whitespace and ignored characters outside the alphabet | [Lenient decoding](docs/benchmarks/base64-python-lenient.svg) |
| Python, full and sliced immutable views | [Memoryview inputs](docs/benchmarks/base64-python-memoryview.svg) |
| Python, ASCII `str` decoding | [String inputs](docs/benchmarks/base64-python-str.svg) |
| Python, mutable `bytearray` input | [Mutable inputs](docs/benchmarks/base64-python-mutable.svg) |
| Python, batches | [Returned bytes](docs/benchmarks/base64-python-batch.svg), [reusable outputs](docs/benchmarks/base64-python-batch-reusable.svg) |
| Python, batches of memoryviews | [Memoryview batches](docs/benchmarks/base64-python-batch-memoryview.svg) |
| Python, batches of 1 MiB items | [Large batches](docs/benchmarks/base64-python-batch-large.svg) |

Batch charts use item count on the horizontal axis. Reusable Base64 batches provide one destination per item.
Lenient cases insert CRLF or `!` after each line of 76 characters.

## MurmurHash3 results

| API and workload | Charts |
| --- | --- |
| Rust, x86-32, x86-128, and x64-128 | [Rust MurmurHash3](docs/benchmarks/murmur3-rust.svg) |
| Python, single calls and incremental hashing | [Python MurmurHash3](docs/benchmarks/murmur3-python.svg) |
| Python, mutable `bytearray` input | [Mutable inputs](docs/benchmarks/murmur3-python-mutable.svg) |

Incremental cases include construction, `update`, and digest creation.

## XXH3 results

| API and workload | Charts |
| --- | --- |
| Rust, XXH3-64 and XXH3-128, single calls and batches of 32 items | [Rust XXH3](docs/benchmarks/xxh3-rust.svg) |
| Rust, batches of two and three items | [Batch remainders](docs/benchmarks/xxh3-rust-batch-remainders.svg) |
| Python, single calls, list results, and packed output | [Python XXH3](docs/benchmarks/xxh3-python.svg) |

Rust allocating batches include allocation of the result vector. Python list batches create one integer per digest.
Packed batches write digests in little endian order into one reusable `bytearray`. Python batch comparisons use
32 inputs of equal size by default and compare against the upstream `xxhash` extension.

The Python small-input panels cover 16, 17, 33, 65, 97, and 240 bytes.

## JVM results

| Operation | Throughput charts |
| --- | --- |
| Padded standard and URL-safe Base64 | [JVM Base64](docs/benchmarks/base64-jvm.svg) |
| MurmurHash3 x86-32 and x64-128 | [JVM MurmurHash3](docs/benchmarks/murmur3-jvm.svg) |
| XXH3-64 and XXH3-128 | [JVM XXH3](docs/benchmarks/xxh3-jvm.svg) |

The [JVM measurements](docs/benchmarks/jvm.csv) include operations per second, GiB/s, heap bytes per operation,
and peak resident memory for every case. The runs used Linux on WSL 2, CPU 2, and Rust 1.100.1. Each fork ran
eight 500 ms warmups and five 200 ms measurements. The charts use the median throughput. Base64 counts the
original binary payload for both directions.

The [JMH benchmarks](jvm/src/benchmarks/java/io/github/kozistr/hashcodecs/HashcodecsBenchmarks.java) prepare
identical byte arrays of 64 B, 4 KiB, or 1 MiB with `Random(42)` and check results before timing. Hashes use seed
42. The 128-bit methods return each library's full native result type. The comparisons use matching variants
and compare the two 64-bit words in setup. JMH consumes the returned values.

The median `gc.alloc.rate.norm` measures Java heap allocation per operation. Small fractional values include
measurement overhead. Linux `VmHWM` measures peak resident memory for the entire fork, including warmup,
the Java heap, and native allocations.
