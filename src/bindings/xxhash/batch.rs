use std::borrow::Cow;
use std::mem::MaybeUninit;

#[cfg(Py_GIL_DISABLED)]
use pyo3::PyTypeInfo;
use pyo3::exceptions::{PyMemoryError, PyValueError};
use pyo3::ffi;
use pyo3::prelude::*;
#[cfg(Py_GIL_DISABLED)]
use pyo3::sync::critical_section::with_critical_section;
use pyo3::types::PyBytes;
use pyo3::types::{PyByteArray, PyInt, PyList};

#[cfg(Py_GIL_DISABLED)]
use crate::bindings::buffer::bytes_slice;
use crate::bindings::buffer::{BytesLike, bytes_like, with_bytearray};
#[cfg(Py_GIL_DISABLED)]
use crate::bindings::objects::list_items_and_all;
use crate::bindings::objects::{
    batch_results, bytearray_data, bytearray_size, bytes_data, bytes_size, list_from_fn,
};
#[cfg(not(Py_GIL_DISABLED))]
use crate::bindings::objects::{exact_bytes_at, exact_bytes_total, list_items};
use crate::xxhash::{xxh3_64_batch_for_each, xxh3_128_batch_for_each};

const BATCH_TOO_LARGE: &str = "XXH3 batch is too large";
// Batch setup and output costs differ from one-shot hashing. Bound both input
// traffic and per-item work, including arbitrarily large batches of empty bytes.
const BATCH_DETACH_BYTES: usize = 1024 * 1024;
const BATCH_DETACH_ITEMS: usize = 16 * 1024;

fn should_detach(items: usize, total: usize) -> bool {
    total >= BATCH_DETACH_BYTES || items >= BATCH_DETACH_ITEMS
}

// At most 512 bytes for XXH3-128 results; larger batches use a fallible Vec.
const STACK_BATCH_RESULTS: usize = 32;
const STACK_BATCH_INPUTS: usize = 64;

#[cfg(not(Py_GIL_DISABLED))]
struct ExactBytesList<'items, 'py> {
    items: &'items Bound<'py, PyList>,
    total: usize,
}

#[cfg(not(Py_GIL_DISABLED))]
impl<'items, 'py> ExactBytesList<'items, 'py> {
    fn checked(items: &'items Bound<'py, PyList>) -> Option<Self> {
        exact_bytes_total(items).map(|total| Self { items, total })
    }

    fn len(&self) -> usize {
        self.items.len()
    }

    fn get(&self, index: usize) -> &'items [u8] {
        // `checked` established this invariant, and no operation used through
        // this representation may call Python before all raw borrows are consumed.
        unsafe { exact_bytes_at(self.items, index) }
    }

    fn with_stack<const CAPACITY: usize, T>(
        &self,
        operation: impl FnOnce(&[&'items [u8]]) -> T,
    ) -> Option<T> {
        if self.len() > CAPACITY || should_detach(self.len(), self.total) {
            return None;
        }

        let mut inputs = [&[][..]; CAPACITY];
        let inputs = &mut inputs[..self.len()];

        for (index, input) in inputs.iter_mut().enumerate() {
            *input = self.get(index);
        }

        Some(operation(inputs))
    }

    fn borrow(&self) -> PyResult<Vec<&'items [u8]>> {
        let mut inputs = batch_results(self.len(), BATCH_TOO_LARGE)?;
        inputs.extend((0..self.len()).map(|index| self.get(index)));
        Ok(inputs)
    }

    fn retain(&self) -> PyResult<Vec<Py<PyBytes>>> {
        let mut retained = batch_results(self.len(), BATCH_TOO_LARGE)?;

        for index in 0..self.len() {
            unsafe {
                let item = ffi::PyList_GET_ITEM(self.items.as_ptr(), index as ffi::Py_ssize_t);
                retained.push(
                    Bound::from_borrowed_ptr(self.items.py(), item)
                        .cast_into_unchecked::<PyBytes>()
                        .unbind(),
                );
            }
        }

        Ok(retained)
    }
}

fn borrow_retained<'a>(retained: &'a [Py<PyBytes>], inputs: &mut [&'a [u8]]) {
    for (input, item) in inputs.iter_mut().zip(retained) {
        // Exact bytes are immutable and remain retained while detached.
        *input = unsafe {
            std::slice::from_raw_parts(bytes_data(item.as_ptr()), bytes_size(item.as_ptr()))
        };
    }
}

