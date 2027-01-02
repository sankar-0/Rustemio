package io.github.sankar0.rustemio

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.zIndex
import coil3.compose.AsyncImage
import kotlin.math.abs

val way: LayoutDirection get() = if (Prefs.lang == "ar") LayoutDirection.Rtl else LayoutDirection.Ltr

/** A screen that lies on others. What it has loaded stays with it, and on a television so does the place of the remote. */
class Page(val body: @Composable () -> Unit) {
    val id = next++
    val bag = HashMap<String, Any>()
    var last = ""
    /** It has just come up, and something on it is to be lit. */
    var want by mutableStateOf(true)
    companion object { private var next = 1 }
}
val LocalPage = compositionLocalOf<Page> { error("no page") }
object Nav {
    val stack = mutableStateListOf<Page>()
    var tab by mutableIntStateOf(0)
    fun go(body: @Composable () -> Unit) { stack.add(Page(body)) }
    fun back() { if (stack.isNotEmpty()) { stack.removeAt(stack.size - 1); relight() } }
    fun relight() { (stack.lastOrNull() ?: tabs[tab]).want = true }
    val tabs: List<Page> by lazy { listOf(Page { HomeView() }, Page { SearchView() }, Page { LibraryView() }, Page { SettingsView() }) }
}
@Composable fun <T : Any> kept(key: String, make: () -> T): T { val p = LocalPage.current; @Suppress("UNCHECKED_CAST") return p.bag.getOrPut(key, make) as T }

// ---------------------------------------------------------------- words and pictures

@Composable fun T(s: String, size: Int = 15, w: Int = 500, color: Color = Color.White, lines: Int = Int.MAX_VALUE, align: TextAlign = TextAlign.Unspecified, mod: Modifier = Modifier, tall: Float = 1.4f, mono: Boolean = false, ltr: Boolean = false) =
    BasicText(s, mod, TextStyle(color = color, fontSize = size.sp, fontWeight = FontWeight(w), textAlign = if (align == TextAlign.Center) align else if (LocalLayoutDirection.current == LayoutDirection.Rtl) TextAlign.Right else TextAlign.Left, lineHeight = (size * tall).sp, fontFamily = if (mono) FontFamily.Monospace else Ink.face, fontFeatureSettings = "tnum", textDirection = if (ltr) TextDirection.Ltr else TextDirection.Content), overflow = TextOverflow.Ellipsis, maxLines = lines)
@Composable fun Head(s: String, mod: Modifier = Modifier) = T(s, 19, 800, lines = 1, mod = mod)
@Composable fun Icon(i: ImageVector, size: Dp = 22.dp, color: Color = Color.White, mod: Modifier = Modifier) = Image(rememberVectorPainter(i), null, mod.size(size), colorFilter = ColorFilter.tint(color))
@Composable fun Pic(url: String, mod: Modifier = Modifier, fit: ContentScale = ContentScale.Crop, back: Color = Color.White.copy(alpha = 0.05f), align: Alignment = Alignment.Center) =
    AsyncImage(url.ifEmpty { null }, null, mod.background(back), contentScale = fit, alignment = align)

/** Dark glass with a silver edge that catches the light from above. */
fun Modifier.glass(shape: Shape = CircleShape): Modifier = clip(shape).background(Color(0xB3181A20)).background(Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.13f), Color.White.copy(alpha = 0.04f))))
    .border(0.7.dp, Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.34f), Color.White.copy(alpha = 0.07f))), shape)

/** Anything that is pressed, by a finger or by the remote. With the remote on it, it grows a little and has a white ring, or is white itself. */
@Composable fun Modifier.press(shape: Shape = RoundedCornerShape(14.dp), key: String = "", first: Boolean = false, grow: Float = 1.06f, label: String = "", enabled: Boolean = true, lit: (() -> Unit)? = null, hold: (() -> Unit)? = null, ring: Boolean = true, on: () -> Unit): Modifier {
    val page = LocalPage.current
    val src = remember { MutableInteractionSource() }
    val focused by src.collectIsFocusedAsState()
    val pressed by src.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) 0.96f else if (focused) grow else 1f, spring(dampingRatio = 0.8f, stiffness = Spring.StiffnessMediumLow), label = "press")
    val asks = remember { FocusRequester() }
    if (TV && (key.isNotEmpty() || first)) LaunchedEffect(page, page.want) {
        // What has just been put on the page may not be ready to be lit in its first moments.
        if (if (page.last.isEmpty()) first else page.last == key) for (n in 0 until 40) { withFrameNanos { }; if (!page.want) break; runCatching { asks.requestFocus() } }
    }
    return this.zIndex(if (focused) 1f else 0f).graphicsLayer { scaleX = scale; scaleY = scale }
        .then(if (focused && ring) Modifier.border(if (TV) 3.dp else 2.5.dp, Color.White, shape) else Modifier)
        .focusRequester(asks)
        .onFocusChanged { if (it.isFocused) { if (key.isNotEmpty()) page.last = key; page.want = false; lit?.invoke() } }
        .semantics { if (label.isNotEmpty()) contentDescription = label }
        .combinedClickable(src, null, enabled = enabled, role = Role.Button, onLongClick = hold, onClick = on)
}

