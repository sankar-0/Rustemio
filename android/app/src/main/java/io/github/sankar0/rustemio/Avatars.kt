package io.github.sankar0.rustemio

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Search
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.net.URI
import java.text.Normalizer
import java.util.Locale

/** Pictures of a profile, the same as in src/avatars.rs: coloured faces, a library sorted by title, and one's own photo. */
object Avatars {
    const val OWN = 255; const val LIBRARY = 254; const val FACES = 72
    class One(val name: String, val url: String, val title: String)
    class Section(val title: String, val cat: Int, val items: List<One>)
    private val hosts = setOf("s4.anilist.co", "static.tvmaze.com", "images.metahub.space", "image.tmdb.org", "eapi.pcloud.com")
    /** Others may send only pictures from the places that the library uses. */
    fun safe(u: String): Boolean = u.length < 600 && try { URI(u).let { it.scheme == "https" && it.port == -1 && it.userInfo == null && it.host in hosts } } catch (_: Exception) { false }
    val file get() = Files.at("avatar.jpg")
    private val raw by lazy { J.of(try { app.assets.open("avatars.json").bufferedReader().readText() } catch (_: Exception) { null }) }
    val sections: List<Section> by lazy { listOf(Section(L("الأشهر", "Most famous"), 0, raw["stars"].a.map { One(it[0].s, it[1].s, it[2].s) })) + raw["sections"].a.map { s -> val t = s["title"].s; Section(t, s["cat"].i, s["items"].a.map { One(it[0].s, it[1].s, t) }) } }
    private val arabic by lazy { raw["arabic"].a.map { fold(it[0].s) to fold(it[1].s) } }
    private val marks = Regex("\\p{Mn}+"); private val gaps = Regex("[^\\p{L}\\p{N}]+")
    private fun fold(s: String) = Normalizer.normalize(s.lowercase(Locale.ROOT), Normalizer.Form.NFD).replace(marks, "").replace('ة', 'ه').replace('ى', 'ي').trim()
    /** The name itself, its words, and then the title it is from. Arabic is looked up by its English names. */
    fun find(q: String): List<One> {
        val k = fold(q); val asked = listOf(k) + arabic.filter { it.first == k || (k.length > 2 && it.first.startsWith(k)) }.map { it.second }
        fun grade(text: String): Int { val t = fold(text); val has = t.split(gaps); return asked.maxOf { a -> if (t == a) 3 else if (t.startsWith(a)) 2 else if (a.split(' ').all { w -> has.any { it.startsWith(w) } }) 1 else 0 } }
        val out = ArrayList<Pair<One, Int>>()
        for (s in sections) { val t = grade(s.title); for (i in s.items) { val v = maxOf(grade(i.name) * 2, t * 2 - 1); if (v > 0) out.add(i to v) } }
        return out.sortedByDescending { it.second }.map { it.first }.distinctBy { it.url }.take(300)
    }
    /** Characters that the library does not have. */
    suspend fun online(q: String): List<One> = (Net.post("https://graphql.anilist.co", json("query" to "query(\$s:String){Page(perPage:18){characters(search:\$s,sort:FAVOURITES_DESC){name{full} image{large} media(perPage:1,sort:POPULARITY_DESC){nodes{title{english romaji}}}}}}", "variables" to json("s" to q)))?.get("data")?.get("Page")?.get("characters")?.a ?: emptyList())
        .map { val t = it["media"]["nodes"][0]["title"]; One(it["name"]["full"].s, it["image"]["large"].s, t["english"].s.ifEmpty { t["romaji"].s }) }.filter { safe(it.url) && "default" !in it.url }
    fun keep(u: Uri): Boolean = try {
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }; app.contentResolver.openInputStream(u).use { BitmapFactory.decodeStream(it, null, o) }
        o.inSampleSize = maxOf(1, minOf(o.outWidth, o.outHeight) / 960); o.inJustDecodeBounds = false
        val b = app.contentResolver.openInputStream(u).use { BitmapFactory.decodeStream(it, null, o) }!!
        val s = minOf(b.width, b.height); val c = Bitmap.createScaledBitmap(Bitmap.createBitmap(b, (b.width - s) / 2, (b.height - s) / 2, s, s), 480, 480, true)
        file.outputStream().use { c.compress(Bitmap.CompressFormat.JPEG, 85, it) }
    } catch (_: Exception) { false }
}
private val paints = listOf(Triple(0xff5a5f, 0xc81d32, 0xffffff), Triple(0x4f9dff, 0x1b55d6, 0xffffff), Triple(0xffd94a, 0xf0b400, 0x2a2108), Triple(0x3ecf8e, 0x0d8a58, 0xffffff), Triple(0xa67bff, 0x6231d8, 0xffffff), Triple(0xff7fb8, 0xd8337f, 0xffffff),
    Triple(0x3fd6e0, 0x0c8da0, 0xffffff), Triple(0xb7e04a, 0x74a512, 0x1c260a), Triple(0x6e7bff, 0x3137b8, 0xffffff), Triple(0xe06bea, 0x9423a6, 0xffffff), Triple(0xaab4c4, 0x5f6b80, 0xffffff), Triple(0x4a4f5e, 0x1d2029, 0xffffff))
