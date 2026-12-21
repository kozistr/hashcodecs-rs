# Architecture

`hashcodecs` is a native Rust library for Base64 encoding and decoding, MurmurHash3, and XXH3. Its Python extension
and Rust API share one algorithm core, designed for portable performance, predictable results, and efficient use
of caller-owned buffers.

## System structure

```mermaid
flowchart TB
    accTitle: hashcodecs system architecture
    accDescr: Rust and Python applications access a shared Rust core through their respective interfaces.
    RustApp([Rust app])
    PythonApp([Python app])

    subgraph Library[hashcodecs]
        RustAPI[Rust API]
        PythonAPI["Python API<br/>CPython bindings"]
        Core["Shared Rust core<br/>Base64 · MurmurHash3 · XXH3"]

        RustAPI --> Core
        PythonAPI --> Core
    end

    RustApp --> RustAPI
    PythonApp --> PythonAPI
```

The Rust core defines algorithm behavior and owns native execution. The Python interface adapts Python objects,
buffers, errors, and interpreter semantics to that core. Rust applications can use the library independently
of CPython.

## CPU dispatch and portability

```mermaid
flowchart TB
    accTitle: Algorithm-specific CPU dispatch
    accDescr: Each algorithm selects supported kernels using shared CPU capabilities and the requested operation.
    Capabilities[Cached CPU capabilities]
    Operation[Operation and input] --> Dispatch[Per-algorithm dispatch]
    Capabilities -.-> Dispatch
    Dispatch -->|Vector work| SIMD[SIMD backend]
    Dispatch -->|Fallback or scalar work| Scalar[Scalar backend]
    SIMD --> Result[Canonical result]
    Scalar --> Result
```

CPU capability detection is shared, while each algorithm controls kernel selection according to its own
requirements and the workload. SIMD accelerates eligible work on supported CPUs, with scalar processing
available across architectures. All backends preserve the same algorithm semantics.

## Python ownership and concurrency

```mermaid
sequenceDiagram
    accTitle: Python call lifecycle
    accDescr: The bindings establish safe buffer access, invoke native processing, and return results to Python.
    participant Caller as Python caller
    participant Bindings as CPython bindings
    participant Core as Rust core
    Caller->>Bindings: Arguments and optional destination
    Note over Bindings: Validate and secure buffer access
    Bindings->>Core: Stable input bytes
    Core-->>Bindings: Result or written output
    Note over Bindings: Publish results safely
    Bindings-->>Caller: Result or error
```

The bindings borrow input storage where safe and synchronize or copy it when necessary. They manage interpreter
attachment and object lifetimes, including on free-threaded CPython. Native operations execute in the caller's
thread, while batching and reusable output buffers reduce setup and allocation costs.

## Design references

- **Algorithms and API contracts** — [Base64](base64.md), [MurmurHash3](murmur3.md), and [XXH3](xxh3.md)
- **Supported environments and API stability** — [Compatibility](compatibility.md)
- **Performance and measurement** — [Performance](performance.md)
- **Correctness and safety verification** — [Memory safety](SAFETY.md)
