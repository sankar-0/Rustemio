package io.github.sankar0.rustemio

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.FormatListBulleted
import androidx.compose.material.icons.rounded.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

data class Episode(val id: String, val season: Int, val number: Int, val name: String, val desc: String, val thumb: String, val date: Date?) {
    val label get() = L("م$season ح$number", "S$season E$number")
    val soon get() = date?.after(Date()) ?: false
    val day get() = date?.let { SimpleDateFormat("d MMMM yyyy", if (Prefs.lang == "ar") Locale.forLanguageTag("ar-SA-u-ca-gregory-nu-latn") else Locale.ENGLISH).format(it) } ?: ""
}
class DetailModel(first: Item) {
    var item by mutableStateOf(first); private set
    var ar by mutableStateOf<Ar?>(null); private set
    var episodes by mutableStateOf(listOf<Episode>()); private set
    var runtime by mutableStateOf(""); private set
    var mal by mutableStateOf(""); private set
    var ready by mutableStateOf(false); private set
    val name get() = ar?.name?.ifEmpty { null } ?: item.name
    val desc get() = ar?.desc?.ifEmpty { null } ?: item.desc
    val logo get() = ar?.logo?.ifEmpty { null } ?: item.logo
    val genres get() = ar?.genres?.ifEmpty { null } ?: item.genres
    val seasons get() = episodes.map { it.season }.distinct().sortedBy { if (it == 0) 999 else it }
    private fun date(s: String): Date? = if (s.length < 10) null else try { SimpleDateFormat(if (s.length >= 19) "yyyy-MM-dd'T'HH:mm:ss" else "yyyy-MM-dd", Locale.ROOT).apply { timeZone = TimeZone.getTimeZone("UTC") }.parse(s.take(if (s.length >= 19) 19 else 10)) } catch (_: Exception) { null }
    suspend fun load() = coroutineScope {
        if (ready) return@coroutineScope
        // The add-ons for streams speak IMDb's numbers.
        if (item.id.startsWith("tmdb:")) Arabic.get(item.type, item.id)?.let { if (it.imdb.startsWith("tt")) item = item.copy(id = it.imdb) }
        val type = item.type; val id = item.id
        val words = async { if (Prefs.arabic) Arabic.get(type, id) else null }
        for (a in Store.addons) {
            if (!a.supports("meta", type, id)) continue
            val m = Net.get(a.link("meta", type, id))?.get("meta") ?: continue; val i = Item.of(m, type) ?: continue
            item = i.copy(id = id, name = i.name.ifEmpty { item.name }, poster = i.poster.ifEmpty { item.poster }, bg = i.bg.ifEmpty { item.bg }); runtime = m["runtime"].s
            episodes = m["videos"].a.filter { it["id"].s.isNotEmpty() }.map { v -> Episode(v["id"].s, v["season"].i, if (v["episode"].exists) v["episode"].i else v["number"].i, v["name"].s.ifEmpty { v["title"].s }, v["overview"].s.ifEmpty { v["description"].s }, v["thumbnail"].s, date(v["released"].s)) }
                .distinctBy { it.id }.sortedWith(compareBy({ if (it.season == 0) 999 else it.season }, { it.number }))
            break
        }
        ready = true
        words.await()?.let { a ->
            ar = a
            episodes = episodes.map { e -> val w = a.episodes["${e.season}:${e.number}"]; if (w == null) e else e.copy(name = w[0].ifEmpty { e.name }, desc = w[1].ifEmpty { e.desc }, thumb = e.thumb.ifEmpty { w[2] }) }
        }
        if (id.startsWith("tt") && item.genres.any { it == "Animation" || it == "Anime" }) mal = Anime.score(type, id)
    }
    /** The episode to go on with. */
    val next: Episode? get() = episodes.firstOrNull { it.id == Store.lastVideo(item.id) } ?: episodes.firstOrNull { it.season > 0 } ?: episodes.firstOrNull()
}

