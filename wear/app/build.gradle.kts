import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

// Same version as the phone app (package.json): "1.2.3" -> versionCode 10203.
val appVersion: String = run {
    val text = rootProject.file("../package.json").readText()
    Regex("\"version\"\\s*:\\s*\"([^\"]+)\"").find(text)!!.groupValues[1]
}
val appVersionCode: Int = appVersion.split(".").map { it.toInt() }.let { (a, b, c) -> a * 10000 + b * 100 + c }

// Release signing with the phone app's key, never stored in the repo. CI: the ANDROID_KEYSTORE_*
// environment variables. Locally: ~/.config/epiplan-android/keystore.properties (or the file
// named by EPIPLAN_SIGNING). Without either, the release APK comes out unsigned.
val signing: Map<String, String>? = run {
    val env = System.getenv()
    val path = env["ANDROID_KEYSTORE_PATH"]
    if (!path.isNullOrEmpty()) {
        return@run mapOf(
            "storeFile" to path,
            "storePassword" to (env["ANDROID_KEYSTORE_PASSWORD"] ?: ""),
            "keyAlias" to (env["ANDROID_KEY_ALIAS"] ?: ""),
            "keyPassword" to (env["ANDROID_KEY_PASSWORD"] ?: ""),
        )
    }
    val file = File(env["EPIPLAN_SIGNING"] ?: "${System.getProperty("user.home")}/.config/epiplan-android/keystore.properties")
    if (!file.exists()) return@run null
    val p = Properties().apply { file.inputStream().use { load(it) } }
    listOf("storeFile", "storePassword", "keyAlias", "keyPassword").associateWith { p.getProperty(it, "") }
}

android {
    namespace = "io.github.luckythecookie.epiplan.wear"
    compileSdk = 37
    defaultConfig {
        // The phone app's id: the Data Layer only routes data between apps with the same package
        // name and signature.
        applicationId = "io.github.luckythecookie.epiplan"
        minSdk = 30
        targetSdk = 36
        versionCode = appVersionCode
        versionName = appVersion
    }
    signingConfigs {
        if (signing != null) {
            create("release") {
                storeFile = file(signing.getValue("storeFile"))
                storePassword = signing.getValue("storePassword")
                keyAlias = signing.getValue("keyAlias")
                keyPassword = signing.getValue("keyPassword")
            }
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            if (signing != null) signingConfig = signingConfigs.getByName("release")
        }
    }
    buildFeatures { compose = true }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
}
dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.wear.compose.material3)
    implementation(libs.wear.compose.foundation)
    implementation(libs.wear.tiles)
    implementation(libs.wear.protolayout)
    implementation(libs.wear.protolayout.expression)
    implementation(libs.wear.protolayout.material3)
    implementation(libs.wear.complications)
    implementation(libs.play.wearable)
    implementation(libs.serialization.json)
    implementation(libs.coroutines.android)
    implementation(libs.coroutines.play)
    implementation(libs.activity.compose)
    implementation(libs.core.ktx)
    implementation(libs.lifecycle.runtime.compose)
    implementation(libs.guava)
}
