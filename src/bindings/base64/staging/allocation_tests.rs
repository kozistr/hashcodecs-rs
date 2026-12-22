use std::cell::Cell;
use std::ffi::c_void;
use std::ptr;

use pyo3::exceptions::PyMemoryError;
use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::types::PyByteArray;

use crate::base64::{Base64Error, DecodeAlphabet};
use crate::bindings::base64::{encode::b64encode, strict::decode_strict};
use crate::bindings::buffer::BytesLike;
use crate::bindings::schema::{Argument, DefaultValue};
use crate::bindings::test_allocator::{original_malloc, with_allocator};

enum AllocationAction {
    Fail,
    Resize(*mut ffi::PyObject, ffi::Py_ssize_t),
}

thread_local! {
    static NEXT_ALLOCATION: Cell<Option<AllocationAction>> = const { Cell::new(None) };
}

extern "C" fn intercept_allocation(context: *mut c_void, size: usize) -> *mut c_void {
    // Disarm the hook before calling Python so nested allocations use the original allocator.
    match NEXT_ALLOCATION.take() {
        Some(AllocationAction::Fail) => return ptr::null_mut(),
        Some(AllocationAction::Resize(source, length))
            if unsafe { ffi::PyByteArray_Resize(source, length) } != 0 =>
        {
            std::process::abort();
        }
        _ => {}
    }
    original_malloc(context, size)
}

#[test]
fn bytearray_boundaries() {
    let test_name = concat!(module_path!(), "::bytearray_boundaries");
    with_allocator(test_name, intercept_allocation, |py| {
        let padded = Argument::new(ptr::null_mut(), DefaultValue::Bool(true));
        let wrapcol = Argument::new(ptr::null_mut(), DefaultValue::I128(0));
        let source = PyByteArray::new(py, b"abcd");
        NEXT_ALLOCATION.set(Some(AllocationAction::Fail));
        let error = b64encode(py, source.as_any(), None, padded, wrapcol).unwrap_err();
        assert!(error.is_instance_of::<PyMemoryError>(py));

        NEXT_ALLOCATION.set(Some(AllocationAction::Resize(source.as_ptr(), 3)));
        let encoded = b64encode(py, source.as_any(), None, padded, wrapcol).unwrap();
        assert_eq!(encoded.as_bytes(), b"YWJj");

        for bytes in [b"YWJj".to_vec(), b"YWJj".repeat(128)] {
            let source = PyByteArray::new(py, &bytes);
            let input = BytesLike::ByteArray(&source);
            NEXT_ALLOCATION.set(Some(AllocationAction::Fail));
            let error = decode_strict(py, &input, DecodeAlphabet::Standard).unwrap_err();
            assert!(error.is_instance_of::<PyMemoryError>(py));
        }

        let source = PyByteArray::new(py, &b"YWJj".repeat(128));
        let input = BytesLike::ByteArray(&source);
        NEXT_ALLOCATION.set(Some(AllocationAction::Resize(source.as_ptr(), 508)));
        let decoded = decode_strict(py, &input, DecodeAlphabet::Standard).unwrap();
        assert_eq!(decoded.unwrap_err(), Base64Error::InvalidInput);
        assert_eq!(source.len(), 508);
        assert!(NEXT_ALLOCATION.take().is_none());
    });
}