@Composable fun Face(n: Int, mod: Modifier = Modifier) = Canvas(mod) {
    val rad = size.minDimension / 2; val p = paints[maxOf(0, n) % 12];
    fun c(v: Int) = Color(0xFF000000 or v.toLong())
    val ink = c(p.third); val dark = c(0x14151a)
    fun at(x: Double, y: Double) = Offset((center.x + x * rad).toFloat(), (center.y + y * rad).toFloat())
    fun box(x: Double, y: Double, w: Double, h: Double, r: Double, color: Color) = drawRoundRect(color, at(x, y), Size((w * rad).toFloat(), (h * rad).toFloat()), CornerRadius((r * rad).toFloat()))
    fun dot(x: Double, y: Double, k: Double) = drawCircle(ink, (k * rad).toFloat(), at(x, y))
    fun line(a: Pair<Double, Double>, b: Pair<Double, Double>, d: Pair<Double, Double>, e: Pair<Double, Double>, w: Double) {
        val s = at(a.first, a.second); val x = at(b.first, b.second); val y = at(d.first, d.second); val z = at(e.first, e.second)
        drawPath(Path().apply { moveTo(s.x, s.y); cubicTo(x.x, x.y, y.x, y.y, z.x, z.y) }, ink, style = Stroke((w * rad).toFloat(), cap = StrokeCap.Round))
    }
    fun smile() = line(-0.4 to 0.2, -0.22 to 0.52, 0.24 to 0.54, 0.44 to 0.14, 0.11)
    fun shut(x: Double) = line(x - 0.13 to -0.12, x - 0.08 to -0.27, x + 0.08 to -0.27, x + 0.13 to -0.12, 0.09)
    drawCircle(Brush.linearGradient(listOf(c(p.first), c(p.second)), at(-1.0, -1.0), at(-0.5, 1.0)), rad)
    when (maxOf(0, n) / 12 % 6) {
        0 -> { dot(-0.33, -0.18, 0.105); dot(0.33, -0.18, 0.105); smile() }
        1 -> { dot(-0.33, -0.2, 0.105); dot(0.33, -0.2, 0.105)
            val q = listOf(at(-0.44, 0.12), at(-0.2, 0.17), at(0.2, 0.17), at(0.44, 0.12), at(0.42, 0.72), at(-0.42, 0.72))
            drawPath(Path().apply { moveTo(q[0].x, q[0].y); cubicTo(q[1].x, q[1].y, q[2].x, q[2].y, q[3].x, q[3].y); cubicTo(q[4].x, q[4].y, q[5].x, q[5].y, q[0].x, q[0].y); close() }, ink) }
        2 -> { dot(-0.33, -0.18, 0.105); line(0.2 to -0.17, 0.28 to -0.2, 0.38 to -0.2, 0.47 to -0.17, 0.09); smile() }
        3 -> { shut(-0.33); shut(0.33); line(-0.26 to 0.2, -0.14 to 0.42, 0.14 to 0.42, 0.26 to 0.2, 0.11) }
        4 -> { for (x in listOf(-0.33, 0.33)) { box(x - 0.25, -0.34, 0.5, 0.34, 0.13, dark); box(x - 0.16, -0.27, 0.14, 0.05, 0.025, Color.White.copy(alpha = 0.55f)) }; box(-0.6, -0.32, 1.2, 0.07, 0.03, dark); line(-0.22 to 0.34, -0.05 to 0.42, 0.18 to 0.4, 0.34 to 0.2, 0.11) }
        else -> { dot(-0.33, -0.16, 0.13); dot(0.33, -0.16, 0.13); dot(0.0, 0.32, 0.15) }
    }
}
@Composable fun Avatar(face: Int, url: String, name: String, size: Dp, own: Boolean) {
    val mine = if (own && face == Avatars.OWN) remember(Prefs.photoStamp) { BitmapFactory.decodeFile(Avatars.file.path)?.asImageBitmap() } else null
    if (mine != null) Image(mine, null, Modifier.size(size).clip(CircleShape), contentScale = ContentScale.Crop)
    else if (url.isNotEmpty() && face != Avatars.OWN) Pic(url, Modifier.size(size).clip(CircleShape))
    // A photo of their own is on their device only: a face stands in for it.
    else Face(if (face >= Avatars.LIBRARY) name.sumOf { it.code } % 72 else face, Modifier.size(size))
}
@Composable fun MyAvatar(size: Dp) = Avatar(Prefs.face, Prefs.picture, Prefs.shownName, size, true)

