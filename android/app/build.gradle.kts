plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "app.sira.android"
    compileSdk {
        version = release(37) { minorApiLevel = 1 }
    }
    ndkVersion = "27.2.12479018"

    defaultConfig {
        applicationId = "app.sira.android"
        minSdk = 26
        targetSdk = 37
        versionCode = providers.gradleProperty("siraVersionCode").orNull?.toInt() ?: 1
        versionName = providers.gradleProperty("siraVersionName").getOrElse("0.1.0")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    // Instrumentation installs and uninstalls its target. Never point it at the personal inbox.
    buildTypes {
        create("deviceTest") {
            initWith(getByName("debug"))
            applicationIdSuffix = ".verification"
            matchingFallbacks += "debug"
        }
    }
    testBuildType = "deviceTest"

    lint {
        warningsAsErrors = true
    }

    buildFeatures {
        compose = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        named("main") {
            val generated = layout.buildDirectory.get().dir("generated")
            kotlin.directories.add(generated.dir("uniffi").asFile.absolutePath)
            jniLibs.directories.add(generated.dir("jniLibs").asFile.absolutePath)
        }
        named("androidTest") {
            assets.directories.add(rootProject.file("../fixtures").absolutePath)
        }
    }
}

java {
    toolchain {
        languageVersion.set(JavaLanguageVersion.of(libs.versions.jdk.get().toInt()))
    }
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.material3)
    implementation(libs.activity.ktx)
    implementation(libs.activity.compose)
    implementation(libs.zxing.android.embedded)
    implementation(libs.work.runtime.ktx)
    implementation(libs.exifinterface)
    implementation(libs.lifecycle.viewmodel.ktx)
    implementation(libs.mlkit.text.recognition)
    implementation(variantOf(libs.jna) { artifactType("aar") })
    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.compose.ui.test.junit4)
    // Earlier Espresso versions reflect on InputManager.getInstance(), removed in Android 17.
    androidTestImplementation(libs.espresso.core)
    androidTestImplementation(libs.test.core.ktx)
    androidTestImplementation(libs.test.runner)
    androidTestImplementation(libs.test.junit)
}