/// # Safety
/// Every retained list item must be exact `bytes` before detaching.
#[cfg(Py_GIL_DISABLED)]
unsafe fn with_detached_exact<T: Send>(
    py: Python<'_>,
    items: Vec<Bound<'_, PyAny>>,
    operation: impl FnOnce(&[Py<PyBytes>]) -> PyResult<T> + Send,
) -> PyResult<T> {
    debug_assert!(items.iter().all(PyBytes::is_exact_type_of));
    let retained: Vec<_> = items
        .into_iter()
        .map(|item| unsafe { item.cast_into_unchecked::<PyBytes>() }.unbind())
        .collect();
    let result = py.detach(|| operation(&retained));

    for item in retained {
        drop(item.into_bound(py));
    }

    result
}

/// # Safety
/// `hash` must initialize every destination before returning.
#[inline(always)]
unsafe fn collect_retained_hashes<T: Copy>(
    retained: &[Py<PyBytes>],
    seed: u64,
    hash: impl FnOnce(&[&[u8]], u64, &mut [MaybeUninit<T>]) + Copy,
) -> PyResult<Vec<T>> {
    let mut hashes = batch_results(retained.len(), BATCH_TOO_LARGE)?;
    let mut inputs = [&[][..]; STACK_BATCH_INPUTS];

    for chunk in retained.chunks(STACK_BATCH_INPUTS) {
        let inputs = &mut inputs[..chunk.len()];
        borrow_retained(chunk, inputs);
        let end = hashes.len() + inputs.len();
        hash(
            inputs,
            seed,
            &mut hashes.spare_capacity_mut()[..inputs.len()],
        );
        unsafe { hashes.set_len(end) };
    }

    Ok(hashes)
}

fn parse_batch<'a, 'py>(items: &'a [Bound<'py, PyAny>]) -> PyResult<Vec<BytesLike<'a, 'py>>> {
    let mut inputs = batch_results(items.len(), BATCH_TOO_LARGE)?;

    for item in items {
        let input = bytes_like(item, "items element")?;
        #[cfg(Py_GIL_DISABLED)]
        let input = input.into_stable()?;
        inputs.push(input);
    }

    Ok(inputs)
}

/// # Safety
/// `operation` must not call Python or detach while the list's items are borrowed.
#[cfg(Py_GIL_DISABLED)]
#[inline(always)]
unsafe fn with_exact_stack_inputs<T>(
    items: &Bound<'_, PyList>,
    operation: impl FnOnce(&[&[u8]]) -> T,
) -> Option<T> {
    if items.len() > STACK_BATCH_RESULTS {
        return None;
    }

    with_critical_section(items.as_any(), || {
        let count = unsafe { ffi::PyList_GET_SIZE(items.as_ptr()) } as usize;
        let mut scratch = [&[][..]; STACK_BATCH_RESULTS];
        let inputs = scratch.get_mut(..count)?;
        let mut total = 0_usize;

        for (index, input) in inputs.iter_mut().enumerate() {
            let item = unsafe { ffi::PyList_GET_ITEM(items.as_ptr(), index as isize) };
            if unsafe { ffi::PyBytes_CheckExact(item) } == 0 {
                return None;
            }

            // The list lock retains these immutable objects for the whole hash.
            let length = unsafe { bytes_size(item) };
            *input = unsafe { std::slice::from_raw_parts(bytes_data(item), length) };
            total = total.saturating_add(length);
        }

        if should_detach(count, total) {
            return None;
        }

        Some(operation(inputs))
    })
}

#[cfg(Py_GIL_DISABLED)]
type ExactInputs<'a> = (Cow<'a, [&'a [u8]]>, usize);

#[cfg(Py_GIL_DISABLED)]
fn borrow_exact<'a>(
    items: &'a [Bound<'_, PyAny>],
    scratch: &'a mut [&'a [u8]; STACK_BATCH_RESULTS],
) -> PyResult<Option<ExactInputs<'a>>> {
    // The synchronized list reads retained each object. Immutable payloads
    // remain valid while detached even if another thread changes the list.
    debug_assert!(items.iter().all(PyBytes::is_exact_type_of));
    let mut total = 0_usize;
    let borrowed = items.iter().map(|item| {
        let input = unsafe { bytes_slice(item.cast_unchecked::<PyBytes>()) };
        total = total.saturating_add(input.len());
        input
    });

    let inputs = if let Some(scratch) = scratch.get_mut(..items.len()) {
        for (slot, input) in scratch.iter_mut().zip(borrowed) {
            *slot = input;
        }

        Cow::Borrowed(&*scratch)
    } else {
        if items.len() >= BATCH_DETACH_ITEMS {
            // These batches already detach and can borrow the retained items in chunks.
            return Ok(None);
        }

        let mut inputs = batch_results(items.len(), BATCH_TOO_LARGE)?;
        inputs.extend(borrowed);
        Cow::Owned(inputs)
    };

    Ok(Some((inputs, total)))
}

