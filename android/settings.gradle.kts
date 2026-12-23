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
        // No JitPack: the Ghostty terminal-part AARs are vendored
        // pinned in app/libs (refs #575, see android/README.md).
    }
}

rootProject.name = "herdr-rtui-android"
include(":app")
