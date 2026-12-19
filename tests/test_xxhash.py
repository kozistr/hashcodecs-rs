import pytest

import hashcodecs


def test_empty_digests() -> None:
    assert hashcodecs.xxh3_64(b'') == 0x2D06800538D394C2
    assert hashcodecs.xxh3_64(bytearray()) == 0x2D06800538D394C2
    assert hashcodecs.xxh3_128(b'') == 0x99AA06D3014798D86001C324468D497F


@pytest.mark.parametrize(
    ('bits', 'expected'),
    [(64, 0x241E5D5372565724), (128, 0xF7209D113313B8877E4D66691B80364D)],
)
def test_seed_bounds(bits: int, expected: int) -> None:
    one_shot = getattr(hashcodecs, f'xxh3_{bits}')
    batch = getattr(hashcodecs, f'xxh3_{bits}_batch')
    batch_into = getattr(hashcodecs, f'xxh3_{bits}_batch_into')
    seed = (1 << 64) - 1
    output = bytearray(bits // 8)
    assert one_shot(b'hello', seed) == expected
    assert batch([b'hello'], seed) == [expected]
    assert batch_into([b'hello'], output, seed) == len(output)
    assert int.from_bytes(output, 'little') == expected

    class IndexSeed:
        def __index__(self) -> int:
            return 42

    for function, args in (
        (one_shot, (b'hello',)),
        (batch, ([b'hello'],)),
        (batch_into, ([b'hello'], output)),
    ):
        for invalid in (-1, 1 << 64):
            with pytest.raises(OverflowError):
                function(*args, seed=invalid)
        for invalid in (None, 1.0, IndexSeed()):
            with pytest.raises(TypeError):
                function(*args, seed=invalid)

    assert int.from_bytes(output, 'little') == expected
