package io.github.sankar0.rustemio

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

private fun titles(j: J?) = j?.a?.mapNotNull { Item.of(it) } ?: emptyList()
/** What surrounds a title: its people, the films it belongs with, others like it, and where it is shown. */
private class Around { var cast by mutableStateOf(listOf<J>()); var set by mutableStateOf(listOf<Item>()); var setName by mutableStateOf(""); var like by mutableStateOf(listOf<Item>()); var at by mutableStateOf(listOf<J>()); var one = false; var two = false }
@Composable fun AroundView(i: Item) {
    val a = kept("around") { Around() }; val ctx = LocalContext.current
    val wanted = i.id.startsWith("tt") && (Prefs.cast || Prefs.similar || Prefs.offers)
    LaunchedEffect(i.id) { if (wanted && !a.one) Engine.about("about", "type" to i.type, "id" to i.id)?.let { a.one = true; a.cast = it["cast"].a.take(25); a.set = titles(it["set"]["items"]); a.setName = it["set"]["name"].s } }
    LaunchedEffect(i.id) { if (wanted && !a.two) Engine.about("market", "type" to i.type, "id" to i.id, "name" to i.name, "country" to "SA")?.let { j -> a.two = true; a.like = titles(j["like"]); a.at = j["at"].a.filter { it["url"].s.startsWith("https://") } } }
    Column(verticalArrangement = Arrangement.spacedBy(24.dp)) {
        if (Prefs.offers && a.at.isNotEmpty()) Strip(L("وين ينعرض", "Where to watch"), 10.dp) { items(a.at) { o ->
            val s = RoundedCornerShape(14.dp)
            Row(Modifier.press(s, "at${o["name"].s}") { runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(o["url"].s))) } }.clip(s).background(Ink.card).padding(8.dp).padding(end = 6.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) { Pic(o["icon"].s, Modifier.size(34.dp).clip(RoundedCornerShape(8.dp))); T(o["name"].s, 14, 700, lines = 1) }
        } }
        if (Prefs.cast && a.cast.isNotEmpty()) Strip(L("طاقم العمل", "Cast"), 14.dp) { items(a.cast) { p ->
            val name = p["name"].s
            Column(Modifier.width(88.dp), Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally) { Pic(p["photo"].s, Modifier.size(76.dp).press(CircleShape, "p$name", label = name) { Nav.go { PersonView(name) } }.clip(CircleShape)); T(name, 12, 700, lines = 1, align = TextAlign.Center); T(p["role"].s, 11, color = Ink.dim, lines = 1, align = TextAlign.Center) }
        } }
        if (Prefs.similar) { Titles(a.setName, a.set); Titles(L("أعمال مشابهة", "More like this"), a.like) }
    }
}
private class Lists { var a by mutableStateOf(listOf<Item>()); var b by mutableStateOf(listOf<Item>()); var done by mutableStateOf(false); var next: String? = ""; var series by mutableStateOf(false); var busy by mutableStateOf(false) }
@Composable fun PersonView(name: String) {
    val m = kept("works") { Lists() }; val across = columns()
    LaunchedEffect(Unit) { if (!m.done) { val j = Engine.about("person", "name" to name); m.a = titles(j?.get("films")); m.b = titles(j?.get("shows")); m.done = true } }
    Sheet(name) {
        if (!m.done) item { Wait() } else if (m.a.isEmpty() && m.b.isEmpty()) item { Empty(L("ما لقينا أعماله", "Nothing found")) }
        if (m.a.isNotEmpty()) { item { Head(L("أفلام", "Movies")) }; grid(m.a, across, true) }
        if (m.b.isNotEmpty()) { item { Head(L("مسلسلات", "Series")) }; grid(m.b, across, m.a.isEmpty()) }
    }
}

