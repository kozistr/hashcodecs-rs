//! Python decoding entry points, ordered native attempts, and CPython fallback.

use core::slice;

use pyo3::PyTypeInfo;
use pyo3::exceptions::{PyAssertionError, PyDeprecationWarning, PyFutureWarning, PyValueError};
use pyo3::ffi;
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::types::{PyByteArray, PyBytes, PyDict, PyMemoryView, PyString, PyType};

use super::batch::PreflightError;
use super::configured::{
    ConfiguredDecoder, decode_configured, decode_configured_into, decode_configured_strict_into,
    translated_strict_decoded_len,
};
use super::lenient::{lenient_decoded_len, try_decode_lenient, try_decode_lenient_into};
use super::policy::{
    ConfiguredShortcut, DecodeAttempt, DecodePolicy, DecodeRoute, ErrorWrites, Padding,
    PreparedDecoder, Validation, WarningScan,
};
use super::scan::is_lenient_symbol;
use super::staging::{output_too_small, with_output_ptr};
use super::strict::{
    decode_strict, decode_strict_into, decode_unpadded, decode_unpadded_into, strict_decoded_len,
    translate_altchars,
};
use crate::base64::{Base64Error, DecodeAlphabet, STANDARD_ALPHABET};
use crate::bindings::buffer::{
    BytesLike, DecodeDataObject, ascii_or_bytes, binascii_ascii_or_bytes_exported,
    binascii_decode_type_error, contiguous_bytes_like, contiguous_bytes_like_exported,
    decode_data_object,
};
#[cfg(Py_GIL_DISABLED)]
use crate::bindings::compatibility::bytearray_has_unique_reference;
use crate::bindings::compatibility::{PythonSemantics, parse_altchars, python_at_least};
use crate::bindings::objects::bytearray_size;
use crate::bindings::runtime::BASE64_DETACH_THRESHOLD;
use crate::bindings::schema::Argument;

#[derive(Clone, Copy)]
enum NativeDecoder<'decoder> {
    Direct(DecodeAlphabet, Padding),
    CustomStrict(&'decoder ConfiguredDecoder, [u8; 2]),
    Configured(&'decoder ConfiguredDecoder),
}

// Storage owns allocation and writes; PreparedDecoder owns the order of attempts.
trait DecodeOutput<'py> {
    type Value;
    const REUSABLE: bool;

    fn native(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        decoder: NativeDecoder<'_>,
        prepared: &PreparedDecoder,
        writes: ErrorWrites,
    ) -> PyResult<Result<Self::Value, Base64Error>>;

    fn lenient(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        prepared: &PreparedDecoder,
    ) -> PyResult<Result<Self::Value, Base64Error>>;

    fn store_fallback(&self, bytes: Bound<'py, PyBytes>) -> PyResult<Self::Value>;
}

struct Allocating;

impl<'py> DecodeOutput<'py> for Allocating {
    type Value = Bound<'py, PyBytes>;
    const REUSABLE: bool = false;

    fn native(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        decoder: NativeDecoder<'_>,
        prepared: &PreparedDecoder,
        _writes: ErrorWrites,
    ) -> PyResult<Result<Self::Value, Base64Error>> {
        match decoder {
            NativeDecoder::Direct(alphabet, Padding::Padded) => decode_strict(py, input, alphabet),
            NativeDecoder::Direct(alphabet, Padding::Unpadded) => {
                decode_unpadded(py, input, alphabet)
            }
            NativeDecoder::CustomStrict(decoder, _) | NativeDecoder::Configured(decoder) => {
                decode_configured(py, input, decoder, prepared.semantics)
            }
        }
    }

    fn lenient(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        prepared: &PreparedDecoder,
    ) -> PyResult<Result<Self::Value, Base64Error>> {
        prepared.with_lenient_table(|table| {
            try_decode_lenient(
                py,
                input,
                prepared.policy.altchars,
                prepared.policy.padding,
                table,
                prepared.semantics,
            )
        })
    }

    fn store_fallback(&self, bytes: Bound<'py, PyBytes>) -> PyResult<Self::Value> {
        Ok(bytes)
    }
}

impl<'py> DecodeOutput<'py> for Bound<'py, PyByteArray> {
    type Value = usize;
    const REUSABLE: bool = true;

    fn native(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        decoder: NativeDecoder<'_>,
        prepared: &PreparedDecoder,
        writes: ErrorWrites,
    ) -> PyResult<Result<usize, Base64Error>> {
        match decoder {
            // `decode_into` stabilizes mutable inputs and snapshots aliases
            // before any attempt. The helpers retain output locking and sizing.
            NativeDecoder::Direct(alphabet, Padding::Padded) => {
                Ok(unsafe { decode_strict_into(input, self, alphabet, writes) })
            }
            NativeDecoder::Direct(alphabet, Padding::Unpadded) => {
                Ok(unsafe { decode_unpadded_into(input, self, alphabet, writes) })
            }
            NativeDecoder::CustomStrict(decoder, altchars) => {
                decode_configured_strict_into(input, self, altchars, decoder, writes)
            }
            NativeDecoder::Configured(decoder) => {
                decode_configured_into(py, input, self, decoder, prepared.semantics)
            }
        }
    }

    fn lenient(
        &self,
        _py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        prepared: &PreparedDecoder,
    ) -> PyResult<Result<usize, Base64Error>> {
        prepared.with_lenient_table(|table| {
            try_decode_lenient_into(
                input,
                self,
                prepared.policy.altchars,
                prepared.policy.padding,
                table,
                prepared.semantics,
            )
        })
    }

    fn store_fallback(&self, bytes: Bound<'py, PyBytes>) -> PyResult<usize> {
        copy_decoded_into(&bytes, self)
    }
}

