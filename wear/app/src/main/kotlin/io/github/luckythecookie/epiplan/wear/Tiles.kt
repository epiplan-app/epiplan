package io.github.luckythecookie.epiplan.wear

import android.content.Context
import androidx.wear.protolayout.ActionBuilders
import androidx.wear.protolayout.DimensionBuilders.dp
import androidx.wear.protolayout.DimensionBuilders.expand
import androidx.wear.protolayout.LayoutElementBuilders
import androidx.wear.protolayout.LayoutElementBuilders.Column
import androidx.wear.protolayout.LayoutElementBuilders.Row
import androidx.wear.protolayout.LayoutElementBuilders.Spacer
import androidx.wear.protolayout.ModifiersBuilders
import androidx.wear.protolayout.ResourceBuilders.Resources
import androidx.wear.protolayout.TimelineBuilders.Timeline
import androidx.wear.protolayout.TimelineBuilders.TimelineEntry
import androidx.wear.protolayout.material3.MaterialScope
import androidx.wear.protolayout.material3.Typography
import androidx.wear.protolayout.material3.materialScope
import androidx.wear.protolayout.material3.primaryLayout
import androidx.wear.protolayout.material3.text
import androidx.wear.protolayout.material3.textEdgeButton
import androidx.wear.protolayout.types.layoutString
import androidx.wear.tiles.RequestBuilders.ResourcesRequest
import androidx.wear.tiles.RequestBuilders.TileRequest
import androidx.wear.tiles.TileBuilders.Tile
import androidx.wear.tiles.TileService
import io.github.luckythecookie.epiplan.wear.PlanEvent
import io.github.luckythecookie.epiplan.wear.PlanSnapshot
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture

private const val RES_VERSION = "2"

private fun clip(s: String, n: Int) = if (s.length <= n) s else s.take(n - 1).trimEnd() + "…"

/** Shared plumbing: load the cached planning, render a Material 3 layout, refresh at the right moment. */
abstract class PlanningTileService : TileService() {

    protected abstract fun MaterialScope.layout(snap: PlanSnapshot?, now: Long, open: ModifiersBuilders.Clickable): LayoutElementBuilders.LayoutElement

    /** When the tile content changes by itself (an event starts or ends); at least every 15 min. */
    protected open fun nextChange(snap: PlanSnapshot?, now: Long): Long {
        val next = snap?.next(now) ?: return now + 15 * 60_000
        return if (now < next.start) next.start else next.end
    }

    override fun onTileRequest(requestParams: TileRequest): ListenableFuture<Tile> {
        val snap = PlanStore.snapshot.value ?: PlanStore.reload(this)
        val now = System.currentTimeMillis()
        val open = ModifiersBuilders.Clickable.Builder()
            .setId("open")
            .setOnClick(
                ActionBuilders.LaunchAction.Builder().setAndroidActivity(
                    ActionBuilders.AndroidActivity.Builder()
                        .setPackageName(packageName)
                        .setClassName(MainActivity::class.java.name)
                        .build()
                ).build()
            ).build()

        val root = materialScope(this, requestParams.deviceConfiguration, allowDynamicTheme = true) {
            layout(snap, now, open)
        }
        val freshness = (nextChange(snap, now) - now).coerceIn(60_000L, 15 * 60_000L)
        return Futures.immediateFuture(
            Tile.Builder()
                .setResourcesVersion(RES_VERSION)
                .setFreshnessIntervalMillis(freshness)
                .setTileTimeline(
                    Timeline.Builder().addTimelineEntry(
                        TimelineEntry.Builder().setLayout(
                            LayoutElementBuilders.Layout.Builder().setRoot(root).build()
                        ).build()
                    ).build()
                ).build()
        )
    }

    override fun onTileResourcesRequest(requestParams: ResourcesRequest): ListenableFuture<Resources> =
        Futures.immediateFuture(Resources.Builder().setVersion(RES_VERSION).build())
}

/** Plain tile: big blue countdown, title below, hour and room in grey. Tap opens the app. */
class NextEventTileService : PlanningTileService() {

