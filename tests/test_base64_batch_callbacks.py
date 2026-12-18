import base64 as stdlib_base64
import binascii
import gc
import sys
import warnings
from collections.abc import Callable

import pytest
from base64_compat_harness import (
    Action,
    BufferHook,
    Invocation,
    Raised,
    Returned,
    SentinelError,
    WarningFilter,
    observe,
)

import hashcodecs.base64 as base64

PYTHON_315 = sys.version_info >= (3, 15)
FREE_THREADED = not getattr(sys, '_is_gil_enabled', lambda: True)()


def _batch_decode_case(mode: str, warning_case: bool = False) -> Callable[[], Invocation]:
    def factory() -> Invocation:
        sentinel = SentinelError('sentinel')
        values = [b'YWJj', b'++8=', b'//8=', b'ZGVm'] if warning_case else [b'YWJj', b'YWJjY===', b'ZGVm']
        outputs = [bytearray(b'......') for _ in values]
        initial = {f'output{index}': bytes(output) for index, output in enumerate(outputs)}

        def call() -> list[int]:
            if mode == 'batch':
                return base64.b64decode_batch_into(
                    values,
                    outputs,
                    b'-_' if warning_case else None,
                    validate=not warning_case,
                )

            written = []
            for value, output in zip(values, outputs, strict=True):
                if mode == 'cpython':
                    decoded = stdlib_base64.b64decode(
                        value,
                        b'-_' if warning_case else None,
                        validate=not warning_case,
                    )
                    output[: len(decoded)] = decoded
                    written.append(len(decoded))
                else:
                    written.append(base64.b64decode_into(value, output, validate=True))
            return written

        output_map = {f'output{index}': output for index, output in enumerate(outputs)}
        return Invocation(
            call,
            [],
            sentinel,
            mutables=output_map,
            outputs=output_map,
            output_initial=initial,
        )

    return factory


def _batch_encode_case(batch: bool) -> Callable[[], Invocation]:
    def factory() -> Invocation:
        sentinel = SentinelError('sentinel')
        values = [b'abc', b'def', b'ghi']
        outputs = [bytearray(b'.....'), bytearray(b'...'), bytearray(b'.....')]
        initial = {f'output{index}': bytes(output) for index, output in enumerate(outputs)}

        def call() -> list[int]:
            if batch:
                return base64.b64encode_batch_into(values, outputs)
            return [base64.b64encode_into(value, output) for value, output in zip(values, outputs, strict=True)]

        output_map = {f'output{index}': output for index, output in enumerate(outputs)}
        return Invocation(
            call,
            [],
            sentinel,
            mutables=output_map,
            outputs=output_map,
            output_initial=initial,
        )

    return factory


@pytest.mark.skipif(not PYTHON_315, reason='requires Python 3.15 compatibility warnings')
@pytest.mark.parametrize('warning_filter', ['always', 'error'])
def test_batch_warning_order(
    warning_filter: WarningFilter,
) -> None:
    actual = observe(_batch_decode_case('batch', warning_case=True), warning_filter)
    assert actual == observe(_batch_decode_case('cpython', warning_case=True), warning_filter)
    if warning_filter == 'error':
        assert isinstance(actual.outcome, Raised)
        assert actual.outcome.type is FutureWarning
        assert [state.contents for state in actual.outputs] == [b'abc...', b'......', b'......', b'......']
    else:
        assert actual.outcome == Returned(list, [3, 2, 2, 3])
        assert [warning.category for warning in actual.warnings] == [FutureWarning, FutureWarning]
        assert [warning.message.split("'")[1] for warning in actual.warnings] == ['+', '/']
        assert [state.contents for state in actual.outputs] == [
            b'abc...',
            b'\xfb\xef....',
            b'\xff\xff....',
            b'def...',
        ]


def test_batch_failure_state() -> None:
    actual = observe(_batch_decode_case('batch'))
    assert actual == observe(_batch_decode_case('into'))
    assert isinstance(actual.outcome, Raised)
    assert actual.outcome.type is binascii.Error
    assert [state.contents for state in actual.outputs] == [b'abc...', b'abc...', b'......']