fn batch_detach_safe(inputs: &[BytesLike<'_, '_>]) -> bool {
    let total = inputs
        .iter()
        .fold(0_usize, |total, input| total.saturating_add(input.len()));
    should_detach(inputs.len(), total) && inputs.iter().all(BytesLike::detach_safe)
}

fn direct_output_safe(
    inputs: &[BytesLike<'_, '_>],
    output: &Bound<'_, PyByteArray>,
    detach: bool,
) -> bool {
    !detach
        && inputs
            .iter()
            .all(|input| !input.overlaps(output) && !input.buffer_release_may_reenter())
}

fn borrow_batch<'a>(inputs: &'a [BytesLike<'_, '_>]) -> PyResult<Vec<&'a [u8]>> {
    let mut borrowed = batch_results(inputs.len(), BATCH_TOO_LARGE)?;
    borrowed.extend(inputs.iter().map(BytesLike::stable_bytes));
    Ok(borrowed)
}

/// # Safety
/// `hash` must initialize every destination before returning.
unsafe fn hash_into_scratch<'a, T: Copy>(
    inputs: &[&[u8]],
    seed: u64,
    scratch: &'a mut [T],
    hash: impl FnOnce(&[&[u8]], u64, &mut [MaybeUninit<T>]),
) -> PyResult<Cow<'a, [T]>> {
    if inputs.len() <= scratch.len() {
        let hashes = &mut scratch[..inputs.len()];
        let destinations =
            unsafe { std::slice::from_raw_parts_mut(hashes.as_mut_ptr().cast(), hashes.len()) };
        hash(inputs, seed, destinations);

        return Ok(Cow::Borrowed(hashes));
    }

    let mut hashes = batch_results(inputs.len(), BATCH_TOO_LARGE)?;
    hash(
        inputs,
        seed,
        &mut hashes.spare_capacity_mut()[..inputs.len()],
    );
    unsafe { hashes.set_len(inputs.len()) };
    Ok(Cow::Owned(hashes))
}

/// # Safety
/// `hash` must initialize every destination. It may run while detached or
/// while borrowing GIL-protected inputs, so it must avoid Python API calls.
unsafe fn batch_hashes<'a, T: Copy + Send + Sync>(
    py: Python<'_>,
    items: &Bound<'_, PyList>,
    seed: u64,
    scratch: &'a mut [T],
    hash: impl FnOnce(&[&[u8]], u64, &mut [MaybeUninit<T>]) + Copy + Sync,
) -> PyResult<Cow<'a, [T]>> {
    // Complete all input reads before allocating Python results. This also
    // avoids retaining small immutable inputs across a GC reentrancy point.
    #[cfg(not(Py_GIL_DISABLED))]
    if let Some(exact) = ExactBytesList::checked(items) {
        if exact.len() <= scratch.len() && !should_detach(exact.len(), exact.total) {
            let mut inputs = [&[][..]; STACK_BATCH_RESULTS];
            let inputs = &mut inputs[..exact.len()];

            for (index, input) in inputs.iter_mut().enumerate() {
                *input = exact.get(index);
            }

            return unsafe { hash_into_scratch(inputs, seed, scratch, hash) };
        }

        if !should_detach(exact.len(), exact.total) {
            let inputs = exact.borrow()?;

            return unsafe { hash_into_scratch(&inputs, seed, scratch, hash) };
        }

        let retained = exact.retain()?;
        let hashes = py.detach(|| unsafe { collect_retained_hashes(&retained, seed, hash) });

        for item in retained {
            drop(item.into_bound(py));
        }

        return hashes.map(Cow::Owned);
    }

    #[cfg(Py_GIL_DISABLED)]
    if let Some(count) = unsafe {
        with_exact_stack_inputs(items, |inputs| {
            let hashes = &mut scratch[..inputs.len()];
            let destinations =
                std::slice::from_raw_parts_mut(hashes.as_mut_ptr().cast(), hashes.len());
            hash(inputs, seed, destinations);
            hashes.len()
        })
    } {
        return Ok(Cow::Borrowed(&scratch[..count]));
    }

    #[cfg(not(Py_GIL_DISABLED))]
    let items = list_items(items)?;
    #[cfg(Py_GIL_DISABLED)]
    let (items, exact) = unsafe { list_items_and_all(items, PyBytes::is_exact_type_of)? };

    #[cfg(Py_GIL_DISABLED)]
    if exact {
        let mut borrowed = [&[][..]; STACK_BATCH_RESULTS];
        let Some((inputs, total)) = borrow_exact(&items, &mut borrowed)? else {
            return unsafe {
                with_detached_exact(py, items, |retained| {
                    collect_retained_hashes(retained, seed, hash)
                })
            }
            .map(Cow::Owned);
        };

        return if should_detach(inputs.len(), total) {
            py.detach(|| unsafe { hash_into_scratch(&inputs, seed, scratch, hash) })
        } else {
            unsafe { hash_into_scratch(&inputs, seed, scratch, hash) }
        };
    }

    let parsed = parse_batch(&items)?;
    let detach = batch_detach_safe(&parsed);
    let inputs = borrow_batch(&parsed)?;

    if detach {
        py.detach(|| unsafe { hash_into_scratch(&inputs, seed, scratch, hash) })
    } else {
        unsafe { hash_into_scratch(&inputs, seed, scratch, hash) }
    }
}

