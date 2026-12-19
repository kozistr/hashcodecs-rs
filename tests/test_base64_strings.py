import base64 as stdlib_base64
import binascii
from collections.abc import Callable
from functools import partial

import pytest
from base64_compat_harness import Raised, Returned, observe_call

import hashcodecs.base64 as base64

dynamic_b64decode_into: Callable[..., int] = base64.b64decode_into


@pytest.mark.parametrize('api', ['b64decode', 'b64decode_into', 'b64decode_batch', 'b64decode_batch_into'])
@pytest.mark.parametrize('text', ['é', '\ud800'])
def test_subclass_ascii_errors(api: str, text: str) -> None:
    class StringSubclass(str):
        pass

    value = StringSubclass(text)
    args = ([value],) if 'batch' in api else (value,)
    if api.endswith('_into'):
        args += ([bytearray(16)],) if 'batch' in api else (bytearray(16),)
    with pytest.raises(ValueError, match='ASCII') as error:
        getattr(base64, api)(*args)
    with pytest.raises(ValueError, match='ASCII') as reference:
        stdlib_base64.b64decode(value)
    assert type(error.value) is type(reference.value)
    assert str(error.value) == str(reference.value)


@pytest.mark.parametrize('api', ['b64decode', 'b64decode_into', 'b64decode_batch', 'b64decode_batch_into'])
@pytest.mark.parametrize('exception', [RuntimeError, ValueError, UnicodeDecodeError])
def test_subclass_encode_errors(api: str, exception: type[Exception]) -> None:
    failure = (
        UnicodeDecodeError('ascii', b'\xff', 0, 1, 'custom decode failure')
        if exception is UnicodeDecodeError
        else exception('custom encode failure')
    )

    class RaisingString(str):
        def encode(self, encoding: str = 'utf-8', errors: str = 'strict') -> bytes:
            raise failure

    value = RaisingString('YWJj')
    args = ([value],) if 'batch' in api else (value,)
    if api.endswith('_into'):
        args += ([bytearray(16)],) if 'batch' in api else (bytearray(16),)
    with pytest.raises(exception) as error:
        getattr(base64, api)(*args)
    assert error.value is failure


@pytest.mark.parametrize(
    'length', [0, 1, 2, 3, 11, 12, 13, 23, 24, 25, 47, 48, 49, 63, 64, 65, 95, 96, 97, 255, 256, 257, 262145]
)
@pytest.mark.parametrize('validate', [False, True])
@pytest.mark.parametrize('altchars', [None, b'-_', b'@#'])
def test_ascii_boundaries(length: int, validate: bool, altchars: bytes | None) -> None:
    payload = (bytes(range(256)) * (length // 256 + 1))[:length]
    encoded = stdlib_base64.b64encode(payload, altchars).decode('ascii')
    assert base64.b64decode(encoded, altchars, validate=validate) == payload
    if not validate and altchars is None:
        assert base64.standard_b64decode(encoded) == payload
    if not validate and altchars == b'-_':
        assert base64.urlsafe_b64decode(encoded, padded=True) == payload
    for slack in (0, 7):
        output = bytearray(b'\xa5' * (length + slack))
        assert base64.b64decode_into(encoded, output, altchars, validate=validate) == length
        assert output == payload + b'\xa5' * slack
        if not validate and altchars is None:
            output[:] = b'\xa5' * len(output)
            assert base64.standard_b64decode_into(encoded, output) == length
            assert output == payload + b'\xa5' * slack
        if not validate and altchars == b'-_':
            output[:] = b'\xa5' * len(output)
            assert base64.urlsafe_b64decode_into(encoded, output, padded=True) == length
            assert output == payload + b'\xa5' * slack

    if length:
        output = bytearray(b'\xa5' * (length - 1))
        with pytest.raises(ValueError, match='Base64 output requires'):
            base64.b64decode_into(encoded, output, altchars, validate=validate)
        assert output == b'\xa5' * (length - 1)


@pytest.mark.parametrize('validate', [False, True])
@pytest.mark.parametrize(
    ('text', 'altchars'),
    # Text errors use both standard and custom decoding. Exercise alphabet
    # translation and invalid option lengths independently of those errors.
    [
        (text, altchars)
        for text in (
            'é',
            '\u0100',
            '\U0001f600',
            '\ud800',
            'A',
            'AA=',
            '=AAA',
            'AA==A',
            'AB==',
            'YW\x00Jj',
            'YWJj\r\n',
            'YW!Jj',
            '+/8=',
            '-_8=',
            '@#8=',
        )
        for altchars in (None, b'@#')
    ]
    + [
        ('+/8=', b'+/'),
        ('-_8=', b'-_'),
        ('+/8=', b'=='),
        ('+/8=', b'A_'),
        ('+/8=', b'++'),
        ('+/8=', b'/+'),
        ('+/8=', b'\x00\xff'),
    ]
    + [(text, altchars) for text in ('YWJj', 'é') for altchars in (b'', b'_', b'abc')],
)
def test_exact_strings(text: str, validate: bool, altchars: bytes | None) -> None:
    reference = observe_call(partial(stdlib_base64.b64decode, text, altchars, validate=validate))
    assert observe_call(partial(base64.b64decode, text, altchars, validate=validate)) == reference
    if isinstance(reference.outcome, Raised):
        output = bytearray(b'\xa5' * 16)
        assert observe_call(partial(base64.b64decode_into, text, output, altchars, validate=validate)) == reference
        return

    expected = reference.outcome.value
    assert isinstance(expected, bytes)
    output = bytearray(b'\xa5' * (len(expected) + 7))
    actual = observe_call(partial(base64.b64decode_into, text, output, altchars, validate=validate))
    assert actual.outcome == Returned(int, len(expected))
    assert actual.warnings == reference.warnings
    assert output == expected + b'\xa5' * 7


@pytest.mark.parametrize(('text', 'error'), [('A', binascii.Error), ('é', ValueError), ('\ud800', ValueError)])
def test_urlsafe_string_errors(text: str, error: type[ValueError]) -> None:
    with pytest.raises(error) as reference:
        stdlib_base64.urlsafe_b64decode(text)
    with pytest.raises(type(reference.value)) as actual:
        base64.urlsafe_b64decode(text)
    assert actual.value.args == reference.value.args

    output = bytearray(b'....')
    with pytest.raises(type(reference.value)) as actual:
        base64.urlsafe_b64decode_into(text, output)
    assert actual.value.args == reference.value.args
    assert output == b'....'


@pytest.mark.parametrize('text', ['YWJj', 'é', '\ud800'])
@pytest.mark.parametrize('altchars', [None, b'-_', b'@#'])
def test_normalization_before_callbacks(text: str, altchars: bytes | None) -> None:
    events: list[str] = []
    output = bytearray(8)

    class Validation:
        def __bool__(self) -> bool:
            events.append('validate')
            output.clear()
            return True

    with pytest.raises(ValueError, match=r'Base64 output requires|ASCII') as actual:
        dynamic_b64decode_into(text, output, altchars, validate=Validation())
    if text == 'YWJj':
        assert events == ['validate']
        assert output == b''
        assert 'Base64 output requires' in str(actual.value)
    else:
        assert events == []
        assert output == bytearray(8)
        with pytest.raises(ValueError, match='ASCII') as reference:
            stdlib_base64.b64decode(text)
        assert actual.value.args == reference.value.args
