package io.github.kozistr.hashcodecs;

import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.invoke.VarHandle;
import java.nio.ByteOrder;

/** XXH3's 17–128 byte path, using the same secret words as the Rust core. */
final class Xxh3 {
    private static final VarHandle LONG = MethodHandles.byteArrayViewVarHandle(long[].class, ByteOrder.LITTLE_ENDIAN);
    private static final MethodHandle UNSIGNED_HIGH = unsignedMultiplyHigh();
    private static final long PRIME1 = 0x9e3779b185ebca87L;
    private static final long PRIME2 = 0xc2b2ae3d27d4eb4fL;
    private static final long PRIME4 = 0x85ebca77c2b2ae63L;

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

    private Xxh3() {}

    static long hash64(byte[] input, long seed) {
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

    static long[] hash128(byte[] input, long seed) {
        int length = input.length;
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

        long combined = low * PRIME1 + high * PRIME4 + (length - seed) * PRIME2;
        return new long[] {avalanche(low + high), -avalanche(combined)};
    }

    private static long mix32(byte[] input, int first, int second, long key1, long key2, long seed, long acc) {
        long sum = (long) LONG.get(input, second) + (long) LONG.get(input, second + 8);
        return (acc + mix16(input, first, key1, key2, seed)) ^ sum;
    }

    private static long mix16(byte[] input, int offset, long key1, long key2, long seed) {
        long x = (long) LONG.get(input, offset) ^ (key1 + seed);
        long y = (long) LONG.get(input, offset + 8) ^ (key2 - seed);
        return (x * y) ^ highProduct(x, y);
    }

    private static long avalanche(long hash) {
        hash ^= hash >>> 37;
        hash *= 0x165667919e3779f9L;
        return hash ^ (hash >>> 32);
    }

    // Resolve the JDK intrinsic once while keeping the JAR compatible with Java 17.
    private static MethodHandle unsignedMultiplyHigh() {
        try {
            return MethodHandles.publicLookup().findStatic(
                Math.class, "unsignedMultiplyHigh", MethodType.methodType(long.class, long.class, long.class)
            );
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
