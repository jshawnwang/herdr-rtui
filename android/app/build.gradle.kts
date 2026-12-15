plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "io.github.jshawnwang.herdrrtui"
    compileSdk = 35

    defaultConfig {
        applicationId = "io.github.jshawnwang.herdrrtui"
        minSdk = 28
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0-slice1"

        // arm64 only: bundled native binaries (BusyBox, herdr-rtui)
        // are aarch64. Other ABIs are a later slice, not a silent gap.
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    buildTypes {
        debug {
            // Debug signing only. No release signing in slice 1.
            isMinifyEnabled = false
        }
        release {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }

    packaging {
        jniLibs {
            // Bundled executables ship as lib*.so and must be extracted
            // to nativeLibraryDir so they can be exec'd (W^X rule).
            useLegacyPackaging = true
        }
    }
}

dependencies {
    // Termux terminal-view + terminal-emulator libraries, Apache-2.0.
    // terminal-emulator comes in as terminal-view's dependency.
    // termux-shared / the GPL Termux app code are NOT used.
    implementation("com.termux.termux-app:terminal-view:0.118.0")
}
