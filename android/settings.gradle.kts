pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
        // Termux terminal libraries (Apache-2.0) are published on JitPack.
        maven { url = uri("https://jitpack.io") }
    }
}

rootProject.name = "herdr-rtui-android"
include(":app")