struct DecodedLength;

impl<'py> DecodeOutput<'py> for DecodedLength {
    type Value = usize;
    const REUSABLE: bool = false;

    fn native(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        decoder: NativeDecoder<'_>,
        prepared: &PreparedDecoder,
        writes: ErrorWrites,
    ) -> PyResult<Result<usize, Base64Error>> {
        if let NativeDecoder::Direct(alphabet, Padding::Padded) = decoder {
            return Ok(strict_decoded_len(py, input, alphabet));
        }

        Allocating
            .native(py, input, decoder, prepared, writes)
            .map(|result| result.map(|bytes| bytes.as_bytes().len()))
    }

    fn lenient(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        prepared: &PreparedDecoder,
    ) -> PyResult<Result<usize, Base64Error>> {
        let detach = input.detach_safe() && input.len() >= BASE64_DETACH_THRESHOLD;

        Ok(unsafe {
            input.with_bytes(|input| {
                let count = || {
                    lenient_decoded_len(
                        input,
                        prepared.policy.altchars,
                        prepared.policy.padding.is_padded(),
                        prepared.semantics.continues_after_padding,
                    )
                };
                (if detach { py.detach(count) } else { count() })
                    .map_err(|_| Base64Error::InvalidInput)
            })
        })
    }

    fn store_fallback(&self, bytes: Bound<'py, PyBytes>) -> PyResult<usize> {
        Ok(bytes.as_bytes().len())
    }
}

#[derive(Default)]
pub(super) struct BatchDecode<'py> {
    warning: Option<u8>,
    fallback: Option<CachedFallback<'py>>,
}

impl BatchDecode<'_> {
    pub(super) fn has_effects(&self) -> bool {
        self.warning.is_some() || self.fallback.is_some()
    }
}

struct CachedFallback<'py> {
    input: Vec<u8>,
    result: PyResult<Bound<'py, PyBytes>>,
}

impl<'py> CachedFallback<'py> {
    fn get(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
    ) -> Option<PyResult<Bound<'py, PyBytes>>> {
        unsafe { input.with_bytes(|input| input == self.input) }.then(|| {
            self.result
                .as_ref()
                .cloned()
                .map_err(|error| error.clone_ref(py))
        })
    }
}

enum Fallback<'cache, 'py> {
    Call,
    Record(&'cache mut Option<CachedFallback<'py>>),
    Replay(&'cache CachedFallback<'py>),
}

impl<'py> Fallback<'_, 'py> {
    fn decode(
        self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        decode: impl FnOnce() -> PyResult<Bound<'py, PyBytes>>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        match self {
            Self::Call => decode(),
            Self::Replay(cached) => cached.get(py, input).unwrap_or_else(decode),
            Self::Record(cache) => {
                if let Some(result) = cache.as_ref().and_then(|cached| cached.get(py, input)) {
                    return result;
                }

                // An exporter or warning handler can mutate the input before the write.
                let input = input.try_snapshot()?;
                let result = decode();
                let returned = result
                    .as_ref()
                    .cloned()
                    .map_err(|error| error.clone_ref(py));
                *cache = Some(CachedFallback { input, result });
                returned
            }
        }
    }
}

