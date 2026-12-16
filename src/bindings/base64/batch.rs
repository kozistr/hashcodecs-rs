//! Batch entry points, retained inputs, and cross-item alias snapshots.

use std::collections::HashSet;
use std::sync::OnceLock;

use pyo3::PyTypeInfo;
use pyo3::exceptions::{PyMemoryError, PyTypeError, PyValueError};
use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::sync::critical_section::with_critical_section;
use pyo3::types::{PyAny, PyByteArray, PyBytes, PyInt, PyList, PyMemoryView, PyString};

#[cfg(all(Py_3_12, not(any(Py_GIL_DISABLED, PyPy, GraalPy))))]
use super::batch_result::BatchResult;
use super::decode::BatchDecode;
#[cfg(not(Py_GIL_DISABLED))]
use super::encode::encode_small_padded;
use super::encode::{PreparedEncoder, encode_into, encode_with_prepared};
use super::policy::{DecodePolicy, PreparedDecoder};
use super::staging::output_too_small;
#[cfg(not(Py_GIL_DISABLED))]
use super::staging::pybytes_with_len;
#[cfg(all(Py_3_12, not(any(Py_GIL_DISABLED, PyPy, GraalPy))))]
use crate::bindings::buffer::CompactMemoryViews;
use crate::bindings::buffer::{
    BufferRange, BytesLike, ascii_or_bytes, ascii_or_bytes_owned, contiguous_bytes_like,
    contiguous_bytes_like_owned, with_bytearray,
};
use crate::bindings::compatibility::parse_altchars;
#[cfg(not(Py_GIL_DISABLED))]
use crate::bindings::objects::list_items_and_all;
use crate::bindings::objects::{batch_results, bytearray_size, list_from_fn, list_items};

const BATCH_TOO_LARGE: &str = "Base64 batch is too large";
const LINEAR_OUTPUT_IDENTITIES_MAX: usize = 32;

struct BatchOutputs<'py> {
    outputs: Vec<Bound<'py, PyByteArray>>,
    identities: Option<HashSet<*mut ffi::PyObject>>,
    ranges: OnceLock<Vec<BufferRange>>,
}

impl<'py> BatchOutputs<'py> {
    fn try_new(length: usize) -> PyResult<Self> {
        let mut identities = (length > LINEAR_OUTPUT_IDENTITIES_MAX).then(HashSet::new);

        if let Some(identities) = &mut identities {
            identities
                .try_reserve(length)
                .map_err(|_| PyMemoryError::new_err(BATCH_TOO_LARGE))?;
        }

        Ok(Self {
            outputs: batch_results(length, BATCH_TOO_LARGE)?,
            identities,
            ranges: OnceLock::new(),
        })
    }

    fn get(&self, index: usize) -> &Bound<'py, PyByteArray> {
        &self.outputs[index]
    }

    fn contains_identity(&self, identity: *mut ffi::PyObject) -> bool {
        self.identities.as_ref().map_or_else(
            || {
                self.outputs
                    .iter()
                    .any(|output| output.as_ptr() == identity)
            },
            |identities| identities.contains(&identity),
        )
    }

    fn ranges(&self) -> PyResult<&[BufferRange]> {
        if let Some(ranges) = self.ranges.get() {
            return Ok(ranges);
        }

        let mut ranges = batch_results(self.outputs.len(), BATCH_TOO_LARGE)?;
        ranges.extend(self.outputs.iter().filter_map(BufferRange::for_bytearray));
        ranges.sort_unstable_by_key(|range| range.start());
        let _ = self.ranges.set(ranges);
        Ok(self
            .ranges
            .get()
            .expect("Base64 output ranges were initialized"))
    }

    fn snapshot_alias(&self, input: &BytesLike<'py, 'py>) -> PyResult<Option<Vec<u8>>> {
        if input
            .bytearray_identity()
            .is_some_and(|identity| self.contains_identity(identity))
        {
            return input.snapshot_if(true);
        }

        let Some(input_range) = input.buffer_range() else {
            return Ok(None);
        };

        let ranges = self.ranges()?;
        let index = ranges.partition_point(|output| output.start() < input_range.end());
        let aliases_output = index != 0 && ranges[index - 1].overlaps(input_range);

        input.snapshot_if(aliases_output)
    }
}

