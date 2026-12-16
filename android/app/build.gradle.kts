import java.util.Properties

plugins {
    id("com.android.application")
}

fun setting(name: String) = providers.gradleProperty(name)
    .orElse(providers.environmentVariable(name)).orNull?.takeIf { it.isNotBlank() }

val keystore = setting("DICTOR_KEYSTORE")
val abiNames = listOf("arm64-v8a", "armeabi-v7a")
val apiLevel = 26

android {
    namespace = "app.dictor.local"
    compileSdk = 37
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "app.dictor.local"
        minSdk = apiLevel
        targetSdk = 37
        versionCode = 3
        versionName = "0.1.0-rc.3"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    splits.abi {
        isEnable = true
        reset()
        include(*abiNames.toTypedArray())
        isUniversalApk = false
    }
    packaging.jniLibs.useLegacyPackaging = false

    if (keystore != null) {
        val releaseKey = signingConfigs.create("release") {
            storeFile = file(keystore)
            storePassword = requireNotNull(setting("DICTOR_KEYSTORE_PASS")) { "Задайте DICTOR_KEYSTORE_PASS" }
            keyAlias = requireNotNull(setting("DICTOR_KEY_ALIAS")) { "Задайте DICTOR_KEY_ALIAS" }
            keyPassword = requireNotNull(setting("DICTOR_KEY_PASS")) { "Задайте DICTOR_KEY_PASS" }
            enableV2Signing = true
            enableV3Signing = true
        }
        buildTypes.getByName("release").signingConfig = releaseKey
    }
}

dependencies {
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("junit:junit:4.13.2")
}

val localProps = Properties().apply {
    val f = rootProject.file("local.properties")
    if (f.isFile) f.inputStream().use(::load)
}
val sdk = setting("ANDROID_HOME") ?: setting("ANDROID_SDK_ROOT") ?: localProps.getProperty("sdk.dir")
    ?: error("Задайте ANDROID_HOME / ANDROID_SDK_ROOT или sdk.dir в local.properties")
val ndk = setting("ANDROID_NDK_HOME") ?: localProps.getProperty("ndk.dir") ?: "$sdk/ndk/${android.ndkVersion}"
val rust = file("../rust")
val repo = rootDir.parentFile
val cargoTargetDir = setting("CARGO_TARGET_DIR") ?: localProps.getProperty("cargo.target.dir") ?: run {
    val targetPath = rust.resolve("target").toPath()
    val real = runCatching { targetPath.toRealPath() }.getOrNull()
    when {
        real != null && real != targetPath.toAbsolutePath() && real.toString().all { it.code < 128 } -> real.toString()
        rust.absolutePath.any { it.code >= 128 } -> file("${System.getProperty("java.io.tmpdir")}/dictor-android-target").absolutePath
        else -> null
    }
}

abstract class CargoNdk : Exec() {
    @get:OutputDirectory abstract val jniLibs: DirectoryProperty
}

androidComponents.onVariants { variant ->
    val output = layout.buildDirectory.dir("generated/jniLibs/${variant.name}")
    val release = variant.buildType == "release"
    val cargo = tasks.register<CargoNdk>("cargoNdk${variant.name.replaceFirstChar { it.uppercase() }}") {
        workingDir(rust)
        environment("ANDROID_HOME", sdk)
        environment("ANDROID_NDK_HOME", ndk)
        cargoTargetDir?.let { environment("CARGO_TARGET_DIR", it) }
        inputs.property("ndk", ndk)
        inputs.property("api", apiLevel)
        inputs.property("abis", abiNames)
        inputs.files(rust.resolve("Cargo.toml"), rust.resolve("Cargo.lock"), rust.resolve(".cargo/config.toml"))
        inputs.dir(rust.resolve("src"))
        inputs.dir(repo.resolve("vendor/tinyasr"))
        inputs.files(
            repo.resolve("src/asr/assets.rs"), repo.resolve("src/asr/engine.rs"),
            repo.resolve("src/asr/formatting.rs"), repo.resolve("src/audio/resample.rs"),
            repo.resolve("assets/models/en-ru-uk.tzf.gz"), repo.resolve("assets/models/silero_vad.onnx.gz")
        )
        jniLibs.set(output)
        commandLine("cargo", "ndk", "-P", apiLevel)
        abiNames.forEach { args("-t", it) }
        args("-o", jniLibs.get().asFile, "build")
        if (release) args("--release", "--locked")
    }
    variant.sources.jniLibs!!.addGeneratedSourceDirectory(cargo, CargoNdk::jniLibs)
}