/** What each streaming service has, in the order the engine knows them by. */
private val services = listOf("Netflix" to R.drawable.service_0, "Disney+" to R.drawable.service_1, "Prime Video" to R.drawable.service_2, "Apple TV+" to R.drawable.service_3, "Max" to R.drawable.service_4, "OSN+" to R.drawable.service_5, "Shahid" to R.drawable.service_6, "Hulu" to R.drawable.service_7, "Crunchyroll" to R.drawable.service_8, "STARZ" to R.drawable.service_9, "AMC+" to R.drawable.service_10)
@Composable fun ServicesRow() = Strip(L("المنصات", "Services"), 11.dp) { items(services.size) { n ->
    val (name, art) = services[n]; val s = RoundedCornerShape(18.dp)
    Box(Modifier.size(if (TV) 160.dp else 138.dp, if (TV) 88.dp else 76.dp).press(s, "service$n", label = name) { Nav.go { ServiceView(n) } }.clip(s).background(Ink.card), Alignment.Center) { Image(painterResource(art), null, Modifier.width(122.dp)) }
} }
@Composable fun ServiceView(i: Int) {
    val m = kept("service") { Lists() }; val across = columns(); var ask by remember { mutableIntStateOf(0) }
    LaunchedEffect(m.series, ask) {
        val from = m.next ?: return@LaunchedEffect; if (ask == 0 && m.a.isNotEmpty()) return@LaunchedEffect
        m.busy = true
        try { val j = Engine.about("service", "i" to i, "series" to m.series, "after" to from); m.a = (m.a + titles(j?.get("items"))).distinctBy { it.id }; m.next = j?.get("next")?.takeIf { it.exists }?.s } finally { m.busy = false }
    }
    fun kind(s: Boolean) { if (m.series != s) { m.a = emptyList(); m.next = ""; ask = 0; m.series = s } }
    Sheet(services[i].first) {
        item { Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { Chip(L("أفلام", "Movies"), !m.series, "films", true) { kind(false) }; Chip(L("مسلسلات", "Series"), m.series, "shows") { kind(true) } } }
        grid(m.a, across)
        if (m.busy) item { Wait() } else if (m.a.isEmpty()) item { Empty(L("ما جانا شي من هذه المنصة الآن", "Nothing came from this service now")) }
        else if (m.next != null) item { Box(Modifier.fillMaxWidth(), Alignment.Center) { GlassPill(L("المزيد", "More"), key = "more") { ask++ } } }
    }
}
/** Films that belong together, like all of Harry Potter. */
private val sets = mutableStateMapOf<String, List<Item>>()
@Composable fun SetsRow() {
    val lang = Prefs.lang; val all = sets[lang]
    LaunchedEffect(lang) { if (sets[lang] == null) titles(Engine.about("sets")?.get("items")).let { if (it.isNotEmpty()) sets[lang] = it.distinctBy { s -> s.id } } }
    if (all != null) Strip(L("سلاسل الأفلام", "Film collections")) { items(all, { it.id }) { i ->
        val s = RoundedCornerShape(16.dp)
        Box(Modifier.size(220.dp, 124.dp).press(s, "set${i.id}", label = i.name) { Nav.go { SetView(i) } }.clip(s)) { Pic(i.bg, Modifier.fillMaxSize()); Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0.45f to Color.Transparent, 1f to Color.Black.copy(alpha = 0.82f)))); T(i.name, 15, 800, lines = 1, mod = Modifier.align(Alignment.BottomStart).padding(11.dp)) }
    } } else Spacer(Modifier.height(1.dp))
}
@Composable fun SetView(i: Item) {
    val m = kept("set") { Lists() }; val across = columns()
    LaunchedEffect(Unit) { if (!m.done) { m.a = titles(Engine.about("about", "type" to "movie", "id" to i.id)?.get("set")?.get("items")); m.done = true } }
    Sheet(i.name) { if (!m.done) item { Wait() } else if (m.a.isEmpty()) item { Empty(L("ما جانا شي الآن", "Nothing came now")) }; grid(m.a, across, true) }
}

// ---------------------------------------------------------------- the party

