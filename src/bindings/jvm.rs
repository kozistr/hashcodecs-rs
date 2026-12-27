//! JNI entry points for the Java and Kotlin API.

use jni::EnvUnowned;
use jni::native_method;
use jni::objects::{JByteArray, JClass, JIntArray, JLongArray};
use jni::sys::{jboolean, jint, jlong};

use crate::{base64, murmur3, xxhash};

mod arrays;
use arrays::{Error, with_input};

const MAX_ARRAY_LEN: usize = jint::MAX as usize;
// A padded result occupies four bytes for each group of up to three input bytes.
const MAX_ENCODE_INPUT: usize = MAX_ARRAY_LEN / 4 * 3;

// The raw entry points share panic and exception handling in with_input.
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    static raw extern fn encode(input: jbyte[], url_safe: jboolean) -> jbyte[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    static raw extern fn decode(input: jbyte[], url_safe: jboolean) -> jbyte[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "murmur3X86_32",
    static raw extern fn murmur3_x86_32(input: jbyte[], seed: jint) -> jint,
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "murmur3X86_128",
    static raw extern fn murmur3_x86_128(input: jbyte[], seed: jint) -> jint[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "murmur3X64_128",
    static raw extern fn murmur3_x64_128(input: jbyte[], seed: jint) -> jlong[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "xxh3_64",
    static raw extern fn xxh3_64(input: jbyte[], seed: jlong) -> jlong,
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "xxh3_128",
    static raw extern fn xxh3_128(input: jbyte[], seed: jlong) -> jlong[],
};

fn encode<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    url_safe: jboolean,
) -> JByteArray<'local> {
    with_input(env, input, MAX_ENCODE_INPUT, |arrays, input| {
        let len = base64::b64encoded_len(input.len()).ok_or(Error::OutOfMemory)?;
        // SAFETY: len is the exact encoded length. Use cached stores for the immediate JNI copy.
        unsafe {
            arrays.write_bytes(len, |output| {
                base64::encode_to_ptr::<true>(input, output, url_safe);
                Ok(())
            })
        }
    })
}

fn decode<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    url_safe: jboolean,
) -> JByteArray<'local> {
    with_input(env, input, MAX_ARRAY_LEN, |arrays, input| {
        let layout = base64::decode_layout(input).map_err(|_| Error::InvalidBase64)?;
        let alphabet = if url_safe {
            base64::DecodeAlphabet::UrlSafe
        } else {
            base64::DecodeAlphabet::Standard
        };

        // SAFETY: layout describes this input. The destination has no store slack.
        unsafe {
            arrays.write_bytes(layout.output_len(), |output| {
                base64::decode_to_ptr_with_layout(input, output, layout, alphabet, false)
                    .map_err(|_| Error::InvalidBase64)
            })
        }
    })
}

fn murmur3_x86_32<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    seed: jint,
) -> jint {
    with_input(env, input, MAX_ARRAY_LEN, |_, input| {
        Ok(murmur3::murmur3_x86_32(input, seed as u32) as jint)
    })
}

fn murmur3_x86_128<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    seed: jint,
) -> JIntArray<'local> {
    with_input(env, input, MAX_ARRAY_LEN, |arrays, input| {
        arrays.ints(murmur3::murmur3_x86_128(input, seed as u32))
    })
}

fn murmur3_x64_128<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    seed: jint,
) -> JLongArray<'local> {
    with_input(env, input, MAX_ARRAY_LEN, |arrays, input| {
        arrays.longs(murmur3::murmur3_x64_128(input, seed as u32))
    })
}

fn xxh3_64<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    seed: jlong,
) -> jlong {
    with_input(env, input, MAX_ARRAY_LEN, |_, input| {
        Ok(xxhash::xxh3_64(input, seed as u64) as jlong)
    })
}

fn xxh3_128<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    seed: jlong,
) -> JLongArray<'local> {
    with_input(env, input, MAX_ARRAY_LEN, |arrays, input| {
        arrays.longs(xxhash::xxh3_128(input, seed as u64))
    })
}
