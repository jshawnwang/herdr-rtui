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
        versionName = System.getenv("ANDROID_VERSION_NAME") ?: "0.1.0"

        // arm64 only: bundled native binaries (BusyBox, herdr-rtui)
        // are aarch64. Other ABIs are a later slice, not a silent gap.
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    signingConfigs {
        create("release") {
            // Keystore comes from CI secrets only; never committed.
            // Env: ANDROID_KEYSTORE_PATH (decoded by workflow),
            // ANDROID_KEYSTORE_PASSWORD, ANDROID_KEY_ALIAS,
            // ANDROID_KEY_PASSWORD. Absent => debug-key fallback below.
            val ks = System.getenv("ANDROID_KEYSTORE_PATH")
            if (!ks.isNullOrBlank()) {
                storeFile = file(ks)
                storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("ANDROID_KEY_ALIAS")
                keyPassword = System.getenv("ANDROID_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        debug {
            isMinifyEnabled = false
        }
        release {
            // Release build: debuggable=false (default), installable
            // signed APK. Minify stays off until device-verified with
            // the Termux terminal libs + QuickJS jniLibs.
            isMinifyEnabled = false
            isShrinkResources = false
            signingConfig = if (System.getenv("ANDROID_KEYSTORE_PATH").isNullOrBlank()) {
                // Interim sideload-only: release build signed with the
                // debug key, clearly labelled; not a store/formal
                // release. Owner keystore secrets replace this.
                signingConfigs.getByName("debug")
            } else {
                signingConfigs.getByName("release")
            }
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
