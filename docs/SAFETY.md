# Memory safety verification

Use these contracts when reviewing unsafe Rust and CPython buffer handling. See
[Architecture](ARCHITECTURE.md) for implementation details and the
[CI workflow](https://github.com/kozistr/hashcodecs-rs/blob/main/.github/workflows/ci.yml) for the
verification jobs.

## Memory contracts

- **Dispatch.** Check the CPU features required by each kernel and its fallback paths before
  executing SIMD instructions.
- **Input.** Keep scalar and vector loads within the input allocation, including overlapping tail
  reads.
- **Output.** Check capacity for the full width of each store, initialize the returned prefix
  before exposing it, and preserve bytes beyond that prefix on success. Reusable Base64 batches can
  retain writes on error. Packed XXH3 batches validate and stabilize inputs before writing.
- **CPython.** Retain buffer owners and stabilize mutable or overlapping inputs before callbacks,
  writes, or interpreter detachment. Callbacks can run during allocation, conversion, or buffer
  release, including with the GIL held. Keep self-referential buffer descriptors valid across Rust
  moves and before C API access. Recheck output capacity after reattaching and before publishing.

## What the checks cover

| Check | Scope and limits |
| --- | --- |
| Kani | Scalar Base64 output bounds, hash word loads, MurmurHash3 scalar block loops, and XXH3 scheduling from 241 to 3,072 bytes, within each harness's assumptions and unwind bounds. |
| Miri | Scalar allocation, pointer provenance, exact Base64 outputs, MurmurHash3 incremental state, and XXH3 length classes and batches. SIMD kernels are exercised by native checks. |
| AddressSanitizer | Invalid accesses in the native harness, including available SIMD backends, exact Base64 outputs, and hash batches. |
| MemorySanitizer | Uninitialized reads in the instrumented Rust core and rebuilt standard library. |
| libFuzzer | Bounded differential checks against `base64`, `murmur3`, and `xxhash-rust`, including XXH3 batches of one to nine inputs with equal or mixed lengths. |
| Binding tests | Callback order, finalizers, mutation, retained owners, aliasing, buffer moves, output publication and resizing, and free-threaded access. Some cases require specific CPython builds. |

Kani, Miri, sanitizers, and fuzzing exercise the Rust core. Binding tests cover CPython. Preserve and
reproduce failing inputs or counterexamples before changing the affected code.

## Reproduce locally

Run from the repository root. The Rust commands below use Linux x86-64 with a C/C++ toolchain.
Install [Kani](https://model-checking.github.io/kani/install-guide.html) and run `cargo kani setup`
before the proofs.

```sh
rustup toolchain install nightly --component rust-src --component miri
cargo install cargo-fuzz --locked
cargo kani
MIRIFLAGS=-Zmiri-strict-provenance cargo +nightly miri test --lib miri_tests

for safety_sanitizer in address memory; do
  RUSTFLAGS="-Zsanitizer=$safety_sanitizer" \
  RUSTDOCFLAGS="-Zsanitizer=$safety_sanitizer" \
    cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu --test sanitizers
done

for safety_target in base64 murmur3 xxhash; do
  cargo +nightly fuzz run "$safety_target" -- -max_total_time=30 -rss_limit_mb=2048
done
```

For CPython, build a wheel from the current checkout before testing it. Use `3.10` or `3.11` for
the finalizer subprocess cases and `3.15t` for cases requiring free-threaded Python. Check test
skips against the selected interpreter.

```sh
safety_python=3.12
uv sync --python "$safety_python" --frozen --no-install-project
uv run --python "$safety_python" --frozen --no-sync python tools/install_local_wheel.py
uv run --python "$safety_python" --frozen --no-sync pytest tests
uv run --python "$safety_python" --frozen --no-sync cargo test --features python
```
