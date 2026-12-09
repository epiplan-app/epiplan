package io.github.luckythecookie.epiplan.wear

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.wear.compose.foundation.lazy.TransformingLazyColumn
import androidx.wear.compose.foundation.lazy.rememberTransformingLazyColumnState
import androidx.wear.compose.material3.AppScaffold
import androidx.wear.compose.material3.Card
import androidx.wear.compose.material3.CardDefaults
import androidx.wear.compose.material3.LinearProgressIndicator
import androidx.wear.compose.material3.ListHeader
import androidx.wear.compose.material3.MaterialTheme
import androidx.wear.compose.material3.ScreenScaffold
import androidx.wear.compose.material3.SurfaceTransformation
import androidx.wear.compose.material3.Text
import androidx.wear.compose.material3.lazy.rememberTransformationSpec
import androidx.wear.compose.material3.lazy.transformedHeight
import io.github.luckythecookie.epiplan.wear.PlanEvent
import io.github.luckythecookie.epiplan.wear.SyncError
import kotlinx.coroutines.delay

/** Stable pastel hue per module, so each subject keeps its colour across the app. */
private fun accent(code: String?): Color {
    val h = ((code ?: "?").hashCode().toLong() and 0x7fffffff) % 360
    return Color.hsv(h.toFloat(), 0.45f, 0.98f)
}

@Composable
fun EpiplanWearApp() {
    MaterialTheme {
        AppScaffold { Root() }
    }
}

@Composable
private fun Root() {
    val snapshot by PlanStore.snapshot.collectAsState()
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(Unit) { while (true) { now = System.currentTimeMillis(); delay(30_000) } }

    var selectedId by rememberSaveable { mutableStateOf<Long?>(null) }
    val events = snapshot?.events.orEmpty()
    val selected = selectedId?.let { id -> events.firstOrNull { it.id == id } }
    BackHandler(enabled = selected != null) { selectedId = null }

    AnimatedContent(
        targetState = selected,
        transitionSpec = {
            if (targetState != null) {
                (slideInHorizontally { it / 3 } + fadeIn()) togetherWith (fadeOut())
            } else {
                fadeIn() togetherWith (slideOutHorizontally { it / 3 } + fadeOut())
            }
        },
        label = "screen",
    ) { sel ->
        if (sel == null) {
            PlanningScreen(snapshot, now, onOpen = { selectedId = it.id })
        } else {
            DetailScreen(sel, now)
        }
    }
}

// ---------- list ----------

@Composable
private fun PlanningScreen(snap: PlanSnapshot?, now: Long, onOpen: (PlanEvent) -> Unit) {
    val state = rememberTransformingLazyColumnState()
    val spec = rememberTransformationSpec()

    ScreenScaffold(state) { padding ->
        TransformingLazyColumn(state = state, contentPadding = padding) {
            if (snap == null) {
                item { EmptyState("Pas encore de planning", "Ouvre l'appli sur ton téléphone et connecte-toi à Epitech.", Modifier.transformedHeight(this, spec)) }
                return@TransformingLazyColumn
            }
            if (snap.error == SyncError.AUTH_REQUIRED) {
                item { Banner("Reconnecte-toi sur le téléphone", Modifier.transformedHeight(this, spec), SurfaceTransformation(spec)) }
            }
            val upcoming = snap.upcoming(now)
            if (upcoming.isEmpty()) {
                item { EmptyState("Rien de prévu", "Aucune activité à venir dans ton planning.", Modifier.transformedHeight(this, spec)) }
                return@TransformingLazyColumn
            }

            item {
                ListHeader(modifier = Modifier.transformedHeight(this, spec), transformation = SurfaceTransformation(spec)) {
                    Text(if (now in upcoming.first().start until upcoming.first().end) "En cours" else "Prochain")
                }
            }
            item {
                HeroCard(upcoming.first(), now, { onOpen(upcoming.first()) },
                    Modifier.transformedHeight(this, spec), SurfaceTransformation(spec))
            }

            for ((_, dayEvents) in upcoming.drop(1).groupBy { dayOf(it.start) }) {
                item {
                    ListHeader(modifier = Modifier.transformedHeight(this, spec), transformation = SurfaceTransformation(spec)) {
                        Text(dayLabel(dayEvents.first().start, now))
                    }
                }
                for (e in dayEvents) {
                    item(key = e.id) {
                        EventRow(e, { onOpen(e) }, Modifier.transformedHeight(this, spec), SurfaceTransformation(spec))
                    }
                }
            }
            item {
                Text(
                    "Synchronisé " + syncAge(snap.syncedAt, now),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().padding(vertical = 14.dp),
                )
            }
        }
    }
}

