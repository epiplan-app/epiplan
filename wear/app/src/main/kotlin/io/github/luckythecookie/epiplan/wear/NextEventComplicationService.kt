package io.github.luckythecookie.epiplan.wear

import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import androidx.wear.watchface.complications.data.ComplicationData
import androidx.wear.watchface.complications.data.ComplicationText
import androidx.wear.watchface.complications.data.ComplicationType
import androidx.wear.watchface.complications.data.CountDownTimeReference
import androidx.wear.watchface.complications.data.LongTextComplicationData
import androidx.wear.watchface.complications.data.MonochromaticImage
import androidx.wear.watchface.complications.data.PlainComplicationText
import androidx.wear.watchface.complications.data.RangedValueComplicationData
import androidx.wear.watchface.complications.data.ShortTextComplicationData
import androidx.wear.watchface.complications.data.TimeDifferenceComplicationText
import androidx.wear.watchface.complications.data.TimeDifferenceStyle
import androidx.wear.watchface.complications.datasource.ComplicationDataSourceUpdateRequester
import androidx.wear.watchface.complications.datasource.ComplicationRequest
import androidx.wear.watchface.complications.datasource.SuspendingComplicationDataSourceService
import io.github.luckythecookie.epiplan.wear.PlanEvent
import java.time.Instant

/**
 * Next class on any watch face.
 *  - short text: start hour + module
 *  - long text:  title + "hour · room"
 *  - ranged:     arc that fills as the class approaches (or elapses once it started) + live countdown
 * Tapping opens the app.
 */
class NextEventComplicationService : SuspendingComplicationDataSourceService() {

    override fun getPreviewData(type: ComplicationType): ComplicationData? {
        val now = System.currentTimeMillis()
        val sample = PlanEvent(
            id = 0, title = "Algorithmique", moduleCode = "B-CPE-100",
            start = now + 45 * 60_000, end = now + 135 * 60_000, room = "Hyrule",
        )
        return build(type, sample, now)
    }

    override suspend fun onComplicationRequest(request: ComplicationRequest): ComplicationData? {
        val snap = PlanStore.snapshot.value ?: PlanStore.reload(this)
        val now = System.currentTimeMillis()
        return build(request.complicationType, snap?.next(now), now)
    }

    private fun tap(): PendingIntent = PendingIntent.getActivity(
        this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun plain(s: String): ComplicationText = PlainComplicationText.Builder(s).build()

    private fun build(type: ComplicationType, e: PlanEvent?, now: Long): ComplicationData? {
        val icon = MonochromaticImage.Builder(Icon.createWithResource(this, R.drawable.ic_calendar)).build()
        val desc = plain(e?.let { "Prochain : ${it.title}, ${hour(it.start)}" } ?: "Aucun cours à venir")
        val live = e != null && now in e.start until e.end

        return when (type) {
            ComplicationType.SHORT_TEXT -> ShortTextComplicationData.Builder(
                plain(e?.let { hour(it.start) } ?: "--:--"), desc,
            )
                .setTitle(plain(e?.let { shortTitle(it).take(8) } ?: "Libre"))
                .setMonochromaticImage(icon)
                .setTapAction(tap())
                .build()

            ComplicationType.LONG_TEXT -> LongTextComplicationData.Builder(
                plain(e?.title ?: "Rien de prévu"), desc,
            )
                .setTitle(plain(e?.let { listOfNotNull(hour(it.start), it.room).joinToString(" · ") } ?: "Planning à jour"))
                .setMonochromaticImage(icon)
                .setTapAction(tap())
                .build()

            ComplicationType.RANGED_VALUE -> {
                // 0..100: share of the class already elapsed, or how close it is (120 min window).
                val pct = when {
                    e == null -> 0f
                    live -> elapsed(e, now) * 100f
                    else -> (100f - ((e.start - now) / 60_000f).coerceIn(0f, 120f) / 120f * 100f)
                }
                val text: ComplicationText = when {
                    e == null -> plain("--")
                    live -> plain("En cours")
                    e.start - now < 24 * 3_600_000L -> TimeDifferenceComplicationText.Builder(
                        TimeDifferenceStyle.SHORT_SINGLE_UNIT,
                        CountDownTimeReference(Instant.ofEpochMilli(e.start)),
                    ).build()
                    else -> plain(countdownShort(e, now))
                }
                RangedValueComplicationData.Builder(pct, 0f, 100f, desc)
                    .setText(text)
                    .setTitle(e?.let { plain(shortTitle(it).take(6)) })
                    .setMonochromaticImage(icon)
                    .setTapAction(tap())
                    .build()
            }

            else -> null
        }
    }

    companion object {
        fun requestUpdate(ctx: Context) {
            runCatching {
                ComplicationDataSourceUpdateRequester.create(
                    ctx.applicationContext,
                    ComponentName(ctx.applicationContext, NextEventComplicationService::class.java),
                ).requestUpdateAll()
            }
        }
    }
}