/** Across a room only one button may be white: the one that the remote stands on. */
fun Modifier.face(hot: Boolean, shape: Shape = CircleShape): Modifier = if (hot) clip(shape).background(Color.White) else if (TV) clip(shape).background(Color.White.copy(alpha = 0.15f)) else glass(shape)
/** The white pill of a screen's main deed. */
@Composable fun MainPill(s: String, icon: ImageVector? = null, mod: Modifier = Modifier, key: String = "", first: Boolean = false, enabled: Boolean = true, on: () -> Unit) {
    var hot by remember { mutableStateOf(false) }; val ink = if (TV && !hot) Color.White else Color.Black
    Row(mod.onFocusChanged { hot = it.isFocused }.press(CircleShape, key, first, enabled = enabled, ring = !TV, on = on).clip(CircleShape).background(Color.White.copy(alpha = if (TV && !hot) 0.22f else if (enabled) 1f else 0.35f)).padding(horizontal = if (TV) 28.dp else 22.dp, vertical = 13.dp), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
        if (icon != null) Icon(icon, 22.dp, ink); T(s, if (TV) 17 else 16, 700, ink, 1)
    }
}
@Composable fun GlassPill(s: String, icon: ImageVector? = null, mod: Modifier = Modifier, key: String = "", first: Boolean = false, color: Color = Color.White, on: () -> Unit) {
    var hot by remember { mutableStateOf(false) }; val on0 = TV && hot; val ink = if (on0) Color.Black else color
    Row(mod.onFocusChanged { hot = it.isFocused }.press(CircleShape, key, first, ring = !TV, on = on).face(on0).padding(horizontal = 20.dp, vertical = 12.dp), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
        if (icon != null) Icon(icon, 20.dp, ink); T(s, 15, 700, ink, 1)
    }
}
@Composable fun Round(i: ImageVector, name: String, size: Dp = 48.dp, mod: Modifier = Modifier, key: String = "", first: Boolean = false, on: () -> Unit) {
    var hot by remember { mutableStateOf(false) }; val on0 = TV && hot
    Box(mod.onFocusChanged { hot = it.isFocused }.size(size).press(CircleShape, key, first, 1.1f, name, ring = !TV, on = on).face(on0), Alignment.Center) { Icon(i, size * 0.46f, if (on0) Color.Black else Color.White) }
}
@Composable fun Chip(s: String, chosen: Boolean, key: String = "", first: Boolean = false, on: () -> Unit) {
    var hot by remember { mutableStateOf(false) }; val white = if (TV) hot else chosen
    Box(Modifier.onFocusChanged { hot = it.isFocused }.press(CircleShape, key, first, ring = !TV, on = on).clip(CircleShape).background(if (white) Color.White else if (chosen) Color.White.copy(alpha = 0.3f) else Ink.card).padding(horizontal = if (TV) 20.dp else 16.dp, vertical = 10.dp)) { T(s, if (TV) 15 else 14, 700, if (white) Color.Black else Color.White, 1) }
}

@Composable fun Spin(mod: Modifier = Modifier, size: Dp = 34.dp) {
    val t by rememberInfiniteTransition(label = "spin").animateFloat(0f, 360f, infiniteRepeatable(tween(900, easing = LinearEasing)), label = "spin")
    Canvas(mod.size(size)) { val w = size.toPx() * 0.1f; drawArc(Color.White.copy(alpha = 0.16f), 0f, 360f, false, style = Stroke(w), topLeft = Offset(w, w), size = this.size.copy(this.size.width - 2 * w, this.size.height - 2 * w)); drawArc(Color.White, t, 90f, false, style = Stroke(w, cap = StrokeCap.Round), topLeft = Offset(w, w), size = this.size.copy(this.size.width - 2 * w, this.size.height - 2 * w)) }
}
@Composable fun Wait(mod: Modifier = Modifier) = Box(mod.fillMaxWidth().padding(50.dp), Alignment.Center) { Spin() }
@Composable fun Empty(s: String) = Box(Modifier.fillMaxWidth().padding(50.dp), Alignment.Center) { T(s, 15, color = Ink.dim, align = TextAlign.Center) }

