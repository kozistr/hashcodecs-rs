//! Transfer Java arrays within the caller's JNI frame.

use std::ffi::c_void;
use std::mem::MaybeUninit;
use std::panic::{AssertUnwindSafe, catch_unwind};

use jni::errors::{Result as JniResult, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JIntArray, JLongArray};
use jni::refs::Reference;
use jni::sys::{JNI_ABORT, jsize};
use jni::{EnvUnowned, jni_str};

pub(super) const MAX_ARRAY_LEN: usize = jsize::MAX as usize;

pub(super) const BLOCK_BYTES: usize = 8 * 1024;

pub(super) enum Error {
    NullInput,
    InvalidBase64,
    OutOfMemory,
    Pending,
    Panic,
}

pub(super) struct Arrays<'local>(EnvUnowned<'local>);

pub(super) fn result_size(env: EnvUnowned<'_>, size: Result<usize, Error>) -> jsize {
    match size.and_then(|size| jsize::try_from(size).map_err(|_| Error::OutOfMemory)) {
        Ok(size) => size,
        Err(error) => Arrays(env).throw(error),
    }
}

// Use the caller's JNI frame for the common path. The jni crate only needs to
// set up a thread attachment guard when translating an error into an exception.
pub(super) fn with_array<'local, T: Default>(
    env: EnvUnowned<'local>,
    input: JByteArray<'local>,
    len: jsize,
    max_len: usize,
    operation: impl FnOnce(&Arrays<'local>, JByteArray<'local>, usize) -> Result<T, Error>,
) -> T {
    let mut arrays = Arrays(env);
    match catch_unwind(AssertUnwindSafe(|| {
        if input.is_null() {
            return Err(Error::NullInput);
        }

        let len = len as usize;
        if len > max_len {
            return Err(Error::OutOfMemory);
        }

        operation(&arrays, input, len)
    })) {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => arrays.throw(error),
        Err(_) => arrays.throw(Error::Panic),
    }
}

pub(super) fn with_input<'local, T: Default>(
    env: EnvUnowned<'local>,
    input: JByteArray<'local>,
    len: jsize,
    operation: impl FnOnce(&Arrays<'local>, &[u8]) -> Result<T, Error>,
) -> T {
    with_array(env, input, len, MAX_ARRAY_LEN, |arrays, input, len| {
        if len == 0 {
            return operation(arrays, &[]);
        }

        let mut inline;
        let mut heap;
        let buffer = if len <= BLOCK_BYTES {
            inline = [MaybeUninit::<u8>::uninit(); BLOCK_BYTES];
            &mut inline[..len]
        } else {
            heap = Vec::<u8>::new();
            heap.try_reserve_exact(len)
                .map_err(|_| Error::OutOfMemory)?;
            &mut heap.spare_capacity_mut()[..len]
        };

        operation(arrays, arrays.read(&input, 0, buffer)?)
    })
}

// Keep the critical section within the caller's JNI frame, including on unwind.
struct CriticalOutput<'a, 'local> {
    arrays: &'a Arrays<'local>,
    array: &'a JByteArray<'local>,
    data: *mut c_void,
    copy: bool,
}

impl Drop for CriticalOutput<'_, '_> {
    fn drop(&mut self) {
        let env = self.arrays.0.as_raw();
        let mode = if self.copy { JNI_ABORT } else { 0 };

        // SAFETY: the guard owns the single outstanding acquisition of this array.
        unsafe {
            ((**env).v1_2.ReleasePrimitiveArrayCritical)(env, self.array.as_raw(), self.data, mode);
        }
    }
}

impl<'local> Arrays<'local> {
    #[inline(never)]
    fn prepare_output(&self, array: &JByteArray<'local>, len: usize) -> Result<(), Error> {
        self.check_output_len(array, len)?;

        // Initialize dispatch before entering a critical section, where blocking is forbidden.
        crate::base64::prepare_encoder();
        Ok(())
    }

    #[inline]
    fn check_output_len(&self, array: &JByteArray<'local>, len: usize) -> Result<(), Error> {
        let env = self.0.as_raw();
        // SAFETY: the output is a live byte array in the caller's frame.
        if unsafe { ((**env).v1_1.GetArrayLength)(env, array.as_raw()) } as usize != len {
            return Err(Error::InvalidBase64);
        }

        Ok(())
    }

