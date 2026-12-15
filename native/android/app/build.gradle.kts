import java.security.MessageDigest

// The Android app (#1249): Jetpack Compose screens over the core (`:core`),
// doing what the iPhone app does.
plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("com.mikepenz.aboutlibraries.plugin")
}

android {
    namespace = "io.arugula.app"
    // Compose and AndroidX ask for 37; the app runs from 26 on.
    compileSdk = 37
    compileSdkMinor = 2

    defaultConfig {
        applicationId = "io.arugula.app"
        minSdk = 26
        targetSdk = 36
        // Each upload to Play needs a higher versionCode:
        // scripts/native-android-release gives the commit count (#1250).
        versionCode = providers.gradleProperty("arugula.versionCode").orNull?.toInt() ?: 1
        versionName = "0.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // Only the ABIs the core is built for (gradle.properties): AndroidX's
        // own libraries come for 32-bit ones too, where the app would start
        // without its core, so Play offers it to no such phone.
        ndk { abiFilters += providers.gradleProperty("arugula.abis").get().split(",") }
        // Where control is; a test or a dev build points elsewhere with
        // -Parugula.control=URL.
        buildConfigField(
            "String",
            "CONTROL_URL",
            "\"" + (providers.gradleProperty("arugula.control").orNull ?: "https://control.arugula.io") + "\"",
        )
        // Firebase, for push (Arugula #1436): its public client config, which
        // the google-services plugin would read from a JSON file. It's set up
        // in code instead (Push.setUp), with these, and a fork's build points
        // at its own project with -Parugula.firebase.project=… and the rest.
        fun firebase(name: String, default: String) =
            buildConfigField("String", name, "\"" + (providers.gradleProperty("arugula.firebase.${name.lowercase().removePrefix("firebase_")}").orNull ?: default) + "\"")
        firebase("FIREBASE_PROJECT", "arugula-2bd0f")
        firebase("FIREBASE_APP", "1:115570650995:android:f0dc97dc46b5f447345f06")
        firebase("FIREBASE_SENDER", "115570650995")
        // A Firebase API key names the project to Google's APIs; it isn't a
        // secret (Firebase's docs say as much), so gitleaks lets this line be.
        firebase("FIREBASE_KEY", "AIzaSyD-KFdc-ceAqdm2jVU8mttGTZrLNQIW9gU") // gitleaks:allow
    }

    // The release build for Play is signed with the upload key (#1250):
    // scripts/native-android-release puts the keystore in a file only the user
    // can read and names it, and its passwords and alias, in the environment.
    // Without ARUGULA_UPLOAD_KEYSTORE the release build is unsigned.
    val keystore = providers.environmentVariable("ARUGULA_UPLOAD_KEYSTORE").orNull
    if (keystore != null) {
        signingConfigs.create("upload") {
            storeFile = file(keystore)
            storePassword = providers.environmentVariable("ANDROID_UPLOAD_STORE_PASSWORD").get()
            keyAlias = providers.environmentVariable("ANDROID_UPLOAD_KEY_ALIAS").get()
            keyPassword = providers.environmentVariable("ANDROID_UPLOAD_KEY_PASSWORD").get()
        }
        buildTypes["release"].signingConfig = signingConfigs["upload"]
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    sourceSets["main"].res.directories.add(layout.buildDirectory.dir("generated/fonts").get().asFile.path)
}

dependencies {
    implementation(project(":core"))
    implementation(platform("androidx.compose:compose-bom:2026.11.01"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    // Machines' list beside its session on a tablet (ListDetailPaneScaffold).
    implementation("androidx.compose.material3.adaptive:adaptive:1.3.0")
    implementation("androidx.compose.material3.adaptive:adaptive-layout:1.3.0")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.11.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("androidx.browser:browser:1.10.0")
    // A Doc's page: its links come to the app through a message listener (Docs.kt).
    implementation("androidx.webkit:webkit:1.18.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    // Push (Arugula #1436): FCM's token and its messages.
    implementation(platform("com.google.firebase:firebase-bom:35.2.0"))
    implementation("com.google.firebase:firebase-messaging")
    // Firebase brings Fragment 1.1, older than the notification permission's
    // ActivityResult call works with: a release build's lint refuses it.
    implementation("androidx.fragment:fragment:1.8.9")
    debugImplementation("androidx.compose.ui:ui-tooling")

    // The read models, on the JVM: Android's org.json is a stub there.
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20250517")

    androidTestImplementation(platform("androidx.compose:compose-bom:2026.11.01"))
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test:core:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("junit:junit:4.13.2")
}

// The release build's runtime dependencies and their licences, for
// scripts/native-notices (`:app:exportLibraryDefinitions`), which turns them
// into assets/notices/notices-gradle.txt: Acknowledgements (Arugula #2193).
aboutLibraries {
    collect {
        // What a POM leaves out: rustls-platform-verifier's names no licence.
        configPath = file("notices")
        includePlatform = false
    }
    export {
        outputFile = layout.buildDirectory.file("notices/aboutlibraries.json").get().asFile
        variant = "release"
        prettyPrint = true
    }
}

// The swarm's fonts, as the web sets them and the iPhone's build.sh fetches
// them: Big Shoulders Display, Instrument Sans and JetBrains Mono (SIL Open
// Font License 1.1), from Google Fonts at a pinned commit and checked. The
// repository keeps no binaries, so they're fetched into the build.
val fonts = tasks.register("fonts") {
    val rev = "c30b221beb0c1da59d563feb91ec8656a1fa972a"
    val list = listOf(
        Triple("60e208dc276a1c35fc5b62e94f9fb959c40c11783a9eb7548175c14b1fbeb720", "bigshouldersdisplay/BigShouldersDisplay%5Bwght%5D.ttf", "big_shoulders.ttf"),
        Triple("b24f1812584816958afcf22e22d08e44318c5e51651e25d2438efdde389b33b1", "instrumentsans/InstrumentSans%5Bwdth,wght%5D.ttf", "instrument_sans.ttf"),
        Triple("48715a42ec242c21e9f02692891e147d022299a52e48d5e413e1a942193ffeda", "jetbrainsmono/JetBrainsMono%5Bwght%5D.ttf", "jetbrains_mono.ttf"),
    )
    val dir = layout.buildDirectory.dir("generated/fonts/font").get().asFile
    inputs.property("fonts", list.toString())
    outputs.dir(dir)
    doLast {
        dir.mkdirs()
        fun sha(f: File) = MessageDigest.getInstance("SHA-256").digest(f.readBytes()).joinToString("") { "%02x".format(it) }
        for ((sum, path, name) in list) {
            val file = dir.resolve(name)
            if (file.exists() && sha(file) == sum) continue
            val part = dir.resolve("$name.part")
            uri("https://raw.githubusercontent.com/google/fonts/$rev/ofl/$path").toURL().openStream().use { i -> part.outputStream().use { i.copyTo(it) } }
            check(sha(part) == sum) { "$name isn't the font it should be" }
            part.renameTo(file)
        }
    }
}

tasks.named("preBuild") { dependsOn(fonts) }