private class Target(val id: String, val label: String)
private val stillShape = RoundedCornerShape(12.dp)
@Composable fun DetailView(first: Item) {
    val m = kept("title") { DetailModel(first) }
    val season = kept("season") { mutableIntStateOf(-1) }
    var pick by remember { mutableStateOf<Target?>(null) }
    LaunchedEffect(Unit) { m.load() }
    LaunchedEffect(m.ready) { if (m.ready && season.intValue < 0) season.intValue = m.next?.season ?: 1 }
    fun play(video: String, label: String, s: Source? = null) {
        // Without the wish for the best one, the list comes first.
        if (s == null && !Prefs.auto) { pick = Target(video, label); return }
        Stage.play = Stage.Play(m.item.copy(name = m.name), video, label, m.episodes, s)
    }
    val next = m.next; val target = if (next != null) Target(next.id, next.label) else Target(m.item.id, "")
    val go = listOf(if (Store.place(m.item.id, target.id) > 0) L("أكمل", "Resume") else L("شاهد", "Watch"), target.label).filter { it.isNotEmpty() }.joinToString(" ")
    val buttons: @Composable () -> Unit = {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            MainPill(go, Icons.Rounded.PlayArrow, key = "watch", first = true) { if (m.ready || m.item.type == "movie") play(target.id, target.label) }
            Round(Icons.AutoMirrored.Rounded.FormatListBulleted, L("المصادر", "Sources"), key = "sources") { pick = target }
            Round(if (Hearts.has(m.item.id)) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder, L("المفضلة", "Favorites"), key = "heart") { Hearts.toggle(m.item) }
            Round(if (Store.has(m.item.id)) Icons.Rounded.Check else Icons.Rounded.Add, L("مكتبتي", "Library"), key = "library") { Store.toggle(m.item) }
        }
    }
    val list = m.episodes.filter { it.season == season.intValue }
    Box(Modifier.fillMaxSize()) {
        if (TV) Backdrop(backdrop(m.item, m.ar), Modifier.fillMaxSize())
        CompositionLocalProvider(LocalBringIntoViewSpec provides inside(if (TV) 72.dp else 40.dp)) {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = if (TV) 180.dp else 60.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
                item("head") {
                    if (TV) Column(Modifier.padding(start = side).height(388.dp).widthIn(max = 580.dp), Arrangement.spacedBy(14.dp, Alignment.Bottom)) {
                        TitleArt(m.name, m.logo, 136.dp, 420.dp, true); Facts(m.item.year, m.item.rating, m.genres.take(3), m.runtime, m.mal)
                        T(m.desc, 16, color = Color.White.copy(alpha = 0.88f), lines = 4, tall = 1.5f); Spacer(Modifier.height(2.dp)); buttons()
                    } else Box { Backdrop(backdrop(m.item, m.ar), Modifier.fillMaxWidth().height(440.dp)); Column(Modifier.fillMaxWidth().padding(horizontal = side).padding(top = 260.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
                        TitleArt(m.name, m.logo); Facts(m.item.year, m.item.rating, emptyList(), m.runtime, m.mal)
                        if (m.genres.isNotEmpty()) T(m.genres.take(4).joinToString("  ·  "), 13, 600, Ink.dim, 1)
                        buttons()
                        T(m.desc, 15, color = Color.White.copy(alpha = 0.86f), mod = Modifier.fillMaxWidth(), tall = 1.55f)
                    } }
                }
                if (!m.ready) item("wait") { Wait() }
                if (m.episodes.isNotEmpty()) {
                    item("seasons") { Strip(L("الحلقات", "Episodes"), 8.dp) { items(m.seasons) { s -> Chip(if (s == 0) L("حلقات خاصة", "Specials") else L("الموسم $s", "Season $s"), season.intValue == s, "season$s") { season.intValue = s } } } }
                    if (TV) item("episodes") {
                        val at = rememberLazyListState(); LaunchedEffect(season.intValue) { val k = list.indexOfFirst { it.id == next?.id }; at.scrollToItem(maxOf(0, k)) }
                        CompositionLocalProvider(LocalBringIntoViewSpec provides inside(56.dp)) { LazyRow(state = at, contentPadding = PaddingValues(horizontal = side, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) { items(list, { it.id }) { e ->
                            Column(Modifier.width(256.dp).alpha(if (e.soon) 0.5f else 1f), Arrangement.spacedBy(6.dp)) {
                                Still(e, m, Modifier.fillMaxWidth().height(144.dp).press(stillShape, e.id, label = e.name, hold = { pick = Target(e.id, e.label) }) { play(e.id, e.label) })
                                EpisodeWords(e, 2)
                            }
                        } } }
                    } else items(list, { it.id }) { e ->
                        Row(Modifier.fillMaxWidth().press(stillShape, e.id, grow = 1f, hold = { pick = Target(e.id, e.label) }) { play(e.id, e.label) }.padding(horizontal = side).alpha(if (e.soon) 0.5f else 1f), Arrangement.spacedBy(12.dp)) {
                            Still(e, m, Modifier.size(138.dp, 78.dp)); Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) { EpisodeWords(e, 2) }
                        }
                    }
                }
                if (m.ready) item("around") { AroundView(m.item) }
            }
        }
        if (!TV) BackRound(Modifier.statusBarsPadding().padding(start = 14.dp, top = 6.dp))
    }
    pick?.let { t -> SourcesPanel(m.item.type, t.id, m.item.drawn, null, { pick = null }) { s -> pick = null; play(t.id, t.label, s) } }
}
@Composable private fun Still(e: Episode, m: DetailModel, mod: Modifier) = Box(mod.clip(stillShape)) { Pic(e.thumb.ifEmpty { m.item.bg }, Modifier.fillMaxSize()) }
@Composable private fun EpisodeWords(e: Episode, lines: Int) {
    val n = L("الحلقة ${e.number}", "Episode ${e.number}")
    T(e.name.ifEmpty { n }, if (TV) 16 else 15, 700, lines = 1); T(listOf(n, e.day).filter { it.isNotEmpty() }.joinToString("  ·  "), if (TV) 13 else 12, 600, Ink.dim, 1); if (e.desc.isNotEmpty()) T(e.desc, if (TV) 13 else 12, color = Ink.dim, lines = lines)
}
@Composable fun SourcesPanel(type: String, video: String, anime: Boolean, now: Source?, close: () -> Unit, choose: (Source) -> Unit) {
    var found by remember { mutableStateOf(Found()) }; var done by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { Sources.find(type, video, anime).collect { found = it }; done = true }
    Panel(L("المصادر", "Sources"), close, 470.dp) {
        val l = found.list
        items(l.size) { n -> val s = l[n]; Pick(s.label.ifEmpty { L("جودة غير معروفة", "Unknown quality") }, s.url == now?.url, s.title, s.addon.take(22), first = n == 0) { choose(s) } }
        if (!done) item { Wait() } else if (l.isEmpty()) item { Empty(Sources.none(found.torrents)) }
        else if (found.torrents > 0 && !Prefs.torrents) item { T(L("فيه ${found.torrents} مصدر تورنت مخفي، شغّل التورنت من الإعدادات", "${found.torrents} torrents are hidden; turn them on in Settings"), 12, color = Ink.dim, align = TextAlign.Center, mod = Modifier.padding(14.dp)) }
    }
}
