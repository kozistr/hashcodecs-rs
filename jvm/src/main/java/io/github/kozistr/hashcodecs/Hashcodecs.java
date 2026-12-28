package io.github.kozistr.hashcodecs;

/**
 * One-shot Base64 and hash operations. Calls into Rust copy the input into native memory.
 * Seeds and hash words preserve all bits of the JVM integer. A null input throws
 * {@link NullPointerException}.
 */
public final class Hashcodecs {
    static {
        System.loadLibrary("hashcodecs");
    }

    private Hashcodecs() {}

    private static final int INLINE_BYTES = 128;
    private static final boolean VECTOR_AVAILABLE = ModuleLayer.boot().findModule("jdk.incubator.vector").isPresent();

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
    public static byte[] encode(byte[] input, boolean urlSafe) {
        int length = input.length;
        if (VECTOR_AVAILABLE && length <= INLINE_BYTES) {
            return VectorBase64.encode(input, urlSafe);
        }
        // For short inputs the JVM can allocate the result in its thread-local buffer.
        byte[] output = length <= INLINE_BYTES ? new byte[(length + 2) / 3 * 4] : null;
        return encodeNative(input, length, output, urlSafe);
    }

    private static native byte[] encodeNative(byte[] input, int length, byte[] output, boolean urlSafe);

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
    public static byte[] decode(byte[] input, boolean urlSafe) {
        int length = input.length;
        if ((length & 3) != 0) {
            throw new IllegalArgumentException("invalid Base64 input");
        }
        if (length > INLINE_BYTES) {
            return decodeNative(input, length, null, 0, urlSafe);
        }
        if (VECTOR_AVAILABLE) {
            return VectorBase64.decode(input, urlSafe);
        }

        int size = length / 4 * 3;
        if (length != 0 && input[length - 1] == '=') {
            size--;
            if (input[length - 2] == '=') {
                size--;
            }
        }
        return decodeNative(input, length, new byte[size], size, urlSafe);
    }

    private static native byte[] decodeNative(byte[] input, int length, byte[] output, int size, boolean urlSafe);

    /**
     * Computes MurmurHash3 x86-32.
     * @param input data to hash
     * @param seed 32-bit seed
     * @return the 32-bit hash
     */
    public static int murmur3X86_32(byte[] input, int seed) {
        return Murmur3.hash32(input, seed);
    }

    /**
     * Computes MurmurHash3 x86-128.
     * @param input data to hash
     * @param seed 32-bit seed
     * @return four 32-bit words in low-to-high order
     */
    public static int[] murmur3X86_128(byte[] input, int seed) {
        int length = input.length;
        int[] output = new int[4];
        murmur3X86_128Into(input, length, seed, output);
        return output;
    }

    private static native void murmur3X86_128Into(byte[] input, int length, int seed, int[] output);

    /**
     * Computes MurmurHash3 x64-128.
     * @param input data to hash
     * @param seed 32-bit seed
     * @return two 64-bit words in low-to-high order
     */
    public static long[] murmur3X64_128(byte[] input, int seed) {
        return Murmur3.hash128(input, seed);
    }

    /**
     * Computes XXH3-64.
     * @param input data to hash
     * @param seed 64-bit seed
     * @return the 64-bit hash
     */
    public static long xxh3_64(byte[] input, long seed) {
        int length = input.length;
        if (length > 16 && length <= INLINE_BYTES) {
            return Xxh3.hash64(input, seed);
        }
        return xxh3_64Native(input, length, seed);
    }

    private static native long xxh3_64Native(byte[] input, int length, long seed);

    /**
     * Computes XXH3-128.
     * @param input data to hash
     * @param seed 64-bit seed
     * @return two 64-bit words in low-to-high order
     */
    public static long[] xxh3_128(byte[] input, long seed) {
        int length = input.length;
        if (length > 16 && length <= INLINE_BYTES) {
            return Xxh3.hash128(input, seed);
        }
        long[] output = new long[2];
        xxh3_128Into(input, length, seed, output);
        return output;
    }

    private static native void xxh3_128Into(byte[] input, int length, long seed, long[] output);
}
