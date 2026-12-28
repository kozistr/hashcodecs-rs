package io.github.kozistr.hashcodecs;

import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.invoke.VarHandle;
import java.nio.ByteOrder;

/** XXH3 for inputs up to one block, using the same secret words as the Rust core. */
final class Xxh3 {
    static final int BLOCK_BYTES = 1024;
    private static final int MAX_SHORT_BYTES = 240;
    private static final VarHandle INT = MethodHandles.byteArrayViewVarHandle(int[].class, ByteOrder.LITTLE_ENDIAN);
    private static final VarHandle LONG = MethodHandles.byteArrayViewVarHandle(long[].class, ByteOrder.LITTLE_ENDIAN);
    private static final MethodHandle UNSIGNED_HIGH = unsignedMultiplyHigh();
    private static final long PRIME1 = 0x9e3779b185ebca87L;
    private static final long PRIME2 = 0xc2b2ae3d27d4eb4fL;
    private static final long PRIME3 = 0x165667b19e3779f9L;
    private static final long PRIME4 = 0x85ebca77c2b2ae63L;
    private static final long MX2 = 0x9fb21c651e98df25L;

    // The JIT can fold each secret word into the corresponding mix.
    private static final long K0 = 0xbe4ba423396cfeb8L;
    private static final long K1 = 0x1cad21f72c81017cL;
    private static final long K2 = 0xdb979083e96dd4deL;
    private static final long K3 = 0x1f67b3b7a4a44072L;
    private static final long K4 = 0x78e5c0cc4ee679cbL;
    private static final long K5 = 0x2172ffcc7dd05a82L;
    private static final long K6 = 0x8e2443f7744608b8L;
    private static final long K7 = 0x4c263a81e69035e0L;
    private static final long K8 = 0xcb00c391bb52283cL;
    private static final long K9 = 0xa32e531b8b65d088L;
    private static final long K10 = 0x4ef90da297486471L;
    private static final long K11 = 0xd8acdea946ef1938L;
    private static final long K12 = 0x3f349ce33f76faa8L;
    private static final long K13 = 0x1d4f0bc7c7bbdcf9L;
    private static final long K14 = 0x3159b4cd4be0518aL;
    private static final long K15 = 0x647378d9c97e9fc8L;
    private static final long K16 = 0xc3ebd33483acc5eaL;

    private static final long[] SECRET = {
        K0,
        K1,
        K2,
        K3,
        K4,
        K5,
        K6,
        K7,
        K8,
        K9,
        K10,
        K11,
        K12,
        K13,
        K14,
        K15,
        K16,
        0xeb6313faffa081c5L,
        0x49daf0b751dd0d17L,
        0x9e68d429265516d3L,
        0xfca1477d58be162bL,
        0xce31d07ad1b8f88fL,
        0x280416958f3acb45L,
        0x7e404bbbcafbd7afL,
    };
    private static final long[] TAIL_KEYS = tailKeys();
    private static final long KEY32_0 = (K0 ^ (K0 >>> 32)) & 0xffffffffL;
    private static final long KEY32_1 = (K1 ^ (K1 >>> 32)) & 0xffffffffL;

    // The last 32 secret bytes used by the 128-bit formula start at offset 103.
    private static final long LAST_0 = K12 >>> 56 | K13 << 8;
    private static final long LAST_1 = K13 >>> 56 | K14 << 8;
    private static final long LAST_2 = K14 >>> 56 | K15 << 8;
    private static final long LAST_3 = K15 >>> 56 | K16 << 8;

    private Xxh3() {}

    private static long[] tailKeys() {
        // The second pass starts at secret byte 3 and consumes at most seven 16-byte blocks.
        long[] keys = new long[(MAX_SHORT_BYTES - 128) / Long.BYTES];

        for (int i = 0; i < keys.length; i++) {
            keys[i] = (SECRET[i] >>> 24) | (SECRET[i + 1] << 40);
        }

        return keys;
    }

    private static long avalanche64(long hash) {
        hash = (hash ^ (hash >>> 33)) * PRIME2;
        hash = (hash ^ (hash >>> 29)) * PRIME3;
        return hash ^ (hash >>> 32);
    }

    private static int combine(byte[] input) {
        int length = input.length;

        return ((input[0] & 255) << 16) | (input[length >>> 1] << 24) | (input[length - 1] & 255) | (length << 8);
    }

    private static long mixedSeed(long seed) {
        return seed ^ ((long) Integer.reverseBytes((int) seed) << 32);
    }