fn batch_outputs<'py>(
    items_length: usize,
    outputs: &Bound<'py, PyList>,
) -> PyResult<BatchOutputs<'py>> {
    with_critical_section(outputs, || {
        if outputs.len() != items_length {
            return Err(PyValueError::new_err(
                "items and outputs must have the same length",
            ));
        }

        let mut batch = BatchOutputs::try_new(items_length)?;

        for index in 0..items_length {
            // The critical section preserves the checked length and keeps each item alive until retained.
            let output = unsafe { outputs.get_item_unchecked(index) }
                .cast_into::<PyByteArray>()
                .map_err(|_| {
                    PyTypeError::new_err(format!("outputs[{index}] must be a bytearray"))
                })?;
            let duplicate = batch.identities.as_mut().map_or_else(
                || {
                    batch
                        .outputs
                        .iter()
                        .any(|retained| retained.as_ptr() == output.as_ptr())
                },
                |identities| !identities.insert(output.as_ptr()),
            );

            if duplicate {
                return Err(PyValueError::new_err(
                    "outputs must contain distinct bytearrays",
                ));
            }

            batch.outputs.push(output);
        }

        Ok(batch)
    })
}

#[derive(Clone, Copy)]
enum BatchCodec<'codec> {
    Encode(&'codec PreparedEncoder),
    Decode(&'codec PreparedDecoder),
}

impl BatchCodec<'_> {
    #[inline]
    fn parse<'a, 'py>(self, input: &'a Bound<'py, PyAny>) -> PyResult<BytesLike<'a, 'py>> {
        match self {
            Self::Encode(_) => contiguous_bytes_like(input, "s"),
            Self::Decode(_) => ascii_or_bytes(input.py(), input, "s"),
        }
    }

    fn parse_owned<'py>(self, input: &Bound<'py, PyAny>) -> PyResult<BytesLike<'py, 'py>> {
        match self {
            Self::Encode(_) => contiguous_bytes_like_owned(input, "s"),
            Self::Decode(_) => ascii_or_bytes_owned(input, "s"),
        }
    }

    fn check_output<'py>(
        self,
        item: &Bound<'py, PyAny>,
        prepared: Option<&PreparedBatchItem<'py>>,
        output: &Bound<'py, PyByteArray>,
        state: &mut BatchDecode<'py>,
    ) -> Result<(), PreflightError> {
        let parsed;
        let input = if let Some(prepared) = prepared {
            prepared
                .input
                .as_ref()
                .expect("prepared inputs precede the first error")
        } else {
            parsed = self.parse(item).map_err(PreflightError::BeforeWrite)?;
            &parsed
        };

        let required = match self {
            Self::Encode(encoder) => encoder.output_len(input.len()),
            Self::Decode(decoder) => {
                let (required, warning) = decoder
                    .batch_decoded_len(output.py(), input, state)
                    .map_err(PreflightError::Replay)?;
                decoder
                    .warn_batch(output.py(), warning, state)
                    .map_err(PreflightError::BeforeWrite)?;
                required
            }
        };
        let provided = with_bytearray(output, || unsafe { bytearray_size(output.as_ptr()) });

        if required > provided {
            return Err(PreflightError::Capacity { required, provided });
        }

        Ok(())
    }

    #[inline]
    fn write<'py>(
        self,
        input: &BytesLike<'_, 'py>,
        output: &Bound<'py, PyByteArray>,
        state: Option<&BatchDecode<'py>>,
    ) -> PyResult<usize> {
        match self {
            Self::Encode(encoder) => encode_into(input, output, encoder),
            Self::Decode(decoder) => decoder.decode_into(input, output, state),
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum SnapshotPolicy {
    AliasesOnly,
    ReleaseBeforeWrite,
}

struct PreparedBatchItem<'py> {
    index: usize,
    input: PyResult<BytesLike<'py, 'py>>,
    policy: SnapshotPolicy,
}

enum PreflightError {
    Capacity { required: usize, provided: usize },
    Replay(PyErr),
    BeforeWrite(PyErr),
}

struct PreparedBatch<'py> {
    items: Vec<PreparedBatchItem<'py>>,
    decoded: Vec<(usize, BatchDecode<'py>)>,
    preflight_error: Option<(usize, PreflightError)>,
}

fn stage_snapshots<'py>(
    prepared: &mut [PreparedBatchItem<'py>],
    mut snapshot: impl FnMut(&BytesLike<'py, 'py>, SnapshotPolicy) -> PyResult<Option<Vec<u8>>>,
) -> PyResult<()> {
    let mut candidates = prepared.iter().map(|item| match &item.input {
        Ok(input) => snapshot(input, item.policy),
        Err(_) => Ok(None),
    });
    let Some((start, first)) = candidates
        .by_ref()
        .enumerate()
        .find(|(_, candidate)| !matches!(candidate, Ok(None)))
    else {
        return Ok(());
    };
    let first = first?;
    let mut snapshots = batch_results(prepared.len() - start, BATCH_TOO_LARGE)?;
    snapshots.push(first);

    for candidate in candidates {
        snapshots.push(candidate?);
    }

    for (item, snapshot) in prepared[start..].iter_mut().zip(snapshots) {
        if let (Ok(input), Some(snapshot)) = (&mut item.input, snapshot) {
            *input = BytesLike::OwnedVec(snapshot);
        }
    }

    Ok(())
}

#[cfg(Py_GIL_DISABLED)]
fn release_batch_exports(_py: Python<'_>, prepared: &mut [PreparedBatchItem<'_>]) -> PyResult<()> {
    stage_snapshots(prepared, |input, policy| {
        // A temporary memoryview returned by a string subclass is not retained by the items list.
        input.snapshot_if(
            input.needs_snapshot_before_write(policy == SnapshotPolicy::ReleaseBeforeWrite),
        )
    })
}

