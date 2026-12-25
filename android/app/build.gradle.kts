plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
}

/** Reads the verifier's version from Cargo.lock, because a mismatch can crash at runtime. */
abstract class RustlsVersion : ValueSource<String, RustlsVersion.Params> {
    interface Params : ValueSourceParameters {
        val lockFile: RegularFileProperty
    }

    override fun obtain(): String {
        val lines = parameters.lockFile.get().asFile.readLines()
        val name = lines.indexOfFirst { it.trim() == "name = \"$CRATE_NAME\"" }
        check(name >= 0) { "$CRATE_NAME is not in Cargo.lock" }
        return lines.drop(name + 1)
            .first { it.trimStart().startsWith("version = ") }
            .substringAfter('"')
            .substringBefore('"')
    }

    companion object {
        const val CRATE_NAME = "rustls-platform-verifier-android"
    }
}

val rustlsVersion = providers.of(RustlsVersion::class.java) {
    parameters.lockFile.set(layout.projectDirectory.file("../../Cargo.lock"))
}

val packagedAbis = providers.gradleProperty("sonoraAbis").orElse("arm64-v8a,x86_64")

configurations.configureEach {
    resolutionStrategy.eachDependency {
        if (requested.group == "org.rustls" && requested.name == "rustls-platform-verifier") {
            useVersion(rustlsVersion.get())
            because("the Kotlin component must match ${RustlsVersion.CRATE_NAME} in Cargo.lock")
        }
    }
}

android {
    namespace = "app.sonora"
    compileSdk = 36
    ndkVersion = providers.gradleProperty("sonoraNdkVersion").get()

    defaultConfig {
        applicationId = "app.sonora"
        minSdk = providers.gradleProperty("sonoraMinSdk").get().toInt()
        targetSdk = 36
        versionCode = 35
        versionName = "0.55.1"
        ndk {
            abiFilters += packagedAbis.get().split(',')
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildTypes {
        getByName("release") {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
        create("benchmark") {
            initWith(getByName("release"))
            applicationIdSuffix = ".benchmark"
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += "release"
        }
    }

    // scripts/android.py copies the Rust library for each build type before packaging.
    sourceSets {
        getByName("main").jniLibs.setSrcDirs(emptyList<String>())
        for (variant in listOf("debug", "release", "benchmark")) {
            getByName(variant).jniLibs.srcDir(layout.buildDirectory.dir("sonora/$variant/jniLibs"))
        }
    }
    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }
}

dependencies {
    implementation(libs.androidx.core)
    implementation(libs.androidx.browser)
    implementation(libs.androidx.media)
    implementation(libs.rustls.platform.verifier)
}
