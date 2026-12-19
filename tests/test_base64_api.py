import base64 as stdlib_base64
import binascii
import inspect
import os
import subprocess
import sys
import sysconfig
import warnings
from collections.abc import Callable
from pathlib import Path

import pytest

import hashcodecs.base64 as base64

dynamic_b64encode: Callable[..., bytes] = base64.b64encode

dynamic_b64decode: Callable[..., bytes] = base64.b64decode

dynamic_b64decode_into: Callable[..., int] = base64.b64decode_into

dynamic_standard_b64encode: Callable[..., bytes] = base64.standard_b64encode

dynamic_urlsafe_b64encode: Callable[..., bytes] = base64.urlsafe_b64encode

dynamic_standard_b64decode: Callable[..., bytes] = base64.standard_b64decode

PYTHON_315 = sys.version_info >= (3, 15)

ALTCHARS_ERROR = ValueError if PYTHON_315 else AssertionError


@pytest.mark.parametrize(
    'length', [0, 1, 2, 3, 11, 12, 13, 23, 24, 25, 47, 48, 49, 63, 64, 65, 95, 96, 97, 255, 256, 257, 1023, 1024, 1025]
)
@pytest.mark.parametrize('urlsafe', [False, True], ids=['standard', 'urlsafe'])
def test_block_boundaries(length: int, urlsafe: bool) -> None:
    payload = bytes((index * 37 + 11) & 0xFF for index in range(length))
    encode = base64.urlsafe_b64encode if urlsafe else base64.b64encode
    decode = base64.urlsafe_b64decode if urlsafe else base64.b64decode
    encode_into = base64.urlsafe_b64encode_into if urlsafe else base64.b64encode_into
    decode_into = base64.urlsafe_b64decode_into if urlsafe else base64.b64decode_into
    reference = stdlib_base64.urlsafe_b64encode if urlsafe else stdlib_base64.b64encode
    expected = reference(payload)

    assert encode(payload) == expected
    assert decode(expected) == payload
    if not urlsafe:
        assert base64.standard_b64encode(payload) == expected
        assert base64.standard_b64decode(expected.decode('ascii')) == payload

    for extra in (0, 1):
        encoded = bytearray(b'\xa5' * (len(expected) + extra))
        decoded = bytearray(b'\xa5' * (length + extra))
        assert encode_into(payload, encoded) == len(expected)
        assert encoded == expected + b'\xa5' * extra
        assert decode_into(expected, decoded) == length
        assert decoded == payload + b'\xa5' * extra


@pytest.mark.skipif(
    sys.platform != 'linux' or sysconfig.get_config_var('Py_GIL_DISABLED'),
    reason='requires Linux address-space limits and the system allocator',
)
def test_encode_allocation_failure(tmp_path: Path) -> None:
    result = subprocess.run(
        [
            sys.executable,
            '-c',
            """
import os
import resource
from pathlib import Path

from hashcodecs import standard_b64encode

payload = bytes(8 * 1024 * 1024)
pages = int(Path('/proc/self/statm').read_text().split()[0])
limit = pages * os.sysconf('SC_PAGE_SIZE') + 1024 * 1024
_, hard = resource.getrlimit(resource.RLIMIT_AS)
resource.setrlimit(resource.RLIMIT_AS, (limit, hard))
try:
    standard_b64encode(payload)
except MemoryError:
    pass
else:
    raise AssertionError('output allocation must fail')
""",
        ],
        cwd=tmp_path,
        env={**os.environ, 'PYTHONMALLOC': 'malloc'},
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )
    assert result.returncode == 0, result.stderr


