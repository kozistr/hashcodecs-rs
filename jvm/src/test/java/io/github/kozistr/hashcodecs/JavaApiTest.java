package io.github.kozistr.hashcodecs;

import static java.nio.charset.StandardCharsets.US_ASCII;
import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

import org.junit.jupiter.api.Test;

class JavaApiTest {
    @Test
    void oneShotCalls() {
        byte[] input = "hello".getBytes(US_ASCII);

        assertArrayEquals("aGVsbG8=".getBytes(US_ASCII), Hashcodecs.encode(input));
        assertEquals(0x248bfa47, Hashcodecs.murmur3X86_32(input, 0));
        assertArrayEquals(new long[] {0x6001c324468d497fL, 0x99aa06d3014798d8L}, Hashcodecs.xxh3_128(new byte[0], 0));
    }

    @Test
    void nullInputThrows() {
        assertThrows(NullPointerException.class, () -> Hashcodecs.encode(null));
        assertThrows(NullPointerException.class, () -> Hashcodecs.decode(null));
        assertThrows(NullPointerException.class, () -> Hashcodecs.murmur3X86_32(null, 0));
        assertThrows(NullPointerException.class, () -> Hashcodecs.murmur3X86_128(null, 0));
        assertThrows(NullPointerException.class, () -> Hashcodecs.murmur3X64_128(null, 0));
        assertThrows(NullPointerException.class, () -> Hashcodecs.xxh3_64(null, 0));
        assertThrows(NullPointerException.class, () -> Hashcodecs.xxh3_128(null, 0));
    }
}
