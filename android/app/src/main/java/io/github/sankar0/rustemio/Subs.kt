package io.github.sankar0.rustemio

import android.graphics.Typeface as Face
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Hearing
import androidx.compose.material.icons.rounded.Search
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Locale
import kotlin.math.abs

/** How subtitles look. They are drawn by the app, so every kind looks the same. */
object Look {
    val colors = listOf(Triple("أبيض", "White", Color.White), Triple("أصفر", "Yellow", Color(0xFFFFE04D)), Triple("رمادي", "Grey", Color(0xFFC7C7C7)), Triple("سماوي", "Cyan", Color(0xFF8CE6FF)), Triple("أخضر", "Green", Color(0xFF99FF9E)))
    val fonts get() = listOf("" to L("خط الجهاز", "The device's own"), "thmanyah" to L("ثمانية", "Thmanyah"), "serif" to L("نسخ", "Serif"), "monospace" to "Monospace")
    private val own get() = Files.at("subtitle-font")
    private var stamp by mutableIntStateOf(0)
    private var made: Pair<Int, FontFamily?>? = null
    val family: FontFamily get() = when (Prefs.subFont) {
        "" -> FontFamily.Default; "thmanyah" -> Ink.thmanyah ?: FontFamily.Default; "serif" -> FontFamily.Serif; "monospace" -> FontFamily.Monospace
        else -> { val n = stamp; (made?.takeIf { it.first == n } ?: (n to read()).also { made = it }).second ?: FontFamily.Default }
    }
    private fun read(): FontFamily? = try { Face.createFromFile(own)?.takeIf { it != Face.DEFAULT }?.let { FontFamily(it) } } catch (_: Exception) { null }
    /** The user's own font is copied into the app. */
    fun bring(u: Uri): Boolean = try {
        val t = Files.at("subtitle-font.new"); app.contentResolver.openInputStream(u)!!.use { i -> t.outputStream().use { i.copyTo(it) } }
        if (t.length() in 1..(40L shl 20) && Face.createFromFile(t) != Face.DEFAULT) { t.renameTo(own); true } else { t.delete(); false }
    } catch (_: Exception) { false }
    fun brought() { stamp++; Prefs.subFont = "own" }
}
@Composable fun SubText(s: String, tall: Dp) {
    val k = LocalDensity.current
    val size = with(k) { (tall * (maxOf(12.0, Prefs.subSize * tall.value / 360) / tall.value).toFloat()).toSp() }
    val ar = s.any { it.code in 0x600..0x6ff }
    val style = TextStyle(Look.colors[Prefs.subColor.coerceIn(0, Look.colors.size - 1)].third, size, FontWeight.SemiBold, fontFamily = Look.family, textAlign = TextAlign.Center, lineHeight = size * 1.32f, textDirection = if (ar) TextDirection.Rtl else TextDirection.Ltr)
    Box(Modifier.then(if (Prefs.subBox) Modifier.background(Color.Black.copy(alpha = 0.62f), RoundedCornerShape(9.dp)).padding(horizontal = 12.dp, vertical = 5.dp) else Modifier)) {
        if (Prefs.subEdge > 0) BasicText(s, Modifier.clearAndSetSemantics { }, style.copy(color = Color.Black, drawStyle = Stroke(with(k) { (Prefs.subEdge * 2 * tall.value / 360).dp.toPx() }, join = StrokeJoin.Round)))
        BasicText(s, style = style)
    }
}
/** The line of this moment, over the film. */
@Composable fun Words(m: PlayerModel, tall: Dp, raised: Dp, mod: Modifier) {
    val s by produceState("") { while (true) { value = m.words(); delay(80) } }
    if (s.isNotEmpty()) Box(mod.padding(horizontal = 64.dp).padding(bottom = maxOf((Prefs.subPos * tall.value / 360).dp, raised))) { SubText(s, tall) }
}

