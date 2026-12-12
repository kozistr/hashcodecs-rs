# Base64

`hashcodecs.base64` implements a subset of Python's `base64` API and adds batch calls and reusable output buffers.

```python
import hashcodecs.base64 as base64

encoded = base64.b64encode(b'hello')
assert encoded == b'aGVsbG8='
assert base64.b64decode(encoded, validate=True) == b'hello'
```

## Encodings

`b64encode(s, altchars=None, *, padded=True, wrapcol=0)` uses the standard alphabet by default.
Pass two bytes in `altchars` to replace `+` and `/`. Use `b'-_'` for URL-safe Base64.

```python
assert base64.b64encode(b'\xfb\xff') == b'+/8='
assert base64.b64encode(b'\xfb\xff', b'-_') == b'-_8='
assert base64.urlsafe_b64encode(b'\xfb\xff', padded=False) == b'-_8'
```

Set `padded=False` to omit trailing `=` characters. Use `wrapcol` to wrap lines. The encoder rounds positive
widths down to a multiple of four, with a minimum of four. The default width of `0` produces a single line.

Use `standard_b64encode` or `urlsafe_b64encode` to select the alphabet by name. The same prefixes apply to
`*_into` and `*_batch` functions.

## Decoding and Validation

`b64decode(s, altchars=None, validate=..., *, padded=True, ignorechars=..., canonical=False)` decodes an ASCII
string or bytes-like value.

- Set `validate=True` for strict decoding, which rejects bytes outside the alphabet.
- Set `ignorechars` to list the bytes the decoder may skip. Supplying it selects strict mode unless you pass
  `validate=False`. Omit both options for Python's default lenient behavior.
- Set `padded=False` to accept a final group without padding.
- Set `canonical=True` to reject nonzero unused bits in the final group.

```python
assert base64.b64decode(b'Y W\nJj') == b'abc'
assert base64.b64decode(b'YWJj', validate=True) == b'abc'
assert base64.b64decode(b'-_8', b'-_', padded=False, validate=True) == b'\xfb\xff'

assert base64.b64decode(b'AA', padded=False, canonical=True) == b'\x00'
```

Catch `binascii.Error` for malformed Base64. Pass `padded` to `urlsafe_b64decode` if your protocol specifies a
padding rule. Its default follows the running CPython version.

## Reusable Outputs

Pass a `bytearray` to `b64encode_into` or `b64decode_into`. On success, each function returns the length of the
prefix it wrote and preserves any trailing bytes.

```python
payload = b'hello'
encoded = bytearray(4 * ((len(payload) + 2) // 3))
written = base64.b64encode_into(payload, encoded)
assert encoded[:written] == b'aGVsbG8='

decoded = bytearray(len(payload))
written = base64.b64decode_into(encoded, decoded, validate=True)
assert decoded[:written] == payload
```

Allocate `4 * ((len(data) + 2) // 3)` bytes for padded encoding. For decoding, a buffer the size of the encoded
input has room for the result.

## Batches

Pass a list to `b64encode_batch` or `b64decode_batch` to get a list of byte strings. For `*_batch_into`, pass one
distinct `bytearray` per input. Use the returned lengths to read the results.

```python
values = [b'one', b'two']
outputs = [bytearray(4), bytearray(4)]
lengths = base64.b64encode_batch_into(values, outputs)
assert [output[:length] for output, length in zip(outputs, lengths)] == [b'b25l', b'dHdv']
```

The batch checks the destination list before processing inputs and checks each buffer's capacity before writing.
If an input overlaps a destination, the batch copies that input before the first write. It checks earlier items
before converting a later input that calls Python. On the first error, the batch raises an exception and keeps
completed writes.

See the [Base64 API Reference](api/base64.md) for the complete runtime signatures and docstrings.
