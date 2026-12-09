package io.github.luckythecookie.epiplan

// Installs a downloaded update on Android (called from src-tauri/src/update.rs).
//
// An app cannot install itself silently: this hands the APK to the system installer, which asks
// the user to confirm. The APK must be signed with the key of the installed app, or Android
// refuses it. The first time, Android also asks to allow Epiplan to install apps.

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File

@TauriPlugin
class UpdatePlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun installApk(invoke: Invoke) {
        // getArgs, not a parsed class: release builds shrink classes that only reflection reaches.
        val file = File(invoke.getArgs().getString("path", "") ?: "")
        // Only the app's own cache folder: never a path the page could choose elsewhere.
        if (!file.isFile || !file.canonicalPath.startsWith(activity.cacheDir.canonicalPath + File.separator)) {
            invoke.reject("Fichier de mise à jour introuvable.")
            return
        }
        if (!activity.packageManager.canRequestPackageInstalls()) {
            val settings = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${activity.packageName}"))
            activity.startActivity(settings)
            invoke.reject("Autorise Epiplan à installer des applications dans la fenêtre qui s'ouvre, puis touche Installer de nouveau.")
            return
        }
        val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
        val install = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        activity.startActivity(install)
        invoke.resolve()
    }
}
