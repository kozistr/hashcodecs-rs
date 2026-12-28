package io.github.kozistr.hashcodecs;

import java.lang.invoke.MethodHandles;
import java.lang.invoke.VarHandle;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

/** Scalar Base64 for short inputs and the tails of vector blocks. */
final class ScalarBase64 {
    private static final byte[] STANDARD =
            "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".getBytes(StandardCharsets.US_ASCII);
    private static final byte[] URL_SAFE =
            "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".getBytes(StandardCharsets.US_ASCII);
    private static final VarHandle INT = MethodHandles.byteArrayViewVarHandle(int[].class, ByteOrder.LITTLE_ENDIAN);
    private static final short[] STANDARD_PAIRS = pairs(STANDARD);
    private static final short[] URL_SAFE_PAIRS = pairs(URL_SAFE);
    private static final int[] STANDARD_VALUES = values(STANDARD);
    private static final int[] URL_SAFE_VALUES = values(URL_SAFE);

    private ScalarBase64() {}

    // A 12-bit index selects two ASCII characters in little-endian order.
    private static short[] pairs(byte[] alphabet) {
        short[] table = new short[4096];
        for (int i = 0; i < table.length; i++) {
            table[i] = (short) (alphabet[i >>> 6] | (alphabet[i & 63] << 8));
        }

        return table;
    }

    // Each symbol contributes bits to the three output bytes. Invalid entries set the sign bit.
    private static int[] values(byte[] alphabet) {
        int[] table = new int[4 * 256];
        Arrays.fill(table, -1);
        for (int i = 0; i < alphabet.length; i++) {
            int symbol = alphabet[i];
            table[symbol] = (i << 2);
            table[256 + symbol] = (i >>> 4) | ((i & 15) << 12);
            table[512 + symbol] = ((i >>> 2) << 8) | ((i & 3) << 22);
            table[768 + symbol] = i << 16;
        }

        return table;
    }

    private static int encodeTriple(short[] pairs, int bits) {
        return (pairs[bits >>> 12] & 0xffff) | (pairs[bits & 4095] << 16);
    }

    static void encode(byte[] input, byte[] output, boolean urlSafe, int source, int destination) {
        int length = input.length;
        short[] pairs = urlSafe ? URL_SAFE_PAIRS : STANDARD_PAIRS;

        while (source <= length - 4) {
            int bits = Integer.reverseBytes((int) INT.get(input, source)) >>> 8;
            INT.set(output, destination, encodeTriple(pairs, bits));
            source += 3;
            destination += 4;
        }

        if (source == length) {
            return;
        }

        byte[] alphabet = urlSafe ? URL_SAFE : STANDARD;
        int a = input[source] & 0xff;
        int b = source + 1 < length ? input[source + 1] & 0xff : 0;
        int c = source + 2 < length ? input[source + 2] & 0xff : 0;

        output[destination] = alphabet[a >>> 2];
        output[destination + 1] = alphabet[((a & 3) << 4) | (b >>> 4)];
        output[destination + 2] = source + 1 < length ? alphabet[((b & 15) << 2) | (c >>> 6)] : (byte) '=';
        output[destination + 3] = source + 2 < length ? alphabet[c & 63] : (byte) '=';
    }

    static void decode(byte[] input, byte[] output, boolean urlSafe, int source, int destination) {
        int[] table = urlSafe ? URL_SAFE_VALUES : STANDARD_VALUES;
        int invalid = 0;

        // Each little-endian store overlaps the next group by one byte.
        while (destination <= output.length - 4) {
            int word = (int) INT.get(input, source);
            int bits =
                    table[word & 255]
                            | table[256 + ((word >>> 8) & 255)]
                            | table[512 + ((word >>> 16) & 255)]
                            | table[768 + (word >>> 24)];
            invalid |= bits;
            INT.set(output, destination, bits);
            source += 4;
            destination += 3;
        }

        int remaining = output.length - destination;
        if (remaining != 0) {
            int word = (int) INT.get(input, source);
            int bits = table[word & 255] | table[256 + ((word >>> 8) & 255)];
            if (remaining >= 2) {
                bits |= table[512 + ((word >>> 16) & 255)];
            }

            if (remaining == 3) {
                bits |= table[768 + (word >>> 24)];
            }

            invalid |= bits;
            output[destination++] = (byte) bits;
            if (remaining >= 2) {
                output[destination++] = (byte) (bits >>> 8);
            }

            if (remaining == 3) {
                output[destination] = (byte) (bits >>> 16);
            }
        }

        if (invalid < 0) {
            throw new IllegalArgumentException("invalid Base64 input");
        }
    }
}