#[cfg(not(Py_GIL_DISABLED))]
fn release_batch_exports<'py>(
    py: Python<'py>,
    prepared: &mut [PreparedBatchItem<'py>],
) -> PyResult<()> {
    let needs_snapshot = |input: &BytesLike<'_, '_>, policy| {
        input.needs_snapshot_before_write(policy == SnapshotPolicy::ReleaseBeforeWrite)
    };
    let mut snapshots = prepared.iter().filter_map(|item| {
        item.input
            .as_ref()
            .ok()
            .filter(|input| needs_snapshot(input, item.policy))
    });
    let Some(first) = snapshots.next() else {
        return Ok(());
    };
    let total = snapshots.clone().fold(first.len(), |total, input| {
        total.saturating_add(input.len())
    });

    // SAFETY: Live exports fix the source lengths. The destination is fresh, and
    // the GIL protects the sources through allocation and copying without callbacks.
    // pybytes_with_len rejects a saturated length before invoking the copy.
    let allocated = unsafe {
        pybytes_with_len(py, total, |mut destination| {
            for input in std::iter::once(first).chain(snapshots) {
                input.with_bytes(|input| {
                    std::ptr::copy_nonoverlapping(input.as_ptr(), destination, input.len());
                    destination = destination.add(input.len());
                });
            }
        })
    };

    allocated.map(|(owner, ())| {
        // A release hook can mutate other inputs, so release only after every copy.
        let mut offset = 0;
        for item in prepared {
            if let Ok(input) = &mut item.input
                && needs_snapshot(input, item.policy)
            {
                let len = input.len();
                *input = BytesLike::OwnedBytesSlice {
                    owner: owner.clone(),
                    offset,
                    len,
                };
                offset += len;
            }
        }
    })
}

