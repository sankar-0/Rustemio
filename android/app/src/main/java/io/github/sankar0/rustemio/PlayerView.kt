package io.github.sankar0.rustemio

import android.view.SurfaceView
import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.FormatListBulleted
import androidx.compose.material.icons.rounded.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.media3.ui.SubtitleView
import kotlinx.coroutines.delay
import java.util.Locale

private enum class Open { NONE, SUBS, AUDIO, SPEED, SOURCES, PARTY, SYNC, LOOK }

@Composable fun PlayerScreen(play: Stage.Play) {
    val m = remember { PlayerModel(play) }
    val ctx = LocalContext.current; val view = LocalView.current
    var bars by remember { mutableStateOf(true) }; var touched by remember { mutableDoubleStateOf(Party.now) }
    var open by remember { mutableStateOf(Open.NONE) }
    var flash by remember { mutableIntStateOf(0) }
    /** Where the remote or a finger is heading, before it is let go. */
    var goal by remember { mutableStateOf<Double?>(null) }; var pushes by remember { mutableIntStateOf(0) }
    val base = remember { FocusRequester() }; val main = remember { FocusRequester() }
    fun stir() { touched = Party.now }
    fun nudge(dir: Int, times: Int) { if (!m.shown || m.all <= 0) return; val step = if (times > 24) 60 else if (times > 8) 30 else 10; goal = ((goal ?: m.place) + dir * step).coerceIn(0.0, maxOf(0.0, m.all - 2)); pushes++; stir() }

    DisposableEffect(Unit) {
        val a = ctx.main(); upright(a, false); a?.window?.let { hideBars(it, view); it.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
        onDispose { m.close(); upright(a, true); a?.window?.let { it.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON); WindowCompat.getInsetsController(it, view).show(WindowInsetsCompat.Type.systemBars()) } }
    }
    LaunchedEffect(m.paused) { ctx.main()?.window?.let { if (m.paused) it.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) else it.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) } }
    LaunchedEffect(pushes) { if (pushes > 0) { delay(550); goal?.let { m.seek(it) }; goal = null } }
    LaunchedEffect(flash) { if (flash != 0) { delay(500); flash = 0 } }
    LaunchedEffect(Unit) { while (true) { delay(400); if (bars && m.shown && !m.paused && !m.waiting && goal == null && open == Open.NONE && Party.now - touched > (if (TV) 5.0 else 4.0)) bars = false } }
    val showing = bars || m.error.isNotEmpty()
    LaunchedEffect(showing, m.shown, m.error) { if (TV) { withFrameNanos { }; runCatching { if (showing && (m.shown || m.error.isNotEmpty())) main.requestFocus() else base.requestFocus() } } }
    BackHandler { if (TV && bars && m.shown && m.error.isEmpty()) bars = false else Stage.play = null }

    fun key(e: KeyEvent): Boolean {
        if (e.type != KeyEventType.KeyDown) return !showing && (e.key == Key.DirectionCenter || e.key == Key.Enter)
        stir(); val n = e.nativeKeyEvent.repeatCount
        when (e.key) {
            Key.MediaPlayPause, Key.Spacebar -> { if (n == 0) { m.toggle(); bars = true }; return true }
            Key.MediaPlay -> { if (m.paused) m.toggle(); return true }; Key.MediaPause -> { if (!m.paused) m.toggle(); bars = true; return true }
            Key.MediaFastForward -> { nudge(1, n); return true }; Key.MediaRewind -> { nudge(-1, n); return true }
            Key.MediaNext -> { m.following?.let { m.go(it) }; return true }
            Key.Captions -> { open = Open.SUBS; return true }
        }
        if (showing) return false
        when (e.key) {
            Key.DirectionLeft -> nudge(-1, n); Key.DirectionRight -> nudge(1, n)
            Key.DirectionCenter, Key.Enter, Key.NumPadEnter -> if (n == 0) { val s = m.skip; val f = m.following; if (s != null) m.seek(s.second) else if (m.ending && f != null) m.go(f) else { m.toggle(); bars = true } }
            Key.DirectionUp, Key.DirectionDown -> bars = true
            else -> return false
        }
        return true
    }

    // The film itself runs from left to right in every language.
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black).clipToBounds().onPreviewKeyEvent(::key).focusRequester(base).focusable()) {
            val w = maxWidth; val h = maxHeight; val tall = minOf(w, h)
            val wide = (w / h > m.shape) != Prefs.fill
            val pw = if (wide) h * m.shape else w; val ph = if (wide) h else w / m.shape
            AndroidView({ c -> SurfaceView(c).also { m.show(it) } }, Modifier.align(Alignment.Center).requiredSize(pw, ph))
            if (m.pictures.isNotEmpty()) AndroidView({ c -> SubtitleView(c) }, Modifier.align(Alignment.Center).requiredSize(pw, ph)) { it.setCues(m.pictures) }
            Words(m, tall, if (bars) (if (TV) 224.dp else 92.dp) else 0.dp, Modifier.align(Alignment.BottomCenter))
            if (!TV) Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures(onDoubleTap = { p -> val d = if (p.x > size.width / 2) 1 else -1; m.jump(d * 10.0); flash = d }) { bars = !bars; stir() } })
            if (flash != 0) Box(Modifier.align(if (flash > 0) Alignment.CenterEnd else Alignment.CenterStart).padding(horizontal = w * 0.16f)) { Icon(if (flash > 0) Icons.Rounded.Forward10 else Icons.Rounded.Replay10, 54.dp) }
            if (m.error.isNotEmpty()) Column(Modifier.align(Alignment.Center).widthIn(max = 460.dp), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
                Icon(Icons.Rounded.ErrorOutline, 44.dp); T(m.error, 16, align = TextAlign.Center); GlassPill(L("المصادر", "Sources"), mod = Modifier.focusRequester(main)) { open = Open.SOURCES }
            } else if (m.waiting) Column(Modifier.align(Alignment.Center), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) { Spin(size = 48.dp); if (m.note.isNotEmpty()) Box(Modifier.glass().padding(horizontal = 14.dp, vertical = 8.dp)) { T(m.note, 14, 600, lines = 1) } }
            Waits(m, Modifier.align(Alignment.Center).padding(top = 210.dp))
            if (m.aiNote.isNotEmpty() && m.shown && m.error.isEmpty()) Box(Modifier.align(Alignment.TopCenter).padding(top = 88.dp).glass().padding(horizontal = 14.dp, vertical = 8.dp)) { T(m.aiNote, 13, 600, lines = 1) }
            AnimatedVisibility(showing, enter = fadeIn(tween(160)), exit = fadeOut(tween(260))) { Controls(m, main, goal, { goal = it; stir() }, { m.seek(it); goal = null; stir() }, ::nudge, { stir() }) { open = it } }
            val g = goal; if (!showing && g != null) Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.7f)))).padding(horizontal = 56.dp, vertical = 30.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) { T(time(g), 26, 800); Seek(m, g, Modifier.fillMaxWidth().height(20.dp)) }
            if (m.error.isEmpty() && open == Open.NONE) {
                val s = m.skip; val f = m.following
                val at = Modifier.align(Alignment.BottomEnd).padding(end = 56.dp, bottom = if (showing) (if (TV) 230.dp else 104.dp) else 56.dp).then(if (TV && !showing) Modifier.border(2.5.dp, Color.White, CircleShape) else Modifier)
                if (s != null) GlassPill(s.first, Icons.Rounded.FastForward, at) { m.seek(s.second) } else if (m.ending && f != null) GlassPill(L("الحلقة التالية", "Next episode"), Icons.Rounded.SkipNext, at) { m.go(f) }
            }
            val r = Party.room; val c = r?.chat?.lastOrNull()
            if (c != null && c.by != r.me && m.at >= 0 && Party.now - c.at < 8) Box(Modifier.align(Alignment.BottomStart).padding(start = 54.dp, bottom = if (TV) 230.dp else 100.dp).widthIn(max = 380.dp).glass(RoundedCornerShape(18.dp)).padding(horizontal = 16.dp, vertical = 10.dp)) { T("${c.name}: ${c.text}", 14, 600, lines = 3) }
            Note(Modifier.align(Alignment.TopCenter).padding(top = 16.dp))
        }
    }
    val close = { open = Open.NONE; stir() }
    when (open) {
        Open.NONE -> {}
        Open.SUBS -> SubPanel(m, close, { open = Open.SYNC }, { open = Open.LOOK })
        Open.AUDIO -> Panel(L("الصوت", "Audio"), close) { val l = m.tracks.filter { !it.sub }; if (l.isEmpty()) item { Empty(L("ما فيه مسارات صوت الآن", "No audio tracks yet")) }; items(l.size) { n -> Pick(l[n].label, l[n].on, first = l[n].on) { m.hear(l[n]); close() } } }
        Open.SPEED -> Panel(L("السرعة", "Speed"), close, 300.dp) { val l = listOf(0.5, 0.75, 1.0, 1.25, 1.5, 2.0); items(l.size) { n -> Pick("${l[n].toString().removeSuffix(".0")}×", m.speed == l[n], first = m.speed == l[n]) { m.run(l[n]); close() } } }
        Open.SOURCES -> SourcesPanel(m.play.item.type, m.play.video, m.play.item.drawn, m.source, close) { m.choose(it); close() }
        Open.PARTY -> PartyPanel(close)
        Open.SYNC -> SyncPanel(m, close)
        Open.LOOK -> { val s = remember { SubInput() }; Panel(L("شكل الترجمة وإعداداتها", "Look and settings"), { m.set(m.delay); close() }, 430.dp) { subRows(s, false) } }
    }
}
/** Who the room waits for. */
@Composable private fun Waits(m: PlayerModel, mod: Modifier) {
    val r = Party.room ?: return
    if (!Party.on || !m.shown || m.waiting || !r.st.play || r.opener || r.waits.isEmpty()) return
    Column(mod, Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) { T(L("ننتظر ", "Waiting for ") + r.waits.joinToString(L("، ", ", ")), 16, 700, lines = 1); GlassPill(L("كمّل بدون انتظار", "Go on without them")) { Party.goOn() } }
}
@Composable private fun Controls(m: PlayerModel, main: FocusRequester, goal: Double?, drag: (Double) -> Unit, drop: (Double) -> Unit, nudge: (Int, Int) -> Unit, stir: () -> Unit, open: (Open) -> Unit) {
    if (TV) return TvControls(m, main, goal, nudge, stir, open)
    val edge = 44.dp
    Column(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Color.Black.copy(alpha = 0.66f), 0.32f to Color.Transparent, 0.6f to Color.Transparent, 1f to Color.Black.copy(alpha = 0.78f))).padding(horizontal = edge, vertical = if (TV) 30.dp else 20.dp)) {
        @Composable fun icon(i: androidx.compose.ui.graphics.vector.ImageVector, s: String, size: Dp = 46.dp, mod: Modifier = Modifier, go: () -> Unit) = Round(i, s, size, mod) { stir(); go() }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            if (!TV) icon(Icons.Rounded.Close, L("إغلاق", "Close")) { Stage.play = null }
            Column(Modifier.weight(1f)) { T(m.play.item.name, if (TV) 22 else 17, 800, lines = 1); T(listOf(m.play.label, m.source?.label ?: "", m.source?.addon ?: "").filter { it.isNotEmpty() }.joinToString(" · "), 13, 600, Color.White.copy(alpha = 0.72f), 1) }
            if (Prefs.party) Box { icon(Icons.Rounded.Group, L("نتابع سوا", "Watch together")) { open(Open.PARTY) }; val n = Party.room?.unread ?: 0; if (n > 0) Box(Modifier.align(Alignment.TopEnd).background(Color(0xFFE5484D), CircleShape).padding(horizontal = 6.dp, vertical = 1.dp)) { T("$n", 11, 800) } }
            icon(Icons.Rounded.Subtitles, L("الترجمة", "Subtitles")) { open(Open.SUBS) }
            icon(Icons.Rounded.GraphicEq, L("الصوت", "Audio")) { open(Open.AUDIO) }
            icon(Icons.Rounded.Speed, L("السرعة", "Speed")) { open(Open.SPEED) }
            icon(if (Prefs.fill) Icons.Rounded.FullscreenExit else Icons.Rounded.Fullscreen, L("ملء الشاشة", "Fill the screen")) { Prefs.fill = !Prefs.fill }
            icon(Icons.AutoMirrored.Rounded.FormatListBulleted, L("المصادر", "Sources")) { open(Open.SOURCES) }
        }
        Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
            if (m.shown && m.error.isEmpty()) Row(Modifier.alpha(if (m.waiting) 0.25f else 1f), Arrangement.spacedBy(40.dp), Alignment.CenterVertically) {
                icon(Icons.Rounded.Replay10, L("رجوع 10 ثواني", "Back 10 seconds"), 56.dp) { m.jump(-10.0) }
                icon(if (m.paused) Icons.Rounded.PlayArrow else Icons.Rounded.Pause, if (m.paused) L("تشغيل", "Play") else L("إيقاف", "Pause"), 74.dp, Modifier.focusRequester(main)) { m.toggle() }
                icon(Icons.Rounded.Forward10, L("تقديم 10 ثواني", "Forward 10 seconds"), 56.dp) { m.jump(10.0) }
            }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
            T(time(goal ?: m.at), 14, 700, lines = 1)
            var lit by remember { mutableStateOf(false) }
            Seek(m, goal ?: m.at, Modifier.weight(1f).height(36.dp).semantics { contentDescription = L("مكان الفيلم", "Place in the film") }
                .onKeyEvent { e -> if (e.type == KeyEventType.KeyDown && (e.key == Key.DirectionLeft || e.key == Key.DirectionRight)) { nudge(if (e.key == Key.DirectionRight) 1 else -1, e.nativeKeyEvent.repeatCount); true } else if (e.type == KeyEventType.KeyDown && (e.key == Key.DirectionCenter || e.key == Key.Enter)) { m.toggle(); true } else false }
                .onFocusChanged { lit = it.isFocused }.focusable(TV)
                .pointerInput(Unit) { detectTapGestures { p -> if (m.all > 0) drop(m.all * (p.x / size.width).coerceIn(0f, 1f)) } }
                .pointerInput(Unit) { var x = 0f; detectHorizontalDragGestures({ x = it.x }, { if (m.all > 0) drop(m.all * (x / size.width).coerceIn(0f, 1f)) }, { }) { c, _ -> x = c.position.x; if (m.all > 0) drag(m.all * (x / size.width).coerceIn(0f, 1f)) } }, lit || goal != null)
            T(time(m.all), 14, 700, lines = 1)
            m.following?.let { e -> GlassPill(L("التالية", "Next"), Icons.Rounded.SkipNext) { m.go(e) } }
        }
    }
}
/** Across a room: the name and the time large at the foot, and everything to press in one line under them. */
@Composable private fun TvControls(m: PlayerModel, main: FocusRequester, goal: Double?, nudge: (Int, Int) -> Unit, stir: () -> Unit, open: (Open) -> Unit) {
    Column(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Color.Black.copy(alpha = 0.3f), 0.25f to Color.Transparent, 0.5f to Color.Transparent, 1f to Color.Black.copy(alpha = 0.9f))).padding(horizontal = 52.dp, vertical = 34.dp), Arrangement.spacedBy(14.dp, Alignment.Bottom)) {
        @Composable fun icon(i: androidx.compose.ui.graphics.vector.ImageVector, s: String, mod: Modifier = Modifier, go: () -> Unit) = Round(i, s, 50.dp, mod) { stir(); go() }
        T(m.play.item.name, 30, 900, lines = 1, tall = 1.25f)
        T(listOf(m.play.label, m.source?.label ?: "", m.source?.addon ?: "").filter { it.isNotEmpty() }.joinToString("  ·  "), 15, 600, Color.White.copy(alpha = 0.76f), 1)
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
            T(time(goal ?: m.at), 17, 700, lines = 1)
            var lit by remember { mutableStateOf(false) }
            Seek(m, goal ?: m.at, Modifier.weight(1f).height(26.dp).semantics { contentDescription = L("مكان الفيلم", "Place in the film") }
                .onKeyEvent { e -> if (e.type == KeyEventType.KeyDown && (e.key == Key.DirectionLeft || e.key == Key.DirectionRight)) { nudge(if (e.key == Key.DirectionRight) 1 else -1, e.nativeKeyEvent.repeatCount); true } else if (e.type == KeyEventType.KeyDown && (e.key == Key.DirectionCenter || e.key == Key.Enter)) { m.toggle(); true } else false }
                .onFocusChanged { lit = it.isFocused }.focusable(), lit || goal != null)
            T(time(m.all), 17, 700, lines = 1)
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            if (m.error.isEmpty()) {
                icon(if (m.paused) Icons.Rounded.PlayArrow else Icons.Rounded.Pause, if (m.paused) L("تشغيل", "Play") else L("إيقاف", "Pause"), Modifier.focusRequester(main)) { m.toggle() }
                icon(Icons.Rounded.Replay10, L("رجوع 10 ثواني", "Back 10 seconds")) { m.jump(-10.0) }
                icon(Icons.Rounded.Forward10, L("تقديم 10 ثواني", "Forward 10 seconds")) { m.jump(10.0) }
            }
            m.following?.let { e -> GlassPill(L("الحلقة التالية", "Next episode"), Icons.Rounded.SkipNext) { m.go(e) } }
            Spacer(Modifier.weight(1f))
            GlassPill(L("الترجمة", "Subtitles"), Icons.Rounded.Subtitles) { stir(); open(Open.SUBS) }
            GlassPill(L("المصادر", "Sources"), Icons.AutoMirrored.Rounded.FormatListBulleted) { stir(); open(Open.SOURCES) }
            icon(Icons.Rounded.GraphicEq, L("الصوت", "Audio")) { open(Open.AUDIO) }
            icon(Icons.Rounded.Speed, L("السرعة", "Speed")) { open(Open.SPEED) }
            icon(if (Prefs.fill) Icons.Rounded.FullscreenExit else Icons.Rounded.Fullscreen, L("ملء الشاشة", "Fill the screen")) { Prefs.fill = !Prefs.fill }
            if (Prefs.party) icon(Icons.Rounded.Group, L("نتابع سوا", "Watch together")) { open(Open.PARTY) }
        }
    }
}
@Composable private fun Seek(m: PlayerModel, at: Double, mod: Modifier, lit: Boolean = false) = Canvas(mod) {
    fun x(t: Double) = if (m.all > 0) size.width * (t / m.all).coerceIn(0.0, 1.0).toFloat() else 0f
    val k = (if (lit) 9.dp else 6.dp).toPx(); val y = (size.height - k) / 2; val r = CornerRadius(k / 2)
    drawRoundRect(Color.White.copy(alpha = 0.22f), Offset(0f, y), Size(size.width, k), r); drawRoundRect(Color.White.copy(alpha = 0.3f), Offset(0f, y), Size(x(m.ahead), k), r); drawRoundRect(Color.White, Offset(0f, y), Size(x(at), k), r)
    drawCircle(Color.White, (if (lit) 11.dp else 8.dp).toPx(), Offset(x(at), size.height / 2))
}