    private static long word32(byte[] input, int offset) {
        return Integer.toUnsignedLong((int) INT.get(input, offset));
    }

    // Inputs below 17 bytes use distinct mixing rules for each word size.
    private static long tiny64(byte[] input, long seed) {
        int length = input.length;

        if (length == 0) {
            return avalanche64(seed ^ K7 ^ K8);
        }

        if (length <= 3) {
            return avalanche64(Integer.toUnsignedLong(combine(input)) ^ (KEY32_0 + seed));
        }

        if (length <= 8) {
            seed = mixedSeed(seed);
            long value = (word32(input, 0) << 32) | word32(input, length - 4);
            long hash = value ^ ((K1 ^ K2) - seed);
            hash ^= Long.rotateLeft(hash, 49) ^ Long.rotateLeft(hash, 24);
            hash *= MX2;
            hash ^= (hash >>> 35) + length;
            hash *= MX2;
            return hash ^ (hash >>> 28);
        }

        long low = (long) LONG.get(input, 0) ^ ((K3 ^ K4) + seed);
        long high = (long) LONG.get(input, length - 8) ^ ((K5 ^ K6) - seed);
        return avalanche(length + Long.reverseBytes(low) + high + fold(low, high));
    }

    private static long[] tiny128(byte[] input, long seed) {
        int length = input.length;

        if (length == 0) {
            return new long[] {avalanche64(seed ^ K8 ^ K9), avalanche64(seed ^ K10 ^ K11)};
        }

        if (length <= 3) {
            int value = combine(input);
            int reversed = Integer.rotateLeft(Integer.reverseBytes(value), 13);
            return new long[] {
                avalanche64(Integer.toUnsignedLong(value) ^ (KEY32_0 + seed)),
                avalanche64(Integer.toUnsignedLong(reversed) ^ (KEY32_1 - seed)),
            };
        }

        if (length <= 8) {
            seed = mixedSeed(seed);
            long value = word32(input, 0) | (word32(input, length - 4) << 32);
            long mixed = value ^ ((K2 ^ K3) + seed);
            long factor = PRIME1 + (length << 2);
            long low = mixed * factor;
            long high = highProduct(mixed, factor) + (low << 1);

            low ^= high >>> 3;
            low ^= low >>> 35;
            low *= MX2;
            return new long[] {low ^ (low >>> 28), avalanche(high)};
        }

        long first = (long) LONG.get(input, 0);
        long last = (long) LONG.get(input, length - 8);
        long mixed = first ^ last ^ ((K4 ^ K5) - seed);
        long low = mixed * PRIME1 + ((long) (length - 1) << 54);
        long high = highProduct(mixed, PRIME1);

        last ^= (K6 ^ K7) + seed;
        high += last + (last & 0xffffffffL) * 0x85ebca76L;
        low ^= Long.reverseBytes(high);

        return new long[] {
            avalanche(low * PRIME2), avalanche(highProduct(low, PRIME2) + high * PRIME2),
        };
    }

    static long hash64(byte[] input, long seed) {
        int length = input.length;

        if (length <= 16) {
            return tiny64(input, seed);
        }

        if (length <= 128) {
            return short64(input, seed);
        }

        if (length <= MAX_SHORT_BYTES) {
            return middle64(input, seed);
        }

        return block(input, seed, null);
    }

    private static long short64(byte[] input, long seed) {
        int length = input.length;
        long acc = length * PRIME1;

        if (length > 32) {
            if (length > 64) {
                if (length > 96) {
                    acc += mix16(input, 48, K12, K13, seed);
                    acc += mix16(input, length - 64, K14, K15, seed);
                }

                acc += mix16(input, 32, K8, K9, seed);
                acc += mix16(input, length - 48, K10, K11, seed);
            }

            acc += mix16(input, 16, K4, K5, seed);
            acc += mix16(input, length - 32, K6, K7, seed);
        }

        acc += mix16(input, 0, K0, K1, seed);
        acc += mix16(input, length - 16, K2, K3, seed);
        return avalanche(acc);
    }

    private static long middle64(byte[] input, long seed) {
        int length = input.length;
        long acc = length * PRIME1;

        // Independent products let the JIT schedule the first eight mixes in parallel.
        acc += mix16(input, 0, K0, K1, seed) + mix16(input, 16, K2, K3, seed);
        acc += mix16(input, 32, K4, K5, seed) + mix16(input, 48, K6, K7, seed);
        acc += mix16(input, 64, K8, K9, seed) + mix16(input, 80, K10, K11, seed);
        acc += mix16(input, 96, K12, K13, seed) + mix16(input, 112, K14, K15, seed);

        long tail = mix16(input, input.length - 16, LAST_2, LAST_3, seed);

        for (int offset = 128; offset <= input.length - 16; offset += 16) {
            int key = (offset - 128) / Long.BYTES;
            tail += mix16(input, offset, TAIL_KEYS[key], TAIL_KEYS[key + 1], seed);
        }

        return avalanche(avalanche(acc) + tail);
    }

