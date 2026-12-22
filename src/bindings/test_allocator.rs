use std::ffi::c_void;
use std::process::Command;
use std::sync::OnceLock;

use pyo3::ffi;
use pyo3::ffi::PyMemAllocatorDomain::PYMEM_DOMAIN_OBJ;
use pyo3::prelude::*;

type Malloc = extern "C" fn(*mut c_void, usize) -> *mut c_void;
static ORIGINAL_MALLOC: OnceLock<Malloc> = OnceLock::new();

pub(super) fn original_malloc(context: *mut c_void, size: usize) -> *mut c_void {
    ORIGINAL_MALLOC.get().unwrap()(context, size)
}

pub(super) fn with_allocator(
    test_name: &str,
    intercept: Malloc,
    operation: impl FnOnce(Python<'_>),
) {
    const CHILD: &str = "HASHCODECS_ALLOCATOR_TEST_CHILD";
    let (_, test_name) = test_name.split_once("::").unwrap();

    if std::env::var(CHILD).ok().as_deref() != Some(test_name) {
        // The allocator is process-wide. Run the hook with no other Python tests.
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test_name, "--nocapture"])
            .env(CHILD, test_name)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && stdout.contains("running 1 test"),
            "{stdout}\n{stderr}"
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
            malloc: Some(intercept),
            ..original
        };
        unsafe { ffi::PyMem_SetAllocator(PYMEM_DOMAIN_OBJ, &mut wrapped) };

        operation(py);

        unsafe { ffi::PyMem_SetAllocator(PYMEM_DOMAIN_OBJ, &mut original) };
    });
}
