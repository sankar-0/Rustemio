package io.github.sankar0.rustemio

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImagePainter
import coil3.compose.rememberAsyncImagePainter
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.abs

val cardWidth: Dp get() = if (TV) 132.dp else 116.dp
private val posterShape = RoundedCornerShape(14.dp)
/** The title in Arabic, once it is known. */
@Composable fun arabic(i: Item): Ar? {
    if (!Prefs.arabic) return null
    val a by produceState(Arabic.known(i.id), i.id) { value = Arabic.get(i.type, i.id) }
    return a
}
fun backdrop(i: Item, a: Ar?): String = a?.bg?.ifEmpty { null } ?: i.bg.ifEmpty { if (i.id.startsWith("tt")) "https://images.metahub.space/background/medium/${i.id}/img" else i.poster }
fun openTitle(i: Item) = Nav.go { DetailView(i) }

/** A poster with its name; in Arabic where there is one. */
@Composable fun Card(i: Item, key: String, first: Boolean = false, width: Dp = cardWidth, hold: (() -> Unit)? = null, named: Boolean = true, lit: ((Item) -> Unit)? = null) {
    val a = arabic(i)
    val name = a?.name?.ifEmpty { null } ?: i.name
    val poster = a?.poster?.ifEmpty { null } ?: i.poster.ifEmpty { if (i.id.startsWith("tt")) "https://images.metahub.space/poster/medium/${i.id}/img" else "" }
    Column(Modifier.width(width), Arrangement.spacedBy(7.dp), Alignment.CenterHorizontally) {
        Box(Modifier.size(width, width * 1.5f).press(posterShape, key, first, label = name, lit = lit?.let { { it(i) } }, hold = hold) { openTitle(i) }.clip(posterShape).border(0.7.dp, Color.White.copy(alpha = 0.09f), posterShape)) {
            Pic(poster, Modifier.fillMaxSize())
            if (i.progress > 0) Box(Modifier.align(Alignment.BottomCenter).padding(8.dp).fillMaxWidth().height(4.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.5f))) { Box(Modifier.fillMaxWidth(i.progress.toFloat()).fillMaxHeight().background(Color.White)) }
        }
        if (named) T(name, 13, 600, Color.White.copy(alpha = 0.86f), 1, TextAlign.Center)
    }
}
/** What was left half seen: its picture lying down, with the episode and how far it got. */
@Composable fun WideCard(i: Item, key: String, hold: (() -> Unit)? = null, lit: ((Item) -> Unit)? = null) {
    val a = arabic(i); val name = a?.name?.ifEmpty { null } ?: i.name; val logo = a?.logo?.ifEmpty { null } ?: i.logo
    val v = (Store.lastVideo(i.id) ?: "").split(":")
    Box(Modifier.size(248.dp, 140.dp).press(posterShape, key, label = name, lit = lit?.let { { it(i) } }, hold = hold) { openTitle(i) }.clip(posterShape)) {
        Pic(backdrop(i, a), Modifier.fillMaxSize())
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0.3f to Color.Transparent, 1f to Color.Black.copy(alpha = 0.86f))))
        Column(Modifier.align(Alignment.BottomStart).fillMaxWidth().padding(12.dp), Arrangement.spacedBy(7.dp)) {
            if (logo.isEmpty()) T(name, 17, 900, lines = 1) else TitleArt(name, logo, 40.dp, 130.dp, true)
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Box(Modifier.weight(1f).height(4.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.3f))) { Box(Modifier.fillMaxWidth(i.progress.toFloat().coerceIn(0f, 1f)).fillMaxHeight().background(Color.White)) }
                if (v.size == 3) T(L("م${v[1]} ح${v[2]}", "S${v[1]} E${v[2]}"), 12, 700, lines = 1)
            }
        }
    }
}
@Composable fun Strip(title: String, gap: Dp = 12.dp, body: LazyListScope.() -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(if (TV) 8.dp else 12.dp)) {
    Head(title, Modifier.padding(start = edge, end = side))
    CompositionLocalProvider(LocalBringIntoViewSpec provides inside(if (TV) 100.dp else 56.dp)) { LazyRow(Modifier.fillMaxWidth(), contentPadding = PaddingValues(start = edge, end = side, top = if (TV) 8.dp else 0.dp, bottom = if (TV) 8.dp else 0.dp), horizontalArrangement = Arrangement.spacedBy(if (TV) gap + 4.dp else gap), content = body) }
}
@Composable fun Titles(title: String, list: List<Item>, first: Boolean = false, away: ((Item) -> Unit)? = null, lit: ((Item) -> Unit)? = null) {
    if (list.isEmpty()) return
    val all = remember(list) { list.distinctBy { it.id } }
    var ask by remember { mutableStateOf<Item?>(null) }
    Strip(title) { items(all, { it.id }) { i -> val h: (() -> Unit)? = away?.let { { ask = i } }; if (TV && away != null) WideCard(i, "$title|${i.id}", h, lit) else Card(i, "$title|${i.id}", first && i === all[0], hold = h, named = !TV, lit = lit) } }
    ask?.let { i -> Panel(i.name, { ask = null }) { item { Pick(L("شيله من الصف", "Remove from row"), icon = Icons.Rounded.Close, first = true) { away?.invoke(i); ask = null } } } }
}
/** Posters side by side, as many as there is room for. */
@Composable fun columns(): Int = ((LocalConfiguration.current.screenWidthDp - (if (TV) 44 else 0) - side.value * 2 + 12) / (104 + 12)).toInt().coerceIn(3, 9).let { if (TV) 6 else it }
fun LazyListScope.grid(list: List<Item>, across: Int, first: Boolean = false) = items(list.distinctBy { it.id }.chunked(across)) { r ->
    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), Arrangement.spacedBy(12.dp)) { r.forEach { i -> BoxWithConstraints(Modifier.weight(1f)) { Card(i, i.id, first && i === list[0], maxWidth) } }; repeat(across - r.size) { Spacer(Modifier.weight(1f)) } }
}