    static long[] hash128(byte[] input, long seed) {
        int length = input.length;

        if (length > MAX_SHORT_BYTES) {
            long[] output = new long[2];
            block(input, seed, output);
            return output;
        }

        if (length <= 16) {
            return tiny128(input, seed);
        }

        if (length > 128) {
            return middle128(input, seed);
        }

        long low = length * PRIME1;
        long high = 0;

        if (length > 32) {
            if (length > 64) {
                if (length > 96) {
                    low = mix32(input, 48, length - 64, K12, K13, seed, low);
                    high = mix32(input, length - 64, 48, K14, K15, seed, high);
                }

                low = mix32(input, 32, length - 48, K8, K9, seed, low);
                high = mix32(input, length - 48, 32, K10, K11, seed, high);
            }

            low = mix32(input, 16, length - 32, K4, K5, seed, low);
            high = mix32(input, length - 32, 16, K6, K7, seed, high);
        }

        low = mix32(input, 0, length - 16, K0, K1, seed, low);
        high = mix32(input, length - 16, 0, K2, K3, seed, high);

        return finish128(low, high, length, seed);
    }

    private static long[] middle128(byte[] input, long seed) {
        int length = input.length;
        long low = length * PRIME1;
        long high = 0;

        low = mix32(input, 0, 16, K0, K1, seed, low);
        high = mix32(input, 16, 0, K2, K3, seed, high);
        low = mix32(input, 32, 48, K4, K5, seed, low);
        high = mix32(input, 48, 32, K6, K7, seed, high);
        low = mix32(input, 64, 80, K8, K9, seed, low);
        high = mix32(input, 80, 64, K10, K11, seed, high);
        low = mix32(input, 96, 112, K12, K13, seed, low);
        high = mix32(input, 112, 96, K14, K15, seed, high);

        low = avalanche(low);
        high = avalanche(high);

        for (int offset = 128; offset <= length - 32; offset += 32) {
            int key = (offset - 128) / Long.BYTES;
            low = mix32(input, offset, offset + 16, TAIL_KEYS[key], TAIL_KEYS[key + 1], seed, low);
            high = mix32(input, offset + 16, offset, TAIL_KEYS[key + 2], TAIL_KEYS[key + 3], seed, high);
        }

        low = mix32(input, length - 16, length - 32, LAST_0, LAST_1, -seed, low);
        high = mix32(input, length - 32, length - 16, LAST_2, LAST_3, -seed, high);

        return finish128(low, high, length, seed);
    }

    private static long[] finish128(long low, long high, int length, long seed) {
        long combined = low * PRIME1 + high * PRIME4 + (length - seed) * PRIME2;
        return new long[] {avalanche(low + high), -avalanche(combined)};
    }

    private static long fold(long lo, long hi) {
        return (lo * hi) ^ highProduct(lo, hi);
    }

    // XXH3 applies the alternating seed before reading an unaligned secret word.
    private static long shiftedWord(int offset, long seed) {
        int word = offset / Long.BYTES;
        int shift = (offset % Long.BYTES) * Byte.SIZE;
        return ((SECRET[word] + seed) >>> shift) | ((SECRET[word + 1] - seed) << (Long.SIZE - shift));
    }

    private static long merge(long first, long second, int offset, long seed) {
        return fold(first ^ shiftedWord(offset, seed), second ^ shiftedWord(offset + 8, -seed));
    }

    private static long multiplyHalves(long value) {
        return (value & 0xffffffffL) * (value >>> 32);
    }