fn packed_output_len(
    output: &Bound<'_, PyByteArray>,
    items: usize,
    digest_size: usize,
) -> PyResult<usize> {
    let required = items
        .checked_mul(digest_size)
        .ok_or_else(|| PyMemoryError::new_err("XXH3 batch output is too large"))?;
    let provided = unsafe { bytearray_size(output.as_ptr()) };

    if provided < required {
        return Err(PyValueError::new_err(format!(
            "XXH3 batch output requires {required} bytes but the destination has {provided}"
        )));
    }

    Ok(required)
}

fn write_packed_64_at(output: *mut u8, index: usize, hash: u64) {
    let bytes = hash.to_le_bytes();
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), output.add(index * 8), 8) };
}

fn write_packed_128_at(output: *mut u8, index: usize, [low, high]: [u64; 2]) {
    let offset = index * 16;
    let low = low.to_le_bytes();
    let high = high.to_le_bytes();
    unsafe {
        std::ptr::copy_nonoverlapping(low.as_ptr(), output.add(offset), 8);
        std::ptr::copy_nonoverlapping(high.as_ptr(), output.add(offset + 8), 8);
    }
}

/// # Safety
/// Implementations must have exactly `SIZE` initialized bytes without padding.
/// On little-endian hosts their native representation must match packed output.
/// `for_each` must emit one digest per input in order without calling Python or
/// detaching, and `write_at` must write exactly `SIZE` bytes at the digest's index.
unsafe trait PackedDigest: Copy + Send + Sync {
    const SIZE: usize;

    fn for_each(inputs: &[&[u8]], seed: u64, callback: impl FnMut(Self));

    fn write_at(output: *mut u8, index: usize, hash: Self);

    #[inline(always)]
    fn collect(inputs: &[&[u8]], seed: u64) -> PyResult<Vec<Self>> {
        let mut hashes = batch_results(inputs.len(), BATCH_TOO_LARGE)?;
        Self::for_each(inputs, seed, |hash| hashes.push(hash));
        Ok(hashes)
    }

    fn collect_retained(retained: &[Py<PyBytes>], seed: u64) -> PyResult<Vec<Self>> {
        let mut hashes = batch_results(retained.len(), BATCH_TOO_LARGE)?;
        let mut inputs = [&[][..]; STACK_BATCH_INPUTS];

        for chunk in retained.chunks(STACK_BATCH_INPUTS) {
            let inputs = &mut inputs[..chunk.len()];
            borrow_retained(chunk, inputs);
            Self::for_each(inputs, seed, |hash| hashes.push(hash));
        }

        Ok(hashes)
    }

    #[inline(always)]
    fn write_direct(
        output: &Bound<'_, PyByteArray>,
        inputs: &[&[u8]],
        seed: u64,
    ) -> PyResult<usize> {
        with_bytearray(output, || {
            let written = packed_output_len(output, inputs.len(), Self::SIZE)?;
            let output = unsafe { bytearray_data(output.as_ptr()) };
            let mut index = 0;
            Self::for_each(inputs, seed, |hash| {
                Self::write_at(output, index, hash);
                index += 1;
            });
            debug_assert_eq!(index, inputs.len());
            Ok(written)
        })
    }

    #[inline(always)]
    fn write_results(output: &Bound<'_, PyByteArray>, hashes: &[Self]) -> PyResult<usize> {
        with_bytearray(output, || {
            let written = packed_output_len(output, hashes.len(), Self::SIZE)?;
            let output = unsafe { bytearray_data(output.as_ptr()) };
            // Both implementations are padding-free u64 words in packed order.
            // On little-endian hosts the staged results already have the wire
            // representation, so publish them with one copy after reacquiring
            // the GIL (or bytearray critical section) and rechecking its size.
            #[cfg(target_endian = "little")]
            unsafe {
                debug_assert_eq!(std::mem::size_of::<Self>(), Self::SIZE);
                std::ptr::copy_nonoverlapping(hashes.as_ptr().cast::<u8>(), output, written);
            }

            #[cfg(target_endian = "big")]
            for (index, hash) in hashes.iter().copied().enumerate() {
                Self::write_at(output, index, hash);
            }

            Ok(written)
        })
    }
}

unsafe impl PackedDigest for u64 {
    const SIZE: usize = 8;

