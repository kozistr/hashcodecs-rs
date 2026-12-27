package io.github.kozistr.hashcodecs;

import java.lang.invoke.MethodHandles;
import java.lang.invoke.VarHandle;
import java.nio.ByteOrder;

/** Little-endian loads let the JIT mix words directly from the Java array. */
final class Murmur3 {
    private static final VarHandle INT = MethodHandles.byteArrayViewVarHandle(int[].class, ByteOrder.LITTLE_ENDIAN);
    private static final VarHandle LONG = MethodHandles.byteArrayViewVarHandle(long[].class, ByteOrder.LITTLE_ENDIAN);
    private static final long C1 = 0x87c37b91114253d5L;
    private static final long C2 = 0x4cf5ad432745937fL;

    private Murmur3() {}

    static int hash32(byte[] input, int seed) {
        int hash = seed;
        int end = input.length & ~3;
        for (int offset = 0; offset < end; offset += 4) {
            int word = (int) INT.get(input, offset);
            hash ^= Integer.rotateLeft(word * 0xcc9e2d51, 15) * 0x1b873593;
            hash = Integer.rotateLeft(hash, 13) * 5 + 0xe6546b64;
        }

        int tail = 0;
        for (int offset = end; offset < input.length; offset++) {
            tail |= (input[offset] & 0xff) << (8 * (offset - end));
        }
        hash ^= Integer.rotateLeft(tail * 0xcc9e2d51, 15) * 0x1b873593;
        hash ^= input.length;
        hash = (hash ^ (hash >>> 16)) * 0x85ebca6b;
        hash = (hash ^ (hash >>> 13)) * 0xc2b2ae35;
        return hash ^ (hash >>> 16);
    }

    static long[] hash128(byte[] input, int seed) {
        long low = Integer.toUnsignedLong(seed);
        long high = low;
        int end = input.length & ~15;
        for (int offset = 0; offset < end; offset += 16) {
            long first = (long) LONG.get(input, offset);
            long second = (long) LONG.get(input, offset + 8);
            low ^= Long.rotateLeft(first * C1, 31) * C2;
            low = (Long.rotateLeft(low, 27) + high) * 5 + 0x52dce729;
            high ^= Long.rotateLeft(second * C2, 33) * C1;
            high = (Long.rotateLeft(high, 31) + low) * 5 + 0x38495ab5;
        }

        long first = 0;
        long second = 0;
        for (int i = 0; i < input.length - end; i++) {
            long value = input[end + i] & 0xffL;
            if (i < 8) {
                first |= value << (8 * i);
            } else {
                second |= value << (8 * (i - 8));
            }
        }
        low ^= Long.rotateLeft(first * C1, 31) * C2;
        high ^= Long.rotateLeft(second * C2, 33) * C1;

        low ^= input.length;
        high ^= input.length;
        low += high;
        high += low;
        low = fmix64(low);
        high = fmix64(high);
        low += high;
        return new long[] {low, low + high};
    }

    private static long fmix64(long hash) {
        hash = (hash ^ (hash >>> 33)) * 0xff51afd7ed558ccdL;
        hash = (hash ^ (hash >>> 33)) * 0xc4ceb9fe1a85ec53L;
        return hash ^ (hash >>> 33);
    }
}