@Composable
private fun HeroCard(e: PlanEvent, now: Long, onClick: () -> Unit, modifier: Modifier, transformation: SurfaceTransformation) {
    val live = now in e.start until e.end
    val colors = MaterialTheme.colorScheme
    val tint = accent(e.moduleCode)
    val base = if (live) colors.tertiaryContainer else colors.primaryContainer
    val shape = MaterialTheme.shapes.extraLarge
    Card(
        onClick = onClick,
        modifier = modifier.fillMaxWidth().clip(shape).background(
            Brush.linearGradient(listOf(base, lerp(base, tint, 0.28f)))
        ),
        transformation = transformation,
        colors = CardDefaults.cardColors(
            containerColor = Color.Transparent,
            contentColor = if (live) colors.onTertiaryContainer else colors.onPrimaryContainer,
        ),
        contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp, vertical = 14.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(countdown(e, now), style = MaterialTheme.typography.displaySmall)
            e.moduleCode?.let { ModuleChip(it, tint) }
            Text(
                e.title, style = MaterialTheme.typography.titleSmall,
                maxLines = 3, overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(2.dp))
            Text(
                listOfNotNull(timeRange(e), e.room).joinToString(" · "),
                style = MaterialTheme.typography.labelMedium,
                maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
            if (live) {
                Spacer(Modifier.height(4.dp))
                LinearProgressIndicator(
                    progress = { elapsed(e, now) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun ModuleChip(code: String, tint: Color) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Box(Modifier.size(8.dp).background(tint, CircleShape))
        Text(code, style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.Medium)
    }
}

@Composable
private fun EventRow(e: PlanEvent, onClick: () -> Unit, modifier: Modifier, transformation: SurfaceTransformation) {
    val tint = accent(e.moduleCode)
    Card(
        onClick = onClick,
        modifier = modifier.fillMaxWidth(),
        transformation = transformation,
        contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 0.dp, end = 12.dp, top = 0.dp, bottom = 0.dp),
    ) {
        Row(Modifier.height(IntrinsicSize.Min), verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier.fillMaxHeight().width(6.dp)
                    .background(tint, RoundedCornerShape(topEnd = 3.dp, bottomEnd = 3.dp))
            )
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f).padding(vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(hour(e.start), style = MaterialTheme.typography.titleMedium, color = tint)
                    Text(duration(e), style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant)
                    if (e.isExam) {
                        Box(Modifier.size(8.dp).background(MaterialTheme.colorScheme.error, CircleShape))
                    }
                }
                Text(e.title, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                e.room?.let {
                    Text(it, style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

// ---------- detail ----------

@Composable
private fun DetailScreen(e: PlanEvent, now: Long) {
    val state = rememberTransformingLazyColumnState()
    val spec = rememberTransformationSpec()
    val tint = accent(e.moduleCode)
    val live = now in e.start until e.end
    val past = now >= e.end

    ScreenScaffold(state) { padding ->
        TransformingLazyColumn(state = state, contentPadding = padding) {
            item {
                Column(
                    Modifier.fillMaxWidth().transformedHeight(this, spec).padding(horizontal = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(
                        if (past) "Terminé" else countdown(e, now),
                        style = MaterialTheme.typography.displaySmall,
                        color = if (live) MaterialTheme.colorScheme.tertiary else tint,
                        textAlign = TextAlign.Center,
                    )
                    if (live) {
                        Spacer(Modifier.height(6.dp))
                        LinearProgressIndicator(progress = { elapsed(e, now) }, modifier = Modifier.fillMaxWidth(0.7f))
                    }
                }
            }
            item {
                Text(
                    e.title, style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp),
                )
            }
            item { InfoRow("Quand", longDay(e.start) + "\n" + timeRange(e) + " (" + duration(e) + ")", tint, Modifier.transformedHeight(this, spec), SurfaceTransformation(spec)) }
            e.room?.let { r ->
                item { InfoRow("Salle", r, tint, Modifier.transformedHeight(this, spec), SurfaceTransformation(spec)) }
            }
            val module = listOfNotNull(e.moduleCode, e.moduleName).joinToString(" · ")
            if (module.isNotEmpty()) {
                item { InfoRow("Module", module, tint, Modifier.transformedHeight(this, spec), SurfaceTransformation(spec)) }
            }
            if (e.isExam) {
                item {
                    Banner("Examen", Modifier.transformedHeight(this, spec), SurfaceTransformation(spec))
                }
            }
            item { Spacer(Modifier.height(16.dp)) }
        }
    }
}

@Composable
private fun InfoRow(label: String, value: String, tint: Color, modifier: Modifier, transformation: SurfaceTransformation) {
    Card(
        onClick = {},
        modifier = modifier.fillMaxWidth(),
        transformation = transformation,
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(label.uppercase(), style = MaterialTheme.typography.labelSmall, color = tint)
            Text(value, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

// ---------- misc ----------

@Composable
private fun EmptyState(title: String, body: String, modifier: Modifier) {
    Column(
        modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(title, style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
        Text(
            body, style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun Banner(text: String, modifier: Modifier, transformation: SurfaceTransformation) {
    Card(
        onClick = {},
        modifier = modifier.fillMaxWidth(),
        transformation = transformation,
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.errorContainer,
            contentColor = MaterialTheme.colorScheme.onErrorContainer,
        ),
    ) { Text(text, style = MaterialTheme.typography.titleSmall, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth()) }
}

private fun syncAge(syncedAt: Long, now: Long): String {
    if (syncedAt == 0L) return "jamais"
    val m = (now - syncedAt) / 60_000
    return when {
        m < 1 -> "à l'instant"
        m < 60 -> "il y a $m min"
        m < 24 * 60 -> "il y a ${m / 60} h"
        else -> "il y a ${m / (24 * 60)} j"
    }
}
