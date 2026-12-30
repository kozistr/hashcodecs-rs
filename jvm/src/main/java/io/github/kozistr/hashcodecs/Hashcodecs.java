package io.github.kozistr.hashcodecs;

/**
 * One-shot Base64 and hash operations backed by the Rust library. Seeds and hash words preserve all bits of the JVM
 * integer. A null input throws {@link NullPointerException}.
 */
public final class Hashcodecs {
    static {
        System.loadLibrary("hashcodecs");
    }

    private Hashcodecs() {}

    /**
     * Encodes bytes as padded standard Base64.
     *
     * @param input binary data
     * @return Base64 ASCII bytes
     */
    public static byte[] encode(byte[] input) {
        return encode(input, false);
    }

    /**
     * Encodes bytes as padded Base64.
     *
     * @param input binary data
     * @param urlSafe whether to use the URL-safe alphabet
     * @return Base64 ASCII bytes
     */
    public static byte[] encode(byte[] input, boolean urlSafe) {
        if (input.length == 0) {
            return new byte[0];
        }

        byte[] output = new byte[encodedLength(input.length)];
        encodeInto(input, input.length, urlSafe, output, output.length);
        return output;
    }

    private static native int encodedLength(int length);

    private static native void encodeInto(byte[] input, int length, boolean urlSafe, byte[] output, int outputLength);

    /**
     * Decodes padded standard Base64.
     *
     * @param input Base64 ASCII bytes
     * @return decoded binary data
     * @throws IllegalArgumentException for invalid characters, padding, or length
     */
    public static byte[] decode(byte[] input) {
        return decode(input, false);
    }

    /**
     * Decodes padded Base64.
     *
     * @param input Base64 ASCII bytes
     * @param urlSafe whether to use the URL-safe alphabet
     * @return decoded binary data
     * @throws IllegalArgumentException for invalid characters, padding, or length
     */
    public static byte[] decode(byte[] input, boolean urlSafe) {
        int length = input.length;
        if (length == 0) {
            return new byte[0];
        }

        byte[] output =
                new byte[decodedLength(length, length < 2 ? 0 : input[length - 2], length < 2 ? 0 : input[length - 1])];
        decodeInto(input, length, urlSafe, output, output.length);
        return output;
    }

    private static native int decodedLength(int length, byte penultimate, byte last);

    private static native void decodeInto(byte[] input, int length, boolean urlSafe, byte[] output, int outputLength);

    /**
     * Computes MurmurHash3 x86-32.
     *
     * @param input data to hash
     * @param seed 32-bit seed
     * @return the 32-bit hash
     */
    public static int murmur3X86_32(byte[] input, int seed) {
        return murmur3X86_32Native(input, input.length, seed);
    }

    private static native int murmur3X86_32Native(byte[] input, int length, int seed);

    /**
     * Computes MurmurHash3 x86-128.
     *
     * @param input data to hash
     * @param seed 32-bit seed
     * @return four 32-bit words in low-to-high order
     */
    public static int[] murmur3X86_128(byte[] input, int seed) {
        int[] output = new int[4];
        murmur3X86_128Into(input, input.length, seed, output);
        return output;
    }

    private static native void murmur3X86_128Into(byte[] input, int length, int seed, int[] output);

    /**
     * Computes MurmurHash3 x64-128.
     *
     * @param input data to hash
     * @param seed 32-bit seed
     * @return two 64-bit words in low-to-high order
     */
    public static long[] murmur3X64_128(byte[] input, int seed) {
        long[] output = new long[2];
        murmur3X64_128Into(input, input.length, seed, output);
        return output;
    }

    private static native void murmur3X64_128Into(byte[] input, int length, int seed, long[] output);

    /**
     * Computes XXH3-64.
     *
     * @param input data to hash
     * @param seed 64-bit seed
     * @return the 64-bit hash
     */
    public static long xxh3_64(byte[] input, long seed) {
        return xxh3_64Native(input, input.length, seed);
    }

    private static native long xxh3_64Native(byte[] input, int length, long seed);

    /**
     * Computes XXH3-128.
     *
     * @param input data to hash
     * @param seed 64-bit seed
     * @return two 64-bit words in low-to-high order
     */
    public static long[] xxh3_128(byte[] input, long seed) {
        long[] output = new long[2];
        xxh3_128Into(input, input.length, seed, output);
        return output;
    }

    private static native void xxh3_128Into(byte[] input, int length, long seed, long[] output);
}
