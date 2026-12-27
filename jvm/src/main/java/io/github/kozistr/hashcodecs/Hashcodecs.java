package io.github.kozistr.hashcodecs;

/**
 * One-shot Base64 and hash operations. Each call copies its input into native memory.
 * Seeds and hash words preserve all bits of the JVM integer. A null input throws
 * {@link NullPointerException}.
 */
public final class Hashcodecs {
    static {
        System.loadLibrary("hashcodecs");
    }

    private Hashcodecs() {}

    /**
     * Encodes bytes as padded standard Base64.
     * @param input binary data
     * @return Base64 ASCII bytes
     */
    public static byte[] encode(byte[] input) {
        return encode(input, false);
    }

    /**
     * Encodes bytes as padded Base64.
     * @param input binary data
     * @param urlSafe whether to use the URL-safe alphabet
     * @return Base64 ASCII bytes
     */
    public static native byte[] encode(byte[] input, boolean urlSafe);

    /**
     * Decodes padded standard Base64.
     * @param input Base64 ASCII bytes
     * @return decoded binary data
     * @throws IllegalArgumentException for invalid characters, padding, or length
     */
    public static byte[] decode(byte[] input) {
        return decode(input, false);
    }

    /**
     * Decodes padded Base64.
     * @param input Base64 ASCII bytes
     * @param urlSafe whether to use the URL-safe alphabet
     * @return decoded binary data
     * @throws IllegalArgumentException for invalid characters, padding, or length
     */
    public static native byte[] decode(byte[] input, boolean urlSafe);

    /**
     * Computes MurmurHash3 x86-32.
     * @param input data to hash
     * @param seed 32-bit seed
     * @return the 32-bit hash
     */
    public static native int murmur3X86_32(byte[] input, int seed);

    /**
     * Computes MurmurHash3 x86-128.
     * @param input data to hash
     * @param seed 32-bit seed
     * @return four 32-bit words in low-to-high order
     */
    public static native int[] murmur3X86_128(byte[] input, int seed);

    /**
     * Computes MurmurHash3 x64-128.
     * @param input data to hash
     * @param seed 32-bit seed
     * @return two 64-bit words in low-to-high order
     */
    public static native long[] murmur3X64_128(byte[] input, int seed);

    /**
     * Computes XXH3-64.
     * @param input data to hash
     * @param seed 64-bit seed
     * @return the 64-bit hash
     */
    public static native long xxh3_64(byte[] input, long seed);

    /**
     * Computes XXH3-128.
     * @param input data to hash
     * @param seed 64-bit seed
     * @return two 64-bit words in low-to-high order
     */
    public static native long[] xxh3_128(byte[] input, long seed);
}