    #[inline(always)]
    fn for_each(inputs: &[&[u8]], seed: u64, callback: impl FnMut(Self)) {
        xxh3_64_batch_for_each(inputs, seed, callback);
    }

    #[inline(always)]
    fn write_at(output: *mut u8, index: usize, hash: Self) {
        write_packed_64_at(output, index, hash);
    }
}

unsafe impl PackedDigest for [u64; 2] {
    const SIZE: usize = 16;

    #[inline(always)]
    fn for_each(inputs: &[&[u8]], seed: u64, callback: impl FnMut(Self)) {
        xxh3_128_batch_for_each(inputs, seed, callback);
    }

    #[inline(always)]
    fn write_at(output: *mut u8, index: usize, hash: Self) {
        write_packed_128_at(output, index, hash);
    }
}

pub(super) fn int_from_u128<'py>(py: Python<'py>, value: &u128) -> PyResult<Bound<'py, PyInt>> {
    #[cfg(Py_3_14)]
    {
        #[cfg(target_endian = "little")]
        const DIGIT_ENDIANNESS: i8 = -1;
        #[cfg(target_endian = "big")]
        const DIGIT_ENDIANNESS: i8 = 1;
        static NATIVE_30_BIT_DIGITS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let supported = *NATIVE_30_BIT_DIGITS.get_or_init(|| {
            let layout = unsafe { &*ffi::PyLong_GetNativeLayout() };
            layout.bits_per_digit == 30
                && layout.digit_size == 4
                && layout.digits_order == -1
                && layout.digit_endianness == DIGIT_ENDIANNESS
        });

        unsafe { int_from_u128_with_layout(py, value, supported) }
    }
    #[cfg(not(Py_3_14))]
    int_from_u128_bytes(py, value)
}

#[cfg(Py_3_14)]
#[inline(always)]
/// # Safety
/// `native_30_bit` may be true only for native-endian, least-significant-first 30-bit digits stored in u32s.
unsafe fn int_from_u128_with_layout<'py>(
    py: Python<'py>,
    value: &u128,
    native_30_bit: bool,
) -> PyResult<Bound<'py, PyInt>> {
    if !native_30_bit {
        return int_from_u128_bytes(py, value);
    }

    const MASK: u32 = (1 << 30) - 1;
    let mut digits = std::ptr::null_mut();
    let writer = unsafe { ffi::PyLongWriter_Create(0, 5, &mut digits) };

    if writer.is_null() {
        return Err(PyErr::fetch(py));
    }

    // Every 128-bit digest fits in five 30-bit digits. The writer normalizes leading zeros.
    let digits = digits.cast::<[u32; 5]>();
    unsafe {
        digits.write([
            *value as u32 & MASK,
            (*value >> 30) as u32 & MASK,
            (*value >> 60) as u32 & MASK,
            (*value >> 90) as u32 & MASK,
            (*value >> 120) as u32,
        ]);
        Ok(
            Bound::from_owned_ptr_or_err(py, ffi::PyLongWriter_Finish(writer))?
                .cast_into_unchecked(),
        )
    }
}

#[inline]
fn int_from_u128_bytes<'py>(py: Python<'py>, value: &u128) -> PyResult<Bound<'py, PyInt>> {
    // Convert directly from the staged integer's native byte representation.
    unsafe {
        #[cfg(Py_3_13)]
        let result = ffi::PyLong_FromUnsignedNativeBytes(
            std::ptr::from_ref(value).cast(),
            std::mem::size_of::<u128>(),
            ffi::Py_ASNATIVEBYTES_NATIVE_ENDIAN,
        );
        #[cfg(not(Py_3_13))]
        let result = ffi::_PyLong_FromByteArray(
            std::ptr::from_ref(value).cast(),
            std::mem::size_of::<u128>(),
            cfg!(target_endian = "little").into(),
            0,
        );
        Ok(Bound::from_owned_ptr_or_err(py, result)?.cast_into_unchecked())
    }
}

pub(super) fn xxh3_64_batch<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    seed: u64,
) -> PyResult<Bound<'py, PyList>> {
    let mut scratch = [0; STACK_BATCH_RESULTS];
    let hashes = unsafe {
        batch_hashes(py, items, seed, &mut scratch, |inputs, seed, hashes| {
            let mut hashes = hashes.iter_mut();
            xxh3_64_batch_for_each(inputs, seed, |hash| {
                hashes.next().expect("hash count is exact").write(hash);
            });
        })
    }?;
    let hashes = hashes.as_ref();
    list_from_fn(py, hashes.len(), |index| Ok(PyInt::new(py, hashes[index])))
}