/** One line to write in. The remote passes through it; its middle button brings up the keyboard. */
@Composable fun Field(value: String, hint: String, mod: Modifier = Modifier, key: String = "", first: Boolean = false, icon: ImageVector? = null, secret: Boolean = false, ltr: Boolean = false, kind: KeyboardType = KeyboardType.Text, big: Boolean = false, done: ImeAction = ImeAction.Done, after: () -> Unit = {}, on: (String) -> Unit) {
    val go = LocalFocusManager.current
    val asks = remember { FocusRequester() }
    var writing by remember { mutableStateOf(false) }
    var was by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(18.dp)
    val style = TextStyle(Color.White, (if (big) 22 else 16).sp, FontWeight(if (big) 800 else 500), fontFamily = Ink.face, textAlign = if (big) TextAlign.Center else TextAlign.Start, textDirection = if (ltr) TextDirection.Ltr else TextDirection.Content)
    // On a television the frame is what the remote stops at, and the text inside only once it is pressed.
    Row(mod.fillMaxWidth().then(if (TV) Modifier.press(shape, key, first, 1.01f) { writing = true } else Modifier).clip(shape).background(Color.White.copy(alpha = 0.09f)).padding(horizontal = 16.dp, vertical = if (big) 17.dp else 14.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        if (icon != null) Icon(icon, 21.dp, Ink.dim)
        Box(Modifier.weight(1f), if (big) Alignment.Center else Alignment.CenterStart) {
            if (value.isEmpty()) T(hint, if (big) 22 else 16, if (big) 800 else 500, Color.White.copy(alpha = 0.4f), 1)
            if (!TV || writing) BasicTextField(value, on, Modifier.fillMaxWidth().focusRequester(asks).onFocusChanged { if (it.isFocused) was = true else if (TV && was) { was = false; writing = false } }.onPreviewKeyEvent { e ->
                if (!TV || e.type != KeyEventType.KeyDown) false else when (e.key) { Key.DirectionUp -> { writing = false; go.moveFocus(FocusDirection.Up); true }; Key.DirectionDown -> { writing = false; go.moveFocus(FocusDirection.Down); true }; else -> false }
            }, singleLine = true, textStyle = style, cursorBrush = SolidColor(Color.White), visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
                keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = if (secret) KeyboardType.Password else kind, imeAction = done), keyboardActions = KeyboardActions { if (TV) { writing = false; go.moveFocus(FocusDirection.Down) } else go.clearFocus(); after() })
            else if (value.isNotEmpty()) BasicText(if (secret) "•".repeat(value.length) else value, style = style, maxLines = 1)
        }
        if (value.isNotEmpty() && !TV) Box(Modifier.semantics { contentDescription = L("مسح", "Clear") }.clickable { on("") }) { Icon(Icons.Rounded.Close, 20.dp, Ink.dim) }
    }
    if (TV && writing) LaunchedEffect(Unit) { withFrameNanos { }; runCatching { asks.requestFocus() } }
}

// ---------------------------------------------------------------- pages and panels

/** Rows move under the remote so that what it stands on is whole, with its heading. */
@Composable fun pinned(top: Dp): BringIntoViewSpec { val px = with(androidx.compose.ui.platform.LocalDensity.current) { top.toPx() }; return remember(px) { object : BringIntoViewSpec { override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float) = offset - px } } }
@Composable fun inside(edge: Dp): BringIntoViewSpec { val px = with(androidx.compose.ui.platform.LocalDensity.current) { edge.toPx() }; return remember(px) { object : BringIntoViewSpec { override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float { val a = offset - px; val b = offset + size + px - containerSize; return if (a < 0) a else if (b > 0) b else 0f } } } }

