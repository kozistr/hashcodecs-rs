package io.github.kozistr.hashcodecs;

import static jdk.incubator.vector.VectorOperators.AND;
import static jdk.incubator.vector.VectorOperators.GT;
import static jdk.incubator.vector.VectorOperators.LSHL;
import static jdk.incubator.vector.VectorOperators.LSHR;
import static jdk.incubator.vector.VectorOperators.NE;

import jdk.incubator.vector.ByteVector;
import jdk.incubator.vector.IntVector;
import jdk.incubator.vector.ShortVector;
import jdk.incubator.vector.VectorShuffle;

/** Short, padded Base64 on the JVM. The caller provides the exact output size. */
final class VectorBase64 {
    // Four triples become four groups of four ASCII bytes. Each triple abc is shuffled to bacb.
    private static final VectorShuffle<Byte> EXPAND =
            VectorShuffle.fromValues(ByteVector.SPECIES_128, 1, 0, 2, 1, 4, 3, 5, 4, 7, 6, 8, 7, 10, 9, 11, 10);
    private static final VectorShuffle<Byte> PACK =
            VectorShuffle.fromValues(ByteVector.SPECIES_128, 2, 1, 0, 6, 5, 4, 10, 9, 8, 14, 13, 12, 0, 0, 0, 0);
    private static final ShortVector ALIGN =
            IntVector.broadcast(IntVector.SPECIES_128, 0x00100001).reinterpretAsShorts();
    private static final ShortVector SHIFT =
            IntVector.broadcast(IntVector.SPECIES_128, 0x01000010).reinterpretAsShorts();

    private static final ByteVector STANDARD_OFFSETS =
            bytes(65, 71, -4, -4, -4, -4, -4, -4, -4, -4, -4, -4, -19, -16, 0, 0);
    private static final ByteVector URL_SAFE_OFFSETS =
            bytes(65, 71, -4, -4, -4, -4, -4, -4, -4, -4, -4, -4, -17, 32, 0, 0);

    // The high and low nibble tables share a bit for every invalid character.
    private static final ByteVector STANDARD_HIGH = bytes(32, 32, 1, 2, 4, 8, 4, 8, 32, 32, 32, 32, 32, 32, 32, 32);
    private static final ByteVector STANDARD_LOW =
            bytes(37, 33, 33, 33, 33, 33, 33, 33, 33, 33, 35, 42, 43, 43, 43, 42);
    private static final ByteVector URL_SAFE_HIGH = bytes(32, 32, 1, 2, 4, 8, 4, 16, 32, 32, 32, 32, 32, 32, 32, 32);
    private static final ByteVector URL_SAFE_LOW =
            bytes(37, 33, 33, 33, 33, 33, 33, 33, 33, 33, 35, 59, 59, 58, 59, 51);
    // Move the low nibbles of '-', '/' and '_' to distinguish them from the other symbols.
    private static final ByteVector NIBBLE_SHIFT = bytes(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 0, 11);
    private static final ByteVector DECODE_OFFSETS =
            bytes(224, 185, 19, 4, 191, 191, 185, 185, 0, 0, 17, 0, 191, 16, 185, 191);

    private VectorBase64() {}

    private static ByteVector bytes(int... values) {
        byte[] table = new byte[16];
        for (int i = 0; i < table.length; i++) {
            table[i] = (byte) values[i];
        }

        return ByteVector.fromArray(ByteVector.SPECIES_128, table, 0);
    }

    static void encode(byte[] input, byte[] output, boolean urlSafe) {
        int length = input.length;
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

        ScalarBase64.encode(input, output, urlSafe, source, destination);
    }

    static void decode(byte[] input, byte[] output, boolean urlSafe) {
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

        if (errors.compare(NE, (byte) 0).anyTrue()) {
            throw new IllegalArgumentException("invalid Base64 input");
        }

        ScalarBase64.decode(input, output, urlSafe, source, destination);
    }
}
