package io.github.luckythecookie.epiplan

// Sends the planning to the Wear OS app (called from src-tauri/src/wear.rs).
//
// The watch app (wear/) has this app's package name and signature, which is what makes the Data
// Layer deliver the data to it. The payload is the JSON of `PlanSnapshot` (see wear/). Nothing
// here reads or logs it.

import android.app.Activity
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.android.gms.wearable.PutDataMapRequest
import com.google.android.gms.wearable.Wearable

private const val PATH_PLANNING = "/planning"
private const val KEY_PAYLOAD = "payload"

@TauriPlugin
class WearPlugin(private val activity: Activity) : Plugin(activity) {
    /** Puts the planning in the Data Layer: the watch gets it now, or when it next connects. */
    @Command
    fun push(invoke: Invoke) {
        val payload = invoke.getArgs().getString("payload", "") ?: ""
        if (payload.isEmpty()) {
            invoke.reject("Rien à envoyer.")
            return
        }
        val request = PutDataMapRequest.create(PATH_PLANNING).apply {
            dataMap.putString(KEY_PAYLOAD, payload)
            // The same payload twice would not wake the watch: each one is made unique.
            dataMap.putLong("ts", System.currentTimeMillis())
        }.asPutDataRequest().setUrgent()
        Wearable.getDataClient(activity).putDataItem(request)
            .addOnSuccessListener { invoke.resolve() }
            .addOnFailureListener { invoke.reject("Envoi à la montre impossible.") }
    }

    /** The watches connected right now (empty without Google Play services or without a watch). */
    @Command
    fun watches(invoke: Invoke) {
        Wearable.getNodeClient(activity).connectedNodes
            .addOnSuccessListener { nodes ->
                val names = JSArray()
                nodes.forEach { names.put(it.displayName) }
                invoke.resolve(JSObject().put("names", names))
            }
            .addOnFailureListener { invoke.resolve(JSObject().put("names", JSArray())) }
    }
}
