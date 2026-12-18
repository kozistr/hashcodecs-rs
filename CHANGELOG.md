# Changelog

This file records notable user-facing changes to `hashcodecs`. Version 1.0.0 starts the stable Python API policy.

## [Unreleased]

## [1.6.0] - 2026-12-18

### What's Changed
* refactor: Apply Google Rust style across the codebase by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/153
* perf: Reduce Python worker import memory by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/154
* perf: Reduce initial mimalloc arena in Linux wheels by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/155
* perf: Reserve Base64 batch storage for memoryview inputs by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/156
* perf: Reduce Python batch scratch allocations by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/157
* docs: Consolidate repository and Rust style guidance by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/158
* fix: Preserve Python buffer contracts and validate release commits by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/159
* refactor: Share MurmurHash3 formatting and test cases by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/160
* refactor: Consolidate codec helpers and concurrency tests by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/161
* perf: Avoid redundant Base64 decode allocation padding by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/162
* perf: Streamline Python Base64 encoding and batch validation by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/163
* perf: Reuse AVX2 blocks in lenient Base64 decoding by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/164
* Fix Python Base64 batch callback semantics by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/165
* fix: Refresh the fuzz lockfile during release preparation by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/166
* perf: Reduce Python batch buffer storage by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/167
* perf: Avoid copying ASCII Base64 decode input by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/168
* perf: Streamline free-threaded Python XXH3 batches by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/169
* docs: Keep safety contracts near unsafe code by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/170
* chore: Run ARM64 Rust CI on macOS by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/171
* fix: Check batch decode capacity before fallback by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/172


**Full Changelog**: https://github.com/kozistr/hashcodecs-rs/compare/v1.5.0...v1.6.0

## [1.5.0] - 2026-10-11

### What's Changed
* perf: Reduce Python Base64 and XXH3 overhead by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/132
* build: Speed up Python wheel builds by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/133
* chore: Filter CI and adopt safe Rust 1.94 APIs by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/134
* refactor: Clean up Rust redundancy and control-flow spacing by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/135
* perf: Reduce Python keyword call overhead by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/136
* refactor: Organize Rust and Python test suites by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/137
* fix: Preserve Python buffer metadata across Rust moves by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/138
* refactor: Share SSE decode loops and simplify helper names by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/139
* refactor: Share XXH3 32-byte mixing logic by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/140
* refactor: Read scalar MurmurHash3 blocks as byte arrays by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/141
* perf: Avoid redundant Python hash argument references by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/142
* perf: Avoid redundant Python buffer references by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/143
* perf: Optimize Base64 and refresh Python 3.15t benchmarks by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/144
* perf: Compact benchmark runs and select idle CPU workers by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/145
* perf: Fuse MurmurHash3 x64 state updates with LEA by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/146
* perf: Eliminate AVX2 Base64 padding blends by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/147
* perf: Inline XXH3 short hashes and refine architecture by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/148
* perf: Reduce MurmurHash3 x86-128 latency and stack usage by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/149
* perf: Optimize Base64 counting and 128-bit hash paths by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/150
* perf: Reduce AVX2 register pressure and short-hash dispatch by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/151
* perf: Speed up allocating prepared XXH3-128 batches by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/152


**Full Changelog**: https://github.com/kozistr/hashcodecs-rs/compare/v1.4.2...v1.5.0

## [1.4.2] - 2026-09-29

### What's Changed
* perf: Improve AVX2 Base64 decoding throughput by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/125
* perf: Reduce SSE Base64 decode stores by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/126
* perf: Reduce Python Base64 ASCII decoding overhead by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/127
* docs: Clarify benchmarks, architecture, and safety guidance by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/128
* chore: Refresh all Python benchmarks on free-threaded 3.14 by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/129
* perf: Reduce Python XXH3 seed conversion overhead by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/130
* perf: Speed up short XXH3 inputs by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/131


**Full Changelog**: https://github.com/kozistr/hashcodecs-rs/compare/v1.4.1...v1.4.2

## [1.4.1] - 2026-09-13

### What's Changed
* fix: match CPython Base64 and XXH3 buffer semantics by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/114
* fix: preserve Base64 callback buffer semantics by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/115
* fix: preserve CPython Base64 observable behavior by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/116
* fix: resolve repository type diagnostics by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/117
* fix: release Base64 input buffers before writing output by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/118
* refactor: centralize buffer callback policy and clarify finalizers by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/119
* fix: accelerate custom-alphabet lenient Base64 decoding by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/120
* fix: reduce XXH3 packed batch detachment overhead by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/121
* fix: delay MurmurHash3 x64 SIMD dispatch until 512 bytes by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/122
* fix: restore Python buffer and batch throughput by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/123
* fix: typo in the performance viz image by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/124