class PartyInput { var code by mutableStateOf(""); var text by mutableStateOf(""); var bad by mutableStateOf(false) }
@Composable fun PartyView() { val s = remember { PartyInput() }; val ctx = LocalContext.current; LaunchedEffect(Party.room?.unread) { Party.read() }; Sheet(L("نتابع سوا", "Watch together"), about = L("فيلم واحد على كل الأجهزة، بنفس الثانية", "One film on every device, on the same second")) { party(s) { share(ctx, it) } } }
private fun share(ctx: android.content.Context, code: String) { val t = L("تعال نتابع سوا في Rustemio. كود الغرفة: ", "Watch with me in Rustemio. Party code: ") + Seal.show(code); runCatching { ctx.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, t), null)) } }
@Composable fun PartyPanel(close: () -> Unit) { val s = remember { PartyInput() }; val ctx = LocalContext.current; LaunchedEffect(Party.room?.unread) { Party.read() }; Panel(L("نتابع سوا", "Watch together"), close) { party(s) { share(ctx, it) } } }
private val full = Modifier.fillMaxWidth().wrapContentWidth().widthIn(min = 300.dp)
private fun androidx.compose.foundation.lazy.LazyListScope.party(s: PartyInput, share: (String) -> Unit) {
    val r = Party.room
    if (r == null) item { Column(Modifier.fillMaxWidth().padding(top = 10.dp), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
        Icon(Icons.Rounded.Groups, 60.dp)
        T(L("الجوال والتلفزيون والكمبيوتر يدخلون نفس الغرفة. كل واحد يشغّل من مصادره، والوقت واحد عندكم كلكم.", "Phones, televisions and computers share the same rooms. Everyone plays from their own sources, on the same second."), 15, color = Ink.dim, align = TextAlign.Center)
        Field(s.code, "ABCDE-FGHJK", Modifier.widthIn(max = 420.dp), "code", true, ltr = true, big = true) { s.code = it.uppercase(java.util.Locale.ROOT); s.bad = false }
        if (s.bad) T(L("الكود ناقص أو فيه خطأ", "That code is not complete"), 13, color = Ink.red)
        MainPill(L("ادخل", "Join"), Icons.Rounded.Login, full, "join") { val c = Seal.find(s.code); s.bad = c == null; if (c != null) Party.start(c) }
        GlassPill(L("سوّ غرفة جديدة", "New room"), Icons.Rounded.Add, full, "new") { Party.start() }
        T(L("الدردشة والأسماء واللي تتابعونه كله مشفّر بالكود", "Chat, names and titles are sealed with the code"), 12, color = Ink.dim, align = TextAlign.Center)
    } } else item { Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
        T(Seal.show(r.code), 32, 900, mono = true, ltr = true, lines = 1)
        T(if (!r.linked) L("نتصل بالغرفة…", "Connecting…") else if (r.members.isEmpty()) L("أرسل الكود لأخوياك، وشغّل أي فيلم أو حلقة", "Send the code, then play anything") else L("أي فيلم أو حلقة تشغّلها تنفتح عندكم كلكم", "Whatever you play opens for everyone"), 14, color = Ink.dim, align = TextAlign.Center)
        if (!TV) MainPill(L("أرسل الدعوة", "Invite"), Icons.Rounded.Share, full) { share(r.code) }
        val m = r.st.media; if (m != null && !Party.on) MainPill(L("ادخل معهم", "Join them") + " · " + m.title, Icons.Rounded.PlayArrow, full, "follow", true) { Party.follow() }
        Column(Modifier.fillMaxWidth().background(Ink.card, RoundedCornerShape(20.dp)).padding(14.dp), Arrangement.spacedBy(12.dp)) {
            Person(Prefs.shownName + L(" (أنت)", " (you)"), Prefs.face, Prefs.picture, r.here, r, true); r.members.forEach { Person(it.name, it.avatar, it.url, it.here, r, false) }
        }
        Column(Modifier.fillMaxWidth().background(Ink.card, RoundedCornerShape(20.dp)).padding(12.dp), Arrangement.spacedBy(9.dp)) {
            r.chat.takeLast(30).forEach { c -> Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { T(c.name, 14, 800, Ink.dim, 1); T(c.text, 14) } }
            Field(s.text, L("اكتب رسالة", "Message"), key = "say", first = r.st.media == null || Party.on, done = androidx.compose.ui.text.input.ImeAction.Send, after = { Party.write(s.text); s.text = "" }) { s.text = it }
        }
        if (r.st.host == r.me) GlassPill(if (r.st.lock) L("افتح التحكم للكل", "Let everyone control") else L("التحكم لي أنا بس", "Only I control"), if (r.st.lock) Icons.Rounded.LockOpen else Icons.Rounded.Lock, full, "lock") { Party.lock() }
        GlassPill(L("اطلع من الغرفة", "Leave"), Icons.Rounded.Logout, full, "leave") { Party.leave() }
    } }
}
@Composable private fun Person(name: String, face: Int, url: String, h: Here, r: Party.Room, own: Boolean) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    Avatar(face, url, name, 40.dp, own); T(name, 16, 700, lines = 1, mod = Modifier.weight(1f))
    T(if (h == Here.BUSY) L("يحمّل", "Loading") else if (h == Here.AWAY) L("في الغرفة", "In the room") else if (r.st.play) L("يتابع", "Watching") else L("موقّف", "Paused"), 12, 600, Ink.dim, 1)
}
