//! Reuse the input snapshot as the result list.

use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyList};

pub(super) struct BatchResult<'py>(Bound<'py, PyList>);

impl<'py> BatchResult<'py> {
    pub(super) fn new(items: &Bound<'py, PyList>) -> PyResult<Self> {
        let list = unsafe {
            // CPython 3.12 and later schedule GC instead of running it during
            // allocation. The list copy retains all inputs before any callback.
            let list = ffi::PyList_GetSlice(items.as_ptr(), 0, isize::MAX);
            let list = Bound::from_owned_ptr_or_err(items.py(), list)?.cast_into_unchecked();
            // Keep the private staging list out of GC introspection while
            // callbacks can run. Its strong reference keeps all its slots live.
            ffi::PyObject_GC_UnTrack(list.as_ptr().cast());
            list
        };
        Ok(Self(list))
    }

    pub(super) fn map(
        self,
        mut operation: impl FnMut(&Bound<'py, PyAny>) -> PyResult<Bound<'py, PyBytes>>,
    ) -> PyResult<Bound<'py, PyList>> {
        let list = self.0.as_ptr();
        for index in 0..self.0.len() as isize {
            // SAFETY: The private list is fully initialized. Its slot owns the
            // input until the new result replaces it.
            unsafe {
                let input = ffi::PyList_GET_ITEM(list, index);
                let result = operation(Bound::ref_from_ptr(self.0.py(), &input))?;
                ffi::PyList_SET_ITEM(list, index, result.into_ptr());
                ffi::Py_DECREF(input);
            }
        }

        Ok(self.0.clone())
    }
}

impl Drop for BatchResult<'_> {
    fn drop(&mut self) {
        // SAFETY: Restore tracking on our initialized list, including on error.
        unsafe { ffi::PyObject_GC_Track(self.0.as_ptr().cast()) };
    }
}