def test_encode_batch_failure_state() -> None:
    actual = observe(_batch_encode_case(True))
    assert actual == observe(_batch_encode_case(False))
    assert isinstance(actual.outcome, Raised)
    assert actual.outcome.type is ValueError
    assert [state.contents for state in actual.outputs] == [b'YWJj.', b'...', b'.....']


@pytest.mark.parametrize('validate', [True, False], ids=['strict', 'lenient'])
def test_decode_into_stops_before_later_string_callback(validate: bool) -> None:
    events: list[str] = []
    outputs = [bytearray(b'......') for _ in range(3)]

    class LaterInput(str):
        def encode(self, encoding: str = 'utf-8', errors: str = 'strict') -> bytes:
            events.append('encode')
            return b'Z2hp'

    with pytest.raises(binascii.Error):
        base64.b64decode_batch_into([b'YWJj', b'YWJjY===', LaterInput('Z2hp')], outputs, validate=validate)

    assert events == []
    assert outputs == [b'abc...', b'abc...', b'......']


@pytest.mark.parametrize(
    ('blocks', 'altchars', 'noise'),
    [
        pytest.param(64, None, b'', id='small'),
        pytest.param(64 * 1024, None, b'', id='detached'),
        pytest.param(64, b'@#', b'', id='custom-alphabet'),
        pytest.param(64 * 1024, None, b'!', id='detached-lenient'),
    ],
)
def test_decode_into_checks_padded_length_before_later_string_callback(
    blocks: int, altchars: bytes | None, noise: bytes
) -> None:
    events: list[str] = []
    payload = (b'\xfb\xff\xff' if altchars else b'abc') * blocks
    encoded = noise + stdlib_base64.b64encode(payload, altchars) + b'YR=='
    expected = payload + b'a'
    outputs = [bytearray(b'.' * (len(expected) - 1)), bytearray(b'......')]

    class LaterInput(str):
        def encode(self, encoding: str = 'utf-8', errors: str = 'strict') -> bytes:
            events.append('encode')
            return b'Z2hp'

    items = [encoded, LaterInput('Z2hp')]

    with pytest.raises(ValueError, match=f'requires {len(expected)} bytes'):
        base64.b64decode_batch_into(items, outputs, altchars, validate=not noise)

    assert events == []
    assert outputs == [b'.' * (len(expected) - 1), b'......']

    outputs[0].extend(b'..')
    assert base64.b64decode_batch_into(items, outputs, altchars, validate=not noise) == [len(expected), 3]
    assert events == ['encode']
    assert outputs == [expected + b'.', b'ghi...']


def test_decode_into_checks_fallback_length_before_later_string_callback(monkeypatch: pytest.MonkeyPatch) -> None:
    encoded = b'YWJj='
    calls: list[bytes] = []

    def fallback(data: bytes, **kwargs: object) -> bytes:
        calls.append(data)
        return b'abc'

    class LaterInput(str):
        def encode(self, encoding: str = 'utf-8', errors: str = 'strict') -> bytes:
            pytest.fail('the later input callback ran')

    monkeypatch.setattr(binascii, 'a2b_base64', fallback)
    outputs = [bytearray(b'..'), bytearray(b'......')]

    with pytest.raises(ValueError, match='requires 3 bytes'):
        base64.b64decode_batch_into([encoded, LaterInput('Z2hp')], outputs, validate=True)

    assert calls == [encoded]
    assert outputs == [b'..', b'......']


@pytest.mark.parametrize(
    ('altchars', 'encoded', 'required'),
    [
        (None, b'YWJ!', 3),
        (None, b'Y!==', 1),
        (b'-_', b'YWJ!', 3),
        (b'-_', b'Y!==', 1),
        (b'@#', b'YWJ!', 3),
        (b'@#', b'Y!==', 1),
        (b'@=', b'Y!==', 3),
    ],
)
def test_decode_into_checks_strict_capacity_before_fallback(
    monkeypatch: pytest.MonkeyPatch, altchars: bytes | None, encoded: bytes, required: int
) -> None:
    outputs = [bytearray(b'......'), bytearray(b'.' * (required - 1)), bytearray(b'......')]
    calls: list[str] = []

    def fallback(data: bytes, **kwargs: object) -> bytes:
        calls.append('fallback')
        outputs[1].extend(b'.')
        return b''

    class LaterInput(str):
        def encode(self, encoding: str = 'utf-8', errors: str = 'strict') -> bytes:
            calls.append('encode')
            return b'Z2hp'

    monkeypatch.setattr(binascii, 'a2b_base64', fallback)

    with pytest.raises(ValueError, match=f'requires {required} bytes'):
        base64.b64decode_batch_into([b'YWJj', encoded, LaterInput('Z2hp')], outputs, altchars, validate=True)

    assert calls == []
    assert outputs == [b'abc...', b'.' * (required - 1), b'......']