val side: Dp get() = if (TV) 48.dp else 18.dp
/** Where a page begins: beside the tabs, when there are any. */
val edge: Dp get() = if (TV && Nav.stack.isEmpty()) 92.dp else side
/** A page with its name at the top. On a television one with words about it has them beside its list, which is then no wider than is easy to read. */
@Composable fun Sheet(title: String, gap: Dp = 12.dp, about: String = "", body: LazyListScope.() -> Unit) {
    if (TV && about.isNotEmpty()) return Row(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxHeight().weight(0.36f).padding(start = edge, end = 20.dp, top = 64.dp), Arrangement.spacedBy(12.dp)) { T(title, 38, 900, lines = 2, tall = 1.2f); T(about, 16, color = Ink.dim, tall = 1.5f) }
        CompositionLocalProvider(LocalBringIntoViewSpec provides inside(90.dp)) { LazyColumn(Modifier.weight(0.64f).fillMaxHeight().imePadding(), rememberLazyListState(), PaddingValues(10.dp, 40.dp, 48.dp, 140.dp), verticalArrangement = Arrangement.spacedBy(gap), content = body) }
    }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    CompositionLocalProvider(LocalBringIntoViewSpec provides inside(70.dp)) {
        LazyColumn(Modifier.fillMaxSize().imePadding(), rememberLazyListState(), PaddingValues(start = edge, top = top + (if (TV) 34.dp else 16.dp), end = side, bottom = 120.dp), verticalArrangement = Arrangement.spacedBy(gap)) {
            item {
                Row(Modifier.padding(bottom = 8.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) { if (!TV && Nav.stack.isNotEmpty()) BackRound(); T(title, if (TV) 36 else 28, if (TV) 900 else 800, lines = 1) }
            }
            body()
        }
    }
}
@Composable fun BackRound(mod: Modifier = Modifier) = Round(Icons.AutoMirrored.Rounded.ArrowBack, L("رجوع", "Back"), 42.dp, mod) { Nav.back() }

