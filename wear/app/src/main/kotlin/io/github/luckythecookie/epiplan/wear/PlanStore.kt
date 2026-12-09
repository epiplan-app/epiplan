package io.github.luckythecookie.epiplan.wear

import android.content.Context
import android.net.Uri
import io.github.luckythecookie.epiplan.wear.PlanSnapshot
import io.github.luckythecookie.epiplan.wear.Wire
import com.google.android.gms.wearable.DataMapItem
import com.google.android.gms.wearable.Wearable
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.tasks.await
import kotlinx.coroutines.withContext
import java.io.File

/** Local cache of the last snapshot received from the phone: the watch works offline from it. */
object PlanStore {
    private val _snapshot = MutableStateFlow<PlanSnapshot?>(null)
    val snapshot: StateFlow<PlanSnapshot?> = _snapshot.asStateFlow()

    private fun file(ctx: Context) = File(ctx.applicationContext.filesDir, "planning.json")

    /** Re-read the cache from disk (also picks up files pushed with adb for testing). */
    fun reload(ctx: Context): PlanSnapshot? {
        val f = file(ctx)
        val snap = runCatching { if (f.exists()) Wire.decode(f.readText()) else null }.getOrNull()
        _snapshot.value = snap
        return snap
    }

    fun save(ctx: Context, snap: PlanSnapshot) {
        val f = file(ctx)
        val tmp = File(f.parentFile, "planning.json.tmp")
        tmp.writeText(Wire.encode(snap))
        tmp.renameTo(f)
        _snapshot.value = snap
        NextEventTileService.requestUpdate(ctx)
        AgendaTileService.requestUpdate(ctx)
        NextEventComplicationService.requestUpdate(ctx)
    }

    /** The Data Layer keeps the last item: pull it at startup in case no change callback fired. */
    suspend fun pullFromDataLayer(ctx: Context) = withContext(Dispatchers.IO) {
        runCatching {
            val buf = Wearable.getDataClient(ctx).getDataItems(Uri.parse("wear://*${Wire.PATH_PLANNING}")).await()
            try {
                buf.firstOrNull()?.let { item ->
                    val payload = DataMapItem.fromDataItem(item).dataMap.getString(Wire.KEY_PAYLOAD)
                    if (payload != null) {
                        val snap = Wire.decode(payload)
                        if (snap.syncedAt >= (_snapshot.value?.syncedAt ?: 0L)) save(ctx, snap)
                    }
                }
            } finally {
                buf.release()
            }
        }
    }
}
