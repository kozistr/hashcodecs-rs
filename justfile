set windows-shell := ['powershell.exe', '-NoLogo', '-Command']

docs_requirements := 'docs/requirements.txt'

cargo_flags := '-- --format=terse'
coverage_exclude := 'avx512\.rs$'

default:
    @just --list

# Start the local documentation server at http://127.0.0.1:8000.
docs:
    uv run --no-project --with-requirements {{ docs_requirements }} zensical serve

# Build the Read the Docs site without serving it.
docs-build:
    uv run --no-project --with-requirements {{ docs_requirements }} zensical build --strict

format:
    cargo fmt --all
    cargo fmt --manifest-path fuzz/Cargo.toml
    uv run --frozen --no-sync ruff check --fix .
    uv run --frozen --no-sync ruff format .

format-check: rust-format-check python-format-check

rust-format-check:
    cargo fmt --all --check
    cargo fmt --manifest-path fuzz/Cargo.toml --check

python-format-check:
    uv run --frozen --no-sync ruff format --check .

lint: rust-lint python-lint

rust-lint:
    cargo clippy -- -D warnings
    cargo clippy --features jvm -- -D warnings
    cargo clippy --workspace --all-targets --features python -- -D warnings
    cargo clippy --manifest-path fuzz/Cargo.toml --bins --locked -- -D warnings

python-lint:
    uv run --frozen --no-sync ruff check .
    uv run --frozen --no-sync ty check
    uv run --frozen --no-sync python tools/generate_api_metadata.py --check

test: test-rust
    uv run python tools/install_local_wheel.py
    uv run --frozen --no-sync pytest tests --cov --cov-report=term:skip-covered

test-rust:
    cargo test --features python {{ cargo_flags }}

# Test a freshly built wheel for the selected uv interpreter.
test-python report='term':
    uv run --frozen --no-editable --reinstall-package hashcodecs pytest tests --cov --cov-report="{{ report }}"

coverage:
    # Use one core test binary to avoid conflicting generic coverage maps.
    cargo llvm-cov --lib --no-default-features --fail-under-lines 100 --ignore-filename-regex '{{ coverage_exclude }}' --show-missing-lines {{ cargo_flags }}

coverage-report +args:
    cargo llvm-cov report --ignore-filename-regex '{{ coverage_exclude }}' {{ args }}

test-release:
    cargo test --release --features python {{ cargo_flags }}

# Build and verify a wheel from an extracted source distribution.
verify-sdist:
    uv run --frozen --no-sync python tools/verify_sdist.py

# Run the fast local quality gates and a strict documentation build.
check: format-check lint test docs-build

# Run the full pre-PR checks, including extracted-sdist verification.
full-check: check test-release coverage verify-sdist

build:
    uv build --sdist --wheel

bench-base64:
    cargo bench --manifest-path benches/Cargo.toml --bench base64 -- '^(standard|urlsafe)_(encode|decode)/'

bench-murmur3:
    cargo bench --manifest-path benches/Cargo.toml --bench murmur3

bench-xxhash:
    cargo bench --manifest-path benches/Cargo.toml --bench xxhash -- '^(xxh3_(64|128)/(17|33|64|65|97|129|240|1024|4096|1048576|8388608)/|xxh3_batch/((2|3)_items/(1024|4096|1048576)|32_items/(64|1024|4096|1048576))/)'