def test_decode_into_preflight_allows_shorter_lenient_result() -> None:
    calls: list[str] = []

    class LaterInput(str):
        def encode(self, encoding: str = 'utf-8', errors: str = 'strict') -> bytes:
            calls.append('encode')
            return b'ZGVm'

    outputs = [bytearray(3), bytearray(3)]
    assert base64.b64decode_batch_into([b'Y WJ j!!', LaterInput('ZGVm')], outputs) == [3, 3]
    assert calls == ['encode']
    assert outputs == [b'abc', b'def']


@pytest.mark.skipif(not PYTHON_315, reason='requires Python 3.15 compatibility warnings')
def test_decode_into_preflight_preserves_warning_before_capacity_error() -> None:
    class LaterInput(str):
        def encode(self, encoding: str = 'utf-8', errors: str = 'strict') -> bytes:
            pytest.fail('the later input callback ran')

    outputs = [bytearray(1), bytearray(3)]
    items = [b'++8=', LaterInput('ZGVm')]
    with warnings.catch_warnings():
        warnings.simplefilter('error', DeprecationWarning)
        with pytest.raises(DeprecationWarning):
            base64.b64decode_batch_into(items, outputs, b'-_', validate=True)

    assert outputs == [bytearray(1), bytearray(3)]


@pytest.mark.skipif(FREE_THREADED, reason='requires retained memoryview exports')
def test_decode_into_keeps_immutable_views_exported_during_fallback(monkeypatch: pytest.MonkeyPatch) -> None:
    first = memoryview(b'YWJj=')
    last = memoryview(b'_ZGVm')[1:]
    outputs = [bytearray(3), bytearray(3)]

    def fallback(data: bytes, **kwargs: object) -> bytes:
        assert data == b'YWJj='
        with pytest.raises(BufferError):
            first.release()
        with pytest.raises(BufferError):
            last.release()
        return b'abc'

    monkeypatch.setattr(binascii, 'a2b_base64', fallback)
    assert base64.b64decode_batch_into([first, last], outputs, validate=True) == [3, 3]
    assert outputs == [b'abc', b'def']
    first.release()
    last.release()


@pytest.mark.skipif(sys.version_info < (3, 12), reason='requires Python-defined buffer exporters')
def test_encode_batch_retains_input_order_when_exporter_clears_the_list() -> None:
    class ClearingBuffer:
        def __buffer__(self, flags: int) -> memoryview:
            items.clear()
            gc.collect()
            return memoryview(b'abc')

    items = [ClearingBuffer(), memoryview(b'def')]

    result = base64.b64encode_batch(items)
    if not FREE_THREADED and sys.implementation.name == 'cpython':
        assert gc.is_tracked(result)
    assert result == [b'YWJj', b'ZGVm']
    assert items == []


@pytest.mark.skipif(sys.version_info < (3, 12) or FREE_THREADED, reason='requires a retained Python buffer export')
@pytest.mark.parametrize('encoded', [b'ZGVm=', b'ZGV!'])
def test_decode_batch_into_reuses_fallback_after_capacity_recheck(
    monkeypatch: pytest.MonkeyPatch, encoded: bytes
) -> None:
    events: list[str] = []
    sentinel = SentinelError('unexpected callback error')
    outputs = [bytearray(3), bytearray(2), bytearray(3)]
    first = BufferHook('first', b'YWJj', events, sentinel, release=Action('grow'), target=outputs[1])
    last = BufferHook('last', b'Z2hp', events, sentinel)

    def fallback(data: bytes, **kwargs: object) -> bytes:
        assert data == encoded
        events.append('fallback')
        return b'def'

    monkeypatch.setattr(binascii, 'a2b_base64', fallback)
    assert base64.b64decode_batch_into([first, encoded, last], outputs, validate=True) == [3, 3, 3]
    assert outputs == [b'abc', b'def', b'ghi']
    release = 'first.__release_buffer__'
    assert events == [
        'first.__buffer__',
        *([release, 'fallback'] if encoded == b'ZGV!' else ['fallback', release]),
        'last.__buffer__',
        'last.__release_buffer__',
    ]


