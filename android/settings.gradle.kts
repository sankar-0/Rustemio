pluginManagement { repositories { google(); mavenCentral(); gradlePluginPortal() } }
dependencyResolutionManagement {
    repositories {
        google(); mavenCentral()
        // The part of rustls-platform-verifier that is written in Kotlin.
        maven("https://github.com/rustls/rustls-platform-verifier/raw/maven-archive/android-release-support/maven/") { content { includeGroup("org.rustls") } }
    }
}
rootProject.name = "Rustemio"
include(":app")
