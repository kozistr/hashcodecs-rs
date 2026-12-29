//! Copy Java arrays through JNI region calls. The JVM owns the calling thread and frame.

use std::mem::MaybeUninit;
use std::panic::{AssertUnwindSafe, catch_unwind};

use jni::errors::{Result as JniResult, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JIntArray, JLongArray};
use jni::refs::Reference;
use jni::sys::jsize;
use jni::{EnvUnowned, jni_str};

// Base64 reuses one input and one output buffer across all blocks.
pub(super) const INLINE_BYTES: usize = 4 * 1024;

fn scratch<T>(
    len: usize,
    operation: impl FnOnce(&mut [MaybeUninit<u8>]) -> Result<T, Error>,
) -> Result<T, Error> {
    if len <= INLINE_BYTES {
        let mut inline = [MaybeUninit::<u8>::uninit(); INLINE_BYTES];
        return operation(&mut inline[..len]);
    }

    let mut heap = Vec::<u8>::new();
    heap.try_reserve_exact(len)
        .map_err(|_| Error::OutOfMemory)?;
    operation(&mut heap.spare_capacity_mut()[..len])
}

pub(super) enum Error {
    NullInput,
    InvalidBase64,
    OutOfMemory,
    Pending,
    Panic,
}

pub(super) struct Arrays<'local>(EnvUnowned<'local>);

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
    max_len: usize,
    operation: impl FnOnce(&Arrays<'local>, &[u8]) -> Result<T, Error>,
) -> T {
    with_array(env, input, len, max_len, |arrays, input, len| {
        scratch(len, |buffer| {
            operation(arrays, arrays.read(&input, 0, buffer)?)
        })
    })
}

impl<'local> Arrays<'local> {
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
    /// Blocks must fit in the stack buffers and the complete result must fit in a Java array.
    /// The writer must initialize exactly the returned byte count, at most output_block bytes.
    pub(super) unsafe fn transform(
        &self,
        input: JByteArray<'local>,
        len: usize,
        input_block: usize,
        output_block: usize,
        write: impl Fn(&[u8], *mut u8) -> Result<usize, Error>,
    ) -> Result<JByteArray<'local>, Error> {
        let env = self.0.as_raw();
        let mut source = [MaybeUninit::<u8>::uninit(); INLINE_BYTES];
        let mut target = [MaybeUninit::<u8>::uninit(); INLINE_BYTES];
        let last = len.saturating_sub(1) / input_block;
        let mut array = std::ptr::null_mut();

        // Process the final block first to size the result from its actual padding.
        for block in (0..=last).rev() {
            let offset = block * input_block;
            let count = (len - offset).min(input_block);
            let start = block * output_block;
            let bytes = self.read(&input, offset, &mut source[..count])?;
            let size = write(bytes, target.as_mut_ptr().cast())?;

            // SAFETY: the writer initialized size bytes. Every non-final block must fill its
            // entire region. This also rejects padding before the final Base64 group.
            unsafe {
                if block == last {
                    array = ((**env).v1_1.NewByteArray)(env, (start + size) as jsize);
                    if array.is_null() {
                        return Err(Error::OutOfMemory);
                    }
                } else if size != output_block {
                    return Err(Error::InvalidBase64);
                }

                ((**env).v1_1.SetByteArrayRegion)(
                    env,
                    array,
                    start as jsize,
                    size as jsize,
                    target.as_ptr().cast(),
                );
            }
        }

        // SAFETY: the loop always allocates a local array on its first iteration.
        Ok(unsafe { JByteArray::kind_from_raw(array) })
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
