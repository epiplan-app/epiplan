// The Wear OS app of Epiplan: its own Gradle build (newer Android and Kotlin plugins than the
// Tauri project in src-tauri/gen/android), built by .github/workflows/android.yml.
pluginManagement {
    repositories { google(); mavenCentral(); gradlePluginPortal() }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories { google(); mavenCentral() }
}
rootProject.name = "epiplan-wear"
include(":app")
