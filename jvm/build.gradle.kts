import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    `java-library`
    checkstyle
    id("com.diffplug.spotless") version "8.12.0"
    kotlin("jvm") version "2.4.21"
}

repositories {
    mavenCentral()
}

spotless {
    java {
        target("src/*/java/**/*.java")
        googleJavaFormat("2.0.0").aosp().maxLineLength(120).cleanup(false)
    }
}

java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions.jvmTarget.set(JvmTarget.JVM_17)
}

val vectorModule = "--add-modules=jdk.incubator.vector"
val nativeAccess = "--enable-native-access=ALL-UNNAMED"

tasks.withType<JavaCompile>().configureEach {
    options.release.set(17)
}

tasks.compileJava {
    options.compilerArgs.add(vectorModule)
}

val hash4j = "com.dynatrace.hash4j:hash4j:0.31.0"

dependencies {
    testImplementation(kotlin("test"))
    testImplementation(hash4j)
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

val nativeTarget = layout.projectDirectory.dir("../target/jvm")
val nativeLibrary = nativeTarget.dir("release").file(System.mapLibraryName("hashcodecs"))
val buildNative = tasks.register<Exec>("buildNative") {
    workingDir = rootDir.parentFile
    commandLine("cargo", "build", "--locked", "--release", "--features", "jvm", "--target-dir", nativeTarget.asFile)
}

tasks.assemble {
    dependsOn(buildNative)
}

tasks.withType<Test>().configureEach {
    dependsOn(buildNative)
    inputs.file(nativeLibrary)
    useJUnitPlatform()
    systemProperty("java.library.path", nativeLibrary.asFile.parent)
    jvmArgs("-Xcheck:jni", nativeAccess)
    if (JavaVersion.current().isCompatibleWith(JavaVersion.VERSION_24)) {
        jvmArgs("--illegal-native-access=deny")
    }
}

val testVector = tasks.register<Test>("testVector") {
    testClassesDirs = sourceSets.test.get().output.classesDirs
    classpath = sourceSets.test.get().runtimeClasspath
    jvmArgs(vectorModule)
}

tasks.check {
    dependsOn(testVector)
}

val benchmarks = sourceSets.create("benchmarks") {
    compileClasspath += sourceSets.main.get().output
    runtimeClasspath += sourceSets.main.get().output
}

dependencies {
    add(benchmarks.implementationConfigurationName, "org.openjdk.jmh:jmh-core:1.37")
    add(benchmarks.annotationProcessorConfigurationName, "org.openjdk.jmh:jmh-generator-annprocess:1.37")
    add(benchmarks.implementationConfigurationName, "commons-codec:commons-codec:1.23.0")
    add(benchmarks.implementationConfigurationName, "com.google.guava:guava:33.8.0-jre")
    add(benchmarks.implementationConfigurationName, hash4j)
    add(benchmarks.implementationConfigurationName, "net.openhft:zero-allocation-hashing:2026.1")
}

tasks.register<JavaExec>("benchmark") {
    dependsOn(buildNative)
    classpath = benchmarks.runtimeClasspath
    mainClass.set("org.openjdk.jmh.Main")
    val results = layout.buildDirectory.dir("benchmarks/jdk${JavaVersion.current().majorVersion}").get().asFile
    doFirst {
        results.mkdirs()
        standardOutput = results.resolve("forks.log").outputStream()
    }
    doLast { standardOutput.close() }
    args("-foe", "true", "-prof", "gc", "-rf", "json", "-rff", results.resolve("results.json"))
    args("-o", results.resolve("jmh.log"))
    systemProperty("java.library.path", nativeLibrary.asFile.parent)
    jvmArgs(nativeAccess)
}
