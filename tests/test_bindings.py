import ast
import inspect
from collections.abc import Callable
from pathlib import Path

import pytest

import hashcodecs
from hashcodecs import base64, murmur3, xxhash


def test_public_exports() -> None:
    stub = Path(hashcodecs.__file__).with_name('_hashcodecs.pyi')
    declarations = ast.parse(stub.read_text(encoding='utf-8'), filename=str(stub))
    expected = {node.name: node for node in declarations.body if isinstance(node, (ast.FunctionDef, ast.ClassDef))}

    assert set(expected) == set(hashcodecs.__all__)
    assert set(expected) == set(base64.__all__) | set(murmur3.__all__) | set(xxhash.__all__)

    for module in (base64, murmur3, xxhash):
        for name in module.__all__:
            member = getattr(module, name)
            declaration = expected[name]
            assert member is getattr(hashcodecs, name), name
            assert member.__module__ == module.__name__, name
            assert member.__doc__, name
            assert member.__doc__ == ast.get_docstring(declaration, clean=True), name
            is_native = inspect.isclass if isinstance(declaration, ast.ClassDef) else inspect.isbuiltin
            assert is_native(member), name


@pytest.mark.parametrize(
    'function',
    [
        murmur3.murmur3_32,
        murmur3.murmur3_x86_128_digest,
        murmur3.murmur3_x64_128_digest,
        xxhash.xxh3_64,
        xxhash.xxh3_128,
    ],
)
def test_hash_arguments(function: Callable[..., object]) -> None:
    assert str(inspect.signature(function)) == '(s, seed=0)'
    expected = function(b'hello', 42)
    assert function(s=b'hello', seed=42) == expected
    assert function(bytearray(b'hello'), seed=42) == expected
    assert function(memoryview(b'hello'), 42) == expected

    for args, kwargs in (
        ((), {}),
        ((b'hello',), {'s': b'hello'}),
        ((b'hello', 42), {'seed': 42}),
        ((b'hello',), {'unknown': 42}),
        (([1, 2, 3],), {}),
    ):
        with pytest.raises(TypeError):
            function(*args, **kwargs)


class Keyword(str):
    __hash__ = str.__hash__

    def __eq__(self, other: object) -> bool:
        raise AssertionError('binding keyword matching must not call __eq__')

    def __len__(self) -> int:
        raise AssertionError('binding keyword matching must not call __len__')


@pytest.mark.parametrize(
    ('function', 'value', 'options'),
    [
        (hashcodecs.standard_b64encode, b'hello', {}),
        (hashcodecs.b64encode, b'hello', {'altchars': b'-_', 'padded': False}),
        (hashcodecs.urlsafe_b64encode, b'hello', {'padded': False}),
        (hashcodecs.standard_b64decode, b'aGVsbG8=', {}),
        (hashcodecs.b64decode, b'aGVsbG8=', {'validate': True, 'canonical': True}),
        (hashcodecs.urlsafe_b64decode, b'aGVsbG8=', {}),
        (hashcodecs.murmur3_32, b'hello', {'seed': 42}),
        (hashcodecs.murmur3_x86_128_digest, b'hello', {'seed': 42}),
        (hashcodecs.murmur3_x64_128_digest, b'hello', {'seed': 42}),
        (hashcodecs.xxh3_64, b'hello', {'seed': 42}),
        (hashcodecs.xxh3_128, b'hello', {'seed': 42}),
    ],
)
@pytest.mark.parametrize('keyword_type', [str, Keyword])
def test_keyword_strings(
    function: Callable[..., object], value: bytes, options: dict[str, object], keyword_type: type[str]
) -> None:
    expected = function(value, **options)
    # Build fresh names as well as str subclasses; neither requires interning.
    keywords = {keyword_type((name + '!')[:-1]): option for name, option in {'s': value, **options}.items()}
    assert function(**keywords) == expected
    assert function(**dict(reversed(keywords.items()))) == expected

    with pytest.raises(TypeError, match='multiple values'):
        function(value, **keywords)


@pytest.mark.parametrize(
    ('function', 'name'),
    # Murmur3 and XXH3 share the same keyword schema.
    [
        (function, name)
        for function in (hashcodecs.b64encode, hashcodecs.murmur3_32)
        for name in ('', 'S', 's\x00', 'seéd', 'seed\x00', '\uff53', '😀', '\ud800')
    ]
    + [(hashcodecs.xxh3_64, name) for name in ('s\x00', 'seed\x00')],
)
@pytest.mark.parametrize('keyword_type', [str, Keyword])
def test_unknown_keywords(function: Callable[..., object], name: str, keyword_type: type[str]) -> None:
    with pytest.raises(TypeError, match='unexpected keyword argument'):
        function(b'hello', **{keyword_type(name): 0})


@pytest.mark.parametrize(
    'function', [hashcodecs.murmur3_32, hashcodecs.murmur3_x86_128_digest, hashcodecs.murmur3_x64_128_digest]
)
def test_murmur3_seed_bounds(function: Callable[..., object]) -> None:
    class IntSeed(int):
        def __index__(self) -> int:
            raise AssertionError('integer seed conversion must not call __index__')

    class IndexSeed:
        def __index__(self) -> int:
            return 42

    for seed in (0, 1, (1 << 30) - 1, 1 << 30, (1 << 32) - 1):
        expected = function(b'hello', seed)
        assert function(s=b'hello', seed=IntSeed(seed)) == expected

    assert function(b'hello', False) == function(b'hello', 0)
    assert function(b'hello', True) == function(b'hello', 1)

    for seed in (-1, 1 << 32, (1 << 64) - 1, 1 << 64):
        with pytest.raises(OverflowError):
            function(b'hello', seed=seed)

    for invalid in (None, 1.0, IndexSeed()):
        with pytest.raises(TypeError):
            function(b'hello', seed=invalid)
