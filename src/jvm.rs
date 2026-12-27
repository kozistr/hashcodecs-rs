//! JNI entry points for the Java and Kotlin API.

use jni::Env;
use jni::errors::{Error, JniError, Result};
use jni::objects::{JByteArray, JClass, JIntArray, JLongArray};
use jni::refs::Reference;
use jni::sys::{jboolean, jint, jlong};
use jni::{jni_str, native_method};

use crate::{base64, murmur3, xxhash};

// The JNI wrappers catch panics and preserve pending Java exceptions.
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    static extern fn encode(input: jbyte[], url_safe: jboolean) -> jbyte[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    static extern fn decode(input: jbyte[], url_safe: jboolean) -> jbyte[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "murmur3X86_32",
    static extern fn murmur3_x86_32(input: jbyte[], seed: jint) -> jint,
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "murmur3X86_128",
    static extern fn murmur3_x86_128(input: jbyte[], seed: jint) -> jint[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "murmur3X64_128",
    static extern fn murmur3_x64_128(input: jbyte[], seed: jint) -> jlong[],
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "xxh3_64",
    static extern fn xxh3_64(input: jbyte[], seed: jlong) -> jlong,
};
const _: jni::NativeMethod = native_method! {
    java_type = "io.github.kozistr.hashcodecs.Hashcodecs",
    name = "xxh3_128",
    static extern fn xxh3_128(input: jbyte[], seed: jlong) -> jlong[],
};

fn input_bytes(env: &mut Env<'_>, input: JByteArray<'_>) -> Result<Vec<u8>> {
    if input.is_null() {
        env.throw_new(
            jni_str!("java/lang/NullPointerException"),
            jni_str!("input"),
        )?;
    }

    // Java arrays can be shared across threads. Keep an owned copy during native execution.
    env.convert_byte_array(input)
}

fn array_result<T>(env: &mut Env<'_>, result: Result<T>) -> Result<T> {
    // jni converts a failed New*Array call into NoMemory and clears the Java exception.
    if matches!(result, Err(Error::JniCall(JniError::NoMemory))) {
        env.throw_new_void(jni_str!("java/lang/OutOfMemoryError"))?;
    }
    result
}

fn encode<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    url_safe: jboolean,
) -> Result<JByteArray<'local>> {
    if !input.is_null()
        && base64::b64encoded_len(input.len(env)?).is_none_or(|len| len > jint::MAX as usize)
    {
        env.throw_new(
            jni_str!("java/lang/OutOfMemoryError"),
            jni_str!("Base64 output exceeds the JVM array length limit"),
        )?;
    }

    let input = input_bytes(env, input)?;
    let encoded = if url_safe {
        base64::b64encode_urlsafe(&input)
    } else {
        base64::b64encode(&input)
    };
    let output = env.byte_array_from_slice(encoded.as_bytes());
    array_result(env, output)
}

fn decode<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    url_safe: jboolean,
) -> Result<JByteArray<'local>> {
    let input = input_bytes(env, input)?;
    let decoded = if url_safe {
        base64::b64decode_urlsafe(&input)
    } else {
        base64::b64decode(&input)
    };

    let Ok(decoded) = decoded else {
        env.throw_new(
            jni_str!("java/lang/IllegalArgumentException"),
            jni_str!("invalid Base64 input"),
        )?;
        return Ok(JByteArray::null());
    };
    let output = env.byte_array_from_slice(&decoded);
    array_result(env, output)
}

fn murmur3_x86_32<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    seed: jint,
) -> Result<jint> {
    let input = input_bytes(env, input)?;
    Ok(murmur3::murmur3_x86_32(&input, seed as u32) as jint)
}

fn murmur3_x86_128<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    seed: jint,
) -> Result<JIntArray<'local>> {
    let input = input_bytes(env, input)?;
    let words = murmur3::murmur3_x86_128(&input, seed as u32);
    let output = JIntArray::new(env, words.len());
    let output = array_result(env, output)?;
    output.set_region(env, 0, &words.map(|word| word as jint))?;
    Ok(output)
}

fn murmur3_x64_128<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    seed: jint,
) -> Result<JLongArray<'local>> {
    let input = input_bytes(env, input)?;
    long_words(env, murmur3::murmur3_x64_128(&input, seed as u32))
}

fn xxh3_64<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    seed: jlong,
) -> Result<jlong> {
    let input = input_bytes(env, input)?;
    Ok(xxhash::xxh3_64(&input, seed as u64) as jlong)
}

fn xxh3_128<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    input: JByteArray<'local>,
    seed: jlong,
) -> Result<JLongArray<'local>> {
    let input = input_bytes(env, input)?;
    long_words(env, xxhash::xxh3_128(&input, seed as u64))
}

fn long_words<'local>(env: &mut Env<'local>, words: [u64; 2]) -> Result<JLongArray<'local>> {
    let output = JLongArray::new(env, words.len());
    let output = array_result(env, output)?;
    output.set_region(env, 0, &words.map(|word| word as jlong))?;
    Ok(output)
}
