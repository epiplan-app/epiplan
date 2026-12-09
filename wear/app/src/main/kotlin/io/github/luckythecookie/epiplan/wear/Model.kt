package io.github.luckythecookie.epiplan.wear

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/** One planning activity the student is registered to. Times are epoch millis (UTC). */
@Serializable
data class PlanEvent(
    val id: Long,
    val title: String,
    val moduleCode: String? = null,
    val moduleName: String? = null,
    val start: Long,
    val end: Long,
    val room: String? = null,
    val isExam: Boolean = false,
)

enum class SyncError { AUTH_REQUIRED, NETWORK, OTHER }

/** What the phone sends to the watch (and what the watch caches). */
@Serializable
data class PlanSnapshot(
    val events: List<PlanEvent> = emptyList(),
    val syncedAt: Long = 0L,
    val login: String? = null,
    val error: SyncError? = null,
) {
    fun upcoming(now: Long): List<PlanEvent> = events.filter { it.end > now }.sortedBy { it.start }
    fun next(now: Long): PlanEvent? = upcoming(now).firstOrNull()
}

object Wire {
    const val PATH_PLANNING = "/planning"
    const val KEY_PAYLOAD = "payload"
    val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }

    fun encode(s: PlanSnapshot): String = json.encodeToString(PlanSnapshot.serializer(), s)
    fun decode(s: String): PlanSnapshot = json.decodeFromString(PlanSnapshot.serializer(), s)
}