**Full Changelog**: https://github.com/kozistr/hashcodecs-rs/compare/v1.4.0...v1.4.1

## [1.4.0] - 2026-09-10

### What's Changed
* refactor: flatten internal module layout by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/91
* refactor: prepare Base64 decoder policies once by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/92
* refactor: consolidate binding and dispatch cleanup by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/93
* refactor: simplify project module layout by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/94
* refactor: prepare codec policies and unify bindings by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/95
* refactor: accelerate Base64 codec hot paths by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/96
* fix: protect XXH3 batches from GC reentrancy by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/97
* refactor: unify Base64 decode execution by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/98
* refactor: flatten Base64 binding ownership by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/99
* refactor: improve XXH3 loads and internal naming by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/100
* refactor: reduce Base64 decoder setup and retry costs by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/101
* fix: preserve Base64 decode boundaries and restore ARM coverage by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/102
* refactor: keep XXH3 AVX2 tail chains in registers by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/103
* refactor: store AVX2 Base64 vectors in smaller groups by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/104
* fix: reduce Python overhead and align canonical decoding by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/106
* refactor: reduce cached AVX2 encoder setup by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/107
* feat: optimize XXH3 seeded and batch hashing by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/108
* Optimize AVX2 Base64 decoding by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/109
* refactor: optimize Python batch orchestration by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/110
* feat: optimize XXH3 batches and wrapped Base64 by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/111
* Fuse Base64 SIMD lookup paths and Murmur3 hex output by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/112
* fix: preserve custom alphabets and batch typing by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/113


**Full Changelog**: https://github.com/kozistr/hashcodecs-rs/compare/v1.3.0...v1.4.0

## [1.3.0] - 2026-09-04

### What's Changed
* chore: expand XXH3 benchmark coverage by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/61
* refactor: split Base64 decoder bindings by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/62
* refactor: declare Base64 binding schema by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/63
* perf: inspect exact CPython memoryviews directly by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/64
* refactor: avoid copying Base64 fallback inputs by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/65
* chore: strengthen runtime coverage and benchmarks by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/66
* fix: avoid unnecessary batch snapshots and scalar grouping by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/67
* refactor: generate Base64 binding metadata by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/68
* perf: remove advanced decode and batch allocations by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/69
* refactor: finish native codec cleanup by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/70
* chore: verify source distributions in CI by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/71
* fix: stabilize aliased Base64 decode inputs by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/72
* perf: remove Python batch input copies by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/73
* fix: use strict fast paths for decode-into by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/74
* refactor: streamline native bindings and benchmarks by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/75
* fix: restore XXH fast paths and wheel compatibility by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/76
* refactor: use four-lane AArch64 XXH3 accumulation by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/77
* refactor: clarify internal names and technical prose by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/78
* fix: restore Base64 batch encode throughput by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/79
* refactor: clarify internal naming by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/80
* refactor: simplify internal decode and dispatch paths by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/81
* fix: harden hashers and optimize codec paths by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/82
* refactor: centralize Python Base64 decode routing by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/83
* refactor: standardize Rust callback and input names by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/84
* refactor: clarify codec routing and CPU capabilities by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/85
* refactor: consolidate base64 batch ownership by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/86
* refactor: reduce XXH3 dispatch overhead by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/87
* Fix Base64 batch alias stabilization and AVX2 streaming stores by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/88
* fix: restore Base64 encode fast paths by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/89
* fix: restore Base64 memoryview batch throughput by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/90


**Full Changelog**: https://github.com/kozistr/hashcodecs-rs/compare/v1.2.1...v1.3.0

## [1.2.1] - 2026-08-26

### What's Changed
* fix: harden buffer and lenient decode paths by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/58
* Refactor Murmur SIMD and centralize XXH3 long dispatch by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/59
* Repair sdist verification and roll back unpublished 1.2.1 by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/60


**Full Changelog**: https://github.com/kozistr/hashcodecs-rs/compare/v1.2.0...v1.2.1

## [1.2.0] - 2026-08-25

