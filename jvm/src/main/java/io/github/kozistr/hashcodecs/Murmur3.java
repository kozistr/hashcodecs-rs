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
            hash ^= mix32(word);
            hash = Integer.rotateLeft(hash, 13) * 5 + 0xe6546b64;
        }

        int remaining = input.length - end;
        if (remaining != 0) {
            // Discard the bytes already mixed by the last full block.
            int last =
                    end == 0 ? (int) tail(input, 0) : (int) INT.get(input, input.length - 4) >>> (32 - remaining * 8);
            hash ^= mix32(last);
        }

        hash ^= input.length;

        hash = (hash ^ (hash >>> 16)) * 0x85ebca6b;
        hash = (hash ^ (hash >>> 13)) * 0xc2b2ae35;
        return hash ^ (hash >>> 16);
    }

    private static int mix32(int word) {
        return Integer.rotateLeft(word * 0xcc9e2d51, 15) * 0x1b873593;
    }

    static long[] hash128(byte[] input, int seed) {
        long low = Integer.toUnsignedLong(seed);
        long high = low;
        int end = input.length & ~15;

        for (int offset = 0; offset < end; offset += 16) {
            long first = (long) LONG.get(input, offset);
            long second = (long) LONG.get(input, offset + 8);

            low ^= mixLow(first);
            low = (Long.rotateLeft(low, 27) + high) * 5 + 0x52dce729;
            high ^= mixHigh(second);
            high = (Long.rotateLeft(high, 31) + low) * 5 + 0x38495ab5;
        }

        if (input.length - end >= 8) {
            low ^= mixLow((long) LONG.get(input, end));
            high ^= mixHigh(tail(input, end + 8));
        } else {
            low ^= mixLow(tail(input, end));
        }

        low ^= input.length;
        high ^= input.length;
        low += high;
        high += low;

        low = fmix64(low);
        high = fmix64(high);
        low += high;
        return new long[] {low, low + high};
    }

    private static long tail(byte[] input, int offset) {
        if (offset != 0) {
            // A full word precedes the tail, so the final eight bytes are safe to read.
            int remaining = input.length - offset;
            return remaining == 0 ? 0 : (long) LONG.get(input, input.length - 8) >>> (64 - remaining * 8);
        }

        long word = 0;
        for (int i = offset; i < input.length; i++) {
            word |= (input[i] & 0xffL) << (8 * (i - offset));
        }

        return word;
    }

    private static long mixLow(long word) {
        return Long.rotateLeft(word * C1, 31) * C2;
    }

    private static long mixHigh(long word) {
        return Long.rotateLeft(word * C2, 33) * C1;
    }

    private static long fmix64(long hash) {
        hash = (hash ^ (hash >>> 33)) * 0xff51afd7ed558ccdL;
        hash = (hash ^ (hash >>> 33)) * 0xc4ceb9fe1a85ec53L;
        return hash ^ (hash >>> 33);
    }
}