@Composable private fun SubPanel(m: PlayerModel, close: () -> Unit, sync: () -> Unit, look: () -> Unit) {
    var lang by remember { mutableStateOf<String?>(null) }
    val inside = m.tracks.filter { it.sub }
    val langs = remember(m.subs) { val all = m.subs.map { Lang.short(it.lang) }.toSet(); val first = listOf(Lang.short(Prefs.subLang), "en").distinct().filter { it in all }; first + (all - first.toSet()).sortedBy { Lang.name(it) } }
    val l = lang
    if (l != null) return Panel(if (l == "inside") L("داخل الفيلم", "In the film") else Lang.name(l), { lang = null }) {
        if (l == "inside") items(inside.size) { n -> Pick(inside[n].label, inside[n].on, first = n == 0) { m.use(inside[n]); close() } }
        else { val s = m.subs.filter { Lang.short(it.lang) == l }.take(25); items(s.size) { n -> Pick("${n + 1} · ${s[n].addon}", m.sub == s[n].id, first = n == 0) { m.use(s[n]); close() } } }
    }
    Panel(L("الترجمة", "Subtitles"), close) {
        item { Pick(L("بدون ترجمة", "Off"), m.sub == "no", first = true) { m.use(null as Track?); close() } }
        if (Prefs.ai) item { Pick(L("عربي بالذكاء الاصطناعي", "Arabic by AI"), m.sub == "ai", icon = Icons.Rounded.AutoAwesome, enabled = m.canAI) { m.useAI(); close() } }
        if (inside.isNotEmpty()) item { Pick(L("داخل الفيلم", "In the film"), inside.any { it.on }, end = "${inside.size}") { lang = "inside" } }
        items(langs.size) { n -> val k = langs[n]; val s = m.subs.filter { Lang.short(it.lang) == k }; Pick(Lang.name(k), s.any { it.id == m.sub }, end = "${s.size}") { lang = k } }
        item { Steps(L("المزامنة", "Timing"), m.delay, -600.0, 600.0, 0.1, { String.format(Locale.ROOT, "%+.1f", it) }) { m.set(it) } }
        item { Pick(L("المزامنة بالكلمات", "Sync by words"), icon = Icons.Rounded.Hearing, on = sync) }
        item { Pick(L("شكل الترجمة وإعداداتها", "Look and settings"), icon = Icons.Rounded.TextFields, on = look) }
    }
}
