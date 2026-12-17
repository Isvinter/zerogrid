plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "de.zeibig.zerogrid.trail"
    compileSdk = 36

    defaultConfig {
        applicationId = "de.zeibig.zerogrid.trail"
        minSdk = 33
        targetSdk = 36
        versionCode = 1
        versionName = "0.1"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }

    buildTypes {
        debug { applicationIdSuffix = ".debug" }
        release {
            // JNA finds the core's functions by name, which shrinking would break.
            isMinifyEnabled = false
        }
    }

    buildFeatures { compose = true }

    sourceSets {
        // Written by scripts/build-core.sh.
        getByName("main").kotlin.directories.add("build/generated/uniffi")
    }

    testOptions {
        unitTests {
            isReturnDefaultValues = true
            all {
                // The core for this machine, also made by scripts/build-core.sh.
                it.systemProperty("jna.library.path", layout.projectDirectory.dir("build/host").asFile.path)
            }
        }
    }
}

kotlin { jvmToolchain(21) }

dependencies {
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.material3)
    implementation(libs.kotlinx.coroutines.android)
    implementation(variantOf(libs.jna.aar) { artifactType("aar") })

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.jna.aar)
}
