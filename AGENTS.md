# Repository Guidelines

## Scope

`hashcodecs` provides fast Base64, MurmurHash3, and XXHash implementations for Rust and Python.

## Implementation

- Prioritize performance and safety, then memory use. Keep tuning portable and avoid introducing heuristics.
- Keep production codec and hash implementations in this repository.
- Preserve [per-algorithm runtime dispatch](docs/ARCHITECTURE.md#cpu-dispatch-and-portability), including scalar fallbacks and portability across Intel and AMD CPUs.

## Python

- Use `uv` for environments, locking, builds, and tests. Use Hatchling to package and build CPython wheels.
- Support Python 3.10+, including interpreter-specific standard-library behavior.
- Keep type information through the checked-in stubs and `py.typed` marker.

## Style Guide

- Follow the [style guide](docs/STYLE_GUIDE.md) in implementations, bindings, tests, benchmarks, fuzz targets, and generated-code templates. Keep unrelated style migrations separate from functional changes.
- Preserve public APIs, buffer contracts, and measured optimizations during style work.
- Prefer early returns, clear names, and blank lines between logical blocks. Avoid redundant wrappers and use comments to explain constraints the code cannot show.
- Keep `docs/` and `BENCHMARK.md` focused on general project documentation and maintained benchmark charts.
  Record experiment-specific results in the PR description or experiment logs.

## Validation

- Run `just format` and `just lint` before committing, and `just full-check` before opening a PR.
- Maintain 100% Rust core line coverage without default features and 100% Python facade branch coverage. The Python suite behavior-tests the feature-gated CPython bindings.
- The hardware-only AVX-512 implementation is the sole permitted filename exclusion. Keep production behavior independent of coverage instrumentation.
- Cover malformed input, boundary lengths, every available SIMD backend, exact output-slice boundaries, and CPython differential cases.

## Benchmarks

- Keep Rust Base64, Rust MurmurHash3, and Python Base64 results grouped by functionality.
- Pin benchmark processes to one logical CPU and do not run benchmarks in CI.
- Time only the requested API operation. Include result allocation and deallocation for allocating APIs; prepare reusable buffers before timing.
- Run correctness checks outside the timed loop. Keep extra output processing in separately named diagnostic benchmarks.
- Benchmark affected functionality and refresh its README or BENCHMARK charts. Run every group only for changes that can affect them all.
- Published charts need only the refreshed results.

## Delivery

- Keep CI and release workflows separate.
- A release must pass CI before publishing to PyPI or crates.io and creating its GitHub release.
- GitHub releases must include generated changelog notes, wheels, and the source distribution.
- Publish the Rust crate and PyPI package with the same version from the release workflow.

## Commits

Every commit subject must start with one of these prefixes:

| Prefix | Use for |
| --- | --- |
| `feat:` | Add a feature or public API. |
| `fix:` | Correct a bug or unintended behavior. |
| `perf:` | Improve execution speed or resource use. |
| `style:` | Change code formatting without changing behavior. |
| `refactor:` | Restructure code without changing public behavior. |
| `docs:` | Add, revise, or reorganize documentation. |
| `chore:` | Maintain development tools, automation, or repository housekeeping. |
| `build:` | Change build, packaging, or dependency configuration. |
| `update:` | Refresh project content or metadata when no more specific prefix applies. |

Keep the text after the prefix imperative, concise, and specific to the committed change.
