//! Reuse the input snapshot as the result list.

use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyList};

pub(super) fn map_batch_results<'py>(
    items: &Bound<'py, PyList>,
    mut operation: impl FnMut(&Bound<'py, PyAny>) -> PyResult<Bound<'py, PyBytes>>,
) -> PyResult<Bound<'py, PyList>> {
    let py = items.py();
    let result: Bound<'py, PyList> = unsafe {
        // CPython 3.12 and later schedule GC instead of running it during
        // allocation. The list copy retains all inputs before any callback.
        let list = ffi::PyList_GetSlice(items.as_ptr(), 0, isize::MAX);
        let result = Bound::from_owned_ptr_or_err(py, list)?.cast_into_unchecked();
        // Keep the private staging list out of GC introspection while
        // callbacks can run. Its strong reference keeps all its slots live.
        ffi::PyObject_GC_UnTrack(result.as_ptr().cast());
        result
    };
    let tracking = RestoreListTracking(&result);
    let list = result.as_ptr();
    for index in 0..result.len() as isize {
        // SAFETY: The private list is fully initialized. Its slot owns the
        // input until the new result replaces it.
        unsafe {
            let input = ffi::PyList_GET_ITEM(list, index);
            let encoded = operation(Bound::ref_from_ptr(py, &input))?;
            ffi::PyList_SET_ITEM(list, index, encoded.into_ptr());
            ffi::Py_DECREF(input);
        }
    }

    drop(tracking);
    Ok(result)
}

struct RestoreListTracking<'a, 'py>(&'a Bound<'py, PyList>);

impl Drop for RestoreListTracking<'_, '_> {
    fn drop(&mut self) {
        // SAFETY: Restore tracking on our initialized list, including on error.
        unsafe { ffi::PyObject_GC_Track(self.0.as_ptr().cast()) };
    }
}