/** Lays the subtitle on the film: the line that was just heard is picked from the list, or found by a word of it. */
@Composable fun SyncPanel(m: PlayerModel, close: () -> Unit) {
    var text by remember { mutableStateOf("") }; var mark by remember { mutableDoubleStateOf(0.0) }; var held by remember { mutableStateOf(false) }
    val at = rememberLazyListState()
    fun heard() { mark = maxOf(0.0, m.place - if (m.paused) 0.0 else 0.5); /* In a room the film belongs to everyone. */ if (!m.paused && !Party.on) { held = true; m.hold(true) } }
    val all = m.syncLines; val q = Cue.plain(text.trim())
    val list = remember(all, q) { all.filter { q.isEmpty() || q in Cue.plain(it.text) } }
    val near = list.indices.minByOrNull { abs(list[it].at + m.delay - mark) }
    LaunchedEffect(Unit) { heard(); m.readLines() }
    LaunchedEffect(mark, list.size) { if (near != null) at.scrollToItem(maxOf(0, near - 1)) }
    DisposableEffect(Unit) { onDispose { if (held && m.paused) m.hold(false) } }
    Panel(L("المزامنة بالكلمات", "Sync by words"), close, 480.dp, at, {
        Column(Modifier.padding(horizontal = 14.dp), Arrangement.spacedBy(8.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                androidx.compose.runtime.CompositionLocalProvider(androidx.compose.ui.platform.LocalLayoutDirection provides androidx.compose.ui.unit.LayoutDirection.Ltr) { Row(Modifier.weight(1f), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                    Small("−0.5") { m.shift(-0.5) }; Small("−0.1") { m.shift(-0.1) }; T(String.format(Locale.ROOT, "%+.1f", m.delay), 18, 800, lines = 1, ltr = true); Small("+0.1") { m.shift(0.1) }; Small("+0.5") { m.shift(0.5) }
                } }
            }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) { GlassPill(L("سمعتها الآن", "I just heard it"), Icons.Rounded.Hearing, first = true, key = "heard") { heard() }; Small(L("تصفير", "Reset")) { m.set(0.0) } }
            Field(text, L("كلمة من الجملة، مثل: شكرا", "A word of the line, like: thanks"), key = "word", icon = Icons.Rounded.Search) { text = it }
            T(if (m.fitted) L("الترجمة مضبوطة على توقيت الملف تلقائياً. إذا بقى فرق، اختر الجملة اللي سمعتها.", "Already laid on the file's own times. If it is still off, pick the line you heard.") else L("بالناقص تجي أبكر، وبالزايد تجي متأخرة. أو اختر الجملة اللي سمعتها وتنضبط لحالها.", "Minus is sooner, plus is later. Or pick the line you just heard and it falls into place."), 12, color = Ink.dim)
        }
    }) {
        if (all.isEmpty()) item { Empty(if (m.syncing) L("تتحمل الأسطر…", "Loading the lines…") else L("اختر ترجمة أول، أو خل الفيلم يمشي وتطلع أسطره هنا", "Pick a subtitle first, or let the film run and its lines appear here")) }
        else if (list.isEmpty()) item { Empty(L("ما فيه سطر بهذه الكلمة", "No line has this word")) }
        items(list.size) { n -> val c = list[n]; Pick(c.text.replace('\n', ' '), n == near, end = time(c.at + m.delay)) { m.lay(c, mark); close() } }
    }
}

