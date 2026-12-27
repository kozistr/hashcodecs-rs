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
    name = "encodeNative",
    static raw extern fn encode(input: jbyte[], len: jint, output: jbyte[], url_safe: jboolean) -> jbyte[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "decodeNative",
    static raw extern fn decode(input: jbyte[], len: jint, output: jbyte[], size: jint, url_safe: jboolean) -> jbyte[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "murmur3X86_128Into",
    static raw extern fn murmur3_x86_128(input: jbyte[], len: jint, seed: jint, output: jint[]),
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "murmur3X64_128Into",
    static raw extern fn murmur3_x64_128(input: jbyte[], len: jint, seed: jint, output: jlong[]),
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "xxh3_64Native",
    static raw extern fn xxh3_64(input: jbyte[], len: jint, seed: jlong) -> jlong,
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "xxh3_128Into",
    static raw extern fn xxh3_128(input: jbyte[], len: jint, seed: jlong, output: jlong[]),
};

fn encode<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    output: JByteArray<'local>,
    url_safe: jboolean,
) -> JByteArray<'local> {
    with_input(env, input, len, MAX_ENCODE_INPUT, |arrays, input| {
        let len = base64::b64encoded_len(input.len()).ok_or(Error::OutOfMemory)?;
        // SAFETY: len is the exact encoded length. Use cached stores for the immediate JNI copy.
        unsafe {
            arrays.write_bytes(output, len, |buffer| {
                base64::encode_to_ptr::<true>(input, buffer, url_safe);
                Ok(())
            })
        }
    })
}

fn decode<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    output: JByteArray<'local>,
    size: jint,
    url_safe: jboolean,
) -> JByteArray<'local> {
    with_input(env, input, len, MAX_ARRAY_LEN, |arrays, input| {
        let layout = base64::decode_layout(input).map_err(|_| Error::InvalidBase64)?;
        let alphabet = if url_safe {
            base64::DecodeAlphabet::UrlSafe
        } else {
            base64::DecodeAlphabet::Standard
        };

        // Java may have inspected the padding before another thread changed the input.
        if !output.is_null() && size as usize != layout.output_len() {
            return Err(Error::InvalidBase64);
        }

        // SAFETY: layout describes this input. The destination has no store slack.
        unsafe {
            arrays.write_bytes(output, layout.output_len(), |buffer| {
                base64::decode_to_ptr_with_layout(input, buffer, layout, alphabet, false)
                    .map_err(|_| Error::InvalidBase64)
            })
        }
    })
}

fn murmur3_x86_128<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    seed: jint,
    output: JIntArray<'local>,
) {
    with_input(env, input, len, MAX_ARRAY_LEN, |arrays, input| {
        arrays.ints(output, murmur3::murmur3_x86_128(input, seed as u32))
    })
}

fn murmur3_x64_128<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    seed: jint,
    output: JLongArray<'local>,
) {
    with_input(env, input, len, MAX_ARRAY_LEN, |arrays, input| {
        arrays.longs(output, murmur3::murmur3_x64_128(input, seed as u32))
    })
}

fn xxh3_64<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    seed: jlong,
) -> jlong {
    with_input(env, input, len, MAX_ARRAY_LEN, |_, input| {
        Ok(xxhash::xxh3_64(input, seed as u64) as jlong)
    })
}

fn xxh3_128<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    seed: jlong,
    output: JLongArray<'local>,
) {
    with_input(env, input, len, MAX_ARRAY_LEN, |arrays, input| {
        arrays.longs(output, xxhash::xxh3_128(input, seed as u64))
    })
}