impl PreparedDecoder {
    pub(super) fn batch_decoded_len<'py>(
        &self,
        input: &BytesLike<'_, 'py>,
        output: &Bound<'py, PyByteArray>,
        state: &mut BatchDecode<'py>,
    ) -> Result<(usize, Option<u8>), PreflightError> {
        #[cfg(Py_GIL_DISABLED)]
        if let Some(input) = input.snapshot_mutable().map_err(PreflightError::Replay)? {
            return self.batch_decoded_len(&BytesLike::OwnedVec(input), output, state);
        }

        if matches!(self.route, DecodeRoute::Strict { .. }) {
            let required = unsafe {
                input.with_bytes(|input| {
                    translated_strict_decoded_len(
                        input,
                        self.policy.altchars.unwrap_or(*b"+/"),
                        self.policy.padding.is_padded(),
                    )
                })
            };
            let provided = unsafe { bytearray_size(output.as_ptr()) };

            // Strict reusable decoding checks the layout's capacity before validation.
            // A legacy warning uses the allocating decoder and checks capacity afterward.
            if let Ok(required) = required
                && required > provided
                && self.legacy_warning_byte(input).is_none()
            {
                return Err(PreflightError::Capacity { required, provided });
            }
        }

        let length = self
            .execute(
                output.py(),
                input,
                &DecodedLength,
                WarningScan::Complete(None),
                Fallback::Record(&mut state.fallback),
            )
            .map_err(PreflightError::Replay)?;
        Ok((length, self.legacy_warning_byte(input)))
    }

    pub(super) fn warn_batch(
        &self,
        py: Python<'_>,
        warning: Option<u8>,
        state: &mut BatchDecode<'_>,
    ) -> PyResult<()> {
        self.warn(py, warning.filter(|&byte| Some(byte) != state.warning))?;
        state.warning = warning;
        Ok(())
    }

    pub(super) fn decode_allocating<'py>(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        // All attempts and the warning scan must observe one stable input.
        #[cfg(Py_GIL_DISABLED)]
        if let Some(input) = input.snapshot_mutable()? {
            return self.decode_allocating(py, &BytesLike::OwnedVec(input));
        }

        self.decode_allocating_prepared_input(py, input)
    }

    fn decode_allocating_prepared_input<'py>(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let warning = match self.policy.warning_scan {
            WarningScan::Pending => WarningScan::Pending,
            WarningScan::Complete(_) => WarningScan::Complete(self.legacy_warning_byte(input)),
        };
        self.execute(py, input, &Allocating, warning, Fallback::Call)
    }

    pub(super) fn decode_into<'py>(
        &self,
        input: &BytesLike<'_, 'py>,
        output: &Bound<'py, PyByteArray>,
        batch: Option<&BatchDecode<'py>>,
    ) -> PyResult<usize> {
        #[cfg(Py_GIL_DISABLED)]
        if let Some(input) = input.snapshot_mutable()? {
            return self.decode_into(&BytesLike::OwnedVec(input), output, batch);
        }

        if let Some(input) = input.snapshot_for_output(output)? {
            return self.decode_into(&BytesLike::OwnedVec(input), output, batch);
        }

        let py = output.py();
        let fallback = batch
            .and_then(|state| state.fallback.as_ref())
            .map_or(Fallback::Call, Fallback::Replay);
        let warning = self.legacy_warning_byte(input);

        if warning.is_some() {
            // Batch validation can report this warning before a later input callback.
            let pending_warning =
                warning.filter(|&byte| Some(byte) != batch.and_then(|state| state.warning));
            let decoded = self.execute(
                py,
                input,
                &Allocating,
                WarningScan::Complete(pending_warning),
                fallback,
            )?;

            return copy_decoded_into(&decoded, output);
        }

        self.execute(py, input, output, WarningScan::Complete(None), fallback)
    }

    fn execute<'py, O: DecodeOutput<'py>>(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        output: &O,
        warning: WarningScan,
        fallback: Fallback<'_, 'py>,
    ) -> PyResult<O::Value> {
        let scan_warning = || match warning {
            WarningScan::Pending => self.legacy_warning_byte(input),
            WarningScan::Complete(warning) => warning,
        };
        let known_warning = match warning {
            WarningScan::Pending => None,
            WarningScan::Complete(warning) => warning,
        };
        let (urlsafe_315, direct, strict) = match self.route {
            DecodeRoute::Configured(shortcut) => {
                let warning = scan_warning();
                let value = self.configured_output(py, input, output, shortcut)?;

                return self.finish(py, warning, value);
            }
            DecodeRoute::Strict { urlsafe_315 } => (urlsafe_315, false, true),
            DecodeRoute::LenientDirect { urlsafe_315 } => (urlsafe_315, true, false),
            DecodeRoute::LenientCustom => (false, false, false),
        };

        if urlsafe_315 {
            // Successful URL-safe validation also excludes legacy warning bytes.
            if (self.policy.padding.is_padded() || !strict)
                && let Some(value) = self.try_native(
                    py,
                    input,
                    output,
                    NativeDecoder::Direct(DecodeAlphabet::UrlSafe, Padding::Padded),
                    self.attempt,
                )?
            {
                return self.finish(py, known_warning, value);
            }

            if !self.policy.padding.is_padded()
                && let Some(value) = self.try_native(
                    py,
                    input,
                    output,
                    NativeDecoder::Direct(DecodeAlphabet::UrlSafe, Padding::Unpadded),
                    self.attempt,
                )?
            {
                return self.finish(py, known_warning, value);
            }
        }

        let warning = scan_warning();
        let value = if strict {
            self.try_native(
                py,
                input,
                output,
                self.strict_decoder(self.policy.padding),
                self.attempt,
            )?
        } else {
            let padded = if direct && {
                let length = input.len();
                length.is_multiple_of(4)
                    && (length < BASE64_DETACH_THRESHOLD || !self.has_edge_noise(input))
            } {
                self.try_native(
                    py,
                    input,
                    output,
                    self.strict_decoder(Padding::Padded),
                    DecodeAttempt::Probe,
                )?
            } else {
                None
            };

            if padded.is_some() {
                padded
            } else {
                let unpadded = if self.policy.padding == Padding::Unpadded {
                    self.try_native(
                        py,
                        input,
                        output,
                        self.strict_decoder(Padding::Unpadded),
                        self.attempt,
                    )?
                } else {
                    None
                };

                if unpadded.is_some() {
                    unpadded
                } else {
                    DecodeAttempt::Strict
                        .accept(output.lenient(py, input, self)?)
                        .map_err(|error| native_error(py, error))?
                }
            }
        };

        let value = match value {
            Some(value) => value,
            None => output.store_fallback(fallback.decode(py, input, || {
                decode_with_binascii(
                    py,
                    self.semantics,
                    input,
                    self.policy.altchars,
                    self.policy.validation,
                    self.policy.padding,
                )
            })?)?,
        };

        self.finish(py, warning, value)
    }

    fn strict_decoder(&self, padding: Padding) -> NativeDecoder<'_> {
        match self.policy.altchars {
            None => NativeDecoder::Direct(DecodeAlphabet::Standard, padding),
            Some([b'-', b'_']) => NativeDecoder::Direct(DecodeAlphabet::Mixed, padding),
            Some(altchars) => NativeDecoder::CustomStrict(self.strict_custom(), altchars),
        }
    }

    fn has_edge_noise(&self, input: &BytesLike<'_, '_>) -> bool {
        // A noisy edge rules out a successful strict probe without walking the
        // whole input. Clean edges still go through full native validation.
        unsafe {
            input.with_bytes(|input| {
                input[..64]
                    .iter()
                    .chain(&input[input.len() - 64..])
                    .any(|&byte| byte != b'=' && !is_lenient_symbol(byte, self.policy.altchars))
            })
        }
    }

    fn try_native<'py, O: DecodeOutput<'py>>(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        output: &O,
        decoder: NativeDecoder<'_>,
        attempt: DecodeAttempt,
    ) -> PyResult<Option<O::Value>> {
        attempt
            .accept(output.native(py, input, decoder, self, attempt.error_writes())?)
            .map_err(|error| native_error(py, error))
    }

    fn configured_output<'py, O: DecodeOutput<'py>>(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, 'py>,
        output: &O,
        shortcut: ConfiguredShortcut,
    ) -> PyResult<O::Value> {
        if shortcut == ConfiguredShortcut::StandardStrict {
            // Reusable output must reject noncanonical bits before writing. Allocating
            // output retains its specific padding-bit error after alphabet validation.
            let canonical = !self.policy.canonical
                || unsafe {
                    input.with_bytes(|input| {
                        let padding = usize::from(input.ends_with(b"="))
                            + usize::from(input.ends_with(b"=="));
                        let data = &input[..input.len() - padding];
                        data.last().is_none_or(|last| {
                            !STANDARD_ALPHABET.contains(last) || canonical_padding(data)
                        })
                    })
                };

            if (!O::REUSABLE || canonical)
                && let Some(value) = self.try_native(
                    py,
                    input,
                    output,
                    NativeDecoder::Direct(DecodeAlphabet::Standard, Padding::Padded),
                    DecodeAttempt::Probe,
                )?
            {
                if canonical {
                    return Ok(value);
                }

                return Err(decoding_error(py, "Non-zero padding bits"));
            }
        }

        if shortcut == ConfiguredShortcut::CanonicalUnpadded
            && unsafe {
                input.with_bytes(|input| canonical_unpadded_input(input, self.policy.altchars))
            }
            && let Some(value) = self.try_native(
                py,
                input,
                output,
                self.strict_decoder(Padding::Unpadded),
                DecodeAttempt::Probe,
            )?
        {
            return Ok(value);
        }

        match output.native(
            py,
            input,
            NativeDecoder::Configured(self.configured()),
            self,
            ErrorWrites::ValidatedPrefix,
        )? {
            Ok(value) => Ok(value),
            Err(Base64Error::InvalidInput) if self.semantics.binascii_accepts_padding() => {
                output.store_fallback(self.decode_configured_with_binascii(py, input)?)
            }
            Err(error) => Err(native_error(py, error)),
        }
    }

    fn decode_configured_with_binascii<'py>(
        &self,
        py: Python<'py>,
        input: &BytesLike<'_, '_>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let translated = if self.policy.ignorechars_specified {
            None
        } else if let Some(altchars) = self.policy.altchars {
            unsafe { input.with_bytes(|input| translate_altchars(input, altchars)) }?
        } else {
            None
        };

        let data = if let Some(translated) = &translated {
            PyBytes::new(py, translated)
        } else {
            unsafe { input.with_bytes(|input| PyBytes::new(py, input)) }
        };

        let kwargs = PyDict::new(py);
        kwargs.set_item("strict_mode", self.policy.validation.is_strict())?;
        kwargs.set_item("padded", self.policy.padding.is_padded())?;
        kwargs.set_item("canonical", self.policy.canonical)?;

        let constructed_alphabet = if self.policy.alphabet.is_none()
            && self.policy.ignorechars_specified
            && let Some(altchars) = self.policy.altchars
        {
            let mut alphabet = *STANDARD_ALPHABET;
            alphabet[62..].copy_from_slice(&altchars);
            Some(alphabet)
        } else {
            None
        };

        if let Some(alphabet) = self.policy.alphabet.or(constructed_alphabet) {
            kwargs.set_item("alphabet", PyBytes::new(py, &alphabet))?;
        }

        if self.policy.ignorechars_specified {
            let ignorechars = self
                .policy
                .ignored
                .expect("specified ignorechars has a prepared byte set")
                .iter()
                .collect::<Vec<_>>();
            kwargs.set_item("ignorechars", PyBytes::new(py, &ignorechars))?;
        }

        py.import(intern!(py, "binascii"))?
            .getattr(intern!(py, "a2b_base64"))?
            .call((data,), Some(&kwargs))?
            .cast_into::<PyBytes>()
            .map_err(Into::into)
    }

    fn legacy_warning_byte(&self, input: &BytesLike<'_, '_>) -> Option<u8> {
        if self.policy.ignorechars_specified || !self.semantics.warns_legacy_altchars {
            return None;
        }

        if let WarningScan::Complete(badchar) = self.policy.warning_scan {
            return badchar;
        }

        self.policy
            .warning_altchars
            .and_then(|altchars| legacy_altchar_badchar(input, altchars))
    }

    fn warn(&self, py: Python<'_>, warning: Option<u8>) -> PyResult<()> {
        warn_legacy_altchars(
            py,
            warning,
            self.policy.warning_altchars,
            self.policy.validation,
            self.policy.urlsafe_warning,
        )
    }

    fn finish<T>(&self, py: Python<'_>, warning: Option<u8>, value: T) -> PyResult<T> {
        self.warn(py, warning)?;
        Ok(value)
    }
}