/** A list beside what is going on: from below on a phone that stands, from the side elsewhere. The remote stays inside it. */
@Composable fun Panel(title: String, close: () -> Unit, wide: Dp = 400.dp, state: LazyListState = rememberLazyListState(), top: (@Composable () -> Unit)? = null, body: LazyListScope.() -> Unit) = Dialog(close, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
    Immerse()
    val page = remember { Page {} }
    CompositionLocalProvider(LocalPage provides page, androidx.compose.ui.platform.LocalLayoutDirection provides way) {
        BoxWithConstraints(Modifier.fillMaxSize().onPreviewKeyEvent { e -> if (TV && e.key == Key.Back) { if (e.type == KeyEventType.KeyUp) close(); true } else false }.background(Color.Black.copy(alpha = 0.45f)).pointerInput(Unit) { detectTapGestures { close() } }) {
            val low = maxWidth < maxHeight
            val shape = if (low) RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp) else RoundedCornerShape(24.dp)
            Column((if (low) Modifier.align(Alignment.BottomCenter).fillMaxWidth().heightIn(max = maxHeight * 0.78f) else Modifier.align(Alignment.CenterEnd).padding(16.dp).width(minOf(wide, maxWidth * 0.62f)).fillMaxHeight())
                .clip(shape).background(Color(0xFA15171C)).border(0.7.dp, Color.White.copy(alpha = 0.12f), shape).pointerInput(Unit) { detectTapGestures { } }) {
                Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 12.dp, top = 14.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    T(title, 19, 800, lines = 1, mod = Modifier.weight(1f)); if (!TV) Round(Icons.Rounded.Close, L("إغلاق", "Close"), 38.dp, on = close)
                }
                top?.invoke()
                CompositionLocalProvider(LocalBringIntoViewSpec provides inside(60.dp)) {
                    LazyColumn(Modifier.fillMaxWidth().imePadding(), state, contentPadding = PaddingValues(12.dp, 4.dp, 12.dp, 28.dp), verticalArrangement = Arrangement.spacedBy(4.dp), content = body)
                }
            }
        }
    }
}
/** One thing to pick in a panel. */
@Composable fun Pick(s: String, chosen: Boolean = false, under: String = "", end: String = "", icon: ImageVector? = null, first: Boolean = false, enabled: Boolean = true, hold: (() -> Unit)? = null, on: () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Row(Modifier.fillMaxWidth().press(shape, s, first, 1.015f, enabled = enabled, hold = hold, on = on).clip(shape).background(if (chosen) Color.White.copy(alpha = 0.14f) else Color.Transparent).padding(horizontal = 14.dp, vertical = 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        if (icon != null) Icon(icon, 22.dp, if (enabled) Color.White else Ink.dim)
        Column(Modifier.weight(1f)) { T(s, 16, if (chosen) 700 else 500, if (enabled) Color.White else Ink.dim, 2); if (under.isNotEmpty()) T(under, 12, color = Ink.dim, lines = 5) }
        if (end.isNotEmpty()) T(end, 14, 600, Ink.dim, 1)
        if (chosen) Icon(Icons.Rounded.Check, 20.dp)
    }
}

// ---------------------------------------------------------------- settings

fun LazyListScope.group(title: String, foot: String = "", rows: List<@Composable () -> Unit>) = item {
    Column(Modifier.padding(top = 8.dp), Arrangement.spacedBy(8.dp)) {
        if (title.isNotEmpty()) T(title, 14, 700, Ink.dim, mod = Modifier.padding(horizontal = 6.dp))
        Column(Modifier.fillMaxWidth().background(Ink.card, RoundedCornerShape(20.dp)).padding(5.dp)) { rows.forEach { it() } }
        if (foot.isNotEmpty()) T(foot, 12, color = Ink.dim, mod = Modifier.padding(horizontal = 8.dp))
    }
}
private val rowShape = RoundedCornerShape(16.dp)
@Composable private fun Line(key: String, first: Boolean = false, hold: (() -> Unit)? = null, on: () -> Unit, body: @Composable RowScope.() -> Unit) =
    Row(Modifier.fillMaxWidth().press(rowShape, key, first, 1.012f, hold = hold, on = on).clip(rowShape).heightIn(min = 52.dp).padding(horizontal = 14.dp, vertical = 10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically, body)
@Composable fun Go(s: String, icon: ImageVector? = null, end: String = "", under: String = "", color: Color = Color.White, first: Boolean = false, hold: (() -> Unit)? = null, on: () -> Unit) = Line(s, first, hold, on) {
    if (icon != null) Icon(icon, 22.dp, color)
    Column(Modifier.weight(1f)) { T(s, 16, 600, color, 2); if (under.isNotEmpty()) T(under, 12, color = Ink.dim, lines = 2) }
    if (end.isNotEmpty()) T(end, 15, color = Ink.dim, lines = 1)
}
@Composable fun Switch(s: String, on: Boolean, set: (Boolean) -> Unit) = Line(s, on = { set(!on) }) {
    T(s, 16, mod = Modifier.weight(1f))
    val x by animateFloatAsState(if (on) 1f else 0f, tween(160), label = "switch")
    val rtl = way == LayoutDirection.Rtl
    Canvas(Modifier.size(48.dp, 28.dp)) {
        val r = size.height / 2; val track = androidx.compose.ui.graphics.lerp(Color.White.copy(alpha = 0.16f), Color(0xFFC9CEDA), x)
        drawRoundRect(track, cornerRadius = androidx.compose.ui.geometry.CornerRadius(r)); val at = if (rtl) 1 - x else x
        drawCircle(androidx.compose.ui.graphics.lerp(Color(0xFFB8BCC6), Color(0xFF101218), x), r * 0.76f, Offset(r + (size.width - 2 * r) * at, r))
    }
}
/** Shows what is chosen; pressed, it opens the others. */
@Composable fun <K> Choose(s: String, now: K, all: List<Pair<K, String>>, set: (K) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Go(s, end = all.firstOrNull { it.first == now }?.second ?: now.toString()) { open = true }
    if (open) Panel(s, { open = false }) { items(all.size) { n -> Pick(all[n].second, all[n].first == now, first = if (all.any { it.first == now }) all[n].first == now else n == 0) { set(all[n].first); open = false } } }
}
/** A number between two buttons, for fingers and for the remote alike. */
@Composable fun Steps(s: String, v: Double, from: Double, to: Double, by: Double, show: (Double) -> String = { String.format(java.util.Locale.ROOT, "%.0f", it) }, first: Boolean = false, set: (Double) -> Unit) {
    fun go(d: Double) { val n = Math.round((v + d) / by) * by; set(if (abs(n) < by / 2) 0.0 else n.coerceIn(from, to)) }
    Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 7.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        T(s, 16, mod = Modifier.weight(1f))
        Small("−", "$s −", first) { go(-by) }; T(show(v), 16, 700, lines = 1, align = TextAlign.Center, mod = Modifier.widthIn(min = 46.dp), ltr = true); Small("+", "$s +") { go(by) }
    }
}
@Composable fun Small(s: String, label: String = s, first: Boolean = false, on: () -> Unit) = Box(Modifier.press(CircleShape, label, first, label = label, on = on).clip(CircleShape).background(Color.White.copy(alpha = 0.1f)).defaultMinSize(42.dp, 40.dp).padding(horizontal = 11.dp), Alignment.Center) { T(s, 16, 700, lines = 1, ltr = true) }
