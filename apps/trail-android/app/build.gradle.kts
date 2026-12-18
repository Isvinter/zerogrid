import java.util.Properties
import javax.inject.Inject

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

/** The folder of the key files, `ZEROGRID_ANDROID_KEYS` if set. */
val keyFolder: File = File(
    System.getenv("ZEROGRID_ANDROID_KEYS") ?: "${System.getProperty("user.home")}/.config/zerogrid/android",
)
val keyFile = File(keyFolder, "keystore.properties")
val keyNames = listOf("storeFile", "storePassword", "keyAlias", "keyPassword")

/** The properties of the key, or null if there is no file. Debug builds and tests never look further. */
fun keyProperties(): Properties? {
    if (!keyFile.isFile) return null
    return Properties().also { props ->
        keyFile.inputStream().use { props.load(it) }
        // A relative storeFile is read against the key folder, not the module.
        props.getProperty("storeFile")?.let { props.setProperty("storeFile", keyFolder.resolve(it).path) }
    }
}

/** What is wrong with the key file, in German and never with a value; null if it is complete or absent. */
val releaseKeyProblem: String? = keyProperties()?.let { keys ->
    val missing = keyNames.firstOrNull { keys.getProperty(it).isNullOrBlank() }
    when {
        missing != null -> "In ${keyFile.path} fehlt der Eintrag \"$missing\". Es müssen storeFile, storePassword, keyAlias und keyPassword drinstehen."
        !File(keys.getProperty("storeFile")).isFile -> "In ${keyFile.path} zeigt storeFile auf eine Datei, die es nicht gibt."
        else -> null
    }
}

// Only the release build fails on a broken key file; debug builds and the tests do not need the key.
val checkReleaseKey = tasks.register("checkReleaseKey") {
    val problem = releaseKeyProblem
    doLast { if (problem != null) throw GradleException(problem) }
}
tasks.configureEach {
    if (name == "packageRelease" || name == "bundleRelease") dependsOn(checkReleaseKey)
}

android {
    namespace = "de.zeibig.zerogrid.trail"
    compileSdk = 36

    defaultConfig {
        applicationId = "de.zeibig.zerogrid.trail"
        minSdk = 33
        targetSdk = 36
        // Every build counts the commits, so that each one installs over the one before.
        versionCode = commitCount()
        versionName = "0.1"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }

    signingConfigs {
        // The key is the user's, outside the repository; without it the release build stays unsigned.
        // A file that is incomplete signs nothing; `checkReleaseKey` below says what is wrong.
        keyProperties()?.takeIf { releaseKeyProblem == null }?.let { keys ->
            create("release") {
                storeFile = file(keys.getProperty("storeFile"))
                storePassword = keys.getProperty("storePassword")
                keyAlias = keys.getProperty("keyAlias")
                keyPassword = keys.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        debug { applicationIdSuffix = ".debug" }
        release {
            // JNA finds the core's functions by name, which shrinking would break.
            isMinifyEnabled = false
            signingConfigs.findByName("release")?.let { signingConfig = it }
        }
    }

    buildFeatures { compose = true }

    sourceSets {
        // Written by scripts/build-core.sh.
        getByName("main").kotlin.directories.add("build/generated/uniffi")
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
abstract class CopyMapAssets @Inject constructor(private val files: FileSystemOperations) : DefaultTask() {
    @get:InputDirectory @get:PathSensitive(PathSensitivity.RELATIVE) abstract val styles: DirectoryProperty
    @get:InputDirectory @get:PathSensitive(PathSensitivity.RELATIVE) abstract val fonts: DirectoryProperty
    @get:OutputDirectory abstract val output: DirectoryProperty

    @TaskAction fun copy() {
        files.sync {
            into(output)
            from(styles) { include("topo-*.json"); into("styles") }
            from(fonts) { into("fonts") }
        }
    }
}

val mapAssets = tasks.register<CopyMapAssets>("copyMapAssets") {
    styles.set(layout.projectDirectory.dir("../../../styles"))
    fonts.set(layout.projectDirectory.dir("../../../assets/map/fonts"))
    output.set(layout.buildDirectory.dir("generated/mapAssets"))
}

// Wired through the variants, so that every task that reads assets waits for the copy.
androidComponents {
    onVariants { variant ->
        variant.sources.assets?.addGeneratedSourceDirectory(mapAssets, CopyMapAssets::output)
    }
}

dependencies {
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.maplibre)
    implementation(libs.okhttp)
    implementation(libs.androidx.camera.core)
    implementation(libs.androidx.camera.camera2)
    implementation(libs.androidx.camera.lifecycle)
    implementation(libs.androidx.camera.view)
    implementation(libs.zxing.core)
    implementation(libs.valhalla.mobile)
    implementation(libs.valhalla.models.config)
    implementation(variantOf(libs.jna.aar) { artifactType("aar") })

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.jna.aar)

    androidTestImplementation(platform(libs.androidx.compose.bom))
    androidTestImplementation(libs.androidx.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.test.runner)
}

fun commitCount(): Int = providers.exec { commandLine("git", "rev-list", "--count", "HEAD") }
    .standardOutput.asText.get().trim().toInt()