@pytest.mark.parametrize('length', [0, 1, 2, 15, 16, 17, 262144, 262145])
def test_bytearray_encode(length: int) -> None:
    payload = (bytes(range(256)) * (length // 256 + 1))[:length]
    assert base64.b64encode(bytearray(payload)) == stdlib_base64.b64encode(payload)


@pytest.mark.parametrize('length', [0, 1, 2, 191, 192, 193, 262144, 262145])
@pytest.mark.parametrize('validate', [False, True])
def test_bytearray_decode(length: int, validate: bool) -> None:
    payload = (bytes(range(256)) * (length // 256 + 1))[:length]
    encoded = stdlib_base64.b64encode(payload)
    assert base64.b64decode(bytearray(encoded), validate=validate) == payload


def test_alphabets() -> None:
    assert base64.urlsafe_b64encode(b'\xfb\xff') == b'-_8='
    assert base64.urlsafe_b64decode(b'-_8=') == b'\xfb\xff'
    assert base64.b64decode(b'-_8=', b'-_', validate=True) == b'\xfb\xff'
    assert base64.b64decode(b'YWJj', padded=False) == b'abc'
    assert base64.b64encode(b'\xfb\xff', bytearray(b'@#')) == b'@#8='
    with warnings.catch_warnings():
        warnings.simplefilter('ignore')
        assert base64.b64decode(b'++8=', b'-_', validate=True) == b'\xfb\xef'
        assert base64.b64decode(b'//8=', b'-_', validate=True) == b'\xff\xff'
        assert base64.b64decode(b'+-8=', b'-_', validate=True) == stdlib_base64.b64decode(
            b'+-8=', b'-_', validate=True
        )
    assert base64.b64decode(b'-_8=', '-_', validate=True) == b'\xfb\xff'
    assert base64.b64decode(b'++8=', b'++') == stdlib_base64.b64decode(b'++8=', b'++')
    assert base64.b64decode(b'++8=', b'++', validate=True) == stdlib_base64.b64decode(b'++8=', b'++', validate=True)
    assert base64.b64encode(b'\xfb\xff', b'@#') == b'@#8='
    assert base64.b64encode(b'\xfb\xff', b'/+') == b'/+8='
    assert base64.b64encode(b'\xfb\xff', b'+/') == b'+/8='
    assert base64.b64decode(b'+/8=', b'+/', validate=True) == b'\xfb\xff'


def test_signatures() -> None:
    padded_default = 'False' if PYTHON_315 else 'True'
    expected = {
        'b64decode': "(s, altchars=None, validate=['NOT SPECIFIED'], *, padded=True, "
        "ignorechars=['NOT SPECIFIED'], canonical=False)",
        'b64decode_batch': '(items, altchars=None, validate=False)',
        'b64decode_batch_into': '(items, outputs, altchars=None, validate=False)',
        'b64decode_into': "(s, output, altchars=None, validate=['NOT SPECIFIED'], *, padded=True, "
        "ignorechars=['NOT SPECIFIED'], canonical=False)",
        'b64encode': '(s, altchars=None, *, padded=True, wrapcol=0)',
        'b64encode_batch': '(items, altchars=None)',
        'b64encode_batch_into': '(items, outputs, altchars=None)',
        'b64encode_into': '(s, output, altchars=None, *, padded=True, wrapcol=0)',
        'standard_b64decode': '(s)',
        'standard_b64decode_batch': '(items)',
        'standard_b64decode_batch_into': '(items, outputs)',
        'standard_b64decode_into': '(s, output)',
        'standard_b64encode': '(s)',
        'standard_b64encode_batch': '(items)',
        'standard_b64encode_batch_into': '(items, outputs)',
        'standard_b64encode_into': '(s, output)',
        'urlsafe_b64decode': f'(s, *, padded={padded_default})',
        'urlsafe_b64decode_batch': '(items)',
        'urlsafe_b64decode_batch_into': '(items, outputs)',
        'urlsafe_b64decode_into': f'(s, output, *, padded={padded_default})',
        'urlsafe_b64encode': '(s, *, padded=True)',
        'urlsafe_b64encode_batch': '(items)',
        'urlsafe_b64encode_batch_into': '(items, outputs)',
        'urlsafe_b64encode_into': '(s, output, *, padded=True)',
    }
    assert set(expected) == set(base64.__all__)
    assert {name: str(inspect.signature(getattr(base64, name))) for name in expected} == expected


def test_argument_errors() -> None:
    with pytest.raises(TypeError, match=r"standard_b64encode\(\) missing required argument 's'"):
        dynamic_standard_b64encode()
    with pytest.raises(TypeError, match=r'urlsafe_b64encode\(\) takes at most 1 positional arguments'):
        dynamic_urlsafe_b64encode(b'', True)
    with pytest.raises(TypeError, match=r"standard_b64decode\(\) got an unexpected keyword argument 'unknown'"):
        dynamic_standard_b64decode(b'', unknown=True)
    with pytest.raises(TypeError, match=r"b64encode\(\) got multiple values for argument 's'"):
        dynamic_b64encode(b'', s=b'')
    with pytest.raises(TypeError, match=r"b64decode\(\) got multiple values for argument 's'"):
        dynamic_b64decode(b'YWJj', validate=True, s=b'ZGVm')
    with pytest.raises(TypeError, match=r"b64decode\(\) got multiple values for argument 'altchars'"):
        dynamic_b64decode(b'YWJj', b'-_', validate=True, altchars=b'@#')
    assert dynamic_b64decode(validate=True, s=b'YWJj') == b'abc'


def test_omitted_decode_options() -> None:
    parameters = inspect.signature(base64.b64decode_into).parameters
    assert parameters['validate'].default is not None
    assert parameters['ignorechars'].default is not None
    with pytest.raises(TypeError):
        dynamic_b64decode_into(b'YWJj', bytearray(3), ignorechars=None)

    omitted = bytearray(3)
    with pytest.raises(binascii.Error):
        base64.b64decode_into(b'YWJj!', omitted, ignorechars=b'')
    explicit_none = bytearray(3)
    assert dynamic_b64decode_into(b'YWJj!', explicit_none, validate=None, ignorechars=b'') == 3
    assert explicit_none == b'abc'


@pytest.mark.skipif(not PYTHON_315, reason='requires the CPython 3.15 Base64 API')
def test_cpython_decode_signature() -> None:
    assert str(inspect.signature(base64.b64decode)) == str(inspect.signature(stdlib_base64.b64decode))


@pytest.mark.parametrize(
    ('value', 'kwargs', 'exception'),
    [
        (b'YWJj!', {'validate': True}, binascii.Error),
        (b'abc', {}, binascii.Error),
        ('\u2603', {}, ValueError),
        (b'abc', {'altchars': b'x'}, ALTCHARS_ERROR),
        ([65, 66], {}, TypeError),
    ],
)
def test_invalid_decode(value: object, kwargs: dict[str, object], exception: type[Exception]) -> None:
    with pytest.raises(exception):
        dynamic_b64decode(value, **kwargs)


def test_noncontiguous_encode() -> None:
    noncontiguous = memoryview(b'abcdef')[::2]
    with pytest.raises(BufferError):
        base64.b64encode(noncontiguous)
    with pytest.raises(TypeError if PYTHON_315 else BufferError):
        base64.b64encode(b'abc', memoryview(b'_-x_')[::2])
    with pytest.raises(ALTCHARS_ERROR):
        base64.b64encode(b'abc', b'_')


def test_altchars_error_order() -> None:
    def outcome(function: Callable[..., bytes], value: object, altchars: object) -> bytes | type[Exception]:
        try:
            return function(value, altchars)  # type: ignore[arg-type]
        except Exception as error:
            return type(error)

    cases = (
        (b'abc', memoryview(b'-_').cast('H')),
        (b'abc', memoryview(b'----').cast('H')),
        (b'abc', memoryview(b'_-x_')[::2]),
        (b'abc', '-_'),
        (b'abc', object()),
        (object(), b'x'),
    )
    for value, altchars in cases:
        assert outcome(base64.b64encode, value, altchars) == outcome(stdlib_base64.b64encode, value, altchars)