/** The title as its own art, or written where it has none. */
@Composable fun TitleArt(name: String, logo: String, high: Dp = 104.dp, wide: Dp = 290.dp, start: Boolean = false) {
    var bad by remember(logo) { mutableStateOf(logo.isEmpty()) }
    Box(Modifier.heightIn(min = 40.dp, max = high).widthIn(max = wide).semantics { contentDescription = name }, if (start) Alignment.CenterStart else Alignment.Center) {
        if (bad) T(name, if (TV) 44 else 32, 900, lines = 2, align = if (start) TextAlign.Start else TextAlign.Center, tall = 1.15f)
        else { val p = rememberAsyncImagePainter(logo); val s by p.state.collectAsState(); if (s is AsyncImagePainter.State.Error) bad = true; androidx.compose.foundation.Image(p, null, Modifier.size(wide, high), alignment = if (start) Alignment.CenterStart else Alignment.Center, contentScale = ContentScale.Fit) }
    }
}
/** A picture that melts into the page below it, and on a television into the words beside it. */
@Composable fun Backdrop(url: String, mod: Modifier) = Box(mod.clipToBounds()) {
    AnimatedContent(url, Modifier.fillMaxSize(), { fadeIn(tween(450)) togetherWith fadeOut(tween(450)) }, label = "backdrop") { Pic(it, Modifier.fillMaxSize().padding(bottom = 1.dp), back = Color.Transparent, align = Alignment.TopCenter) }
    val bg = Ink.bg
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to bg.copy(alpha = 0.35f), 0.3f to Color.Transparent, 0.55f to bg.copy(alpha = 0.25f), 0.96f to bg, 1f to bg)))
    if (TV) { val l = listOf(bg.copy(alpha = 0.94f), bg.copy(alpha = 0.66f), bg.copy(alpha = 0.16f), Color.Transparent); Box(Modifier.fillMaxSize().background(Brush.horizontalGradient(if (Prefs.lang == "ar") l.reversed() else l))) }
}

// ---------------------------------------------------------------- home