fn native_error(py: Python<'_>, error: Base64Error) -> PyErr {
    match error {
        Base64Error::InvalidInput => decoding_error(py, "Incorrect padding"),
        Base64Error::OutputTooSmall { required, provided } => output_too_small(required, provided),
    }
}

fn canonical_unpadded_input(input: &[u8], altchars: Option<[u8; 2]>) -> bool {
    let remainder = input.len() % 4;

    if !matches!(remainder, 2 | 3) {
        return remainder == 0;
    }

    let last = input[input.len() - 1];

    let value = match altchars {
        Some([_, slash]) if last == slash => Some(63),
        Some([plus, _]) if last == plus => Some(62),
        _ => STANDARD_ALPHABET.iter().position(|&byte| byte == last),
    };

    value.is_some_and(|value| {
        if remainder == 2 {
            value & 0x0f == 0
        } else {
            value & 0x03 == 0
        }
    })
}

fn copy_decoded_into(
    decoded: &Bound<'_, PyBytes>,
    output: &Bound<'_, PyByteArray>,
) -> PyResult<usize> {
    let decoded = decoded.as_bytes();
    with_output_ptr(output, decoded.len(), |output| {
        let output = unsafe { slice::from_raw_parts_mut(output, decoded.len()) };
        output.copy_from_slice(decoded);
    })?;
    Ok(decoded.len())
}

