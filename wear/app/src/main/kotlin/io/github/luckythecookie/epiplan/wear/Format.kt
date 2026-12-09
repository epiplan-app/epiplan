package io.github.luckythecookie.epiplan.wear

import io.github.luckythecookie.epiplan.wear.PlanEvent
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

private val FR = Locale.FRENCH
private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
private val HOUR = DateTimeFormatter.ofPattern("HH:mm", FR)
private val DAY = DateTimeFormatter.ofPattern("EEE d MMM", FR)

fun zone(): ZoneId = ZoneId.systemDefault().takeIf { it.id != "GMT" && it.id != "UTC" } ?: PARIS

fun hour(millis: Long): String = HOUR.format(Instant.ofEpochMilli(millis).atZone(zone()))
fun timeRange(e: PlanEvent) = "${hour(e.start)} – ${hour(e.end)}"

fun dayOf(millis: Long): LocalDate = Instant.ofEpochMilli(millis).atZone(zone()).toLocalDate()

fun dayLabel(millis: Long, now: Long): String {
    val d = dayOf(millis)
    val today = dayOf(now)
    return when (d) {
        today -> "Aujourd'hui"
        today.plusDays(1) -> "Demain"
        else -> DAY.format(d).replaceFirstChar { it.uppercase() }
    }
}

/** "En cours", "dans 12 min", "dans 2 h 15", "demain 09:00", "lun. 23 nov." */
fun countdown(e: PlanEvent, now: Long): String {
    if (now in e.start until e.end) return "En cours"
    val mins = (e.start - now) / 60_000
    return when {
        mins < 1 -> "Maintenant"
        mins < 60 -> "dans $mins min"
        mins < 6 * 60 -> "dans ${mins / 60} h ${"%02d".format(mins % 60)}"
        else -> dayLabel(e.start, now).let { if (it == "Aujourd'hui") "à ${hour(e.start)}" else it }
    }
}

fun shortTitle(e: PlanEvent): String = e.moduleCode ?: e.title

private val LONG_DAY = DateTimeFormatter.ofPattern("EEEE d MMMM", FR)

fun longDay(millis: Long): String =
    LONG_DAY.format(Instant.ofEpochMilli(millis).atZone(zone())).replaceFirstChar { it.uppercase() }

fun duration(e: PlanEvent): String {
    val m = (e.end - e.start) / 60_000
    return if (m < 60) "$m min" else "${m / 60} h" + if (m % 60 == 0L) "" else " ${"%02d".format(m % 60)}"
}

/** Compact form for complications: "1h46", "12 min", "en cours". */
fun countdownShort(e: PlanEvent, now: Long): String {
    if (now in e.start until e.end) return "en cours"
    val mins = ((e.start - now) / 60_000).coerceAtLeast(0)
    return when {
        mins < 60 -> "$mins min"
        mins < 24 * 60 -> "${mins / 60}h${"%02d".format(mins % 60)}"
        else -> "${mins / (24 * 60)} j"
    }
}

/** Fraction (0..1) of the event already elapsed; 0 if it has not started. */
fun elapsed(e: PlanEvent, now: Long): Float =
    if (now <= e.start) 0f else ((now - e.start).toFloat() / (e.end - e.start).coerceAtLeast(1)).coerceIn(0f, 1f)
