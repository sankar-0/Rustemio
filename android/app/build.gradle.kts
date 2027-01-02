plugins { id("com.android.application"); id("org.jetbrains.kotlin.plugin.compose") }

// For the checks on GitHub: another kind of processor, and screens that open by themselves.
val probe = providers.gradleProperty("probe").isPresent
android {
    namespace = "io.github.sankar0.rustemio"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig {
        applicationId = "io.github.sankar0.rustemio"
        minSdk = 24
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
        buildConfigField("boolean", "PROBE", "$probe")
        ndk { abiFilters += if (probe) listOf("x86_64", "x86") else listOf("arm64-v8a", "armeabi-v7a") }
    }
    buildFeatures { compose = true; buildConfig = true }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "rules.pro")
            // The file for everyone is signed afterwards, with a key that GitHub never sees.
            if (probe) signingConfig = signingConfigs.getByName("debug")
        }
    }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    packaging { resources.excludes += setOf("META-INF/{AL2.0,LGPL2.1}", "DebugProbesKt.bin"); jniLibs.useLegacyPackaging = true }
    lint { checkReleaseBuilds = false }
}
kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
        optIn.addAll("androidx.media3.common.util.UnstableApi", "androidx.compose.foundation.ExperimentalFoundationApi", "androidx.compose.ui.ExperimentalComposeUiApi")
    }
}
dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.core:core-ktx:1.20.0")
    val media = "1.11.1"
    implementation("androidx.media3:media3-exoplayer:$media")
    implementation("androidx.media3:media3-exoplayer-hls:$media")
    implementation("androidx.media3:media3-exoplayer-dash:$media")
    implementation("androidx.media3:media3-datasource-okhttp:$media")
    implementation("androidx.media3:media3-ui:$media")
    implementation("io.github.anilbeesetti:nextlib-media3ext:1.11.1-0.19.0")
    implementation("com.squareup.okhttp3:okhttp:5.5.1")
    implementation("io.coil-kt.coil3:coil-compose:3.7.0")
    implementation("io.coil-kt.coil3:coil-network-okhttp:3.7.0")
    implementation("org.rustls:rustls-platform-verifier:0.2.0")
}