fn invalid_altchars(py: Python<'_>, altchars: &Bound<'_, PyAny>) -> PyErr {
    let representation = match altchars.repr() {
        Ok(value) => value.to_string(),
        Err(error) => return error,
    };

    if python_at_least(py, (3, 15)) {
        PyValueError::new_err(format!("invalid altchars: {representation}"))
    } else {
        PyAssertionError::new_err(representation)
    }
}

fn normalized_altchars<'a, 'py>(
    py: Python<'py>,
    altchars: &'a Bound<'py, PyAny>,
) -> PyResult<DecodeDataObject<'a, 'py>> {
    let altchars = decode_data_object(py, altchars, "altchars")?;

    if altchars.as_bound().len()? != 2 {
        return Err(invalid_altchars(py, altchars.as_bound()));
    }

    Ok(altchars)
}

fn construct_decode_alphabet<'py>(
    py: Python<'py>,
    altchars: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let prefix = PyBytes::new(py, &STANDARD_ALPHABET[..62]);
    unsafe {
        Bound::from_owned_ptr_or_err(py, ffi::PyNumber_Add(prefix.as_ptr(), altchars.as_ptr()))
    }
}

struct ParsedDecodeAlphabet {
    altchars: Option<[u8; 2]>,
    full: Option<[u8; 64]>,
}

fn parse_decode_alphabet(alphabet: &Bound<'_, PyAny>) -> PyResult<ParsedDecodeAlphabet> {
    let alphabet = alphabet.cast::<PyBytes>()?;

    if alphabet.as_bytes().len() != STANDARD_ALPHABET.len() {
        return Err(PyValueError::new_err("alphabet must have length 64"));
    }

    let mut table = [0; 64];
    table.copy_from_slice(alphabet.as_bytes());

    if table[..62] == STANDARD_ALPHABET[..62] {
        let altchars = [table[62], table[63]];
        Ok(ParsedDecodeAlphabet {
            altchars: (altchars != *b"+/").then_some(altchars),
            full: None,
        })
    } else {
        Ok(ParsedDecodeAlphabet {
            altchars: None,
            full: Some(table),
        })
    }
}

fn translation_table<'py>(py: Python<'py>, [plus, slash]: [u8; 2]) -> Bound<'py, PyBytes> {
    let mut table: [u8; 256] = std::array::from_fn(|byte| byte as u8);
    table[usize::from(plus)] = b'+';
    table[usize::from(slash)] = b'/';
    PyBytes::new(py, &table)
}

fn prepare_translated_input<'a, 'py>(
    py: Python<'py>,
    input: DecodeDataObject<'a, 'py>,
    altchars: [u8; 2],
) -> PyResult<(DecodeDataObject<'a, 'py>, Option<[u8; 2]>)> {
    if PyBytes::is_exact_type_of(input.as_bound()) {
        return Ok((input, Some(altchars)));
    }

    if PyByteArray::is_exact_type_of(input.as_bound()) {
        let bytes = contiguous_bytes_like(input.as_bound(), "s")?;
        let input = unsafe { bytes.with_bytes(|bytes| PyBytes::new(py, bytes).into_any()) };

        return Ok((DecodeDataObject::Owned(input), Some(altchars)));
    }

    let table = translation_table(py, altchars);
    let translated = input
        .as_bound()
        .call_method1(intern!(py, "translate"), (table,))?;

    let normalized = match decode_data_object(py, &translated, "s") {
        Ok(normalized) => normalized,
        Err(error) if error.is_instance_of::<pyo3::exceptions::PyTypeError>(py) => {
            return Err(binascii_decode_type_error(&translated)?);
        }
        Err(error) => return Err(error),
    };

    let input = match normalized {
        DecodeDataObject::Borrowed(_) => DecodeDataObject::Owned(translated),
        DecodeDataObject::Owned(input) => DecodeDataObject::Owned(input),
    };

    Ok((input, None))
}

#[derive(Clone, Copy)]
struct DecodeArguments<'argument, 'py> {
    altchars: Option<&'argument Bound<'py, PyAny>>,
    validate: Argument,
    padded: Argument,
    ignorechars: Option<&'argument Bound<'py, PyAny>>,
    canonical: Argument,
    before_output_write: bool,
}

