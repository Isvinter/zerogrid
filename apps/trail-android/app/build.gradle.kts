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
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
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
        getByName("main").assets.directories.add("build/generated/mapAssets")
        // The test region is the repository's fixture; the device test copies it inside the app.
        getByName("androidTest").assets.directories.add("../../../fixtures/regions")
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

// The styles and glyphs are shared with the other apps; they are copied into the assets at
// build time, so the repository holds no second copy.
val mapAssets = tasks.register<Copy>("copyMapAssets") {
    from("../../../styles") { include("topo-*.json"); into("styles") }
    from("../../../assets/map/fonts") { into("fonts") }
    into(layout.buildDirectory.dir("generated/mapAssets"))
}

tasks.matching { it.name.matches(Regex("merge.*Assets")) }.configureEach { dependsOn(mapAssets) }

dependencies {
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.maplibre)
    implementation(libs.okhttp)
    implementation(libs.valhalla.mobile)
    implementation(libs.valhalla.models.config)
    implementation(variantOf(libs.jna.aar) { artifactType("aar") })

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.jna.aar)

    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.test.runner)
}