/** Lists of add-ons stay as they came while the app runs. */
private object Kept { val lists = mutableStateMapOf<String, List<Item>>(); var anime by mutableStateOf(listOf(emptyList<Item>(), emptyList())); var lit by mutableStateOf<Item?>(null) }
/** The titles that take turns at the top: a film, a series, a film… */
@Composable private fun heroes(lists: List<Addon.Catalog>): List<Item> {
    val x = lists.firstOrNull(); val y = lists.firstOrNull { it.type != x?.type }
    val a = x?.let { Kept.lists[it.id] } ?: emptyList(); val b = y?.let { Kept.lists[it.id] } ?: emptyList()
    return remember(a, b) { (0 until 20).flatMap { listOfNotNull(a.getOrNull(it), b.getOrNull(it)) }.filter { it.bg.isNotEmpty() && it.desc.isNotEmpty() }.distinctBy { it.id }.take(7) }
}
@Composable private fun Row(c: Addon.Catalog, first: Boolean, lit: ((Item) -> Unit)?) {
    val l = Kept.lists[c.id]
    if (l == null) { LaunchedEffect(c.id) { val got = c.load(); if (got.isNotEmpty()) Kept.lists[c.id] = got }; Spacer(Modifier.height(cardWidth * 1.5f + 62.dp)) } else Titles(c.title, l, first, lit = lit)
}
@Composable fun HomeView() {
    val lists = remember(Store.addons) { Store.addons.flatMap { it.catalogs }.filter { it.type == "movie" || it.type == "series" }.distinctBy { it.id }.take(14) }
    LaunchedEffect(Prefs.anime) { if (Prefs.anime && Kept.anime[0].isEmpty()) Kept.anime = Anime.rows() }
    val going = remember(Store.library) { Store.going }
    val lit: ((Item) -> Unit)? = if (TV) { i -> Kept.lit = i } else null
    val rows: LazyListScope.() -> Unit = {
        if (going.isNotEmpty()) item("going") { Titles(L("أكمل المشاهدة", "Continue watching"), going, !TV, { Store.dismiss(it) }, lit) }
        if (Prefs.services && !TV) item("services") { ServicesRow() }
        lists.take(2).forEachIndexed { n, c -> item(c.id) { Row(c, !TV && n == 0 && going.isEmpty(), lit) } }
        if (Prefs.services && TV) item("services") { ServicesRow() }
        if (Prefs.anime) { item("anime") { Titles(L("أنمي", "Anime"), Kept.anime[0], lit = lit) }; item("animefilms") { Titles(L("أفلام أنمي", "Anime films"), Kept.anime[1], lit = lit) } }
        if (Prefs.sets) item("sets") { SetsRow() }
        lists.drop(2).forEach { c -> item(c.id) { Row(c, false, lit) } }
    }
    if (TV) TvHome(lists, going, rows) else Box(Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 130.dp), verticalArrangement = Arrangement.spacedBy(26.dp)) { item("hero") { Hero(lists) }; rows() }
        Row(Modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = 16.dp, vertical = 6.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Box(Modifier.press(CircleShape, label = L("حسابي", "My profile")) { Nav.go { ProfileView() } }.glass().padding(4.dp)) { MyAvatar(38.dp) }
            if (Prefs.party) Row(Modifier.press(CircleShape, label = L("نتابع سوا", "Watch together")) { Nav.go { PartyView() } }.glass().defaultMinSize(46.dp, 46.dp).padding(horizontal = 12.dp), Arrangement.spacedBy(7.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) { Icon(Icons.Rounded.Group); Party.room?.let { T("${it.members.size + 1}", 15, 800) } }
        }
    }
}
/** Straight into the film, or the episode that is next. */
fun watch(i: Item) {
    if (!Prefs.auto) return openTitle(i)
    if (i.type != "series") { Stage.play = Stage.Play(i, i.id, ""); return }
    Ui.launch { val d = DetailModel(i); d.load(); val e = d.next; if (e == null) openTitle(i) else Stage.play = Stage.Play(d.item.copy(name = d.name), e.id, e.label, d.episodes) }
}
private class TvTop { var n by mutableIntStateOf(0); var down by mutableStateOf(false) }
/** The television's home: one title over the whole screen, and below it the rows. Once the remote is among them, the screen belongs to what it stands on. */
@Composable private fun TvHome(lists: List<Addon.Catalog>, going: List<Item>, rows: LazyListScope.() -> Unit) {
    val top = kept("top") { TvTop() }; val page = LocalPage.current; val all = heroes(lists); val list = rememberLazyListState()
    val head = all.getOrNull(top.n % maxOf(1, all.size)); val now = if (top.down) Kept.lit ?: head else head
    // A quick walk through a row does not load every picture on the way.
    val calm by produceState(now, now?.id) { if (value != null) delay(260); value = now }
    LaunchedEffect(all, top.n, top.down) { if (!top.down && all.size > 1) { delay(9000); top.n = (top.n + 1) % all.size } }
    fun up() { top.down = false; page.last = "hero"; page.want = true }
    BackHandler(top.down) { Ui.launch { list.scrollToItem(0) }; up() }
    val high by animateDpAsState(if (top.down) 206.dp else 372.dp, tween(320, easing = FastOutSlowInEasing), label = "top")
    val dark by animateFloatAsState(if (top.down) 0.5f else 0f, tween(320), label = "top")
    Box(Modifier.fillMaxSize()) {
        val i = calm; val a = if (i != null) arabic(i) else null
        if (i != null) Backdrop(backdrop(i, a), Modifier.fillMaxSize())
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0.2f to Color.Transparent, 0.62f to Ink.bg.copy(alpha = dark * 1.6f))))
        Column(Modifier.fillMaxSize()) {
            Box(Modifier.fillMaxWidth().height(high).padding(start = edge, end = side, bottom = 14.dp).clipToBounds(), Alignment.BottomStart) {
                if (i != null) Column(Modifier.widthIn(max = 540.dp), Arrangement.spacedBy(if (top.down) 8.dp else 14.dp)) {
                    TitleArt(a?.name?.ifEmpty { null } ?: i.name, a?.logo?.ifEmpty { null } ?: i.logo, if (top.down) 72.dp else 128.dp, if (top.down) 270.dp else 400.dp, true)
                    Facts(i.year, i.rating, (a?.genres?.ifEmpty { null } ?: i.genres).take(3))
                    T(a?.desc?.ifEmpty { null } ?: i.desc, 15, color = Color.White.copy(alpha = 0.84f), lines = if (top.down) 2 else 3, tall = 1.45f)
                    if (!top.down && head != null) Row(Modifier.padding(6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                        MainPill(L("شاهد", "Watch"), Icons.Rounded.PlayArrow, key = "hero", first = true) { watch(head) }
                        GlassPill(L("التفاصيل", "Details"), key = "details") { openTitle(head) }
                    }
                }
                if (!top.down && all.size > 1) Row(Modifier.align(Alignment.BottomEnd).padding(bottom = 22.dp), Arrangement.spacedBy(6.dp)) { all.indices.forEach { Box(Modifier.size(if (it == top.n % all.size) 24.dp else 12.dp, 4.dp).background(Color.White.copy(alpha = if (it == top.n % all.size) 1f else 0.3f), CircleShape)) } }
            }
            CompositionLocalProvider(LocalBringIntoViewSpec provides pinned(40.dp)) {
                LazyColumn(Modifier.weight(1f).clipToBounds().onFocusChanged { if (it.hasFocus) top.down = true }.onPreviewKeyEvent { e ->
                    if (e.type == KeyEventType.KeyDown && e.key == Key.DirectionUp && list.firstVisibleItemIndex == 0) { up(); true } else false
                }, list, PaddingValues(top = 2.dp, bottom = 260.dp), verticalArrangement = Arrangement.spacedBy(16.dp), content = rows)
            }
        }
    }
}
@Composable fun Facts(year: String, rating: String, genres: List<String>, runtime: String = "", mal: String = "") = Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
    if (mal.isNotEmpty()) Mark("MAL", Color(0xFF2E51A2), Color.White, mal)
    if (rating.isNotEmpty()) Mark("IMDb", Color(0xFFF5C518), Color.Black, rating)
    val rest = listOf(year, runtime).filter { it.isNotEmpty() }; if (rest.isNotEmpty()) T(rest.joinToString("  ·  "), if (TV) 15 else 13, 700, lines = 1, ltr = true)
    if (genres.isNotEmpty()) T(genres.joinToString("  ·  "), if (TV) 15 else 13, 600, if (TV) Color.White.copy(alpha = 0.78f) else Ink.dim, 1)
}
@Composable private fun Mark(s: String, c: Color, ink: Color, v: String) = Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) { Box(Modifier.background(c, RoundedCornerShape(4.dp)).padding(horizontal = 5.dp, vertical = 1.dp)) { T(s, if (TV) 12 else 10, 900, ink, 1) }; T(v, if (TV) 16 else 14, 700, lines = 1) }