/** Everything about subtitles that the user may set; opened from Settings and from the player. */
class SubInput { var key by mutableStateOf(Vault.read("gemini") ?: ""); var word by mutableStateOf(""); var font by mutableStateOf(""); var asking by mutableStateOf(false)
    fun save() {
        val k = key.trim(); Vault.write(k.ifEmpty { null }, "gemini")
        if (k.isEmpty()) { word = L("انمسح المفتاح", "Key removed"); return }
        asking = true
        Ui.launch { val r = Engine.ask("ai-key", json("key" to k), 40.0)?.get("key")?.s; word = if (r == "ok") L("المفتاح شغّال", "The key works") else if (r == "bad") L("المفتاح غير صحيح", "The key is wrong") else L("انحفظ، وما قدرنا نتأكد منه الآن", "Saved; it could not be checked now"); asking = false }
    }
}
private val langs = listOf("ara", "eng", "fre", "ger", "spa", "ita", "tur", "jpn", "kor", "hin", "urd", "ind")
@Composable fun SubSettings() { val s = remember { SubInput() }; Sheet(L("الترجمة", "Subtitles"), about = L("الحجم واللون والخط، واللغة، وترجمة الذكاء الاصطناعي", "Size, colour and font, the language, and AI translation")) { subRows(s, true) } }
fun LazyListScope.subRows(s: SubInput, sample: Boolean) {
    if (sample) item { Box(Modifier.fillMaxWidth().height(136.dp).clip(RoundedCornerShape(20.dp)).background(Brush.verticalGradient(listOf(Color(0xFF2E3347), Color(0xFF0D0F17)))), Alignment.Center) { SubText(L("كذا يطلع شكل الترجمة\nفوق الفيلم", "This is how subtitles look\nover the film"), 360.dp) } }
    group(L("الشكل", "Look"), rows = listOf(
        { Steps(L("الحجم", "Size"), Prefs.subSize, 14.0, 40.0, 1.0, first = true) { Prefs.subSize = it } },
        { Steps(L("الارتفاع", "Height"), Prefs.subPos, 4.0, 150.0, 6.0) { Prefs.subPos = it } },
        { Steps(L("الحواف السوداء", "Black edge"), Prefs.subEdge, 0.0, 3.0, 0.5, { String.format(Locale.ROOT, "%.1f", it) }) { Prefs.subEdge = it } },
        { Choose(L("اللون", "Colour"), Prefs.subColor, Look.colors.mapIndexed { n, c -> n to L(c.first, c.second) }) { Prefs.subColor = it } },
        { Switch(L("خلفية غامقة", "Dark box"), Prefs.subBox) { Prefs.subBox = it } },
        { Choose(L("الخط", "Font"), Prefs.subFont, Look.fonts + if (Prefs.subFont == "own") listOf("own" to L("خطك", "Your own")) else emptyList()) { Prefs.subFont = it } },
        { if (!TV) { val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { u -> if (u != null) Ui.launch { s.font = if (withContext(Dispatchers.IO) { Look.bring(u) }) { Look.brought(); L("تم، الترجمة الآن بخطك", "Done. Subtitles now use your font") } else L("هذا الملف ما هو خط. اختر ملف ttf أو otf", "This is not a font. Pick a ttf or otf file") } }; Go(L("ارفع خط من عندك", "Use a font of your own"), under = s.font) { runCatching { pick.launch(arrayOf("*/*")) } } } },
        { Go(L("رجّع الشكل الافتراضي", "Back to the default look"), color = Ink.dim) { Prefs.subSize = 22.0; Prefs.subPos = 22.0; Prefs.subEdge = 1.5; Prefs.subColor = 0; Prefs.subBox = false; Prefs.subFont = "" } }))
    group(L("التشغيل", "Playing"), rows = listOf(
        { Switch(L("شغّل الترجمة تلقائياً", "Turn on by itself"), Prefs.subs) { Prefs.subs = it } },
        { Choose(L("لغة الترجمة", "Language"), Prefs.subLang, langs.map { it to Lang.name(it) }) { Prefs.subLang = it } },
        { Switch(L("مزامنة تلقائية مع الملف", "Sync with the file by itself"), Prefs.autoSync) { Prefs.autoSync = it } },
        { Steps(L("تقديم وتأخير لكل الأعمال", "Sooner or later for everything"), Prefs.subShift, -5.0, 5.0, 0.1, { String.format(Locale.ROOT, "%+.1f", it) }) { Prefs.subShift = it } },
        { Switch(L("أخفِ أوصاف الأصوات [موسيقى]", "Hide sound notes [music]"), Prefs.quietNotes) { Prefs.quietNotes = it } },
        { Switch(L("أشكال ترجمة الأنمي الأصلية", "Keep the styles of anime subtitles"), Prefs.ass) { Prefs.ass = it } }))
    group(L("الذكاء الاصطناعي", "AI"), L("تترجم الترجمة الإنجليزية للعربي وأنت تتابع: جمل الترجمة تروح لقوقل، وما يروح معها شي عنك. بمفتاح Gemini حقك تصير أدق لأنها تفهم سياق الكلام، والمفتاح ينحفظ في جهازك بس.", "Turns the English subtitle into Arabic while you watch: its lines go to Google, and nothing about you goes with them. With your own Gemini key it follows the conversation; the key stays on this device."), buildList {
        add { Switch(L("ترجمة الذكاء الاصطناعي", "AI translation"), Prefs.ai) { Prefs.ai = it } }
        if (Prefs.ai) {
            add { Choose(L("متى تشتغل", "When"), Prefs.aiWhen, listOf("none" to L("إذا ما فيه عربي", "When there is no Arabic"), "always" to L("دايم أول خيار", "Always first"), "never" to L("بس إذا اخترتها", "Only when I pick it"))) { Prefs.aiWhen = it } }
            add { Field(s.key, L("مفتاح Gemini (اختياري)", "Gemini key (optional)"), Modifier.padding(6.dp), "gemini", secret = true, ltr = true) { s.key = it } }
            add { Go(L("احفظ المفتاح", "Save the key"), end = if (s.asking) "…" else s.word) { if (!s.asking) s.save() } }
        }
    })
}