@Composable fun ProfileView() {
    var cat by remember { mutableIntStateOf(0) }
    var text by remember { mutableStateOf("") }
    var found by remember { mutableStateOf<List<Avatars.One>?>(null) }
    var sections by remember { mutableStateOf(listOf<Avatars.Section>()) }
    var open by remember { mutableStateOf("") }
    LaunchedEffect(Unit) { sections = withContext(Dispatchers.Default) { Avatars.sections } }
    LaunchedEffect(text) {
        val q = text.trim(); if (q.isEmpty()) { found = null; return@LaunchedEffect }
        delay(250); val mine = withContext(Dispatchers.Default) { Avatars.find(q) }; found = mine
        if (q.length > 1) found = (mine + Avatars.online(q)).distinctBy { it.url }
    }
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { u -> if (u != null) Ui.launch { if (withContext(Dispatchers.IO) { Avatars.keep(u) }) { Prefs.picture = ""; Prefs.face = Avatars.OWN; Prefs.photoStamp++ } } }
    val tabs = listOf(L("الكل", "All"), L("وجوه", "Faces"), L("أنمي", "Anime"), L("مسلسلات", "Series"), L("أفلام", "Movies"), L("كرتون", "Cartoons"), L("ألعاب", "Games"), L("أخرى", "Other"))
    val across = if (TV) 9 else 5
    Sheet(L("حسابي", "My profile"), 16.dp) {
        item { Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
            MyAvatar(108.dp)
            Field(Prefs.nick, L("اسمك", "Your name"), Modifier.widthIn(max = 420.dp), "nick", true, big = true) { Prefs.nick = it.take(24) }
            if (!TV) GlassPill(L("صورة من الجوال", "A photo of yours"), Icons.Rounded.Image) { photo.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
            Field(text, L("دوّر شخصية أو عمل", "Character or title"), key = "find", icon = Icons.Rounded.Search) { text = it }
        } }
        val f = found
        if (f != null) { if (f.isEmpty()) item { Empty(L("ما لقينا شي بهذا الاسم", "Nothing found")) } else faces(f.chunked(across), across) }
        else {
            item { LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { items(tabs.size) { n -> Chip(tabs[n], cat == n, "tab$n", n == 0) { cat = n; open = "" } } } }
            if (cat < 2) {
                item { Head(L("وجوه", "Faces")) }
                val all = if (cat == 1) (0 until Avatars.FACES).toList() else (0 until 12).map { it + 12 * (it % 6) } + (0 until 12)
                if (cat == 1) items(all.chunked(across)) { r -> Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) { r.forEach { FaceTile(it) }; repeat(across - r.size) { Spacer(Modifier.size(62.dp)) } } }
                else item { LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp), contentPadding = PaddingValues(4.dp)) { items(all.distinct()) { FaceTile(it) } } }
            }
            if (cat != 1) for (s in sections.filter { cat == 0 || it.cat == cat }) {
                val id = "${s.title}|${s.cat}"
                item { Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) { Head(s.title, Modifier.weight(1f)); if (s.items.size > 5) Small("${s.items.size}", id) { open = if (open == id) "" else id } } }
                if (open == id) faces(s.items.chunked(across), across) else item { LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp), contentPadding = PaddingValues(4.dp)) { items(s.items.distinctBy { it.url }) { Tile(it) } } }
            }
        }
    }
}
private fun androidx.compose.foundation.lazy.LazyListScope.faces(rows: List<List<Avatars.One>>, across: Int) = items(rows) { r -> Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) { r.forEach { Tile(it) }; repeat(across - r.size) { Spacer(Modifier.size(62.dp)) } } }
@Composable private fun FaceTile(n: Int) { val on = Prefs.picture.isEmpty() && Prefs.face == n; Face(n, Modifier.size(62.dp).press(CircleShape, "face$n", grow = 1.1f, label = "${L("وجه", "Face")} ${n + 1}") { Prefs.picture = ""; Prefs.face = n }.then(if (on) Modifier.border(3.dp, Color.White, CircleShape) else Modifier)) }
@Composable private fun Tile(i: Avatars.One) { val on = Prefs.picture == i.url; Pic(i.url, Modifier.size(62.dp).press(CircleShape, i.url, grow = 1.1f, label = i.name) { Prefs.face = Avatars.LIBRARY; Prefs.picture = i.url }.clip(CircleShape).then(if (on) Modifier.border(3.dp, Color.White, CircleShape) else Modifier)) }