@pytest.mark.parametrize('mode', ['success', 'error', 'changed'])
def test_decode_batch_into_reuses_fallback_for_unchanged_input(monkeypatch: pytest.MonkeyPatch, mode: str) -> None:
    source = bytearray(b'YWJj=')
    outputs = [bytearray(3), bytearray(3)]
    calls: list[bytes] = []
    error = binascii.Error('fallback error')

    def fallback(data: bytes, **kwargs: object) -> bytes:
        calls.append(data)
        if mode == 'error':
            raise error
        return b'abc' if data == b'YWJj=' else b'def'

    class LaterInput(str):
        def encode(self, encoding: str = 'utf-8', errors: str = 'strict') -> bytes:
            if mode == 'error':
                pytest.fail('the later input callback ran')
            if mode == 'changed':
                source[:] = b'ZGVm='
            return b'Z2hp'

    monkeypatch.setattr(binascii, 'a2b_base64', fallback)
    items = [source, LaterInput('Z2hp')]

    if mode == 'error':
        with pytest.raises(binascii.Error) as raised:
            base64.b64decode_batch_into(items, outputs, validate=True)
        assert raised.value is error
        assert outputs == [bytearray(3), bytearray(3)]
    else:
        assert base64.b64decode_batch_into(items, outputs, validate=True) == [3, 3]
        assert outputs == [b'def' if mode == 'changed' else b'abc', b'ghi']

    assert calls == ([b'YWJj=', b'ZGVm='] if mode == 'changed' else [b'YWJj='])


@pytest.mark.skipif(sys.version_info < (3, 12), reason='requires Python-level buffer protocol support')
@pytest.mark.parametrize(('decode', 'repair'), [(False, 'grow-output'), (True, 'shrink-input'), (True, 'none')])
def test_batch_into_rechecks_capacity_after_pending_release(decode: bool, repair: str) -> None:
    first, middle, last = (b'YWJj', b'ZGVm', b'Z2hp') if decode else (b'abc', b'def', b'ghi')
    expected = [b'abc', b'def', b'ghi'] if decode else [b'YWJj', b'ZGVm', b'Z2hp']
    source = bytearray(middle)
    outputs = [bytearray(len(expected[0])), bytearray(1), bytearray(len(expected[2]))]
    events: list[str] = []

    class RepairOnRelease:
        def __buffer__(self, flags: int) -> memoryview:
            return memoryview(first)

        def __release_buffer__(self, view: memoryview) -> None:
            events.append('release')
            if repair == 'grow-output':
                outputs[1].extend(b'.' * (len(expected[1]) - 1))
            elif repair == 'shrink-input':
                source[:] = b'ZA=='

    class LaterInput:
        def __buffer__(self, flags: int) -> memoryview:
            events.append('later')
            return memoryview(last)

    operation = base64.b64decode_batch_into if decode else base64.b64encode_batch_into
    items = [RepairOnRelease(), source, LaterInput()]
    if repair == 'none':
        with pytest.raises(ValueError, match='destination has 1'):
            operation(items, outputs)
        assert events == ['release']
        assert outputs == [expected[0], bytearray(1), bytearray(len(expected[2]))]
        return

    if repair == 'shrink-input':
        expected[1] = b'd'
    assert operation(items, outputs) == [len(value) for value in expected]
    assert events == ['release', 'later']
    assert outputs == expected


@pytest.mark.skipif(sys.version_info < (3, 12) or FREE_THREADED, reason='requires a retained Python buffer export')
def test_decode_into_reports_error_when_a_release_hook_repairs_the_input() -> None:
    bad_input = bytearray(b'YWJ!')
    outputs = [bytearray(b'......') for _ in range(3)]

    class RepairOnRelease:
        def __buffer__(self, flags: int) -> memoryview:
            return memoryview(b'YWJj')

        def __release_buffer__(self, view: memoryview) -> None:
            bad_input[:] = b'ZGVm'

    class LaterInput(str):
        def encode(self, encoding: str = 'utf-8', errors: str = 'strict') -> bytes:
            pytest.fail('the later input callback ran')

    with pytest.raises(binascii.Error):
        base64.b64decode_batch_into([RepairOnRelease(), bad_input, LaterInput('Z2hp')], outputs, validate=True)

    assert bad_input == b'ZGVm'
    assert outputs == [b'abc...', b'def...', b'......']


