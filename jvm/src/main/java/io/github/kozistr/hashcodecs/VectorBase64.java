package io.github.kozistr.hashcodecs;

import static jdk.incubator.vector.VectorOperators.AND;
import static jdk.incubator.vector.VectorOperators.GT;
import static jdk.incubator.vector.VectorOperators.LSHL;
import static jdk.incubator.vector.VectorOperators.LSHR;
import static jdk.incubator.vector.VectorOperators.NE;

import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import jdk.incubator.vector.ByteVector;
import jdk.incubator.vector.IntVector;
import jdk.incubator.vector.ShortVector;
import jdk.incubator.vector.VectorShuffle;

/** Short, padded Base64 on the JVM. The caller checks the length before allocating the result. */
final class VectorBase64 {
    private static final byte[] STANDARD =
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".getBytes(StandardCharsets.US_ASCII);
    private static final byte[] URL_SAFE =
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".getBytes(StandardCharsets.US_ASCII);
    private static final int[] STANDARD_VALUES = values(STANDARD);
    private static final int[] URL_SAFE_VALUES = values(URL_SAFE);

    // Four triples become four groups of four ASCII bytes. Each triple abc is shuffled to bacb.
    private static final VectorShuffle<Byte> EXPAND = VectorShuffle.fromValues(
        ByteVector.SPECIES_128, 1, 0, 2, 1, 4, 3, 5, 4, 7, 6, 8, 7, 10, 9, 11, 10
    );
    private static final VectorShuffle<Byte> PACK = VectorShuffle.fromValues(
        ByteVector.SPECIES_128, 2, 1, 0, 6, 5, 4, 10, 9, 8, 14, 13, 12, 0, 0, 0, 0
    );
    private static final ShortVector ALIGN = IntVector.broadcast(IntVector.SPECIES_128, 0x00100001).reinterpretAsShorts();
    private static final ShortVector SHIFT = IntVector.broadcast(IntVector.SPECIES_128, 0x01000010).reinterpretAsShorts();

    private static final ByteVector STANDARD_OFFSETS = bytes(65, 71, -4, -4, -4, -4, -4, -4, -4, -4, -4, -4, -19, -16, 0, 0);
    private static final ByteVector URL_SAFE_OFFSETS = bytes(65, 71, -4, -4, -4, -4, -4, -4, -4, -4, -4, -4, -17, 32, 0, 0);

    // The high and low nibble tables share a bit for every invalid character.
    private static final ByteVector STANDARD_HIGH = bytes(32, 32, 1, 2, 4, 8, 4, 8, 32, 32, 32, 32, 32, 32, 32, 32);
    private static final ByteVector STANDARD_LOW = bytes(37, 33, 33, 33, 33, 33, 33, 33, 33, 33, 35, 42, 43, 43, 43, 42);
    private static final ByteVector URL_SAFE_HIGH = bytes(32, 32, 1, 2, 4, 8, 4, 16, 32, 32, 32, 32, 32, 32, 32, 32);
    private static final ByteVector URL_SAFE_LOW = bytes(37, 33, 33, 33, 33, 33, 33, 33, 33, 33, 35, 59, 59, 58, 59, 51);
    // Move the low nibbles of '-', '/' and '_' to distinguish them from the other symbols.
    private static final ByteVector NIBBLE_SHIFT = bytes(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 0, 11);
    private static final ByteVector DECODE_OFFSETS = bytes(224, 185, 19, 4, 191, 191, 185, 185, 0, 0, 17, 0, 191, 16, 185, 191);

    private VectorBase64() {}

    private static ByteVector bytes(int... values) {
        byte[] table = new byte[16];
        for (int i = 0; i < table.length; i++) {
            table[i] = (byte) values[i];
        }
        return ByteVector.fromArray(ByteVector.SPECIES_128, table, 0);
    }

    private static int[] values(byte[] alphabet) {
        int[] table = new int[256];
        Arrays.fill(table, -1);
        for (int i = 0; i < alphabet.length; i++) {
            table[alphabet[i]] = i;
        }
        return table;
    }