pub(super) fn xxh3_128_batch<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    seed: u64,
) -> PyResult<Bound<'py, PyList>> {
    let mut scratch = [0_u128; STACK_BATCH_RESULTS];
    let hashes = unsafe {
        batch_hashes(py, items, seed, &mut scratch, |inputs, seed, hashes| {
            let mut hashes = hashes.iter_mut();
            xxh3_128_batch_for_each(inputs, seed, |[low, high]| {
                hashes
                    .next()
                    .expect("hash count is exact")
                    .write((u128::from(high) << 64) | u128::from(low));
            });
        })
    }?;
    let hashes = hashes.as_ref();
    list_from_fn(py, hashes.len(), |index| int_from_u128(py, &hashes[index]))
}

#[inline(always)]
fn packed_batch_into<D: PackedDigest>(
    py: Python<'_>,
    items: &Bound<'_, PyList>,
    output: &Bound<'_, PyByteArray>,
    seed: u64,
) -> PyResult<usize> {
    #[cfg(not(Py_GIL_DISABLED))]
    if let Some(exact) = ExactBytesList::checked(items) {
        if exact.len() <= STACK_BATCH_INPUTS && !should_detach(exact.len(), exact.total) {
            return exact
                .with_stack::<STACK_BATCH_INPUTS, _>(|inputs| D::write_direct(output, inputs, seed))
                .expect("stack exact-byte conditions were checked");
        }

        if !should_detach(exact.len(), exact.total) {
            let inputs = exact.borrow()?;

            return D::write_direct(output, &inputs, seed);
        }

        let retained = exact.retain()?;
        with_bytearray(output, || {
            packed_output_len(output, retained.len(), D::SIZE)
        })?;
        let hashes = py.detach(|| D::collect_retained(&retained, seed));

        // We are attached again: use Bound's direct decref instead of asking
        // Py's destructor to check interpreter attachment for every item.
        for item in retained {
            drop(item.into_bound(py));
        }

        return D::write_results(output, &hashes?);
    }

    #[cfg(Py_GIL_DISABLED)]
    {
        let mut scratch = [MaybeUninit::<D>::uninit(); STACK_BATCH_RESULTS];
        if let Some(count) = unsafe {
            with_exact_stack_inputs(items, |inputs| {
                let mut hashes = scratch[..inputs.len()].iter_mut();
                D::for_each(inputs, seed, |hash| {
                    hashes.next().expect("hash count is exact").write(hash);
                });
                inputs.len()
            })
        } {
            // Release the list lock before acquiring the output lock.
            let hashes = unsafe { std::slice::from_raw_parts(scratch.as_ptr().cast::<D>(), count) };
            return D::write_results(output, hashes);
        }
    }

    #[cfg(not(Py_GIL_DISABLED))]
    let items = list_items(items)?;
    #[cfg(Py_GIL_DISABLED)]
    let (items, exact) = unsafe { list_items_and_all(items, PyBytes::is_exact_type_of)? };
    with_bytearray(output, || packed_output_len(output, items.len(), D::SIZE))?;

    #[cfg(Py_GIL_DISABLED)]
    if exact {
        let mut borrowed = [&[][..]; STACK_BATCH_RESULTS];
        let Some((inputs, total)) = borrow_exact(&items, &mut borrowed)? else {
            let hashes = unsafe {
                with_detached_exact(py, items, |retained| D::collect_retained(retained, seed))
            }?;
            return D::write_results(output, &hashes);
        };

        if !should_detach(inputs.len(), total) {
            return D::write_direct(output, &inputs, seed);
        }

        let hashes = py.detach(|| D::collect(&inputs, seed))?;

        return D::write_results(output, &hashes);
    }

    let parsed = parse_batch(&items)?;
    let detach = batch_detach_safe(&parsed);
    let direct = direct_output_safe(&parsed, output, detach);
    let inputs = borrow_batch(&parsed)?;

    if direct {
        return D::write_direct(output, &inputs, seed);
    }

    let hashes = if detach {
        py.detach(|| D::collect(&inputs, seed))?
    } else {
        D::collect(&inputs, seed)?
    };

    drop(inputs);
    drop(parsed);
    D::write_results(output, &hashes)
}

pub(super) fn xxh3_64_batch_into(
    py: Python<'_>,
    items: &Bound<'_, PyList>,
    output: &Bound<'_, PyByteArray>,
    seed: u64,
) -> PyResult<usize> {
    packed_batch_into::<u64>(py, items, output, seed)
}

