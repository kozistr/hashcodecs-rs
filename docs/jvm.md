# Java and Kotlin

The JVM library exposes one-shot Base64 and hash operations through `io.github.kozistr.hashcodecs.Hashcodecs`.
It targets Java 17 bytecode. CI runs Java and Kotlin tests on Linux with JDK 21 and 26.

## Build

Install Rust 1.94 or newer and JDK 21 or 26. From the repository root, run the Gradle wrapper.

```sh
./jvm/gradlew -p jvm build
```

On Windows, run `jvm\gradlew.bat -p jvm build`. Gradle builds the JAR and invokes Cargo with the
`jvm` feature to build the native library for the host OS and CPU.

## Format and lint Java

The Gradle build checks Java formatting with Spotless and runs Checkstyle on the library, tests,
and benchmarks. To apply the formatter and run the Java checks from the repository root, use

```sh
./jvm/gradlew -p jvm spotlessJavaApply
./jvm/gradlew -p jvm spotlessJavaCheck checkstyleMain checkstyleTest checkstyleBenchmarks
```

## Use in a Gradle application

Set `hashcodecsDir` to the repository path in your application's `build.gradle.kts`. Configure both the
application and its tests to load the native library. The native access flag works on JDK 17 and later
and enables JNI for classpath applications on JDK 24 and later.

```kotlin
val hashcodecsDir = file("../hashcodecs-rs")

dependencies {
    implementation(files(hashcodecsDir.resolve("jvm/build/libs/hashcodecs.jar")))
}

val hashcodecsJvmArgs = listOf(
    "-Djava.library.path=${hashcodecsDir.resolve("target/jvm/release")}",
    "--enable-native-access=ALL-UNNAMED",
)

tasks.withType<JavaExec>().configureEach { jvmArgs(hashcodecsJvmArgs) }
tasks.withType<Test>().configureEach { jvmArgs(hashcodecsJvmArgs) }
```

The Java and Kotlin APIs use JNI to call the Rust library. The Rust core selects the available SIMD backend
for each algorithm and provides scalar fallbacks.

Run the application with `./gradlew run` if it uses Gradle's `application` plugin. For deployment, ship the JAR
and the native library built for the destination OS and CPU. Set `java.library.path` to the directory containing
that library when launching the JVM.

## Java

```java
import io.github.kozistr.hashcodecs.Hashcodecs;
import java.nio.charset.StandardCharsets;

byte[] input = "hello".getBytes(StandardCharsets.UTF_8);
byte[] encoded = Hashcodecs.encode(input);
byte[] decoded = Hashcodecs.decode(encoded);
int hash = Hashcodecs.murmur3X86_32(decoded, 0);
```

## Kotlin

```kotlin
import io.github.kozistr.hashcodecs.Hashcodecs

val input = "hello".encodeToByteArray()
val encoded = Hashcodecs.encode(input, true)
val decoded = Hashcodecs.decode(encoded, true)
val (low, high) = Hashcodecs.xxh3_128(decoded, 42L)
```

## API

Both Base64 methods take a byte array and an optional `urlSafe` boolean. The default uses the standard alphabet.
Pass `true` for the URL-safe alphabet. Encoding adds padding. Decoding requires complete four-byte groups and
throws `IllegalArgumentException` for invalid characters or padding. It accepts nonzero unused bits in the last group.

All hashes take a byte array and an explicit seed. Seeds and results preserve the full bit patterns of the
corresponding unsigned Rust integers. The 128-bit results contain numeric words in low-to-high order.

| Method | Seed | Result |
| --- | --- | --- |
| `murmur3X86_32` | `int` | `int` |
| `murmur3X86_128` | `int` | `int[4]` |
| `murmur3X64_128` | `int` | `long[2]` |
| `xxh3_64` | `long` | `long` |
| `xxh3_128` | `long` | `long[2]` |

For Base64, Rust calculates the exact output length and the Java wrapper allocates the result.
The decoder uses the input length and the final two bytes to determine the size. Rust verifies the
size again when it decodes the last block, before writing to the result array. For empty inputs,
the wrapper returns a fresh empty array without a JNI call.

The encoder reads 6 KiB blocks into a stack buffer. For each full block, Rust can write 8 KiB directly
to the Java result while the JVM pins the array. Partial blocks use a stack output buffer. If the JVM
returns a copy, the encoder uses that buffer for the remaining blocks. The decoder reads 8 KiB blocks
and writes up to 6 KiB into an 8 KiB stack buffer, leaving room for overlapping SIMD stores.

The hash bindings copy the input into Rust-owned storage on the stack up to 8 KiB and on the heap for longer inputs.
The Java wrapper allocates fixed-size arrays for 128-bit hash results. Passing a null input throws
`NullPointerException`.
