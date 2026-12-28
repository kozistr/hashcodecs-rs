package io.github.kozistr.hashcodecs;

import com.dynatrace.hash4j.hashing.HashValue128;
import com.dynatrace.hash4j.hashing.Hasher128;
import com.dynatrace.hash4j.hashing.Hasher32;
import com.dynatrace.hash4j.hashing.Hasher64;
import com.dynatrace.hash4j.hashing.Hashing;
import com.google.common.hash.HashCode;
import com.google.common.hash.HashFunction;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.Base64;
import java.util.Random;
import java.util.concurrent.TimeUnit;
import net.openhft.hashing.LongHashFunction;
import net.openhft.hashing.LongTupleHashFunction;
import org.apache.commons.codec.digest.MurmurHash3;
import org.openjdk.jmh.annotations.Benchmark;
import org.openjdk.jmh.annotations.BenchmarkMode;
import org.openjdk.jmh.annotations.Fork;
import org.openjdk.jmh.annotations.Measurement;
import org.openjdk.jmh.annotations.Mode;
import org.openjdk.jmh.annotations.Param;
import org.openjdk.jmh.annotations.Scope;
import org.openjdk.jmh.annotations.Setup;
import org.openjdk.jmh.annotations.State;
import org.openjdk.jmh.annotations.TearDown;
import org.openjdk.jmh.annotations.Threads;
import org.openjdk.jmh.annotations.Warmup;

@State(Scope.Thread)
@BenchmarkMode(Mode.Throughput)
@Threads(1)
@Fork(
        value = 1,
        jvmArgsAppend = {
            "--add-modules=jdk.incubator.vector",
            "-Xms256m",
            "-Xmx256m",
            "-XX:ActiveProcessorCount=1",
        })
@Warmup(iterations = 3, time = 200, timeUnit = TimeUnit.MILLISECONDS)
@Measurement(iterations = 5, time = 200, timeUnit = TimeUnit.MILLISECONDS)
public class HashcodecsBenchmarks {
    private static final int SEED = 42;
    private static final Hasher32 HASH4J_MURMUR32 = Hashing.murmur3_32(SEED);
    private static final Hasher128 HASH4J_MURMUR128 = Hashing.murmur3_128(SEED);
    private static final Hasher64 HASH4J_XXH64 = Hashing.xxh3_64(SEED);
    private static final Hasher128 HASH4J_XXH128 = Hashing.xxh3_128(SEED);

    private static final HashFunction GUAVA_MURMUR32 = com.google.common.hash.Hashing.murmur3_32_fixed(SEED);
    private static final HashFunction GUAVA_MURMUR128 = com.google.common.hash.Hashing.murmur3_128(SEED);

    private static final LongHashFunction OPENHFT_XXH64 = LongHashFunction.xx3(SEED);
    private static final LongTupleHashFunction OPENHFT_XXH128 = LongTupleHashFunction.xx128(SEED);
    private static final LongTupleHashFunction OPENHFT_MURMUR128 = LongTupleHashFunction.murmur_3(SEED);

    @Param({"64", "4096", "1048576"})
    public int size;

    private byte[] input;
    private byte[] encoded;
    private byte[] urlEncoded;

    @Setup
    public void prepare() {
        input = new byte[size];
        new Random(42).nextBytes(input);
        encoded = encode_jdk();
        urlEncoded = encodeUrl_jdk();

        check(Arrays.equals(encoded, encode_hashcodecs()), "hashcodecs encode");
        check(Arrays.equals(encoded, encode_commons()), "Commons Codec encode");
        check(Arrays.equals(input, decode_hashcodecs()), "hashcodecs decode");
        check(Arrays.equals(input, decode_jdk()), "JDK decode");
        check(Arrays.equals(input, decode_commons()), "Commons Codec decode");
        check(Arrays.equals(urlEncoded, encodeUrl_hashcodecs()), "hashcodecs URL encode");
        check(Arrays.equals(input, decodeUrl_hashcodecs()), "hashcodecs URL decode");
        check(Arrays.equals(input, decodeUrl_jdk()), "JDK URL decode");

        int murmur32 = murmur32_commons();
        check(murmur32 == murmur32_hashcodecs(), "hashcodecs Murmur3 x86-32");
        check(murmur32 == murmur32_hash4j(), "hash4j Murmur3 x86-32");
        check(murmur32 == murmur32_guava(), "Guava Murmur3 x86-32");

        long[] murmur128 = murmur128_commons();
        check(Arrays.equals(murmur128, murmur128_hashcodecs()), "hashcodecs Murmur3 x64-128");
        check(Arrays.equals(murmur128, murmur128_openhft()), "OpenHFT Murmur3 x64-128");
        check(Arrays.equals(murmur128, words(murmur128_hash4j())), "hash4j Murmur3 x64-128");

        ByteBuffer guava = ByteBuffer.wrap(murmur128_guava().asBytes()).order(ByteOrder.LITTLE_ENDIAN);
        check(murmur128[0] == guava.getLong() && murmur128[1] == guava.getLong(), "Guava Murmur3 x64-128");

        check(xxh64_hashcodecs() == xxh64_hash4j(), "hash4j XXH3-64");
        check(xxh64_hashcodecs() == xxh64_openhft(), "OpenHFT XXH3-64");
        check(Arrays.equals(xxh128_hashcodecs(), words(xxh128_hash4j())), "hash4j XXH3-128");
        check(Arrays.equals(xxh128_hashcodecs(), xxh128_openhft()), "OpenHFT XXH3-128");
    }