pub(super) fn xxh3_128_batch_into(
    py: Python<'_>,
    items: &Bound<'_, PyList>,
    output: &Bound<'_, PyByteArray>,
    seed: u64,
) -> PyResult<usize> {
    packed_batch_into::<[u64; 2]>(py, items, output, seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(Py_GIL_DISABLED)]
    #[test]
    fn locked_exact_stack_inputs() {
        Python::initialize();
        Python::attach(|py| {
            let item = PyBytes::new(py, b"xxhash");
            let items = PyList::new(py, std::iter::repeat_n(&item, STACK_BATCH_RESULTS)).unwrap();
            let count = unsafe {
                with_exact_stack_inputs(&items, |inputs| {
                    assert!(inputs.iter().all(|input| *input == b"xxhash"));
                    inputs.len()
                })
            };
            assert_eq!(count, Some(STACK_BATCH_RESULTS));

            items.append(&item).unwrap();
            assert!(unsafe { with_exact_stack_inputs(&items, |_| unreachable!()) }.is_none());

            let mutable = PyByteArray::new(py, b"xxhash");
            let mixed = PyList::new(py, [item.as_any(), mutable.as_any()]).unwrap();
            assert!(unsafe { with_exact_stack_inputs(&mixed, |_| unreachable!()) }.is_none());

            let large = PyBytes::new(py, &vec![0; BATCH_DETACH_BYTES]);
            let large = PyList::new(py, [&large]).unwrap();
            assert!(unsafe { with_exact_stack_inputs(&large, |_| unreachable!()) }.is_none());
        });
    }

    #[cfg(Py_GIL_DISABLED)]
    #[test]
    fn borrow_exact_at_stack_boundary() {
        Python::initialize();
        Python::attach(|py| {
            let payload = [b'x'; STACK_BATCH_RESULTS];
            let items: Vec<_> = (0..=STACK_BATCH_RESULTS)
                .map(|len| PyBytes::new(py, &payload[..len]).into_any())
                .collect();

            for count in [STACK_BATCH_RESULTS, STACK_BATCH_RESULTS + 1] {
                let mut scratch = [&[][..]; STACK_BATCH_RESULTS];
                let (inputs, total) = borrow_exact(&items[..count], &mut scratch)
                    .unwrap()
                    .unwrap();

                assert_eq!(
                    matches!(inputs, Cow::Borrowed(_)),
                    count == STACK_BATCH_RESULTS
                );
                assert_eq!(total, (0..count).sum::<usize>());
                assert_eq!(inputs.len(), count);
                for (len, input) in inputs.iter().enumerate() {
                    assert_eq!(*input, &payload[..len]);
                }
            }
        });
    }

    #[cfg(Py_GIL_DISABLED)]
    #[test]
    fn preserve_output_on_reservation_failure() {
        #[repr(transparent)]
        #[derive(Clone, Copy)]
        struct FailingDigest(u64);

        unsafe impl PackedDigest for FailingDigest {
            const SIZE: usize = u64::SIZE;

            fn for_each(inputs: &[&[u8]], seed: u64, mut callback: impl FnMut(Self)) {
                u64::for_each(inputs, seed, |hash| callback(Self(hash)));
            }

            fn write_at(output: *mut u8, index: usize, hash: Self) {
                u64::write_at(output, index, hash.0);
            }

            fn collect_retained(_: &[Py<PyBytes>], _: u64) -> PyResult<Vec<Self>> {
                // This capacity overflows Vec's byte limit before it invokes the allocator.
                batch_results(usize::MAX, BATCH_TOO_LARGE)
            }
        }

        Python::initialize();
        Python::attach(|py| {
            let payload = b"xxhash";
            let item = PyBytes::new(py, payload);
            let small = PyList::new(py, [&item]).unwrap();
            let large = PyList::new(py, std::iter::repeat_n(item, BATCH_DETACH_ITEMS)).unwrap();
            let mut expected = vec![0xa5; BATCH_DETACH_ITEMS * FailingDigest::SIZE];
            let output = PyByteArray::new(py, &expected);

            assert_eq!(
                packed_batch_into::<FailingDigest>(py, &small, &output, 42).unwrap(),
                FailingDigest::SIZE,
            );
            expected[..FailingDigest::SIZE]
                .copy_from_slice(&crate::xxhash::xxh3_64(payload, 42).to_le_bytes());

            let error = packed_batch_into::<FailingDigest>(py, &large, &output, 42).unwrap_err();
            assert!(error.is_instance_of::<PyMemoryError>(py));
            assert_eq!(output.to_vec(), expected);
        });
    }

    #[cfg(not(Py_GIL_DISABLED))]
    #[test]
    fn bound_stack_inputs() {
        Python::initialize();
        Python::attach(|py| {
            let items = PyList::new(py, [PyBytes::new(py, b""), PyBytes::new(py, b"")]).unwrap();
            let checked = ExactBytesList::checked(&items).unwrap();
            assert!(
                checked
                    .with_stack::<1, ()>(|_| panic!("oversized batch must not borrow stack inputs"))
                    .is_none()
            );
            let items = PyList::new(
                py,
                std::iter::repeat_n(PyBytes::new(py, b""), BATCH_DETACH_ITEMS),
            )
            .unwrap();
            let checked = ExactBytesList::checked(&items).unwrap();
            assert!(
                checked
                    .with_stack::<BATCH_DETACH_ITEMS, ()>(|_| panic!(
                        "detached batch must retain its inputs"
                    ))
                    .is_none()
            );
            let items = PyList::new(py, [PyBytes::new(py, &vec![0; BATCH_DETACH_BYTES])]).unwrap();
            let checked = ExactBytesList::checked(&items).unwrap();
            assert!(
                checked
                    .with_stack::<1, ()>(|_| panic!("detached batch must retain its inputs"))
                    .is_none()
            );
        });
    }

    #[cfg(not(Py_GIL_DISABLED))]
    #[test]
    fn retain_mutated_inputs() {
        Python::initialize();
        Python::attach(|py| {
            let payloads: Vec<_> = (0..65).map(|index| vec![index; 16385]).collect();
            let items =
                PyList::new(py, payloads.iter().map(|input| PyBytes::new(py, input))).unwrap();
            let retained = ExactBytesList::checked(&items).unwrap().retain().unwrap();
            let output = PyByteArray::new(py, &[0; 65 * 16]);
            let shared_items = items.clone().unbind();
            let shared_output = output.clone().unbind();
            let (hashes64, hashes128) = py.detach(|| {
                std::thread::spawn(move || {
                    Python::attach(|py| {
                        shared_items.bind(py).call_method0("clear").unwrap();
                        shared_output.bind(py).resize(1).unwrap();
                    });
                })
                .join()
                .unwrap();
                (
                    u64::collect_retained(&retained, 42).unwrap(),
                    <[u64; 2]>::collect_retained(&retained, 42).unwrap(),
                )
            });
            assert!(items.is_empty());
            assert_eq!(
                hashes64,
                payloads
                    .iter()
                    .map(|input| crate::xxhash::xxh3_64(input, 42))
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                hashes128,
                payloads
                    .iter()
                    .map(|input| crate::xxhash::xxh3_128(input, 42))
                    .collect::<Vec<_>>()
            );
            assert!(u64::write_results(&output, &hashes64).is_err());
            assert!(<[u64; 2]>::write_results(&output, &hashes128).is_err());
            assert_eq!(unsafe { output.as_bytes() }, &[0]);
        });
    }

    #[cfg(not(Py_GIL_DISABLED))]
    #[test]
    fn retain_bytearrays() {
        Python::initialize();
        Python::attach(|py| {
            let items = [PyByteArray::new(py, b"mutable").into_any()];
            let parsed = parse_batch(&items).unwrap();
            assert!(matches!(parsed.first(), Some(BytesLike::ByteArray(_))));
        });
    }

    #[test]
    fn convert_u128_bounds() {
        Python::initialize();
        Python::attach(|py| {
            for value in [
                0,
                1,
                (1 << 30) - 1,
                1 << 30,
                (1 << 60) - 1,
                1 << 60,
                u128::from(u64::MAX),
                1 << 64,
                (1 << 90) - 1,
                1 << 90,
                (1 << 120) - 1,
                1 << 120,
                (1 << 127) - 1,
                1 << 127,
                u128::MAX,
            ] {
                let result = int_from_u128(py, &value).unwrap();
                assert_eq!(result.extract::<u128>().unwrap(), value);

                #[cfg(Py_3_14)]
                {
                    let result = unsafe { int_from_u128_with_layout(py, &value, false) }.unwrap();
                    assert_eq!(result.extract::<u128>().unwrap(), value);
                }
            }
        });
    }

    #[cfg(all(Py_3_14, Py_GIL_DISABLED, not(any(Py_LIMITED_API, PyPy, GraalPy))))]
    #[test]
    fn propagate_integer_allocation_failure() {
        use std::cell::Cell;
        use std::ffi::c_void;

        use crate::bindings::test_allocator::{original_malloc, with_allocator};

        thread_local! {
            static FAIL_NEXT: Cell<bool> = const { Cell::new(false) };
        }

        extern "C" fn fail_allocation(context: *mut c_void, size: usize) -> *mut c_void {
            if FAIL_NEXT.take() {
                return std::ptr::null_mut();
            }

            original_malloc(context, size)
        }

        with_allocator(
            concat!(module_path!(), "::propagate_integer_allocation_failure"),
            fail_allocation,
            |py| {
                FAIL_NEXT.set(true);
                let error = int_from_u128(py, &u128::MAX).unwrap_err();
                assert!(error.is_instance_of::<PyMemoryError>(py));
                assert!(!PyErr::occurred(py));
                assert!(!FAIL_NEXT.take());

                let result = int_from_u128(py, &u128::MAX).unwrap();
                assert_eq!(result.extract::<u128>().unwrap(), u128::MAX);
            },
        );
    }
}