    // Up to one block, stripes only add to the accumulators. Start with the overlapping
    // last stripe and keep the eight lanes in locals so the loop needs no scratch array.
    private static long block(byte[] input, long seed, long[] output) {
        int last = input.length - 64;
        long x0 = (long) LONG.get(input, last);
        long x1 = (long) LONG.get(input, last + 8);
        long x2 = (long) LONG.get(input, last + 16);
        long x3 = (long) LONG.get(input, last + 24);
        long x4 = (long) LONG.get(input, last + 32);
        long x5 = (long) LONG.get(input, last + 40);
        long x6 = (long) LONG.get(input, last + 48);
        long x7 = (long) LONG.get(input, last + 56);

        long a0 = 0xc2b2ae3dL + x1 + multiplyHalves(x0 ^ shiftedWord(121, -seed));
        long a1 = PRIME1 + x0 + multiplyHalves(x1 ^ shiftedWord(129, seed));
        long a2 = PRIME2 + x3 + multiplyHalves(x2 ^ shiftedWord(137, -seed));
        long a3 = PRIME3 + x2 + multiplyHalves(x3 ^ shiftedWord(145, seed));
        long a4 = PRIME4 + x5 + multiplyHalves(x4 ^ shiftedWord(153, -seed));
        long a5 = 0x85ebca77L + x4 + multiplyHalves(x5 ^ shiftedWord(161, seed));
        long a6 = 0x27d4eb2f165667c5L + x7 + multiplyHalves(x6 ^ shiftedWord(169, -seed));
        long a7 = 0x9e3779b1L + x6 + multiplyHalves(x7 ^ shiftedWord(177, seed));

        for (int offset = 0; offset < last; offset += 64) {
            int key = offset / 64;
            long delta = (key & 1) == 0 ? seed : -seed;

            x0 = (long) LONG.get(input, offset);
            x1 = (long) LONG.get(input, offset + 8);
            x2 = (long) LONG.get(input, offset + 16);
            x3 = (long) LONG.get(input, offset + 24);
            x4 = (long) LONG.get(input, offset + 32);
            x5 = (long) LONG.get(input, offset + 40);
            x6 = (long) LONG.get(input, offset + 48);
            x7 = (long) LONG.get(input, offset + 56);

            a0 += x1 + multiplyHalves(x0 ^ (SECRET[key] + delta));
            a1 += x0 + multiplyHalves(x1 ^ (SECRET[key + 1] - delta));
            a2 += x3 + multiplyHalves(x2 ^ (SECRET[key + 2] + delta));
            a3 += x2 + multiplyHalves(x3 ^ (SECRET[key + 3] - delta));
            a4 += x5 + multiplyHalves(x4 ^ (SECRET[key + 4] + delta));
            a5 += x4 + multiplyHalves(x5 ^ (SECRET[key + 5] - delta));
            a6 += x7 + multiplyHalves(x6 ^ (SECRET[key + 6] + delta));
            a7 += x6 + multiplyHalves(x7 ^ (SECRET[key + 7] - delta));
        }

        long low =
                avalanche(
                        input.length * PRIME1
                                + merge(a0, a1, 11, -seed)
                                + merge(a2, a3, 27, -seed)
                                + merge(a4, a5, 43, -seed)
                                + merge(a6, a7, 59, -seed));
        if (output != null) {
            output[0] = low;
            output[1] =
                    avalanche(
                            ~(input.length * PRIME2)
                                    + merge(a0, a1, 117, seed)
                                    + merge(a2, a3, 133, seed)
                                    + merge(a4, a5, 149, seed)
                                    + merge(a6, a7, 165, seed));
        }

        return low;
    }

    private static long mix32(byte[] input, int first, int second, long key1, long key2, long seed, long acc) {
        long sum = (long) LONG.get(input, second) + (long) LONG.get(input, second + 8);
        return (acc + mix16(input, first, key1, key2, seed)) ^ sum;
    }

    private static long mix16(byte[] input, int offset, long key1, long key2, long seed) {
        long x = (long) LONG.get(input, offset) ^ (key1 + seed);
        long y = (long) LONG.get(input, offset + 8) ^ (key2 - seed);
        return fold(x, y);
    }

    private static long avalanche(long hash) {
        hash ^= hash >>> 37;
        hash *= 0x165667919e3779f9L;
        return hash ^ (hash >>> 32);
    }

    // Resolve the JDK intrinsic once while keeping the JAR compatible with Java 17.
    private static MethodHandle unsignedMultiplyHigh() {
        try {
            return MethodHandles.publicLookup()
                    .findStatic(
                            Math.class,
                            "unsignedMultiplyHigh",
                            MethodType.methodType(long.class, long.class, long.class));
        } catch (NoSuchMethodException | IllegalAccessException unavailable) {
            return null;
        }
    }

    private static long highProduct(long x, long y) {
        if (UNSIGNED_HIGH == null) {
            return Math.multiplyHigh(x, y) + ((x >> 63) & y) + ((y >> 63) & x);
        }

        try {
            return (long) UNSIGNED_HIGH.invokeExact(x, y);
        } catch (Throwable failure) {
            throw new AssertionError(failure);
        }
    }
}
