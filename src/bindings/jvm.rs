//! JNI entry points for the Java and Kotlin API.

use jni::EnvUnowned;
use jni::native_method;
use jni::objects::{JByteArray, JClass, JIntArray, JLongArray};
use jni::sys::{jboolean, jbyte, jint, jlong};

use crate::{base64, murmur3, xxhash};

mod arrays;
use arrays::{Error, result_size, with_array, with_input};

// Each block contains whole three-byte groups or their four-character encodings.
const ENCODE_BLOCK: usize = 8 * 1024;
const DECODE_BLOCK: usize = 4 * 1024;

const MAX_ARRAY_LEN: usize = jint::MAX as usize;
// A padded result occupies four bytes for each group of up to three input bytes.
const MAX_ENCODE_INPUT: usize = MAX_ARRAY_LEN / 4 * 3;

// The raw entry points share panic and exception handling in with_array.
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "encodedLength",
    static raw extern fn encoded_length(len: jint) -> jint,
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "encodeInto",
    static raw extern fn encode(input: jbyte[], len: jint, url_safe: jboolean, output: jbyte[], output_len: jint),
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "decodedLength",
    static raw extern fn decoded_length(len: jint, penultimate: jbyte, last: jbyte) -> jint,
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "decodeInto",
    static raw extern fn decode(input: jbyte[], len: jint, url_safe: jboolean, output: jbyte[], output_len: jint),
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

fn encoded_length<'local>(env: EnvUnowned<'local>, _class: JClass<'local>, len: jint) -> jint {
    result_size(
        env,
        base64::b64encoded_len(len as usize).ok_or(Error::OutOfMemory),
    )
}

fn encode<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    url_safe: jboolean,
    output: JByteArray<'local>,
    output_len: jint,
) {
    with_array(env, input, len, MAX_ENCODE_INPUT, |arrays, input, len| {
        // SAFETY: MAX_ENCODE_INPUT bounds the result and each raw block encodes to at most ENCODE_BLOCK.
        unsafe {
            arrays.transform::<{ ENCODE_BLOCK / 4 * 3 }, ENCODE_BLOCK>(
                input,
                len,
                ENCODE_BLOCK,
                output,
                output_len as usize,
                |bytes, buffer| {
                    let size = base64::b64encoded_len(bytes.len()).ok_or(Error::OutOfMemory)?;
                    base64::encode_to_ptr::<true>(bytes, buffer, url_safe);
                    Ok(size)
                },
            )
        }
    })
}

fn decoded_length<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    len: jint,
    penultimate: jbyte,
    last: jbyte,
) -> jint {
    let tail = [penultimate as u8, last as u8];
    let size = base64::decode_layout_from_tail(len as usize, &tail)
        .map(|layout| layout.output_len())
        .map_err(|_| Error::InvalidBase64);
    result_size(env, size)
}

fn decode<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    len: jint,
    url_safe: jboolean,
    output: JByteArray<'local>,
    output_len: jint,
) {
    with_array(env, input, len, MAX_ARRAY_LEN, |arrays, input, len| {
        let alphabet = if url_safe {
            base64::DecodeAlphabet::UrlSafe
        } else {
            base64::DecodeAlphabet::Standard
        };
        // SAFETY: decoded bytes fill at most three quarters of the target, leaving
        // room for the four-byte overlap of the last SIMD store.
        unsafe {
            arrays.transform::<DECODE_BLOCK, DECODE_BLOCK>(
                input,
                len,
                DECODE_BLOCK / 4 * 3,
                output,
                output_len as usize,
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
