package io.github.luckythecookie.epiplan.wear

import io.github.luckythecookie.epiplan.wear.Wire
import com.google.android.gms.wearable.DataEvent
import com.google.android.gms.wearable.DataEventBuffer
import com.google.android.gms.wearable.DataMapItem
import com.google.android.gms.wearable.WearableListenerService

class PlanListenerService : WearableListenerService() {
    override fun onDataChanged(events: DataEventBuffer) {
        for (e in events) {
            if (e.type != DataEvent.TYPE_CHANGED || e.dataItem.uri.path != Wire.PATH_PLANNING) continue
            val payload = DataMapItem.fromDataItem(e.dataItem).dataMap.getString(Wire.KEY_PAYLOAD) ?: continue
            runCatching { PlanStore.save(this, Wire.decode(payload)) }
        }
    }
}
