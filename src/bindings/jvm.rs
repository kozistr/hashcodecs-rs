//! JNI entry points for the Java and Kotlin API.

use jni::EnvUnowned;
use jni::native_method;
use jni::objects::{JByteArray, JClass, JIntArray, JLongArray};
use jni::sys::{jboolean, jint, jlong};

use crate::{base64, murmur3, xxhash};

mod arrays;
use arrays::{Error, INLINE_BYTES, with_array, with_input};

// Each block contains whole three-byte groups or their four-character encodings.
const ENCODED_BYTES: usize = INLINE_BYTES;
const RAW_BYTES: usize = ENCODED_BYTES / 4 * 3;

const MAX_ARRAY_LEN: usize = jint::MAX as usize;
// A padded result occupies four bytes for each group of up to three input bytes.
const MAX_ENCODE_INPUT: usize = MAX_ARRAY_LEN / 4 * 3;

// The raw entry points share panic and exception handling in with_array.
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "encodedLength",
    static raw extern fn encoded_length(input: jbyte[], len: jint) -> jint,
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "encodeInto",
    static raw extern fn encode(input: jbyte[], len: jint, url_safe: jboolean, output: jbyte[]),
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "decodeNative",
    static raw extern fn decode(input: jbyte[], len: jint, url_safe: jboolean) -> jbyte[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "murmur3X86_32Native",
    static raw extern fn murmur3_x86_32(input: jbyte[], len: jint, seed: jint) -> jint,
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

fn encoded_length<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
) -> jint {
    with_array(env, input, len, MAX_ENCODE_INPUT, |_, _, len| {
        Ok(base64::b64encoded_len(len).ok_or(Error::OutOfMemory)? as jint)
    })
}

fn encode<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    url_safe: jboolean,
    output: JByteArray<'local>,
) {
    with_array(env, input, len, MAX_ENCODE_INPUT, |arrays, input, len| {
        if output.is_null() {
            return Err(Error::NullInput);
        }

        // SAFETY: MAX_ENCODE_INPUT bounds the result and each raw block fits ENCODED_BYTES.
        unsafe {
            arrays
                .transform::<RAW_BYTES, ENCODED_BYTES>(input, len, output, |bytes, buffer| {
                    let size = base64::b64encoded_len(bytes.len()).ok_or(Error::OutOfMemory)?;
                    base64::encode_to_ptr::<true>(bytes, buffer, url_safe);
                    Ok(size)
                })
                .map(drop)
        }
    })
}

fn decode<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    url_safe: jboolean,
) -> JByteArray<'local> {
    with_array(env, input, len, MAX_ARRAY_LEN, |arrays, input, len| {
        let alphabet = if url_safe {
            base64::DecodeAlphabet::UrlSafe
        } else {
            base64::DecodeAlphabet::Standard
        };
        // SAFETY: the output buffer holds ENCODED_BYTES. A decoded block uses at most
        // RAW_BYTES, leaving room for the four-byte overlap of the final SIMD store.
        unsafe {
            arrays.transform::<ENCODED_BYTES, RAW_BYTES>(
                input,
                len,
                JByteArray::null(),
                |bytes, buffer| {
                    let layout = base64::decode_layout(bytes).map_err(|_| Error::InvalidBase64)?;
                    base64::decode_to_ptr_with_layout(bytes, buffer, layout, alphabet, true)
                        .map_err(|_| Error::InvalidBase64)?;
                    Ok(layout.output_len())
                },
            )
        }
    })
}

fn murmur3_x86_32<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    seed: jint,
) -> jint {
    with_input(env, input, len, MAX_ARRAY_LEN, |_, input| {
        Ok(murmur3::murmur3_x86_32(input, seed as u32) as jint)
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
