#[cfg(feature = "python")]
use pyo3::prelude::*;
#[cfg(feature = "python")]
use pyo3::types::PyModule;

#[cfg(feature = "python")]
use self::murmur3::{PyMurmur3X64Hasher128, PyMurmur3X86Hasher32, PyMurmur3X86Hasher128};

#[cfg(feature = "python")]
mod arguments;
#[cfg(feature = "python")]
mod base64;
#[cfg(feature = "python")]
mod buffer;
#[cfg(feature = "python")]
mod compatibility;
#[cfg(feature = "jvm")]
mod jvm;
#[cfg(feature = "python")]
mod murmur3;
#[cfg(feature = "python")]
mod objects;
#[cfg(feature = "python")]
mod runtime;
#[cfg(feature = "python")]
mod schema;
#[cfg(feature = "python")]
#[cfg(all(test, Py_GIL_DISABLED, not(any(Py_LIMITED_API, PyPy, GraalPy))))]
mod test_allocator;
#[cfg(feature = "python")]
mod xxhash;

#[cfg(feature = "python")]
#[pymodule(name = "_hashcodecs")]
fn python_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    base64::add_to_module(module)?;
    murmur3::add_to_module(module)?;
    module.add_class::<PyMurmur3X86Hasher32>()?;
    module.add_class::<PyMurmur3X86Hasher128>()?;
    module.add_class::<PyMurmur3X64Hasher128>()?;
    xxhash::add_to_module(module)?;
    Ok(())
}