/// Stabilize inputs whose release or destination writes can invalidate them.
/// Exact immutable values and independent bytearrays remain on the single-pass path.
/// The function handles these inputs:
///
/// * aliased bytearrays
/// * exact memoryviews that overlap any destination
/// * string subclasses and custom buffer exporters with reentrant release hooks
fn prepare_batch_inputs<'py>(
    py: Python<'py>,
    items: &[Bound<'py, PyAny>],
    outputs: &BatchOutputs<'py>,
    codec: BatchCodec<'_>,
) -> PyResult<PreparedBatch<'py>> {
    let snapshot_policy = |item: &Bound<'py, PyAny>| {
        if PyBytes::is_exact_type_of(item) {
            return None;
        }

        if matches!(codec, BatchCodec::Decode(_)) && item.is_instance_of::<PyString>() {
            return (!PyString::is_exact_type_of(item))
                .then_some(SnapshotPolicy::ReleaseBeforeWrite);
        }

        if PyByteArray::is_exact_type_of(item) {
            return outputs
                .contains_identity(item.as_ptr())
                .then_some(SnapshotPolicy::AliasesOnly);
        }

        if PyMemoryView::is_exact_type_of(item) {
            return Some(SnapshotPolicy::AliasesOnly);
        }

        Some(SnapshotPolicy::ReleaseBeforeWrite)
    };

    let prepared_count = if items.iter().all(PyMemoryView::is_exact_type_of) {
        items.len()
    } else {
        items
            .iter()
            .filter(|item| snapshot_policy(item).is_some())
            .count()
    };
    if prepared_count == 0 {
        return Ok(PreparedBatch {
            items: Vec::new(),
            decoded: Vec::new(),
            preflight_error: None,
        });
    }

    // Acquiring a buffer or encoding a string subclass can run arbitrary
    // Python. Keep every acquired value alive until every exporter has run,
    // then stabilize those uncommon inputs before any destination write.
    let mut prepared: Vec<PreparedBatchItem<'py>> = batch_results(prepared_count, BATCH_TOO_LARGE)?;

    let mut preflight_error = None;
    let mut decoded = Vec::new();
    let mut checked_items = 0;
    let mut checked_prepared = 0;

    'prepare: for (index, item) in items.iter().enumerate() {
        let Some(policy) = snapshot_policy(item) else {
            continue;
        };

        if policy == SnapshotPolicy::ReleaseBeforeWrite {
            // Earlier items must pass validation before a later exporter can run.
            // Defer writes until the exports have been stabilized across destinations.
            let mut next_prepared = checked_prepared;

            for (index, item) in (checked_items..index).zip(&items[checked_items..index]) {
                let output = outputs.get(index);
                let prepared_index = prepared
                    .get(next_prepared)
                    .filter(|item| item.index == index)
                    .map(|_| next_prepared);
                next_prepared += usize::from(prepared_index.is_some());

                let mut state = BatchDecode::default();
                let mut result = codec.check_output(
                    item,
                    prepared_index.map(|index| &prepared[index]),
                    output,
                    &mut state,
                );

                if matches!(result, Err(PreflightError::Capacity { .. }))
                    && prepared.iter().any(|item| {
                        item.input
                            .as_ref()
                            .is_ok_and(BytesLike::buffer_release_may_reenter)
                    })
                {
                    // A pending release hook can grow the output or change the input length.
                    release_batch_exports(py, &mut prepared)?;
                    result = codec.check_output(
                        item,
                        prepared_index.map(|index| &prepared[index]),
                        output,
                        &mut state,
                    );
                }

                if state.has_effects() {
                    decoded
                        .try_reserve(1)
                        .map_err(|_| PyMemoryError::new_err(BATCH_TOO_LARGE))?;
                    decoded.push((index, state));
                }

                if let Err(error) = result {
                    preflight_error = Some((index, error));
                    break 'prepare;
                }
            }

            checked_items = index;
            checked_prepared = prepared.len();
        }

        let input = codec.parse_owned(item);
        let failed = input.is_err();
        prepared
            .try_reserve(1)
            .map_err(|_| PyMemoryError::new_err(BATCH_TOO_LARGE))?;
        prepared.push(PreparedBatchItem {
            index,
            input,
            policy,
        });

        if failed {
            break;
        }
    }

    // Release custom exporters before capturing output addresses. Their release
    // hooks can resize a destination. Exact memoryviews remain owned by items.
    release_batch_exports(py, &mut prepared)?;

    // Capture destination ranges after every reentrant release, then stage all
    // alias snapshots before dropping any remaining buffer export.
    stage_snapshots(&mut prepared, |input, _| outputs.snapshot_alias(input))?;
    Ok(PreparedBatch {
        items: prepared,
        decoded,
        preflight_error,
    })
}

