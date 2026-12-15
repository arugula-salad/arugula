plugins {
    id("com.android.library") version "9.5.1" apply false
    id("com.android.application") version "9.5.1" apply false
    // AGP 9 has Kotlin built in; Compose's compiler plugin is the one extra,
    // at the Kotlin it brings.
    id("org.jetbrains.kotlin.plugin.compose") version "2.4.21" apply false
    // The app's third-party notices (scripts/native-notices, Arugula #2193):
    // its export task only, run by hand; nothing of it goes in the app.
    id("com.mikepenz.aboutlibraries.plugin") version "15.3.0" apply false
}
