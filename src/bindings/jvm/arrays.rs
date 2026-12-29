//! Copy Java arrays through JNI region calls. The JVM owns the calling thread and frame.

use std::mem::MaybeUninit;
use std::panic::{AssertUnwindSafe, catch_unwind};

use jni::errors::{Result as JniResult, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JIntArray, JLongArray};
use jni::refs::Reference;
use jni::sys::jsize;
use jni::{EnvUnowned, jni_str};

// Bound each JNI region buffer independently so large arrays use fallible allocations.
const INLINE_BYTES: usize = 4 * 1024;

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
pub(super) fn with_input<'local, T: Default>(
    env: EnvUnowned<'local>,
    input: JByteArray<'local>,
    len: jsize,
    max_len: usize,
    operation: impl FnOnce(&Arrays<'local>, &[u8]) -> Result<T, Error>,
) -> T {
    let mut arrays = Arrays(env);
    match catch_unwind(AssertUnwindSafe(|| {
        arrays.read(input, len, max_len, operation)
    })) {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => arrays.throw(error),
        Err(_) => arrays.throw(Error::Panic),
    }
}

impl<'local> Arrays<'local> {
    fn read<T>(
        &self,
        input: JByteArray<'local>,
        len: jsize,
        max_len: usize,
        operation: impl FnOnce(&Self, &[u8]) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if input.is_null() {
            return Err(Error::NullInput);
        }

        // GetByteArrayRegion checks the length supplied by the Java wrapper.
        let env = self.0.as_raw();
        let len = len as usize;
        if len > max_len {
            return Err(Error::OutOfMemory);
        }

        scratch(len, |buffer| {
            // SAFETY: GetByteArrayRegion writes exactly len bytes into disjoint storage.
            // The copy is initialized only if the JVM reports no pending exception.
            unsafe {
                ((**env).v1_1.GetByteArrayRegion)(
                    env,
                    input.as_raw(),
                    0,
                    len as jsize,
                    buffer.as_mut_ptr().cast(),
                );
                if ((**env).v1_2.ExceptionCheck)(env) {
                    return Err(Error::Pending);
                }
                operation(
                    self,
                    std::slice::from_raw_parts(buffer.as_ptr().cast(), len),
                )
            }
        })
    }

    /// # Safety
    /// The writer must initialize all len bytes on success and never write past the buffer.
    /// A null destination requests a new Java array after successful validation.
    pub(super) unsafe fn write_bytes(
        &self,
        array: JByteArray<'local>,
        len: usize,
        write: impl FnOnce(*mut u8) -> Result<(), Error>,
    ) -> Result<JByteArray<'local>, Error> {
        scratch(len, |output| {
            write(output.as_mut_ptr().cast())?;
            let env = self.0.as_raw();
            let len = jsize::try_from(len).map_err(|_| Error::OutOfMemory)?;
            // SAFETY: the writer initialized len bytes. JNI checks the destination bounds.
            unsafe {
                let array = if array.is_null() {
                    let array = ((**env).v1_1.NewByteArray)(env, len);
                    if array.is_null() {
                        return Err(Error::OutOfMemory);
                    }
                    JByteArray::kind_from_raw(array)
                } else {
                    array
                };
                ((**env).v1_1.SetByteArrayRegion)(
                    env,
                    array.as_raw(),
                    0,
                    len,
                    output.as_ptr().cast(),
                );
                Ok(array)
            }
        })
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