#[inline]
fn write_batch<'py>(
    py: Python<'py>,
    items: &[Bound<'py, PyAny>],
    outputs: &BatchOutputs<'py>,
    codec: BatchCodec<'_>,
) -> PyResult<Bound<'py, PyList>> {
    #[cfg(all(Py_3_12, not(any(Py_GIL_DISABLED, PyPy, GraalPy))))]
    if let Some(mut inputs) = CompactMemoryViews::try_acquire(items) {
        let prefix = inputs.len();
        let mut remaining = if prefix == items.len() {
            Vec::new()
        } else {
            // Every input is an exact memoryview. The general path can
            // prepare the suffix without replaying any Python callbacks.
            let remaining = prepare_batch_inputs(py, &items[prefix..], outputs, codec)?;
            debug_assert!(remaining.decoded.is_empty() && remaining.preflight_error.is_none());
            remaining.items
        }
        .into_iter();
        let mut snapshots = inputs
            .snapshot_aliases(|input| outputs.snapshot_alias(input))?
            .into_iter();
        return list_from_fn(py, items.len(), |index| {
            let input = if index < prefix {
                match inputs.next() {
                    Some(buffer) => BytesLike::Buffer(buffer),
                    None => {
                        let (snapshotted, bytes) =
                            snapshots.next().expect("released exports have snapshots");
                        debug_assert_eq!(index, snapshotted);
                        BytesLike::OwnedVec(bytes)
                    }
                }
            } else {
                remaining
                    .next()
                    .expect("every remaining view is prepared")
                    .input?
            };
            codec
                .write(&input, outputs.get(index), None)
                .map(|written| PyInt::new(py, written))
        });
    }

    let PreparedBatch {
        items: prepared,
        decoded,
        mut preflight_error,
    } = prepare_batch_inputs(py, items, outputs, codec)?;
    let mut prepared = prepared.into_iter().peekable();
    let mut write = |index, state: Option<&BatchDecode<'py>>| {
        let output = outputs.get(index);
        let written = match prepared.next_if(|item| item.index == index) {
            Some(item) => codec.write(&item.input?, output, state),
            None => codec.write(&codec.parse(&items[index])?, output, state),
        }?;
        Ok(PyInt::new(py, written))
    };

    if decoded.is_empty() && preflight_error.is_none() {
        return list_from_fn(py, items.len(), |index| write(index, None));
    }

    let mut decoded = decoded.iter().peekable();

    list_from_fn(py, items.len(), |index| {
        let state = decoded
            .next_if(|(item, _)| *item == index)
            .map(|(_, state)| state);
        let failure = preflight_error.take_if(|(item, _)| *item == index);
        let error = match failure {
            Some((_, PreflightError::Capacity { required, provided })) => {
                return Err(output_too_small(required, provided));
            }
            Some((_, PreflightError::BeforeWrite(error))) => return Err(error),
            Some((_, PreflightError::Replay(error))) => Some(error),
            None => None,
        };
        let written = write(index, state)?;

        if let Some(error) = error {
            // An earlier release hook can repair input or grow a destination after validation.
            return Err(error);
        }

        Ok(written)
    })
}

#[cfg(not(Py_GIL_DISABLED))]
const EXACT_BYTES_BATCH_MAX: usize = 256;

/// Encode each bytes-like item and return the results in input order.
///
/// ``items`` must be a list. ``altchars`` applies to every item.
/// The function stops at the first error and discards the partial result list.
/// The function uses one thread. It releases the GIL for each immutable item of at least 256 KiB.
/// It retains the GIL for smaller or mutable items. Do not change ``items`` during the call.
pub(super) fn b64encode_batch<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    altchars: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyList>> {
    let altchars = parse_altchars(py, altchars, false)?;
    b64encode_batch_parsed(py, items, altchars)
}