/** Titles that take turns at the top. */
@Composable private fun Hero(lists: List<Addon.Catalog>) {
    val all = heroes(lists)
    var n by remember(all) { mutableIntStateOf(0) }
    LaunchedEffect(all, n) { delay(8000); if (all.isNotEmpty()) n = (n + 1) % all.size }
    val tall = (LocalConfiguration.current.screenHeightDp * 0.62f).coerceAtMost(560f).dp
    Box(Modifier.fillMaxWidth().height(tall).pointerInput(all) {
        var sum = 0f
        detectHorizontalDragGestures({ sum = 0f }, { if (abs(sum) > 60 && all.size > 1) n = (n + (if ((sum < 0) == (Prefs.lang != "ar")) 1 else -1) + all.size) % all.size }) { _, d -> sum += d }
    }) {
        val i = all.getOrNull(n) ?: return@Box
        val ar = arabic(i)
        Backdrop(backdrop(i, ar), Modifier.fillMaxSize())
        Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(horizontal = 24.dp), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
            TitleArt(ar?.name?.ifEmpty { null } ?: i.name, ar?.logo?.ifEmpty { null } ?: i.logo)
            Facts(i.year, i.rating, emptyList())
            MainPill(L("شاهد", "Watch"), Icons.Rounded.PlayArrow) { openTitle(i) }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { all.indices.forEach { Box(Modifier.size(if (it == n) 20.dp else 7.dp, 5.dp).background(Color.White.copy(alpha = if (it == n) 1f else 0.28f), CircleShape)) } }
        }
    }
}

