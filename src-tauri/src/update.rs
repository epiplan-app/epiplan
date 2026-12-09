//! Updates: "a new version was found" and installing it.
//!
//! The search and the download are in `planning_core::update`. Installing differs by platform:
//! - Linux: the running binary is replaced (same folder, atomic rename), then the app restarts.
//!   Not possible for an AppImage or a package (.deb, .rpm): the release page is offered instead.
//! - Android: the APK goes to the cache, then `UpdatePlugin.kt` hands it to the system installer.
//!   Android always asks the user to confirm; an app cannot install itself silently.
//! - iPhone: an app cannot install itself either. SideStore is asked to install the .ipa from its
//!   address (`sidestore://install?url=`), and it signs it with the user's Apple ID.

use std::sync::Mutex;

use planning_core::update::{self, Offer, Platform, Update};
use tauri::{AppHandle, Emitter, Manager};

const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// The last offer found: installing uses it, never an address sent by the page.
#[derive(Default)]
pub struct UpdateState(Mutex<Option<Offer>>);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Looks for a newer release. `None`: up to date.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Update>, String> {
    let offer = tauri::async_runtime::spawn_blocking(|| update::check(CURRENT, Platform::current()))
        .await
        .map_err(|e| e.to_string())??;
    let info = offer.as_ref().map(|o| o.update.clone());
    *lock(&app.state::<UpdateState>().0) = offer;
    Ok(info)
}

/// Opens the release page of the last offer (the address comes from the check, not from the page).
#[tauri::command]
pub fn update_open_page(app: AppHandle) -> Result<(), String> {
    let page = lock(&app.state::<UpdateState>().0).as_ref().map(|o| o.update.page.clone()).ok_or("Aucune mise à jour trouvée.")?;
    crate::open_in_browser(&app, &page)
}

/// Installs the offer found by the last check (see the module comment for what that means).
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let offer = lock(&app.state::<UpdateState>().0).clone().ok_or("Aucune mise à jour à installer.")?;
    tauri::async_runtime::spawn_blocking(move || install(&app, &offer)).await.map_err(|e| e.to_string())?
}

fn progress(app: &AppHandle) -> impl FnMut(u64, u64) + '_ {
    let mut last = 0u64;
    move |done, total| {
        // About 100 events per download, not one per 64 KiB.
        let step = (total / 100).max(256 * 1024);
        if done == total || done >= last + step {
            last = done;
            let _ = app.emit("update-progress", serde_json::json!({ "done": done, "total": total }));
        }
    }
}

#[cfg(target_os = "linux")]
fn install(app: &AppHandle, offer: &Offer) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    if std::env::var_os("APPIMAGE").is_some() {
        return Err("Cette copie est un AppImage : télécharge le nouvel AppImage sur la page de la release.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("Dossier de l'application introuvable.")?;
    let not_writable = || "Cette copie est installée par un paquet ou dans un dossier protégé : mets-la à jour avec le paquet de la release.".to_string();
    // Same folder as the binary: the final rename stays on one filesystem, so it is atomic.
    let staged = dir.join(format!(".epiplan-update-{}", std::process::id()));
    if std::fs::File::create(&staged).is_err() {
        return Err(not_writable());
    }
    // The hash is required here: this file is about to run on the user's computer.
    if let Err(e) = update::download(offer, &staged, true, progress(app)) {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    let finish = || -> Result<(), String> {
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        std::fs::rename(&staged, &exe).map_err(|_| not_writable())
    };
    if let Err(e) = finish() {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    // Restart: a shell waits a second (so that this instance has quit and the single-instance
    // lock is free), then starts the new binary. The path was read before the rename: afterwards
    // Linux reports the running one as "(deleted)".
    let _ = std::process::Command::new("sh")
        .args(["-c", "sleep 1; exec \"$0\"", &exe.to_string_lossy()])
        .spawn();
    app.exit(0);
    Ok(())
}

#[cfg(target_os = "android")]
fn install(app: &AppHandle, offer: &Offer) -> Result<(), String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("updates");
    // Old downloads first: they are tens of megabytes each.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let apk = dir.join("epiplan.apk");
    // The hash is checked when GitHub gives one; Android itself refuses an APK that is not signed
    // with the key of the installed app.
    update::download(offer, &apk, false, progress(app))?;
    mobile::install_apk(app, &apk)
}

#[cfg(target_os = "ios")]
fn install(app: &AppHandle, offer: &Offer) -> Result<(), String> {
    let url = offer.url.as_deref().ok_or("Pas de fichier pour cet appareil dans la release.")?;
    let encoded: String = url
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    crate::open_in_browser(app, &format!("sidestore://install?url={encoded}"))
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "ios")))]
fn install(_app: &AppHandle, _offer: &Offer) -> Result<(), String> {
    Err("Pas de mise à jour automatique sur ce système.".into())
}

/// Android: the Kotlin `UpdatePlugin` (in the app's own Android project).
#[cfg(target_os = "android")]
pub mod mobile {
    use std::path::Path;

    use serde::Serialize;
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    const PACKAGE: &str = "io.github.luckythecookie.epiplan";

    struct Plugin(PluginHandle<Wry>);

    #[derive(Serialize)]
    struct InstallArgs<'a> {
        path: &'a str,
    }

    pub fn init() -> TauriPlugin<Wry> {
        Builder::new("epiupdate")
            .setup(|app, api| {
                app.manage(Plugin(api.register_android_plugin(PACKAGE, "UpdatePlugin")?));
                Ok(())
            })
            .build()
    }

    pub fn install_apk(app: &AppHandle, apk: &Path) -> Result<(), String> {
        let plugin = app.try_state::<Plugin>().map(|p| p.0.clone()).ok_or("Installation indisponible.")?;
        plugin
            .run_mobile_plugin::<serde_json::Value>("installApk", InstallArgs { path: &apk.to_string_lossy() })
            .map(|_| ())
            .map_err(|e| match e {
                tauri::plugin::mobile::PluginInvokeError::InvokeRejected(r) => r.message.unwrap_or_else(|| "Installation refusée.".into()),
                other => other.to_string(),
            })
    }
}