### What's Changed
* fix: harden free-threaded bindings and API correctness by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/47
* feat: accelerate Python batch outputs by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/48
* feat: add native lenient Base64 decoding by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/49
* update: tune Python detach thresholds by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/50
* fix: harden Base64 binding edge cases by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/51
* fix: stabilize Base64 GIL release test by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/52
* feat: accelerate XXH3 batch remainders by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/53
* perf: refresh Base64 batch benchmarks by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/54
* perf: accelerate XXH3 long inputs by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/55
* perf: profile Base64 batch allocations by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/56
* refactor: organize Python binding infrastructure by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/57


**Full Changelog**: https://github.com/kozistr/hashcodecs-rs/compare/v1.1.0...v1.2.0

## [1.1.0] - 2026-08-23

### What's Changed
* chore: use trusted publishing for crates.io by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/44
* refactor: establish clean architecture boundaries by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/45
* feat: borrow contiguous Python buffers by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/46


**Full Changelog**: https://github.com/kozistr/hashcodecs-rs/compare/v1.0.0...v1.1.0

## [1.0.0] - 2026-08-22

### What's Changed
* Expand Python and Rust API documentation by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/36
* feat: move base64 batch aliases into Rust by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/37
* feat: support free-threaded Python wheels by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/38
* Update benchmark and Python support docs by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/39
* chore: reduce CI runner usage and latency by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/40
* build: prepare 1.0 release by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/41
* build: publish Rust crate from release workflow by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/42
* feat: expose namespaced Rust API by @kozistr in https://github.com/kozistr/hashcodecs-rs/pull/43


**Full Changelog**: https://github.com/kozistr/hashcodecs-rs/compare/v0.6.1...v1.0.0

## [0.6.1] - 2026-08-22

### Added

- Reusable output buffers for XXH3 batch operations.
- A Read the Docs site with Python and Rust API documentation.

## [0.6.0] - 2026-08-21

### Added

- SIMD-accelerated XXH3-64 and XXH3-128 APIs.
- Native one-shot and batch bindings built on the full CPython API.

### Changed

- Faster Base64 and XXH3 hot paths, including small XXH3 inputs and large AVX2 Base64 inputs.
- One runtime dispatch layer now selects SIMD backends for each codec and hash implementation.

## [0.5.0] - 2026-08-12

### Added

- Batch Base64 APIs that write into caller-provided buffers.

### Changed

- Faster unpadded Base64 and Python decoding paths with fewer aligned-input copies.
- Release validation now runs before packaging and publication.

## [0.4.0] - 2026-08-10

### Added

- CPython 3.15 support.
- Native Base64 batch APIs.

### Changed

- Faster SIMD Base64 codecs and mutable Python buffer handling.
- Simpler URL-safe Base64 wrappers.

## [0.3.0] - 2026-08-09

### Added

- Reusable Python output buffers for allocation-sensitive Base64 operations.

### Changed

- Faster AVX2 Base64 decoding and SIMD encoding paths.

## [0.2.0] - 2026-08-09

### Added

- Incremental MurmurHash3 hashers.
- SIMD implementations for each MurmurHash3 variant and additional codec backends.

### Fixed

- Short NEON Base64 blocks and scalar backend detection on non-x86 systems.

## [0.1.0] - 2026-08-09

### Added

- Initial Python and Rust APIs for Base64 and MurmurHash3.
- Runtime SIMD dispatch and platform-specific CPython wheels.

[Unreleased]: https://github.com/kozistr/hashcodecs-rs/compare/v1.6.0...HEAD
[1.6.0]: https://github.com/kozistr/hashcodecs-rs/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/kozistr/hashcodecs-rs/compare/v1.4.2...v1.5.0
[1.4.2]: https://github.com/kozistr/hashcodecs-rs/compare/v1.4.1...v1.4.2
[1.4.1]: https://github.com/kozistr/hashcodecs-rs/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/kozistr/hashcodecs-rs/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/kozistr/hashcodecs-rs/compare/v1.2.1...v1.3.0
[1.2.1]: https://github.com/kozistr/hashcodecs-rs/compare/v1.2.0...v1.2.1
[1.2.0]: https://github.com/kozistr/hashcodecs-rs/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/kozistr/hashcodecs-rs/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/kozistr/hashcodecs-rs/compare/v0.6.1...v1.0.0
[0.6.1]: https://github.com/kozistr/hashcodecs-rs/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/kozistr/hashcodecs-rs/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/kozistr/hashcodecs-rs/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/kozistr/hashcodecs-rs/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/kozistr/hashcodecs-rs/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/kozistr/hashcodecs-rs/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/kozistr/hashcodecs-rs/tree/v0.1.0