#[cfg(all(Py_3_12, not(any(Py_GIL_DISABLED, PyPy, GraalPy))))]
pub(super) fn b64encode_batch_parsed<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    altchars: Option<[u8; 2]>,
) -> PyResult<Bound<'py, PyList>> {
    let result = BatchResult::new(items)?;
    let encoder = PreparedEncoder::new(altchars, true, None);
    result.map(|item| {
        if PyBytes::is_exact_type_of(item) {
            let bytes = unsafe { item.cast_unchecked::<PyBytes>() }.as_bytes();
            if bytes.len() <= EXACT_BYTES_BATCH_MAX {
                return encode_small_padded(py, bytes, &encoder);
            }
        }

        let input = crate::bindings::buffer::binascii_contiguous_bytes_like(item)?;
        encode_with_prepared(py, &input, &encoder)
    })
}

#[cfg(any(not(Py_3_12), Py_GIL_DISABLED, PyPy, GraalPy))]
pub(super) fn b64encode_batch_parsed<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    altchars: Option<[u8; 2]>,
) -> PyResult<Bound<'py, PyList>> {
    #[cfg(not(Py_GIL_DISABLED))]
    let (items, exact_bytes_fast_path) = unsafe {
        list_items_and_all(items, |item| {
            // Only the length is needed while retaining the list; avoid acquiring
            // the bytes pointer through the C API for every tiny item.
            ffi::PyBytes_CheckExact(item.as_ptr()) != 0
                && ffi::Py_SIZE(item.as_ptr()) as usize <= EXACT_BYTES_BATCH_MAX
        })?
    };
    #[cfg(Py_GIL_DISABLED)]
    let items = list_items(items)?;

    let encoder = PreparedEncoder::new(altchars, true, None);

    #[cfg(not(Py_GIL_DISABLED))]
    if exact_bytes_fast_path {
        // Validation retains every input before allocating the output list.
        // Creating a GC-tracked Python object can run finalizers which mutate
        // the original list.
        return list_from_fn(py, items.len(), |index| {
            let input = BytesLike::Bytes(unsafe { items[index].cast_unchecked::<PyBytes>() });
            unsafe { input.with_bytes(|input| encode_small_padded(py, input, &encoder)) }
        });
    }

    let length = items.len();
    let mut items = items.into_iter();
    list_from_fn(py, length, |_| {
        let item = items.next().expect("batch item count is exact");
        let input = crate::bindings::buffer::binascii_contiguous_bytes_like(&item)?;
        encode_with_prepared(py, &input, &encoder)
    })
}

/// Encode each item into its matching bytearray and return the byte counts.
///
/// ``items`` and ``outputs`` must be lists of equal length. Each destination must be a different bytearray.
/// Each destination keeps its size. The function changes only the written prefix.
/// The function stops at the first error. It does not restore destinations that it changed.
/// The function retains the GIL because outputs are mutable.
/// It copies all inputs that overlap a destination before it writes to the first destination.
pub(super) fn b64encode_batch_into<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    outputs: &Bound<'py, PyList>,
    altchars: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyList>> {
    let altchars = parse_altchars(py, altchars, false)?;
    b64encode_batch_into_parsed(py, items, outputs, altchars)
}

pub(super) fn b64encode_batch_into_parsed<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    outputs: &Bound<'py, PyList>,
    altchars: Option<[u8; 2]>,
) -> PyResult<Bound<'py, PyList>> {
    let items = list_items(items)?;
    let outputs = batch_outputs(items.len(), outputs)?;

    if items.is_empty() {
        return Ok(PyList::empty(py));
    }

    let encoder = PreparedEncoder::new(altchars, true, None);

    if items.iter().all(PyBytes::is_exact_type_of) {
        return list_from_fn(py, items.len(), |index| {
            // SAFETY: The retained inputs were checked before allocating the result list.
            let input = BytesLike::Bytes(unsafe { items[index].cast_unchecked::<PyBytes>() });
            Ok(PyInt::new(
                py,
                encode_into(&input, outputs.get(index), &encoder)?,
            ))
        });
    }

    write_batch(py, &items, &outputs, BatchCodec::Encode(&encoder))
}