impl DecodeArguments<'_, '_> {
    #[inline(always)]
    fn prepare(&self, py: Python<'_>) -> PyResult<PreparedDecoder> {
        let altchars = parse_altchars(py, self.altchars, true)?;
        let validate = self.validate.optional_truthy(py)?;
        let padded = self.padded.truthy(py)?;
        let canonical = self.canonical.truthy(py)?;
        PreparedDecoder::try_new(
            py,
            DecodePolicy::new(altchars, validate, padded, self.ignorechars, canonical),
        )
    }
}

fn b64decode_with<'py, T>(
    py: Python<'py>,
    s: &Bound<'py, PyAny>,
    arguments: DecodeArguments<'_, 'py>,
    decode: impl FnOnce(&PreparedDecoder, &BytesLike<'_, 'py>) -> PyResult<T>,
) -> PyResult<T> {
    if (PyBytes::is_exact_type_of(s)
        || ((PyByteArray::is_exact_type_of(s) || PyMemoryView::is_exact_type_of(s))
            && arguments.validate.has_builtin_truthiness()
            && arguments.padded.has_builtin_truthiness()
            && arguments.canonical.has_builtin_truthiness()))
        && arguments.altchars.is_none_or(PyBytes::is_exact_type_of)
        && arguments.ignorechars.is_none_or(PyBytes::is_exact_type_of)
    {
        // Without user-defined argument conversions, normalization need not
        // materialize a bytes copy. Retain the input's owner and preserve the
        // release-before-write policy for any acquired buffer exports.
        let input = if PyBytes::is_exact_type_of(s) {
            BytesLike::Bytes(unsafe { s.cast_unchecked::<PyBytes>() })
        } else {
            ascii_or_bytes(py, s, "s")?
                .into_stable_after_callbacks(arguments.before_output_write)?
        };

        let decoder = arguments.prepare(py)?;

        return decode(&decoder, &input);
    }

    if arguments.altchars.is_none_or(PyBytes::is_exact_type_of)
        && arguments.ignorechars.is_none_or(PyBytes::is_exact_type_of)
        && PyString::is_exact_type_of(s)
    {
        // Borrow the text through argument callbacks, but validate it before altchars.
        let input = binascii_ascii_or_bytes_exported(s)?;

        if let Some(altchars) = arguments.altchars
            && altchars.len()? != 2
        {
            return Err(invalid_altchars(py, altchars));
        }

        let decoder = arguments.prepare(py)?;

        return decode(&decoder, &input);
    }

    let mut input = decode_data_object(py, s, "s")?;
    let mut parsed_altchars = None;
    let mut warning_altchars = None;
    let mut warning_scan = WarningScan::Pending;
    let mut constructed_alphabet = None;

    if let Some(altchars) = arguments.altchars {
        let altchars = normalized_altchars(py, altchars)?;

        if python_at_least(py, (3, 15)) && arguments.ignorechars.is_some() {
            if PyBytes::is_exact_type_of(altchars.as_bound()) {
                parsed_altchars = parse_altchars(py, Some(altchars.as_bound()), true)?;
            } else {
                constructed_alphabet = Some(construct_decode_alphabet(py, altchars.as_bound())?);
            }
        } else {
            parsed_altchars = parse_altchars(py, Some(altchars.as_bound()), true)?;
            warning_altchars = parsed_altchars;

            if arguments.ignorechars.is_none() {
                if python_at_least(py, (3, 15)) {
                    warning_scan = WarningScan::Complete(python_legacy_altchar_badchar(
                        input.as_bound(),
                        parsed_altchars.unwrap_or(*b"+/"),
                    )?);
                }

                (input, parsed_altchars) =
                    prepare_translated_input(py, input, parsed_altchars.unwrap_or(*b"+/"))?;
            }
        }
    }

    warning_altchars = warning_altchars.or(parsed_altchars);

    let input = binascii_ascii_or_bytes_exported(input.as_bound())?;
    let validate = arguments.validate.optional_truthy(py)?;
    let alphabet = constructed_alphabet
        .as_ref()
        .map(parse_decode_alphabet)
        .transpose()?;

    if let Some(alphabet) = &alphabet {
        parsed_altchars = alphabet.altchars;
        warning_altchars = parsed_altchars;
    }

    let padded = arguments.padded.truthy(py)?;
    let ignorechars = arguments
        .ignorechars
        .map(|ignorechars| contiguous_bytes_like_exported(ignorechars, "ignorechars"))
        .transpose()?;
    let canonical = arguments.canonical.truthy(py)?;

    // Capture every callback-observable value before releasing any export.
    // Release hooks may resize the reusable destination, so they must run
    // before the decoder performs its final capacity check and write.
    let copied_ignorechars = match (arguments.ignorechars, &ignorechars) {
        (Some(ignorechars), Some(_)) if PyBytes::is_exact_type_of(ignorechars) => None,
        (_, Some(ignorechars)) => Some(
            ignorechars
                .snapshot_if(true)?
                .expect("requested ignorechars snapshot is present"),
        ),
        (None, None) => None,
        _ => unreachable!("provided ignorechars has an acquired buffer"),
    };

    let input = input.into_stable_after_callbacks(arguments.before_output_write)?;

    if arguments.before_output_write {
        drop(ignorechars);
    }

    let copied_ignorechars = copied_ignorechars
        .as_deref()
        .map(|ignorechars| PyBytes::new(py, ignorechars));
    let prepared_ignorechars = copied_ignorechars
        .as_ref()
        .map(Bound::as_any)
        .or(arguments.ignorechars);
    let mut policy = DecodePolicy::new(
        parsed_altchars,
        validate,
        padded,
        prepared_ignorechars,
        canonical,
    )
    .with_warning_altchars(warning_altchars)
    .with_alphabet(alphabet.and_then(|alphabet| alphabet.full));

    if let WarningScan::Complete(badchar) = warning_scan {
        policy = policy.with_known_warning_byte(badchar);
    }

    let decoder = PreparedDecoder::try_new(py, policy)?;
    decode(&decoder, &input)
}