    static byte[] encode(byte[] input, boolean urlSafe) {
        int length = input.length;
        byte[] output = new byte[(length + 2) / 3 * 4];
        ByteVector offsets = urlSafe ? URL_SAFE_OFFSETS : STANDARD_OFFSETS;
        int source = 0;
        int destination = 0;
        while (source <= length - 16) {
            ByteVector shuffled = ByteVector.fromArray(ByteVector.SPECIES_128, input, source).rearrange(EXPAND);
            ShortVector words = shuffled.reinterpretAsShorts();
            ShortVector upper = words.mul(ALIGN).lanewise(LSHR, 10);
            ShortVector lower = shuffled.reinterpretAsInts().lanewise(AND, 0x003f03f0).reinterpretAsShorts().mul(SHIFT);
            ByteVector indices = upper.or(lower).reinterpretAsBytes();
            ByteVector lookup = indices.sub((byte) 51).max((byte) 0).add((byte) 1, indices.compare(GT, (byte) 25));
            lookup.selectFrom(offsets).add(indices).intoArray(output, destination);
            source += 12;
            destination += 16;
        }

        byte[] alphabet = urlSafe ? URL_SAFE : STANDARD;
        while (source < length) {
            int bits = (input[source] & 0xff) << 16;
            if (source + 1 < length) {
                bits |= (input[source + 1] & 0xff) << 8;
            }
            if (source + 2 < length) {
                bits |= input[source + 2] & 0xff;
            }
            output[destination] = alphabet[bits >>> 18];
            output[destination + 1] = alphabet[(bits >>> 12) & 63];
            output[destination + 2] = source + 1 < length ? alphabet[(bits >>> 6) & 63] : (byte) '=';
            output[destination + 3] = source + 2 < length ? alphabet[bits & 63] : (byte) '=';
            source += 3;
            destination += 4;
        }
        return output;
    }

    static byte[] decode(byte[] input, boolean urlSafe) {
        int length = input.length;
        if (length == 0) {
            return new byte[0];
        }
        int end = length;
        if (input[length - 1] == '=') {
            end--;
            if (input[length - 2] == '=') {
                end--;
            }
        }
        byte[] output = new byte[length / 4 * 3 - (length - end)];
        ByteVector highClasses = urlSafe ? URL_SAFE_HIGH : STANDARD_HIGH;
        ByteVector lowClasses = urlSafe ? URL_SAFE_LOW : STANDARD_LOW;
        ByteVector errors = ByteVector.zero(ByteVector.SPECIES_128);
        int source = 0;
        int destination = 0;
        // Each store writes 12 decoded bytes and four bytes overwritten by the next block or tail.
        while (destination <= output.length - 16) {
            ByteVector symbols = ByteVector.fromArray(ByteVector.SPECIES_128, input, source);
            ByteVector high = symbols.reinterpretAsShorts().lanewise(LSHR, 4).reinterpretAsBytes().and((byte) 15);
            ByteVector low = symbols.and((byte) 15);
            errors = errors.or(high.selectFrom(highClasses).and(low.selectFrom(lowClasses)));
            ByteVector lookup = high.add(low.selectFrom(NIBBLE_SHIFT)).and((byte) 15);
            IntVector indices = symbols.add(lookup.selectFrom(DECODE_OFFSETS)).reinterpretAsInts();
            IntVector pairs = indices.lanewise(LSHL, 6).and(0x0fc00fc0).or(indices.lanewise(LSHR, 8).and(0x003f003f));
            IntVector bits = pairs.lanewise(LSHL, 12).or(pairs.lanewise(LSHR, 16));
            bits.reinterpretAsBytes().rearrange(PACK).intoArray(output, destination);
            source += 16;
            destination += 12;
        }

        int[] table = urlSafe ? URL_SAFE_VALUES : STANDARD_VALUES;
        int invalid = 0;
        while (source < length - 4) {
            int a = table[input[source] & 0xff];
            int b = table[input[source + 1] & 0xff];
            int c = table[input[source + 2] & 0xff];
            int d = table[input[source + 3] & 0xff];
            invalid |= a | b | c | d;
            output[destination++] = (byte) ((a << 2) | (b >>> 4));
            output[destination++] = (byte) ((b << 4) | (c >>> 2));
            output[destination++] = (byte) ((c << 6) | d);
            source += 4;
        }
        int a = table[input[source] & 0xff];
        int b = table[input[source + 1] & 0xff];
        int c = source + 2 < end ? table[input[source + 2] & 0xff] : 0;
        int d = source + 3 < end ? table[input[source + 3] & 0xff] : 0;
        if ((invalid | a | b | c | d) < 0 || errors.compare(NE, (byte) 0).anyTrue()) {
            throw new IllegalArgumentException("invalid Base64 input");
        }
        output[destination++] = (byte) ((a << 2) | (b >>> 4));
        if (source + 2 < end) {
            output[destination++] = (byte) ((b << 4) | (c >>> 2));
        }
        if (source + 3 < end) {
            output[destination] = (byte) ((c << 6) | d);
        }
        return output;
    }
}
