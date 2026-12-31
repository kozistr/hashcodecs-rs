package io.github.kozistr.hashcodecs

import com.dynatrace.hash4j.hashing.Hashing
import java.lang.reflect.InvocationTargetException
import java.util.Base64
import kotlin.random.Random
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertIs
import kotlin.test.assertNotSame

class HashcodecsTest {
    @Test
    fun emptyResultsAreFreshArrays() {
        val empty = ByteArray(0)
        for (urlSafe in listOf(false, true)) {
            assertNotSame(Hashcodecs.encode(empty, urlSafe), Hashcodecs.encode(empty, urlSafe))
            assertNotSame(Hashcodecs.decode(empty, urlSafe), Hashcodecs.decode(empty, urlSafe))
        }
    }

    @Test
    fun base64MatchesJdkAtBlockBoundaries() {
        for (length in (0..1025) + (3070..3075) + (6142..6147) + 1048576) {
            val input = ByteArray(length) { (it * 197 + 251).toByte() }
            val standard = Base64.getEncoder().encode(input)
            val urlSafe = Base64.getUrlEncoder().encode(input)

            assertContentEquals(standard, Hashcodecs.encode(input), "standard length $length")
            assertContentEquals(input, Hashcodecs.decode(standard), "standard length $length")
            assertContentEquals(urlSafe, Hashcodecs.encode(input, true), "URL-safe length $length")
            assertContentEquals(input, Hashcodecs.decode(urlSafe, true), "URL-safe length $length")
        }
    }

    @Test
    fun decodeChecksPaddingAndAlphabet() {
        for (invalid in listOf("A", "AA", "AAA", "A===", "AA=A", "AA==AAAA", "A A=", "AA\n=", "AA!=", "é==")) {
            assertFailsWith<IllegalArgumentException>(invalid) { Hashcodecs.decode(invalid.encodeToByteArray()) }
            assertFailsWith<IllegalArgumentException>(invalid) { Hashcodecs.decode(invalid.encodeToByteArray(), true) }
        }
        assertFailsWith<IllegalArgumentException> { Hashcodecs.decode("-_8=".encodeToByteArray()) }
        assertFailsWith<IllegalArgumentException> { Hashcodecs.decode("+/8=".encodeToByteArray(), true) }
        assertContentEquals(byteArrayOf(0), Hashcodecs.decode("AB==".encodeToByteArray()))
    }

    @Test
    fun malformedTailAfterValidBlocksThrows() {
        for (length in listOf(128, 132, 172, 176, 1024, 1028, 4092, 4096, 4100, 8188, 8192, 8196)) {
            val input = ByteArray(length) { 'A'.code.toByte() }
            input[length - 1] = '!'.code.toByte()
            assertFailsWith<IllegalArgumentException>("length $length") { Hashcodecs.decode(input) }
            assertFailsWith<IllegalArgumentException>("length $length") { Hashcodecs.decode(input, true) }
        }
    }

    @Test
    fun decodeRejectsShortDestinationBeforeWritingMultipleBlocks() {
        val decode = Hashcodecs::class.java.getDeclaredMethod(
            "decodeInto",
            ByteArray::class.java,
            Int::class.java,
            Boolean::class.java,
            ByteArray::class.java,
            Int::class.java,
        )
        decode.isAccessible = true

        val input = ByteArray(16 * 1024) { 'A'.code.toByte() }
        val expectedSize = 12 * 1024
        val output = ByteArray(expectedSize - 1) { 1 }

        val failure = assertFailsWith<InvocationTargetException> {
            decode.invoke(null, input, input.size, false, output, expectedSize)
        }

        assertIs<IllegalArgumentException>(failure.cause)
        assertContentEquals(ByteArray(output.size) { 1 }, output)
    }

    @Test
    fun rejectsPaddingBeforeTheFinalBlock() {
        for (boundary in listOf(4096, 8192)) {
            val input = ByteArray(boundary + 4) { 'A'.code.toByte() }
            for (padding in 1..2) {
                input.fill('='.code.toByte(), boundary - padding, boundary)
                assertFailsWith<IllegalArgumentException> { Hashcodecs.decode(input) }
                assertFailsWith<IllegalArgumentException> { Hashcodecs.decode(input, true) }
            }
        }
    }

    @Test
    fun base64ValidatesEveryByteInBlocksAndTail() {
        val input = ByteArray(88) { 'A'.code.toByte() }
        for (urlSafe in listOf(false, true)) {
            val decoder = if (urlSafe) Base64.getUrlDecoder() else Base64.getDecoder()
            for (offset in listOf(0, 15, 16, 79, 80, 85)) {
                for (value in 0..255) {
                    input[offset] = value.toByte()
                    val message = "urlSafe=$urlSafe offset=$offset byte=$value"
                    val expected = runCatching { decoder.decode(input) }.getOrNull()
                    if (expected == null) {
                        assertFailsWith<IllegalArgumentException>(message) { Hashcodecs.decode(input, urlSafe) }
                    } else {
                        assertContentEquals(expected, Hashcodecs.decode(input, urlSafe), message)
                    }
                }
                input[offset] = 'A'.code.toByte()
            }
        }
    }

    @Test
    fun hashesMatchHash4jAcrossBlockBoundaries() {
        val random = Random(42)
        for (seed in listOf(0L, -1L, Long.MIN_VALUE, 0x123456789abcdef0L)) {
            val murmur32 = Hashing.murmur3_32(seed.toInt())
            val murmur128 = Hashing.murmur3_128(seed.toInt())
            val xxh64 = Hashing.xxh3_64(seed)
            val xxh128 = Hashing.xxh3_128(seed)

            for (length in (0..1025) + (4095..4097) + (8191..8193)) {
                val input = random.nextBytes(length)
                val message = "length $length, seed $seed"
                assertEquals(murmur32.hashBytesToInt(input), Hashcodecs.murmur3X86_32(input, seed.toInt()), message)
                val murmur = murmur128.hashBytesTo128Bits(input)
                assertContentEquals(
                    longArrayOf(murmur.leastSignificantBits, murmur.mostSignificantBits),
                    Hashcodecs.murmur3X64_128(input, seed.toInt()),
                    message,
                )
                assertEquals(xxh64.hashBytesToLong(input), Hashcodecs.xxh3_64(input, seed), message)
                val xxh = xxh128.hashBytesTo128Bits(input)
                assertContentEquals(
                    longArrayOf(xxh.leastSignificantBits, xxh.mostSignificantBits),
                    Hashcodecs.xxh3_128(input, seed),
                    message,
                )
            }
        }
    }

    @Test
    fun hashesPreserveSeedBitsAndWordOrder() {
        val input = "hello".encodeToByteArray()
        assertEquals(0x237b85cb, Hashcodecs.murmur3X86_32(input, -1))
        assertContentEquals(
            intArrayOf(0x3b499a9e, 0x6cd8784b, 0x2401d747, 0x2401d747),
            Hashcodecs.murmur3X86_128(input, -1),
        )
        assertContentEquals(
            longArrayOf(0x347bad75d7575e14, 0xd940b3d7b5fb075cuL.toLong()),
            Hashcodecs.murmur3X64_128(input, -1),
        )
        assertEquals(0x241e5d5372565724, Hashcodecs.xxh3_64(input, -1))
        assertContentEquals(
            longArrayOf(0x7e4d66691b80364d, 0xf7209d113313b887uL.toLong()),
            Hashcodecs.xxh3_128(input, -1),
        )
    }
}