/// Decode each ASCII string or bytes-like item and return the results in input order.
///
/// ``items`` must be a list. ``altchars`` and ``validate`` apply to every item.
/// The function stops at the first error and discards the partial result list.
/// The function uses one thread. It releases the GIL for each immutable item of at least 256 KiB.
/// It retains the GIL for smaller or mutable items. Do not change ``items`` during the call.
pub(super) fn b64decode_batch<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    altchars: Option<&Bound<'py, PyAny>>,
    validate: bool,
) -> PyResult<Bound<'py, PyList>> {
    let altchars = parse_altchars(py, altchars, true)?;
    b64decode_batch_parsed(py, items, altchars, validate)
}

pub(super) fn b64decode_batch_parsed<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    altchars: Option<[u8; 2]>,
    validate: bool,
) -> PyResult<Bound<'py, PyList>> {
    #[cfg(not(Py_GIL_DISABLED))]
    let (items, exact_bytes_fast_path) =
        unsafe { list_items_and_all(items, PyBytes::is_exact_type_of)? };
    #[cfg(Py_GIL_DISABLED)]
    let items = list_items(items)?;
    let length = items.len();

    let decoder = PreparedDecoder::try_new_for_batch(
        py,
        DecodePolicy::new(altchars, Some(validate), true, None, false),
        length,
    )?;

    #[cfg(not(Py_GIL_DISABLED))]
    if exact_bytes_fast_path {
        // Retain the validated inputs through output-list allocation and borrow
        // them throughout decoding, releasing the references after the batch.
        return list_from_fn(py, length, |index| {
            let input = BytesLike::Bytes(unsafe { items[index].cast_unchecked::<PyBytes>() });
            decoder.decode_allocating(py, &input)
        });
    }

    let mut items = items.into_iter();
    list_from_fn(py, length, |_| {
        let item = items.next().expect("batch item count is exact");
        let input = ascii_or_bytes(py, &item, "s")?;
        decoder.decode_allocating(py, &input)
    })
}

/// Decode each item into its matching bytearray and return the byte counts.
///
/// ``items`` and ``outputs`` must be lists of equal length. Each destination must be a different bytearray.
/// Each destination keeps its size. The function changes only the written prefix.
/// The function stops at the first error. It does not restore destinations that it changed.
/// It can change part of the failing destination. The function retains the GIL because outputs are mutable.
/// It copies all inputs that overlap a destination before it writes to the first destination.
pub(super) fn b64decode_batch_into<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    outputs: &Bound<'py, PyList>,
    altchars: Option<&Bound<'py, PyAny>>,
    validate: bool,
) -> PyResult<Bound<'py, PyList>> {
    let altchars = parse_altchars(py, altchars, true)?;
    b64decode_batch_into_parsed(py, items, outputs, altchars, validate)
}

pub(super) fn b64decode_batch_into_parsed<'py>(
    py: Python<'py>,
    items: &Bound<'py, PyList>,
    outputs: &Bound<'py, PyList>,
    altchars: Option<[u8; 2]>,
    validate: bool,
) -> PyResult<Bound<'py, PyList>> {
    let items = list_items(items)?;
    let outputs = batch_outputs(items.len(), outputs)?;
    let decoder = PreparedDecoder::try_new_for_batch(
        py,
        DecodePolicy::new(altchars, Some(validate), true, None, false),
        items.len(),
    )?;

    if items.iter().all(PyBytes::is_exact_type_of) {
        return list_from_fn(py, items.len(), |index| {
            // SAFETY: The retained inputs were checked before allocating the result list.
            let input = BytesLike::Bytes(unsafe { items[index].cast_unchecked::<PyBytes>() });
            Ok(PyInt::new(
                py,
                decoder.decode_into(&input, outputs.get(index), None)?,
            ))
        });
    }

    write_batch(py, &items, &outputs, BatchCodec::Decode(&decoder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_oversized_destinations() {
        Python::initialize();
        Python::attach(|py| {
            assert!(
                BatchOutputs::try_new(usize::MAX)
                    .is_err_and(|error| error.is_instance_of::<PyMemoryError>(py))
            );
        });
    }
}