@pytest.mark.skipif(not PYTHON_315, reason='requires Python 3.15 compatibility warnings')
@pytest.mark.parametrize(('as_error', 'replacement'), [(False, None), (True, None), (False, b'//8=')])
def test_decode_into_handles_warning_before_later_string_callback(as_error: bool, replacement: bytes | None) -> None:
    events: list[str] = []
    outputs = [bytearray(b'......') for _ in range(3)]
    source = bytearray(b'++8=')

    class LaterInput(str):
        def encode(self, encoding: str = 'utf-8', errors: str = 'strict') -> bytes:
            events.append('encode')
            if replacement is not None:
                source[:] = replacement
            return b'Z2hp'

    items = [b'YWJj', source if replacement is not None else bytes(source), LaterInput('Z2hp')]
    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter('error' if as_error else 'always', FutureWarning)
        if as_error:
            with pytest.raises(FutureWarning):
                base64.b64decode_batch_into(items, outputs, b'-_')
            assert events == []
            assert outputs == [b'abc...', b'......', b'......']
        else:
            assert base64.b64decode_batch_into(items, outputs, b'-_') == [3, 2, 3]
            assert events == ['encode']
            expected = b'\xff\xff....' if replacement is not None else b'\xfb\xef....'
            assert outputs == [b'abc...', expected, b'ghi...']
            assert [str(warning.message).split("'")[1] for warning in emitted] == (
                ['+', '/'] if replacement is not None else ['+']
            )


@pytest.mark.skipif(sys.version_info < (3, 12), reason='requires Python-level buffer protocol support')
def test_encode_into_stops_before_later_buffer_callback() -> None:
    events: list[int] = []
    outputs = [bytearray(b'.....'), bytearray(b'...'), bytearray(b'.....')]

    class LaterInput:
        def __buffer__(self, flags: int) -> memoryview:
            events.append(flags)
            return memoryview(b'ghi')

    with pytest.raises(ValueError, match='requires 4 bytes'):
        base64.b64encode_batch_into([b'abc', b'def', LaterInput()], outputs)

    assert events == []
    assert outputs == [b'YWJj.', b'...', b'.....']


@pytest.mark.skipif(not PYTHON_315, reason='requires Python-level buffer protocol support')
@pytest.mark.parametrize('operation', ['encode', 'decode'])
def test_batch_callback_fail_fast(operation: str) -> None:
    def case(batch: bool) -> Callable[[], Invocation]:
        def factory() -> Invocation:
            sentinel = SentinelError('sentinel')
            events: list[str] = []
            if operation == 'encode':
                inputs = (
                    BufferHook('input0', b'abc', events, sentinel),
                    BufferHook('input1', b'def', events, sentinel, acquire=Action('raise')),
                    BufferHook('input2', b'ghi', events, sentinel),
                )
            else:
                inputs = (
                    BufferHook('input0', b'YWJj', events, sentinel),
                    BufferHook('input1', b'YWJ!', events, sentinel),
                    BufferHook('input2', b'ZGVm', events, sentinel),
                )

            def call() -> list[bytes]:
                if operation == 'encode':
                    if batch:
                        return base64.b64encode_batch(list(inputs))
                    return [stdlib_base64.b64encode(value) for value in inputs]
                if batch:
                    return base64.b64decode_batch(list(inputs), validate=True)
                return [stdlib_base64.b64decode(value, validate=True) for value in inputs]

            return Invocation(
                call,
                events,
                sentinel,
                mutables={f'input{index}': value.owner for index, value in enumerate(inputs)},
                buffers=inputs,
            )

        return factory

    actual = observe(case(True))
    assert actual == observe(case(False))
    expected_callbacks = ['input0.__buffer__', 'input0.__release_buffer__', 'input1.__buffer__']
    if operation == 'decode':
        expected_callbacks.append('input1.__release_buffer__')
    assert list(actual.callbacks) == expected_callbacks
