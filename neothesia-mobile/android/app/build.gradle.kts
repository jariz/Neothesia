import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application") version "8.13.2"
    id("org.jetbrains.kotlin.android") version "2.3.21"
}

kotlin {
    compilerOptions.jvmTarget.set(JvmTarget.JVM_17)
}

val minApi = 29
val ndkRevision = "29.0.14206865"
val abis = providers.gradleProperty("abis").orElse("arm64-v8a").get().split(",")
val projectRoot = rootDir.resolve("../..").canonicalFile

android {
    namespace = "com.github.polymeilex.neothesia"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    ndkVersion = ndkRevision
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    defaultConfig {
        minSdk = minApi
        targetSdk = 36
        versionCode = 1
        versionName = "0.5.0-dev"
        ndk.abiFilters.addAll(abis)
    }
}

val assetsDir = layout.buildDirectory.dir("generated/assets")
val prepareAssets = tasks.register<Sync>("prepareAssets") {
    from(projectRoot.resolve("default.sf2"))
    into(assetsDir)
}
android.sourceSets["main"].assets.srcDir(assetsDir)

val resourcesDir = layout.buildDirectory.dir("generated/neothesiaRes")
val prepareIcon = tasks.register<Sync>("prepareIcon") {
    from(projectRoot.resolve("flatpak/com.github.polymeilex.neothesia.png"))
    rename { "neothesia.png" }
    into(resourcesDir.map { it.dir("drawable-nodpi") })
}
android.sourceSets["main"].res.srcDir(resourcesDir)

abstract class CargoBuild : Exec() {
    @get:OutputDirectory
    abstract val jniLibs: DirectoryProperty
}

val sdk = androidComponents.sdkComponents.sdkDirectory
val cargoHome = providers.environmentVariable("CARGO_HOME").orElse("${System.getProperty("user.home")}/.cargo")
androidComponents.onVariants { variant ->
    val name = variant.name
    val suffix = name.replaceFirstChar { it.uppercase() }
    val buildRust = tasks.register<CargoBuild>("buildRust$suffix") {
        // Let Cargo track workspace sources, embedded assets and build scripts.
        outputs.upToDateWhen { false }
        workingDir(projectRoot)
        environment("ANDROID_NDK_HOME", sdk.get().dir("ndk/$ndkRevision").asFile)
        // Android Studio may inherit a different Rust installation than the shell.
        environment("PATH", "${cargoHome.get()}/bin${File.pathSeparator}${System.getenv("PATH")}")
        environment("RUSTUP_TOOLCHAIN", System.getenv("RUSTUP_TOOLCHAIN") ?: "stable")
        environment("CARGO_TARGET_DIR", projectRoot.resolve("target/android"))
        doFirst {
            commandLine("cargo", "ndk", "--platform", minApi, "-o", jniLibs.get().asFile)
            for (abi in abis) args("-t", abi)
            args("rustc", "--locked", "-p", "neothesia", "--lib", "--crate-type", "cdylib")
            if (variant.buildType == "release") args("--release")
        }
    }
    variant.sources.jniLibs!!.addGeneratedSourceDirectory(buildRust, CargoBuild::jniLibs)
}
tasks.named("preBuild") { dependsOn(prepareAssets, prepareIcon) }
