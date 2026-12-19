from array import array
from collections.abc import Callable
from typing import Any

import pytest

import hashcodecs.murmur3 as murmur3


@pytest.mark.parametrize(
    ('digest', 'payload', 'expected'),
    [
        (murmur3.murmur3_32, bytearray(), 0),
        (murmur3.murmur3_32, b'hello', 0x248BFA47),
        (murmur3.murmur3_32, array('B', b'hello'), 0x248BFA47),
        (murmur3.murmur3_x86_128_digest, b'\x01\x02\x03', bytes.fromhex('e16401f6334213b5334213b5334213b5')),
        (murmur3.murmur3_x64_128_digest, b'\x01\x02\x03', bytes.fromhex('a937130eef3e641a659a233c404a4e49')),
    ],
    ids=['empty', 'x86_32', 'array', 'x86_128', 'x64_128'],
)
def test_known_digests(digest: Callable[..., object], payload: object, expected: object) -> None:
    assert digest(payload) == expected


@pytest.mark.parametrize(
    ('digest', 'constructor'),
    [
        (murmur3.murmur3_32, murmur3.murmur3_x86_32),
        (murmur3.murmur3_x86_128_digest, murmur3.murmur3_x86_128),
        (murmur3.murmur3_x64_128_digest, murmur3.murmur3_x64_128),
    ],
    ids=['x86_32', 'x86_128', 'x64_128'],
)
def test_strided_buffers(digest: Callable[..., object], constructor: Callable[..., Any]) -> None:
    noncontiguous = memoryview(b'h.e.l.l.o.')[::2]
    assert digest(noncontiguous) == digest(b'hello')
    assert constructor(noncontiguous).digest() == constructor(b'hello').digest()
