use std::cell::Cell;
use std::ffi::c_void;
use std::process::Command;
use std::ptr;
use std::sync::OnceLock;

use pyo3::exceptions::PyMemoryError;
use pyo3::ffi;
use pyo3::ffi::PyMemAllocatorDomain::PYMEM_DOMAIN_OBJ;
use pyo3::prelude::*;
use pyo3::types::PyByteArray;

use crate::base64::{Base64Error, DecodeAlphabet};
use crate::bindings::base64::{encode::b64encode, strict::decode_strict};
use crate::bindings::buffer::BytesLike;
use crate::bindings::schema::{Argument, DefaultValue};

enum AllocationAction {
    Fail,
    Resize(*mut ffi::PyObject, ffi::Py_ssize_t),
}

type Malloc = extern "C" fn(*mut c_void, usize) -> *mut c_void;
static ORIGINAL_MALLOC: OnceLock<Malloc> = OnceLock::new();
thread_local! {
    static NEXT_ALLOCATION: Cell<Option<AllocationAction>> = const { Cell::new(None) };
}

extern "C" fn intercept_allocation(context: *mut c_void, size: usize) -> *mut c_void {
    // Disarm the hook before calling Python so nested allocations use the original allocator.
    match NEXT_ALLOCATION.take() {
        Some(AllocationAction::Fail) => return ptr::null_mut(),
        Some(AllocationAction::Resize(source, length)) => {
            // SAFETY: The attached test thread owns the live bytearray and has
            // released the input lock before allocating the output.
            if unsafe { ffi::PyByteArray_Resize(source, length) } != 0 {
                std::process::abort();
            }
        }
        None => {}
    }
    ORIGINAL_MALLOC.get().unwrap()(context, size)
}

#[test]
fn bytearray_allocation_boundaries() {
    const CHILD: &str = "HASHCODECS_BYTEARRAY_ALLOCATION_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let (_, module) = module_path!().split_once("::").unwrap();
        let test = format!("{module}::bytearray_allocation_boundaries");
        // The allocator is process-wide. Run the hook with no other Python tests.
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &test, "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    Python::initialize();
    Python::attach(|py| {
        let mut original = unsafe {
            let mut allocator = std::mem::MaybeUninit::uninit();
            ffi::PyMem_GetAllocator(PYMEM_DOMAIN_OBJ, allocator.as_mut_ptr());
            allocator.assume_init()
        };
        ORIGINAL_MALLOC.set(original.malloc.unwrap()).unwrap();
        let mut wrapped = ffi::PyMemAllocatorEx {
            malloc: Some(intercept_allocation),
            ..original
        };
        // SAFETY: Only malloc is wrapped, all calls delegate with the original
        // context, and the one-shot action is isolated to the test thread.
        unsafe { ffi::PyMem_SetAllocator(PYMEM_DOMAIN_OBJ, &mut wrapped) };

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

        // SAFETY: Restore the allocator while this is still the only Python thread.
        unsafe { ffi::PyMem_SetAllocator(PYMEM_DOMAIN_OBJ, &mut original) };
    });
}