// ---------------------------------------------------------------- search and library

private class Asked { var text by mutableStateOf(""); var found by mutableStateOf<List<Item>?>(null); var done = "" }
@Composable fun SearchView() {
    val m = kept("look") { Asked() }; var busy by remember { mutableStateOf(false) }
    LaunchedEffect(m.text) {
        val q = m.text.trim(); if (q == m.done) return@LaunchedEffect
        if (q.length < 2) { m.found = null; m.done = ""; busy = false; return@LaunchedEffect }
        delay(350); busy = true
        // TMDB knows the Arabic names; the add-ons of the user know the rest.
        val got = coroutineScope {
            val tmdb = listOf("movie", "series").map { t -> async { Net.get("${Arabic.ADDON}/catalog/$t/tmdb.search/search=${Net.enc(q)}.json")?.get("metas")?.a?.mapNotNull { Item.of(it, t) } ?: emptyList() } }
            (tmdb + Store.addons.flatMap { it.searches }.filter { it.type == "movie" || it.type == "series" }.take(8).map { c -> async { c.load(q) } }).awaitAll()
        }
        // The first of each list, then the second of each, and so on; an exact name before all.
        val out = (0 until (got.maxOfOrNull { it.size } ?: 0)).flatMap { n -> got.mapNotNull { it.getOrNull(n) } }.distinctBy { it.id }
        m.found = out.sortedBy { if (it.name.equals(q, true)) 0 else 1 }; m.done = q; busy = false
    }
    val across = columns()
    Sheet(L("بحث", "Search")) {
        item { Field(m.text, L("فيلم أو مسلسل أو أنمي", "Film, series or anime"), key = "search", first = true, icon = Icons.Rounded.Search, done = androidx.compose.ui.text.input.ImeAction.Search) { m.text = it } }
        val f = m.found
        if (busy && f.isNullOrEmpty()) item { Wait() } else if (f == null) item { Empty(L("اكتب الاسم بالعربي أو الإنجليزي", "Type a name, in Arabic or English")) } else if (f.isEmpty()) item { Empty(L("ما لقينا شي بهذا الاسم", "Nothing found")) } else grid(f, across)
    }
}
@Composable fun LibraryView() {
    var kind by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf("") }
    val saved = remember(Store.library) { Store.saved }
    val all = if (kind == "heart") Hearts.all else saved.filter { kind.isEmpty() || it.type == kind }
    val across = columns()
    Sheet(L("مكتبتي", "Library")) {
        item { LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { items(listOf("" to L("الكل", "All"), "movie" to L("أفلام", "Movies"), "series" to L("مسلسلات", "Series"), "heart" to L("المفضلة", "Favorites"))) { (k, s) -> Chip(s, kind == k, "kind$k", k.isEmpty()) { kind = k } } } }
        if (all.isNotEmpty()) grid(all, across)
        else item { Empty(if (kind == "heart") L("المفضلة فاضية. اضغط على القلب داخل أي فيلم أو مسلسل", "No favorites yet. Press the heart on any title") else if (Store.signedIn) L("مكتبتك فاضية. افتح أي عمل واضغط +", "Nothing here yet. Open a title and press +") else L("سجّل دخولك من الإعدادات عشان تجي مكتبتك من ستريميو", "Sign in from Settings to bring your Stremio library")) }
    }
}
