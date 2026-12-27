//! Copy Java arrays through JNI region calls. The JVM owns the calling thread and frame.

use std::mem::MaybeUninit;
use std::panic::{AssertUnwindSafe, catch_unwind};

use jni::errors::{Result as JniResult, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JIntArray, JLongArray};
use jni::refs::Reference;
use jni::sys::jsize;
use jni::{EnvUnowned, jni_str};

// Two 64-byte blocks also cover the padded Base64 output of one block.
const INLINE_BYTES: usize = 128;

fn scratch<T>(
    len: usize,
    operation: impl FnOnce(&mut [MaybeUninit<u8>]) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut inline = [MaybeUninit::<u8>::uninit(); INLINE_BYTES];
    if len <= inline.len() {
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
    max_len: usize,
    operation: impl FnOnce(&Arrays<'local>, &[u8]) -> Result<T, Error>,
) -> T {
    let mut arrays = Arrays(env);
    match catch_unwind(AssertUnwindSafe(|| arrays.read(input, max_len, operation))) {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => arrays.throw(error),
        Err(_) => arrays.throw(Error::Panic),
    }
}

impl<'local> Arrays<'local> {
    fn read<T>(
        &self,
        input: JByteArray<'local>,
        max_len: usize,
        operation: impl FnOnce(&Self, &[u8]) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if input.is_null() {
            return Err(Error::NullInput);
        }

        let env = self.0.as_raw();
        // SAFETY: input is a non-null byte array in this frame. Its length is immutable.
        let len = unsafe { ((**env).v1_1.GetArrayLength)(env, input.as_raw()) } as usize;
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
    pub(super) unsafe fn write_bytes(
        &self,
        len: usize,
        write: impl FnOnce(*mut u8) -> Result<(), Error>,
    ) -> Result<JByteArray<'local>, Error> {
        scratch(len, |output| {
            write(output.as_mut_ptr().cast())?;
            // SAFETY: the writer initialized the complete result.
            let bytes = unsafe { std::slice::from_raw_parts(output.as_ptr().cast(), len) };
            self.bytes(bytes)
        })
    }

    fn bytes(&self, bytes: &[u8]) -> Result<JByteArray<'local>, Error> {
        let env = self.0.as_raw();
        let len = jsize::try_from(bytes.len()).map_err(|_| Error::OutOfMemory)?;
        // SAFETY: the new array belongs to this frame and has exactly len elements.
        unsafe {
            let array = ((**env).v1_1.NewByteArray)(env, len);
            if array.is_null() {
                return Err(Error::OutOfMemory);
            }
            ((**env).v1_1.SetByteArrayRegion)(env, array, 0, len, bytes.as_ptr().cast());
            Ok(JByteArray::kind_from_raw(array))
        }
    }

    pub(super) fn ints(&self, words: [u32; 4]) -> Result<JIntArray<'local>, Error> {
        let env = self.0.as_raw();
        // SAFETY: the new array belongs to this frame. The word layouts differ only in signedness.
        unsafe {
            let array = ((**env).v1_1.NewIntArray)(env, 4);
            if array.is_null() {
                return Err(Error::OutOfMemory);
            }
            ((**env).v1_1.SetIntArrayRegion)(env, array, 0, 4, words.as_ptr().cast());
            Ok(JIntArray::kind_from_raw(array))
        }
    }

    pub(super) fn longs(&self, words: [u64; 2]) -> Result<JLongArray<'local>, Error> {
        let env = self.0.as_raw();
        // SAFETY: the new array belongs to this frame. The word layouts differ only in signedness.
        unsafe {
            let array = ((**env).v1_1.NewLongArray)(env, 2);
            if array.is_null() {
                return Err(Error::OutOfMemory);
            }
            ((**env).v1_1.SetLongArrayRegion)(env, array, 0, 2, words.as_ptr().cast());
            Ok(JLongArray::kind_from_raw(array))
        }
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
