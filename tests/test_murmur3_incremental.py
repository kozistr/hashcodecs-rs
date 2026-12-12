import sys
from collections.abc import Callable
from typing import Any

import pytest

import hashcodecs
import hashcodecs.murmur3 as murmur3

HasherCase = tuple[Callable[..., Any], Callable[..., bytes], str, int, int]


@pytest.fixture(
    params=[
        (
            murmur3.murmur3_x86_32,
            lambda data, seed=0: murmur3.murmur3_32(data, seed).to_bytes(4, 'little'),
            'murmur3_x86_32',
            4,
            4,
        ),
        (murmur3.murmur3_x86_128, murmur3.murmur3_x86_128_digest, 'murmur3_x86_128', 16, 16),
        (murmur3.murmur3_x64_128, murmur3.murmur3_x64_128_digest, 'murmur3_x64_128', 16, 16),
    ],
    ids=lambda case: case[2],
)
def hasher_case(request: pytest.FixtureRequest) -> HasherCase:
    return request.param


def test_hasher_metadata_and_digest_formats(hasher_case: HasherCase) -> None:
    constructor, one_shot, name, digest_size, block_size = hasher_case
    hasher = constructor(memoryview(b'prefix'), 42)
    assert hasher.update(bytearray(b'-suffix')) is None
    expected = one_shot(b'prefix-suffix', 42)
    assert hasher.digest() == expected
    assert hasher.hexdigest() == expected.hex()
    assert hasher.digest() == expected
    assert hasher.name == name
    assert hasher.digest_size == digest_size
    assert hasher.block_size == block_size

    assert constructor().digest() == one_shot(b'')


@pytest.mark.parametrize('length', [3, 4, 15, 16, 17])
def test_hasher_copy_preserves_independent_state(hasher_case: HasherCase, length: int) -> None:
    constructor, one_shot, *_ = hasher_case
    prefix = b'p' * length
    original = constructor(prefix, seed=42)
    snapshot = original.copy()

    assert original.digest() == one_shot(prefix, 42)
    assert original.update(b'') is None
    original.update(b'-original')
    snapshot.update(b'-snapshot')
    assert original.digest() == one_shot(prefix + b'-original', 42)
    assert snapshot.digest() == one_shot(prefix + b'-snapshot', 42)


def test_chunked_updates_match_one_shot_at_block_boundaries(hasher_case: HasherCase) -> None:
    _, one_shot, name, *_ = hasher_case
    constructor = getattr(hashcodecs, name)

    for length in range(65):
        payload = bytes((index * 43 + 5) & 0xFF for index in range(length))
        actual = constructor(seed=0xFEEDBEEF)
        for offset in range(0, length, 3):
            actual.update(payload[offset : offset + 3])
        assert actual.digest() == one_shot(payload, 0xFEEDBEEF), f'{length=}'


def test_hasher_rejects_invalid_inputs(hasher_case: HasherCase) -> None:
    constructor, *_ = hasher_case
    with pytest.raises(TypeError):
        constructor([1, 2, 3])
    with pytest.raises(OverflowError):
        constructor(seed=-1)
    with pytest.raises(TypeError):
        constructor().update([1, 2, 3])


@pytest.mark.skipif(sys.version_info < (3, 12), reason='requires Python buffer callbacks')
def test_reject_reentrant_updates(hasher_case: HasherCase) -> None:
    constructor, *_ = hasher_case
    hasher = constructor(b'prefix')

    class Reentrant:
        def __buffer__(self, flags: int) -> memoryview:
            with pytest.raises(RuntimeError, match='borrowed'):
                hasher.update(b'ignored')
            with pytest.raises(RuntimeError, match='borrowed'):
                hasher.digest()
            return memoryview(b'-suffix')

    hasher.update(Reentrant())
    assert hasher.digest() == constructor(b'prefix-suffix').digest()
