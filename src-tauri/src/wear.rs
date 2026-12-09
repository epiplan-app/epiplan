//! The watch: sends my planning to the Wear OS app (`wear/`) through the Data Layer.
//!
//! The phone does all the work (sign-in, requests), the watch only shows what it receives: the
//! next activities, as tiles, a complication and a list. Android only; elsewhere these commands do
//! nothing.

#[cfg(target_os = "android")]
use chrono::Utc;
#[cfg(target_os = "android")]
use planning_core::planning;
use tauri::AppHandle;

/// Reads my next activities and pushes them to the paired watch (a no-op without one).
#[tauri::command]
pub async fn wear_sync(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let snapshot = crate::run(app.clone(), |c| planning::watch_snapshot(c, Utc::now())).await?;
        let payload = serde_json::to_string(&snapshot).map_err(|e| e.to_string())?;
        return tauri::async_runtime::spawn_blocking(move || mobile::push(&app, &payload)).await.map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(())
    }
}

/// Names of the watches connected right now.
#[tauri::command]
pub async fn wear_watches(app: AppHandle) -> Result<Vec<String>, String> {
    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || mobile::watches(&app)).await.map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(Vec::new())
    }
}

/// Android: the Kotlin `WearPlugin` (in the app's own Android project).
#[cfg(target_os = "android")]
pub mod mobile {
    use serde::{Deserialize, Serialize};
    use tauri::plugin::mobile::PluginInvokeError;
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    const PACKAGE: &str = "io.github.luckythecookie.epiplan";

    struct Plugin(PluginHandle<Wry>);

    #[derive(Serialize)]
    struct PushArgs<'a> {
        payload: &'a str,
    }

    #[derive(Deserialize)]
    struct Watches {
        names: Vec<String>,
    }

    pub fn init() -> TauriPlugin<Wry> {
        Builder::new("epiwear")
            .setup(|app, api| {
                app.manage(Plugin(api.register_android_plugin(PACKAGE, "WearPlugin")?));
                Ok(())
            })
            .build()
    }

    fn handle(app: &AppHandle) -> Result<PluginHandle<Wry>, String> {
        app.try_state::<Plugin>().map(|p| p.0.clone()).ok_or_else(|| "Montre indisponible.".into())
    }

    fn message(e: PluginInvokeError) -> String {
        match e {
            PluginInvokeError::InvokeRejected(r) => r.message.unwrap_or_else(|| "Envoi à la montre refusé.".into()),
            other => other.to_string(),
        }
    }

    pub fn push(app: &AppHandle, payload: &str) -> Result<(), String> {
        handle(app)?.run_mobile_plugin::<serde_json::Value>("push", PushArgs { payload }).map(|_| ()).map_err(message)
    }

    pub fn watches(app: &AppHandle) -> Result<Vec<String>, String> {
        handle(app)?.run_mobile_plugin::<Watches>("watches", ()).map(|w| w.names).map_err(message)
    }
}