    override fun MaterialScope.layout(snap: PlanSnapshot?, now: Long, open: ModifiersBuilders.Clickable) = run {
        val next = snap?.next(now)

        fun line(s: String, size: Float, weight: Int, color: Int, lines: Int = 1) =
            LayoutElementBuilders.Text.Builder().setText(s)
                .setMaxLines(lines)
                .setOverflow(LayoutElementBuilders.TEXT_OVERFLOW_ELLIPSIZE_END)
                .setMultilineAlignment(LayoutElementBuilders.TEXT_ALIGN_CENTER)
                .setFontStyle(
                    LayoutElementBuilders.FontStyle.Builder()
                        .setSize(androidx.wear.protolayout.DimensionBuilders.sp(size))
                        .setWeight(weight)
                        .setColor(androidx.wear.protolayout.ColorBuilders.argb(color))
                        .build()
                ).build()

        val blue = 0xFFB4C5FF.toInt()
        val white = 0xFFE6E1E5.toInt()
        val grey = 0xFFB0B0B8.toInt()
        val gap = { h: Float -> Spacer.Builder().setHeight(dp(h)).build() }

        val col = Column.Builder().setHorizontalAlignment(LayoutElementBuilders.HORIZONTAL_ALIGN_CENTER)
        if (next == null) {
            col.addContent(line("Rien de prévu", 18f, LayoutElementBuilders.FONT_WEIGHT_MEDIUM, white))
            col.addContent(line("Planning à jour", 12f, LayoutElementBuilders.FONT_WEIGHT_NORMAL, grey))
        } else {
            col.addContent(line(countdown(next, now), 28f, LayoutElementBuilders.FONT_WEIGHT_BOLD, blue))
            col.addContent(gap(4f))
            col.addContent(line(next.title, 15f, LayoutElementBuilders.FONT_WEIGHT_MEDIUM, white, lines = 3))
            col.addContent(gap(4f))
            col.addContent(
                line(
                    listOfNotNull(timeRange(next), next.room).joinToString(" · "),
                    12f, LayoutElementBuilders.FONT_WEIGHT_NORMAL, grey, lines = 2,
                )
            )
        }
        LayoutElementBuilders.Box.Builder()
            .setWidth(expand()).setHeight(expand())
            .setHorizontalAlignment(LayoutElementBuilders.HORIZONTAL_ALIGN_CENTER)
            .setVerticalAlignment(LayoutElementBuilders.VERTICAL_ALIGN_CENTER)
            .setModifiers(
                ModifiersBuilders.Modifiers.Builder()
                    .setClickable(open)
                    .setPadding(ModifiersBuilders.Padding.Builder().setAll(dp(22f)).build())
                    .build()
            )
            .addContent(col.build())
            .build()
    }

    companion object {
        fun requestUpdate(ctx: Context) {
            runCatching { getUpdater(ctx.applicationContext).requestUpdate(NextEventTileService::class.java) }
        }
    }
}

/** The day at a glance: the next few events as compact "hour · title" rows. */
class AgendaTileService : PlanningTileService() {

    override fun MaterialScope.layout(snap: PlanSnapshot?, now: Long, open: ModifiersBuilders.Clickable) = run {
        val upcoming = snap?.upcoming(now).orEmpty()
        // Today's events if any, otherwise the next day that has some.
        val day = upcoming.firstOrNull()?.let { dayOf(it.start) }
        val list = upcoming.filter { dayOf(it.start) == day }
        val shown = list.take(MAX_ROWS)

        primaryLayout(
            titleSlot = {
                text(
                    (if (day == null) "Planning" else dayLabel(upcoming.first().start, now)).layoutString,
                    typography = Typography.TITLE_MEDIUM, color = colorScheme.primary,
                )
            },
            mainSlot = {
                if (shown.isEmpty()) {
                    text("Rien de prévu".layoutString, typography = Typography.BODY_MEDIUM)
                } else {
                    val col = Column.Builder().setWidth(expand())
                    shown.forEachIndexed { i, e ->
                        if (i > 0) col.addContent(Spacer.Builder().setHeight(dp(5f)).build())
                        col.addContent(row(e, now))
                    }
                    if (list.size > shown.size) {
                        col.addContent(Spacer.Builder().setHeight(dp(5f)).build())
                        col.addContent(
                            text("+${list.size - shown.size} autres".layoutString,
                                typography = Typography.LABEL_SMALL, color = colorScheme.onSurfaceVariant)
                        )
                    }
                    col.build()
                }
            },
            bottomSlot = { textEdgeButton(onClick = open) { text("Planning".layoutString) } },
        )
    }

    private fun MaterialScope.row(e: PlanEvent, now: Long): LayoutElementBuilders.LayoutElement {
        val live = now in e.start until e.end
        return Row.Builder()
            .setVerticalAlignment(LayoutElementBuilders.VERTICAL_ALIGN_CENTER)
            .addContent(
                text(
                    hour(e.start).layoutString, typography = Typography.LABEL_LARGE,
                    color = if (live) colorScheme.tertiary else colorScheme.primary,
                )
            )
            .addContent(Spacer.Builder().setWidth(dp(8f)).build())
            .addContent(text(clip(e.title, 15).layoutString, typography = Typography.BODY_SMALL, maxLines = 1))
            .build()
    }

    override fun nextChange(snap: PlanSnapshot?, now: Long): Long {
        // An event of the list ends or starts: the rows change.
        val next = snap?.next(now) ?: return now + 15 * 60_000
        return if (now < next.start) next.start else next.end
    }

    companion object {
        private const val MAX_ROWS = 3
        fun requestUpdate(ctx: Context) {
            runCatching { getUpdater(ctx.applicationContext).requestUpdate(AgendaTileService::class.java) }
        }
    }
}