pub(super) fn b64decode<'py>(
    py: Python<'py>,
    s: &Bound<'py, PyAny>,
    altchars: Option<&Bound<'py, PyAny>>,
    validate: Argument,
    padded: Argument,
    ignorechars: Option<&Bound<'py, PyAny>>,
    canonical: Argument,
) -> PyResult<Bound<'py, PyBytes>> {
    b64decode_with(
        py,
        s,
        DecodeArguments {
            altchars,
            validate,
            padded,
            ignorechars,
            canonical,
            before_output_write: false,
        },
        |decoder, input| {
            #[cfg(Py_GIL_DISABLED)]
            if altchars.is_none()
                && ignorechars.is_none()
                && validate.has_builtin_truthiness()
                && padded.as_ptr().is_null()
                && canonical.as_ptr().is_null()
                && let BytesLike::ByteArray(bytes) = input
                // Shared inputs keep one snapshot for all decode attempts.
                && bytearray_has_unique_reference(bytes)
            {
                return decoder.decode_allocating_prepared_input(py, input);
            }

            decoder.decode_allocating(py, input)
        },
    )
}

/// Decode with the standard Base64 alphabet.
pub(super) fn standard_b64decode<'py>(
    py: Python<'py>,
    s: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyBytes>> {
    let input = ascii_or_bytes(py, s, "s")?;
    PreparedDecoder::try_new(py, DecodePolicy::standard())?.decode_allocating(py, &input)
}

/// Decode standard Base64 into a reusable output.
pub(super) fn standard_b64decode_into(
    py: Python<'_>,
    s: &Bound<'_, PyAny>,
    output: &Bound<'_, PyByteArray>,
) -> PyResult<usize> {
    let input = ascii_or_bytes(py, s, "s")?;
    let input = input.into_stable_after_callbacks(true)?;
    PreparedDecoder::try_new(py, DecodePolicy::standard())?.decode_into(&input, output, None)
}

fn urlsafe_b64decode_with<'py, T>(
    py: Python<'py>,
    s: &Bound<'py, PyAny>,
    padded: Argument,
    before_output_write: bool,
    decode: impl FnOnce(&PreparedDecoder, &BytesLike<'_, 'py>) -> PyResult<T>,
) -> PyResult<T> {
    let input = if PyBytes::is_exact_type_of(s) {
        Some(BytesLike::Bytes(unsafe { s.cast_unchecked::<PyBytes>() }))
    } else if PyString::is_exact_type_of(s) {
        Some(binascii_ascii_or_bytes_exported(s)?)
    } else {
        None
    };

    if let Some(input) = input {
        let padded = padded.truthy(py)?;
        let decoder = PreparedDecoder::try_new(
            py,
            DecodePolicy::new(Some(*b"-_"), Some(false), padded, None, false)
                .with_urlsafe_warning(),
        )?;

        return decode(&decoder, &input);
    }

    let input = decode_data_object(py, s, "s")?;

    let known_warning_byte = if python_at_least(py, (3, 15)) {
        python_legacy_altchar_badchar(input.as_bound(), *b"-_")?
    } else {
        None
    };

    let (input, altchars) = prepare_translated_input(py, input, *b"-_")?;
    let input = binascii_ascii_or_bytes_exported(input.as_bound())?;
    let padded = padded.truthy(py)?;
    let input = input.into_stable_after_callbacks(before_output_write)?;
    let decoder = PreparedDecoder::try_new(
        py,
        DecodePolicy::new(altchars, Some(false), padded, None, false)
            .with_warning_altchars(Some(*b"-_"))
            .with_known_warning_byte(known_warning_byte)
            .with_urlsafe_warning(),
    )?;
    decode(&decoder, &input)
}

pub(super) fn urlsafe_b64decode<'py>(
    py: Python<'py>,
    s: &Bound<'py, PyAny>,
    padded: Argument,
) -> PyResult<Bound<'py, PyBytes>> {
    urlsafe_b64decode_with(py, s, padded, false, |decoder, input| {
        decoder.decode_allocating(py, input)
    })
}

pub(super) fn urlsafe_b64decode_into(
    py: Python<'_>,
    s: &Bound<'_, PyAny>,
    output: &Bound<'_, PyByteArray>,
    padded: Argument,
) -> PyResult<usize> {
    urlsafe_b64decode_with(py, s, padded, true, |decoder, input| {
        decoder.decode_into(input, output, None)
    })
}

#[allow(
    clippy::too_many_arguments,
    reason = "the native callback passes the public Python arguments in order"
)]
pub(super) fn b64decode_into(
    py: Python<'_>,
    s: &Bound<'_, PyAny>,
    output: &Bound<'_, PyByteArray>,
    altchars: Option<&Bound<'_, PyAny>>,
    validate: Argument,
    padded: Argument,
    ignorechars: Option<&Bound<'_, PyAny>>,
    canonical: Argument,
) -> PyResult<usize> {
    b64decode_with(
        py,
        s,
        DecodeArguments {
            altchars,
            validate,
            padded,
            ignorechars,
            canonical,
            before_output_write: true,
        },
        |decoder, input| decoder.decode_into(input, output, None),
    )
}

