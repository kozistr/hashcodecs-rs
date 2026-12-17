use std::ffi::c_void;
use std::mem::{ManuallyDrop, forget};
use std::ptr::NonNull;

use pyo3::PyTypeInfo;
use pyo3::ffi;
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyMemoryView};

use super::{
    BorrowedBuffer, BytesLike, C_CONTIGUOUS, MEMORYVIEW_EXPORT, MEMORYVIEW_OWNER_THRESHOLD,
    acquire_buffer, bytes_data, bytes_size, subslice_offset,
};
use crate::bindings::objects::reserve_batch;

struct CompactViewExport {
    data: NonNull<c_void>,
    len: u32,
    readonly: bool,
    immutable: bool,
}

impl CompactViewExport {
    fn export(&self, exporter: *mut ffi::PyObject) -> ffi::Py_buffer {
        ffi::Py_buffer {
            buf: self.data.as_ptr(),
            obj: exporter,
            len: self.len as ffi::Py_ssize_t,
            itemsize: 1,
            readonly: i32::from(self.readonly),
            ndim: 1,
            ..ffi::Py_buffer::new()
        }
    }

    fn buffer<'py>(&self, item: &Bound<'py, PyAny>) -> BorrowedBuffer<'py> {
        BorrowedBuffer {
            view: self.export(item.as_ptr()),
            metadata: MEMORYVIEW_EXPORT | C_CONTIGUOUS,
            _python: std::marker::PhantomData,
        }
    }
}

pub(in crate::bindings) struct CompactMemoryViews<'a, 'py> {
    items: &'a [Bound<'py, PyAny>],
    views: Vec<Option<CompactViewExport>>,
    consumed: usize,
}

impl<'a, 'py> CompactMemoryViews<'a, 'py> {
    pub(in crate::bindings) fn try_acquire(items: &'a [Bound<'py, PyAny>]) -> Option<Self> {
        if !items.iter().all(PyMemoryView::is_exact_type_of) {
            return None;
        }

        let mut batch = Self {
            items,
            views: Vec::new(),
            consumed: 0,
        };
        batch.views.try_reserve_exact(items.len()).ok()?;
        for item in items {
            if batch.try_push(item).is_none() {
                break;
            }
        }

        (!batch.views.is_empty()).then_some(batch)
    }

    fn try_push(&mut self, item: &Bound<'py, PyAny>) -> Option<()> {
        // The full parser handles unsupported views. CPython 3.12 and later
        // defer GC during allocation of an exception from the simple request.
        let buffer = acquire_buffer(item, item.as_ptr(), ffi::PyBUF_SIMPLE).ok()?;
        let view = &buffer.view;
        let len = u32::try_from(view.len).ok()?;
        if len as usize >= MEMORYVIEW_OWNER_THRESHOLD {
            return None;
        }

        let mut compact = CompactViewExport {
            data: NonNull::new(view.buf)?,
            len,
            readonly: view.readonly != 0,
            immutable: false,
        };
        let expanded = compact.export(item.as_ptr());
        if view.obj != expanded.obj
            || view.itemsize != expanded.itemsize
            || view.readonly != expanded.readonly
            || view.ndim != expanded.ndim
            || view.format != expanded.format
            || view.shape != expanded.shape
            || view.strides != expanded.strides
            || view.suboffsets != expanded.suboffsets
            || view.internal != expanded.internal
        {
            return None;
        }

        if compact.readonly {
            let owner = item.getattr(intern!(item.py(), "obj")).ok()?;
            if PyBytes::is_exact_type_of(&owner) {
                let owner_data = unsafe { bytes_data(owner.as_ptr()) };
                let owner_len = unsafe { bytes_size(owner.as_ptr()) };
                compact.immutable =
                    subslice_offset(owner_data, owner_len, view.buf.cast(), len as usize).is_some();
            }
        }

        self.views.push(Some(compact));
        // The exact memoryview remains exported. The compact record and
        // its retained input can reconstruct every field for release.
        forget(buffer);
        Some(())
    }

    pub(in crate::bindings) fn len(&self) -> usize {
        self.views.len()
    }

    pub(in crate::bindings) fn snapshot_aliases(
        &mut self,
        mut snapshot: impl FnMut(&BytesLike<'_, 'py>) -> PyResult<Option<Vec<u8>>>,
    ) -> PyResult<Vec<(usize, Vec<u8>)>> {
        let mut snapshots = Vec::new();
        for (index, (view, item)) in self.views.iter().zip(self.items).enumerate() {
            let view = view
                .as_ref()
                .expect("all exports are retained before snapshots");
            if !view.immutable {
                // The compact record still owns this export during the check.
                let input = ManuallyDrop::new(BytesLike::Buffer(view.buffer(item)));
                if let Some(copy) = snapshot(&input)? {
                    reserve_batch(&mut snapshots, 1, "Base64 batch is too large")?;
                    snapshots.push((index, copy));
                }
            }
        }

        for &(index, _) in &snapshots {
            let view = self.views[index]
                .take()
                .expect("snapshotted export is retained");
            drop(view.buffer(&self.items[index]));
        }

        Ok(snapshots)
    }

    pub(in crate::bindings) fn next(&mut self) -> Option<BorrowedBuffer<'py>> {
        let index = self.consumed;
        self.consumed += 1;
        self.views[index]
            .as_ref()
            .map(|view| view.buffer(&self.items[index]))
    }
}

impl Drop for CompactMemoryViews<'_, '_> {
    fn drop(&mut self) {
        for (view, item) in self.views[self.consumed..]
            .iter()
            .zip(&self.items[self.consumed..])
        {
            if let Some(view) = view {
                drop(view.buffer(item));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pyo3::exceptions::PyBufferError;

    #[test]
    fn release_retained_prefix_when_next_export_has_an_item_format() {
        Python::initialize();
        Python::attach(|py| {
            let items = [
                py.eval(c"memoryview(b'abc')", None, None).unwrap(),
                py.eval(c"memoryview(b'abcd').cast('H')", None, None)
                    .unwrap(),
            ];
            let views = CompactMemoryViews::try_acquire(&items).unwrap();
            assert_eq!(views.len(), 1);
            drop(views);

            for view in &items {
                view.call_method0("release").unwrap();
            }
        });
    }

    #[test]
    fn snapshot_readonly_view_of_mutable_storage() {
        Python::initialize();
        Python::attach(|py| {
            let items = [
                py.eval(c"memoryview(bytearray(b'abc')).toreadonly()", None, None)
                    .unwrap(),
                py.eval(c"memoryview(b'def')", None, None).unwrap(),
            ];
            let mut views = CompactMemoryViews::try_acquire(&items).unwrap();
            let snapshots = views
                .snapshot_aliases(|input| input.try_snapshot().map(Some))
                .unwrap();

            assert_eq!(snapshots, [(0, b"abc".to_vec())]);
            items[0].call_method0("release").unwrap();
            let retained_error = items[1].call_method0("release").unwrap_err();
            assert!(retained_error.is_instance_of::<PyBufferError>(py));
            drop(views);
            items[1].call_method0("release").unwrap();
        });
    }
}
