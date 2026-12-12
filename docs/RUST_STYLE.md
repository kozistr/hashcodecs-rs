# Rust style

Follow the [repository guidelines](https://github.com/kozistr/hashcodecs-rs/blob/main/AGENTS.md)
and the Rust conventions below. Favor direct application code and apply API design guidance most
strictly to public library interfaces.

## Formatting and review

- Use stable Rust and the checked-in
  [rustfmt configuration](https://github.com/kozistr/hashcodecs-rs/blob/main/rustfmt.toml). Write
  lowercase hex, escape invisible characters, and format macro matchers where supported. Reserve
  `#[rustfmt::skip]` for generated code or meaningful alignment.
- Keep the Cargo module tree and feature-gated Python bindings. Name leaf modules for their main
  item. Keep parent modules focused on re-exports, dispatch, and binding coordination.
- Group imports by immediate module and scope traits locally when practical. Import unambiguous
  types directly and qualify external free functions when it clarifies their origin. Distinctive
  algorithm helpers may be imported directly. Reserve globs for architecture intrinsics, `super::*`
  in tests, facade re-exports, and the PyO3 prelude.
- Follow the [workspace lint policy](https://github.com/kozistr/hashcodecs-rs/blob/main/Cargo.toml),
  which the isolated fuzz workspace mirrors. Enable opt-in Clippy lints individually, scope
  suppressions to the smallest affected item, and give a `reason`. Review conventions the tools
  cannot enforce.

## APIs and implementation

- Prefer borrowing and reusable storage. Clone when an owned copy is needed and use `Rc` or `Arc`
  for shared ownership. Preserve contiguous `&[u8]` inputs, exact `&mut [u8]` outputs, allocating
  APIs, and documented hash word order. Generalize to iterators or `Into` only for a concrete caller
  benefit backed by performance review.
- Use newtypes for distinct concepts and named fields when tuple positions obscure meaning.
  Destructure short-lived tuples locally. Use enums for unclear public flags while preserving
  kernel-specific mode flags, const generics, function pointers, inlining, and feature gates where
  needed.
- Derive useful standard traits and provide `Default` for meaningful defaults. Prefer inherent
  methods for type-specific behavior and use the `Ext` suffix for extension traits. Evaluate
  generics and `dyn Trait` against the actual call path and code size. Use idiomatic constructors,
  conversions, and accessors, descriptive lifetime and type parameters, and established algorithm
  and instruction names.
- Document public behavior, errors, and panics. Add examples where they clarify use. Pair companion
  APIs such as `len` and `is_empty`, and respect dependency `#[doc(hidden)]` items. Treat public
  `const` as a compatibility commitment. Choose `#[non_exhaustive]` according to how each public
  type is expected to evolve, and review changes to existing matching or construction for
  compatibility. Keep internal backend enums exhaustive. Add `#[must_use]` when callers need the
  result and its type lacks the attribute.
- Use `Option` for ordinary absence, `Result` for recoverable errors, and panics for broken
  invariants. Match known variants directly and explain invariant failures in `expect` or
  assertions. Tests may use `unwrap` where success is clear. Annotate unclear inferred types, keep
  loops and iterator chains readable, and use `format!` or `write!` for interpolation.
- Prefer ordinary Rust, then `macro_rules!`, then other code generation, with procedural macros
  last. Keep binding generation and SIMD macros where they prevent duplicated contracts. Edit
  templates and regenerate outputs to preserve generated interfaces. Treat poisoned mutexes as
  failures and perform runtime initialization through explicit entry points.

## Tests

- Place unit tests in a `#[cfg(test)] mod tests` block at the bottom of the file they exist.
- Put integration tests in a top-level `tests/` directory.
- If multiple integration test files need shared setup code, put it in `tests/common/mod.rs` rather than `tests/common.rs`.
- Include code examples in `///` doc comments.
- Use descriptive, behavior-focused names. Follow a pattern such as `<unit>_<scenario>_<expected_outcome>`, while keeping its name short and compact.
- Follow the Arange-Act-Assert (AAA) pattern.
- Prefer `assert_eq!` and `assert_ne!` over `assert!(a == b)`.
- Return `Result<(), E>` instead of calling `.unwrap()`.
- Scope `#[should_panic]` with expected.
- Use table-driven tests for input/output matrices. Iterate over a slice of `(input, expected)` tuples for straightforward cases.

## Safety and performance

- Keep unsafe code behind safe entry points and follow the [memory contracts](SAFETY.md), including
  CPython buffer ownership and stabilization. Use unsafe code when intrinsics, FFI, output
  initialization, or measured performance require it. Explain why safe Rust is insufficient.
  Document safety preconditions and explain bounds, initialization, ownership, and CPU feature
  invariants where they are established. State shared invariants once and use local `SAFETY:`
  comments for operation-specific details.
- Keep panic containment at CPython FFI entry points and handle ordinary failures explicitly.
  Scope panic catching to these boundaries, prevent unwinding across the C ABI, and preserve valid
  state when a panic is caught.
- When a refactor can affect performance, compare affected groups against the starting revision on
  the same host with the same toolchain and flags. Resolve repeatable regressions and verify
  dispatch changes on affected architectures. Use the existing test harnesses and follow the
  repository validation and timing rules.
