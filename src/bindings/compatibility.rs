//! CPython version rules and compatible argument validation.

use super::buffer::{ascii_or_bytes, contiguous_bytes_like};
use pyo3::exceptions::{PyAssertionError, PyValueError};
use pyo3::prelude::*;
#[cfg(Py_GIL_DISABLED)]
use pyo3::types::PyByteArray;
use pyo3::types::PyBytes;
use std::sync::OnceLock;

static PYTHON_VERSION: OnceLock<(u8, u8, u8)> = OnceLock::new();
const FULL_CPYTHON_API: bool = !cfg!(any(Py_LIMITED_API, PyPy, GraalPy, RustPython));

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct PythonSemantics {
    pub(super) continues_after_padding: bool,
}

impl PythonSemantics {
    fn from_version(version: (u8, u8, u8)) -> Self {
        let continues_after_padding = match version {
            (3, 13, patch) => patch >= 13,
            (3, 14, patch) => patch >= 4,
            (major, minor, _) => (major, minor) >= (3, 15),
        };

        Self {
            continues_after_padding,
        }
    }
}

#[inline]
pub(super) fn python_at_least(py: Python<'_>, version: (u8, u8)) -> bool {
    // Full CPython wheels target a single minor version.
    if FULL_CPYTHON_API {
        match version {
            (3, 11) => return cfg!(Py_3_11),
            (3, 15) => return cfg!(Py_3_15),
            _ => {}
        }
    }

    let (major, minor, _) = python_version(py);
    (major, minor) >= version
}

#[inline]
pub(super) fn python_semantics(py: Python<'_>) -> PythonSemantics {
    // Padding continuation depends on the patch version only in 3.13 and 3.14.
    if FULL_CPYTHON_API && cfg!(Py_3_15) {
        return PythonSemantics {
            continues_after_padding: true,
        };
    }

    if FULL_CPYTHON_API && !cfg!(Py_3_13) {
        return PythonSemantics {
            continues_after_padding: false,
        };
    }

    PythonSemantics::from_version(python_version(py))
}

fn python_version(py: Python<'_>) -> (u8, u8, u8) {
    *PYTHON_VERSION.get_or_init(|| {
        let version = py.version_info();
        (version.major, version.minor, version.patch)
    })
}

/// Check for a single reference owned by the calling thread via CPython's full
/// C API. PyO3's free-threaded support starts at 3.14, when this check was added.
#[cfg(Py_GIL_DISABLED)]
#[inline]
pub(super) fn bytearray_has_unique_reference(value: &Bound<'_, PyByteArray>) -> bool {
    #[cfg(not(any(Py_LIMITED_API, PyPy, GraalPy)))]
    {
        unsafe { pyo3::ffi::PyUnstable_Object_IsUniquelyReferenced(value.as_ptr()) != 0 }
    }
    #[cfg(any(Py_LIMITED_API, PyPy, GraalPy))]
    {
        let _ = value;
        false
    }
}

pub(super) fn parse_altchars(
    py: Python<'_>,
    value: Option<&Bound<'_, PyAny>>,
    allow_text: bool,
) -> PyResult<Option<[u8; 2]>> {
    let Some(value) = value else {
        return Ok(None);
    };

    let bytes = if allow_text {
        ascii_or_bytes(value, "altchars")?
    } else {
        contiguous_bytes_like(value, "altchars")?
    };

    #[cfg(Py_GIL_DISABLED)]
    let bytes = bytes.into_stable()?;

    if bytes.len() != 2 {
        if python_at_least(py, (3, 15)) {
            let value = if allow_text {
                unsafe { bytes.with_bytes(|bytes| PyBytes::new(py, bytes).repr()) }?.to_string()
            } else {
                value.repr()?.to_string()
            };

            return Err(PyValueError::new_err(format!("invalid altchars: {value}")));
        }

        return Err(PyAssertionError::new_err(
            "altchars must be a bytes-like object or ASCII string of length 2",
        ));
    }

    let altchars = unsafe { bytes.with_bytes(|bytes| [bytes[0], bytes[1]]) };

    Ok((altchars != *b"+/").then_some(altchars))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_interpreter_version() {
        Python::initialize();
        Python::attach(|py| {
            let version = py.version_info();
            let minor = (version.major, version.minor);

            for threshold in [(3, 10), (3, 11), (3, 13), (3, 15), (3, 16)] {
                assert_eq!(python_at_least(py, threshold), minor >= threshold);
            }

            assert_eq!(
                python_semantics(py),
                PythonSemantics::from_version((version.major, version.minor, version.patch)),
            );
        });
    }

    #[test]
    fn select_padding_continuation() {
        for (version, expected) in [
            ((3, 12, 99), false),
            ((3, 13, 12), false),
            ((3, 13, 13), true),
            ((3, 14, 3), false),
            ((3, 14, 4), true),
            ((3, 15, 0), true),
            ((4, 0, 0), true),
        ] {
            assert_eq!(
                PythonSemantics::from_version(version).continues_after_padding,
                expected,
                "version={version:?}",
            );
        }
    }
}
