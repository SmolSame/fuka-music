import java.util.Properties

plugins {
    alias(libs.plugins.android)
    alias(libs.plugins.compose)
}

val workspace: Directory = rootProject.layout.projectDirectory.dir("..")

/** The first match of `pattern` in a file of the Rust workspace, so versions are written once. */
fun workspaceValue(file: String, pattern: String): String =
    Regex(pattern).find(providers.fileContents(workspace.file(file)).asText.get())?.groupValues?.get(1)
        ?: error("cannot find $pattern in $file")

val appVersion = workspaceValue("Cargo.toml", "(?m)^version = \"([^\"]+)\"")
val verifierVersion = workspaceValue(
    "Cargo.lock",
    "name = \"rustls-platform-verifier-android\"\nversion = \"([^\"]+)\"",
)

// The release key stays out of the repository. Without one a release is signed with the debug key,
// which installs but cannot update a copy signed with the real one.
val keystore = rootProject.file("keystore.properties").takeIf(File::exists)?.let { file ->
    Properties().apply { file.inputStream().use(::load) }
}

android {
    namespace = "io.github.smolsame.fuka"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "io.github.smolsame.fuka"
        minSdk = 29
        targetSdk = 36
        versionName = appVersion
        // 1.2.3 becomes 10203
        versionCode = appVersion.substringBefore('-').split('.').fold(0) { sum, part -> sum * 100 + part.toInt() }
    }

    signingConfigs {
        keystore?.let { values ->
            create("release") {
                storeFile = rootProject.file(values.getProperty("storeFile"))
                storePassword = values.getProperty("storePassword")
                keyAlias = values.getProperty("keyAlias")
                keyPassword = values.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        debug {
            // x86_64 is the emulator's
            ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        }
        release {
            ndk { abiFilters += "arm64-v8a" }
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    androidResources {
        generateLocaleConfig = true
    }
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.runtime)
    implementation(libs.media3.session)
    implementation(libs.coil.compose)
    implementation(libs.coil.network)
    implementation(libs.webkit)
    implementation(libs.coroutines)
    implementation(variantOf(libs.jna) { artifactType("aar") })
    implementation("org.rustls:rustls-platform-verifier:$verifierVersion")
}