    private static void check(boolean matches, String operation) {
        if (!matches) {
            throw new AssertionError(operation);
        }
    }

    private static long[] words(HashValue128 value) {
        return new long[] {value.getLeastSignificantBits(), value.getMostSignificantBits()};
    }

    @TearDown
    public void reportPeakMemory() throws IOException {
        // Linux records the high-water mark for the entire fork, including native allocations.
        Path status = Path.of("/proc/self/status");
        if (Files.isReadable(status)) {
            for (String line : Files.readAllLines(status)) {
                if (line.startsWith("VmHWM:")) {
                    System.out.println(line);
                }
            }
        }
    }

    @Benchmark
    public byte[] encode_hashcodecs() {
        return Hashcodecs.encode(input);
    }

    @Benchmark
    public byte[] encode_jdk() {
        return Base64.getEncoder().encode(input);
    }

    @Benchmark
    public byte[] encode_commons() {
        return org.apache.commons.codec.binary.Base64.encodeBase64(input);
    }

    @Benchmark
    public byte[] decode_hashcodecs() {
        return Hashcodecs.decode(encoded);
    }

    @Benchmark
    public byte[] decode_jdk() {
        return Base64.getDecoder().decode(encoded);
    }

    @Benchmark
    public byte[] decode_commons() {
        return org.apache.commons.codec.binary.Base64.decodeBase64Standard(encoded);
    }

    @Benchmark
    public byte[] encodeUrl_hashcodecs() {
        return Hashcodecs.encode(input, true);
    }

    @Benchmark
    public byte[] encodeUrl_jdk() {
        return Base64.getUrlEncoder().encode(input);
    }

    @Benchmark
    public byte[] decodeUrl_hashcodecs() {
        return Hashcodecs.decode(urlEncoded, true);
    }

    @Benchmark
    public byte[] decodeUrl_jdk() {
        return Base64.getUrlDecoder().decode(urlEncoded);
    }

    @Benchmark
    public int murmur32_hashcodecs() {
        return Hashcodecs.murmur3X86_32(input, SEED);
    }

    @Benchmark
    public int murmur32_commons() {
        return MurmurHash3.hash32x86(input, 0, input.length, SEED);
    }

    @Benchmark
    public int murmur32_hash4j() {
        return HASH4J_MURMUR32.hashBytesToInt(input);
    }

    @Benchmark
    public int murmur32_guava() {
        return GUAVA_MURMUR32.hashBytes(input).asInt();
    }

    @Benchmark
    public long[] murmur128_hashcodecs() {
        return Hashcodecs.murmur3X64_128(input, SEED);
    }

    @Benchmark
    public long[] murmur128_commons() {
        return MurmurHash3.hash128x64(input, 0, input.length, SEED);
    }

    @Benchmark
    public HashValue128 murmur128_hash4j() {
        return HASH4J_MURMUR128.hashBytesTo128Bits(input);
    }

    @Benchmark
    public HashCode murmur128_guava() {
        return GUAVA_MURMUR128.hashBytes(input);
    }

    @Benchmark
    public long[] murmur128_openhft() {
        return OPENHFT_MURMUR128.hashBytes(input);
    }

    @Benchmark
    public long xxh64_hashcodecs() {
        return Hashcodecs.xxh3_64(input, SEED);
    }

    @Benchmark
    public long xxh64_hash4j() {
        return HASH4J_XXH64.hashBytesToLong(input);
    }

    @Benchmark
    public long xxh64_openhft() {
        return OPENHFT_XXH64.hashBytes(input);
    }

    @Benchmark
    public long[] xxh128_hashcodecs() {
        return Hashcodecs.xxh3_128(input, SEED);
    }

    @Benchmark
    public HashValue128 xxh128_hash4j() {
        return HASH4J_XXH128.hashBytesTo128Bits(input);
    }

    @Benchmark
    public long[] xxh128_openhft() {
        return OPENHFT_XXH128.hashBytes(input);
    }
}
