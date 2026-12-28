package io.github.kozistr.hashcodecs

import java.util.Base64
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith

class HashcodecsTest {
    @Test
    fun base64MatchesJdkAtBlockBoundaries() {
        val lengths = listOf(
            0, 1, 2, 3, 4, 15, 16, 17, 23, 24, 25, 31, 32, 33, 47, 48, 49, 63, 64, 65,
            95, 96, 97, 127, 128, 129, 4096, 1048576,
        )
        for (length in lengths) {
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
        for (length in listOf(128, 132, 172, 176, 4096)) {
            val input = ByteArray(length) { 'A'.code.toByte() }
            input[length - 1] = '!'.code.toByte()
            assertFailsWith<IllegalArgumentException>("length $length") { Hashcodecs.decode(input) }
            assertFailsWith<IllegalArgumentException>("length $length") { Hashcodecs.decode(input, true) }
        }
    }

    @Test
    fun base64ValidatesEveryByteInVectorAndTail() {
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
    fun hashBlockBoundariesMatchRust() {
        data class Vector(
            val length: Int,
            val murmur32: Int,
            val murmurLow: Long,
            val murmurHigh: Long,
            val xxh64: Long,
            val xxhLow: Long,
            val xxhHigh: Long,
        )

        val vectors = listOf(
            Vector(17, 1039063979, -1673862910570725033L, -3491299803896207070L,
                -8258924987538623694L, 5472563696074661663L, -6492833952749325161L),
            Vector(33, -63225546, 3053409342646887586L, -1362579259321039966L,
                4247894933558138242L, -2969006694177511725L, -5655019321154420382L),
            Vector(64, 284624465, -178992962210326852L, -1053983969666191883L,
                -3374215874803188927L, 2731960055653789011L, -4144844871812115835L),
            Vector(65, -1612311848, 7550021560396327944L, 7922577151242032987L,
                1516063429493088564L, -7894840499195797758L, 3864965446301029785L),
            Vector(97, -2099124947, 5535491093665858303L, 7625040760445236379L,
                4718208255477663095L, -6816403022884653614L, 1743639749993785313L),
            Vector(128, 277018628, 748064866456906890L, -8977538642809411093L,
                1213214453316312232L, -3827284812190040250L, 6585247353568297816L),
            Vector(129, 566518036, 7822643195786444612L, 1865307785696319789L,
                2579344593206209923L, 5148224788868466677L, 8294439539765398381L),
        )
        for (v in vectors) {
            val input = ByteArray(v.length) { (it * 197 + 251).toByte() }
            val message = "length ${v.length}"
            assertEquals(v.murmur32, Hashcodecs.murmur3X86_32(input, -1), message)
            assertContentEquals(longArrayOf(v.murmurLow, v.murmurHigh), Hashcodecs.murmur3X64_128(input, -1), message)
            assertEquals(v.xxh64, Hashcodecs.xxh3_64(input, -1), message)
            assertContentEquals(longArrayOf(v.xxhLow, v.xxhHigh), Hashcodecs.xxh3_128(input, -1), message)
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