    #[inline(never)]
    fn pin_output<'a>(
        &'a self,
        array: &'a JByteArray<'local>,
    ) -> Result<Option<CriticalOutput<'a, 'local>>, Error> {
        let env = self.0.as_raw();
        let mut copy = false;

        // SAFETY: the JVM owns the array and the guard releases the pointer.
        let data =
            unsafe { ((**env).v1_2.GetPrimitiveArrayCritical)(env, array.as_raw(), &mut copy) };
        if data.is_null() {
            return Err(Error::OutOfMemory);
        }

        let output = CriticalOutput {
            arrays: self,
            array,
            data,
            copy,
        };
        Ok((!copy).then_some(output))
    }

    fn read<'buffer>(
        &self,
        input: &JByteArray<'local>,
        offset: usize,
        buffer: &'buffer mut [MaybeUninit<u8>],
    ) -> Result<&'buffer [u8], Error> {
        let env = self.0.as_raw();
        // SAFETY: the region call checks the source bounds and fills the whole buffer on success.
        unsafe {
            ((**env).v1_1.GetByteArrayRegion)(
                env,
                input.as_raw(),
                offset as jsize,
                buffer.len() as jsize,
                buffer.as_mut_ptr().cast(),
            );
            if ((**env).v1_2.ExceptionCheck)(env) {
                return Err(Error::Pending);
            }

            Ok(std::slice::from_raw_parts(
                buffer.as_ptr().cast(),
                buffer.len(),
            ))
        }
    }

    /// # Safety
    /// The complete result must fit in a Java array. The writer must initialize the
    /// returned byte count, at most OUTPUT bytes, and stay within BLOCK_BYTES.
    /// For exact blocks it must run without blocking or calling JNI.
    pub(super) unsafe fn transform<const INPUT: usize, const OUTPUT: usize>(
        &self,
        input: JByteArray<'local>,
        len: usize,
        array: JByteArray<'local>,
        output_len: usize,
        write: impl Fn(&[u8], *mut u8) -> Result<usize, Error>,
    ) -> Result<(), Error> {
        if array.is_null() {
            return Err(Error::NullInput);
        }

        if len == 0 {
            return Ok(());
        }

        let env = self.0.as_raw();
        let mut source = [MaybeUninit::<u8>::uninit(); INPUT];
        let mut target = [MaybeUninit::<u8>::uninit(); BLOCK_BYTES];
        let last = (len - 1) / INPUT;
        let mut end = output_len;

        // The decoder needs extra room for overlapping SIMD stores.
        let mut direct = OUTPUT == BLOCK_BYTES && len >= INPUT;

        if direct {
            self.prepare_output(&array, output_len)?;
        } else if last != 0 {
            // A failed region write would leave an exception pending for the next read.
            self.check_output_len(&array, output_len)?;
        }

        // Check the final block before copying any bytes in case its padding changed after sizing.
        for block in (0..=last).rev() {
            let offset = block * INPUT;
            let count = (len - offset).min(INPUT);
            let start = block * OUTPUT;
            let bytes = self.read(&input, offset, &mut source[..count])?;

            let mut pinned = None;
            if direct && count == INPUT && start + OUTPUT == end {
                pinned = self.pin_output(&array)?;
                // A JVM copy covers the whole array. Use regions for all remaining blocks.
                direct = pinned.is_some();
            }

            let destination = match &pinned {
                // SAFETY: the full block lies within the checked array length.
                Some(output) => unsafe { output.data.cast::<u8>().add(start) },
                None => target.as_mut_ptr().cast(),
            };
            let size = write(bytes, destination)?;

            // Every block must end where the next one begins, so interior padding is invalid.
            if start + size != end {
                return Err(Error::InvalidBase64);
            }

            end = start;
            if pinned.is_some() {
                continue;
            }

            // SAFETY: the writer initialized size bytes and the region fits the array.
            unsafe {
                ((**env).v1_1.SetByteArrayRegion)(
                    env,
                    array.as_raw(),
                    start as jsize,
                    size as jsize,
                    target.as_ptr().cast(),
                );
            }
        }

        Ok(())
    }

    pub(super) fn ints(&self, array: JIntArray<'local>, words: [u32; 4]) -> Result<(), Error> {
        if array.is_null() {
            return Err(Error::NullInput);
        }
        let env = self.0.as_raw();
        // SAFETY: the words have the same layout as the signed JNI types. JNI checks the array length.
        unsafe {
            ((**env).v1_1.SetIntArrayRegion)(env, array.as_raw(), 0, 4, words.as_ptr().cast());
        }
        Ok(())
    }

    pub(super) fn longs(&self, array: JLongArray<'local>, words: [u64; 2]) -> Result<(), Error> {
        if array.is_null() {
            return Err(Error::NullInput);
        }
        let env = self.0.as_raw();
        // SAFETY: the words have the same layout as the signed JNI types. JNI checks the array length.
        unsafe {
            ((**env).v1_1.SetLongArrayRegion)(env, array.as_raw(), 0, 2, words.as_ptr().cast());
        }
        Ok(())
    }

    #[cold]
    fn throw<T: Default>(&mut self, error: Error) -> T {
        // A failed JNI allocation may already have raised OutOfMemoryError.
        // Leave pending exceptions in the caller's frame without attaching a guard.
        let raw = self.0.as_raw();
        // SAFETY: the caller's JNI frame is live. ExceptionCheck permits pending exceptions.
        if unsafe { ((**raw).v1_2.ExceptionCheck)(raw) } {
            return T::default();
        }

        self.0
            .with_env(|env| -> JniResult<T> {
                match error {
                    Error::NullInput => env.throw_new(
                        jni_str!("java/lang/NullPointerException"),
                        jni_str!("input"),
                    )?,
                    Error::InvalidBase64 => env.throw_new(
                        jni_str!("java/lang/IllegalArgumentException"),
                        jni_str!("invalid Base64 input"),
                    )?,
                    Error::OutOfMemory => {
                        env.throw_new_void(jni_str!("java/lang/OutOfMemoryError"))?
                    }
                    Error::Panic => env.throw_new(
                        jni_str!("java/lang/RuntimeException"),
                        jni_str!("hashcodecs native panic"),
                    )?,
                    Error::Pending => {}
                }
                Ok(T::default())
            })
            .resolve::<ThrowRuntimeExAndDefault>()
    }
}