fn decoding_error(py: Python<'_>, message: &'static str) -> PyErr {
    match py
        .import("binascii")
        .and_then(|module| module.getattr("Error"))
        .and_then(|value| value.cast_into::<PyType>().map_err(Into::into))
    {
        Ok(error_type) => PyErr::from_type(error_type, (message,)),
        Err(error) => error,
    }
}

#[inline]
fn warn_legacy_altchars(
    py: Python<'_>,
    badchar: Option<u8>,
    altchars: Option<[u8; 2]>,
    validation: Validation,
    urlsafe: bool,
) -> PyResult<()> {
    let Some(altchars) = altchars else {
        return Ok(());
    };

    let Some(badchar) = badchar else {
        return Ok(());
    };

    if urlsafe {
        let message = format!(
            "invalid character '{}' in URL-safe Base64 data will be discarded in future Python versions",
            char::from(badchar),
        );
        py.import("warnings")?
            .call_method1("warn", (message, py.get_type::<PyFutureWarning>(), 1))?;

        return Ok(());
    }

    let strict_mode = validation.is_strict();
    let mode = if strict_mode { "True" } else { "False" };

    let outcome = if strict_mode {
        "will be an error"
    } else {
        "will be discarded"
    };

    let altchars = PyBytes::new(py, &altchars).repr()?.to_string();
    let message = format!(
        "invalid character '{}' in Base64 data with altchars={altchars} and validate={mode} {outcome} in future Python versions",
        char::from(badchar),
    );

    let category = if strict_mode {
        py.get_type::<PyDeprecationWarning>()
    } else {
        py.get_type::<PyFutureWarning>()
    };

    py.import("warnings")?
        .call_method1("warn", (message, category, 1))?;
    Ok(())
}

fn python_legacy_altchar_badchar(
    input: &Bound<'_, PyAny>,
    altchars: [u8; 2],
) -> PyResult<Option<u8>> {
    for byte in b"+/" {
        if !altchars.contains(byte) && input.contains(u32::from(*byte))? {
            return Ok(Some(*byte));
        }
    }

    Ok(None)
}

fn legacy_altchar_badchar(input: &BytesLike<'_, '_>, altchars: [u8; 2]) -> Option<u8> {
    unsafe {
        input.with_bytes(|input| {
            let plus = !altchars.contains(&b'+');
            let slash = !altchars.contains(&b'/');
            let index = match (plus, slash) {
                (true, true) => memchr::memchr2(b'+', b'/', input),
                (true, false) => memchr::memchr(b'+', input),
                (false, true) => memchr::memchr(b'/', input),
                (false, false) => None,
            }?;
            let byte = input[index];

            Some(
                if plus && byte == b'/' && memchr::memchr(b'+', &input[index + 1..]).is_some() {
                    b'+'
                } else {
                    byte
                },
            )
        })
    }
}

fn decode_with_binascii<'py>(
    py: Python<'py>,
    semantics: PythonSemantics,
    input: &BytesLike<'_, 'py>,
    altchars: Option<[u8; 2]>,
    validation: Validation,
    padding: Padding,
) -> PyResult<Bound<'py, PyBytes>> {
    #[cfg(Py_GIL_DISABLED)]
    if let Some(input) = input.snapshot_mutable()? {
        return decode_with_binascii(
            py,
            semantics,
            &BytesLike::OwnedVec(input),
            altchars,
            validation,
            padding,
        );
    }

    let translated = if let Some(altchars) = altchars {
        unsafe { input.with_bytes(|input| translate_altchars(input, altchars)) }?
    } else {
        None
    };

    let data = if let Some(translated) = translated.as_deref() {
        PyBytes::new(py, translated)
    } else if let Some(bytes) = input.python_bytes(py)? {
        bytes
    } else {
        unsafe { input.with_bytes(|input| PyBytes::new(py, input)) }
    };

    let input = data.as_bytes();
    let decode = py
        .import(intern!(py, "binascii"))?
        .getattr(intern!(py, "a2b_base64"))?;
    let strict_mode = validation.is_strict();

    let output = if semantics.binascii_accepts_padding() {
        let kwargs = PyDict::new(py);
        kwargs.set_item("strict_mode", strict_mode)?;
        kwargs.set_item("padded", padding.is_padded())?;
        decode.call((data,), Some(&kwargs))?
    } else if !semantics.binascii_accepts_strict_mode() {
        if strict_mode && !strict_base64_310(input) {
            return Err(decoding_error(py, "Non-base64 digit found"));
        }

        decode.call1((data,))?
    } else {
        let kwargs = PyDict::new(py);
        kwargs.set_item("strict_mode", strict_mode)?;
        decode.call((data,), Some(&kwargs))?
    };

    output.cast_into::<PyBytes>().map_err(Into::into)
}

fn canonical_padding(input: &[u8]) -> bool {
    let Some(&last) = input.last() else {
        return true;
    };

    let value = STANDARD_ALPHABET
        .iter()
        .position(|&byte| byte == last)
        .expect("normalized Base64 input uses the standard alphabet");

    match input.len() % 4 {
        2 => value & 0x0f == 0,
        3 => value & 0x03 == 0,
        _ => true,
    }
}

fn strict_base64_310(input: &[u8]) -> bool {
    let padding = input
        .iter()
        .position(|&byte| byte == b'=')
        .unwrap_or(input.len());
    input[..padding]
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/'))
        && input[padding..].len() <= 2
        && input[padding..].iter().all(|&byte| byte == b'=')
}

#[cfg(test)]
mod tests;
