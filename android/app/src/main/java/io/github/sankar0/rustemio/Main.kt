package io.github.sankar0.rustemio

import android.content.Context
import android.content.ContextWrapper
import android.content.pm.ActivityInfo
import android.graphics.Color as Paint
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlinx.coroutines.launch

class Main : ComponentActivity() {
    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        enableEdgeToEdge(SystemBarStyle.dark(Paint.TRANSPARENT), SystemBarStyle.dark(Paint.TRANSPARENT))
        upright(this, true)
        setContent { Root() }
        if (BuildConfig.PROBE && b == null) Probe.run(intent)
    }
    /** Back is always one step back, also when the remote stands on something. */
    override fun dispatchKeyEvent(e: android.view.KeyEvent): Boolean {
        if (!TV || e.keyCode != android.view.KeyEvent.KEYCODE_BACK) return super.dispatchKeyEvent(e)
        if (e.action == android.view.KeyEvent.ACTION_UP && !e.isCanceled) onBackPressedDispatcher.onBackPressed()
        return true
    }
    override fun onNewIntent(i: android.content.Intent) { super.onNewIntent(i); if (BuildConfig.PROBE) Probe.run(i) }
    override fun onResume() { super.onResume(); Party.wake(); Ui.launch { Store.refresh() } }
    /** There is nobody to see it behind other apps. */
    override fun onStop() { super.onStop(); Party.player?.let { it.keep(); it.hold(true) } }
}
/** Phones stand, and lie down for a film; tablets and televisions stay as they are. */
fun upright(a: Main?, on: Boolean) { if (a == null || TV || a.resources.configuration.smallestScreenWidthDp >= 600) return; a.requestedOrientation = if (on) ActivityInfo.SCREEN_ORIENTATION_PORTRAIT else ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE }
fun Context.main(): Main? { var c: Context? = this; while (c is ContextWrapper) { if (c is Main) return c; c = c.baseContext }; return null }
/** A panel over a film keeps the system's bars away, as the film does. */
@Composable fun Immerse() { val v = LocalView.current; SideEffect { (v.parent as? DialogWindowProvider)?.window?.let { w -> w.setDimAmount(0f); if (Stage.play != null) hideBars(w, v) } } }
fun hideBars(w: android.view.Window, v: android.view.View) = WindowCompat.getInsetsController(w, v).run { systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE; hide(WindowInsetsCompat.Type.systemBars()) }

@Composable fun Root() {
    val holder = rememberSaveableStateHolder()
    CompositionLocalProvider(LocalLayoutDirection provides way) {
        val play = Stage.play
        if (play != null) { val p = remember(play.id) { Page {} }; CompositionLocalProvider(LocalPage provides p) { key(play.id) { PlayerScreen(play) } } }
        else Box(Modifier.fillMaxSize().background(Ink.bg)) {
            val page = Nav.stack.lastOrNull() ?: Nav.tabs[Nav.tab]
            BackHandler(Nav.stack.isNotEmpty() || Nav.tab != 0) { if (Nav.stack.isNotEmpty()) Nav.back() else { Nav.tab = 0; Nav.relight() } }
            // On a television the pictures run under the tabs; a title has the whole screen.
            run {
                Box(Modifier.fillMaxSize()) { CompositionLocalProvider(LocalPage provides page) { key(page.id) {
                    val a = remember { Animatable(0f) }; LaunchedEffect(Unit) { a.animateTo(1f, tween(220, easing = FastOutSlowInEasing)) }
                    val turn = if (way == LayoutDirection.Rtl) -1 else 1; val deep = Nav.stack.isNotEmpty()
                    Box(Modifier.fillMaxSize().graphicsLayer { alpha = a.value; translationX = if (deep && !TV) (1 - a.value) * 28.dp.toPx() * turn else 0f }.focusGroup()) { if (TV) Anchor(page); holder.SaveableStateProvider(page.id) { page.body() } }
                } } }
            }
            if (TV && Nav.stack.isEmpty()) Rail()
            if (!TV && Nav.stack.isEmpty()) Bar(Modifier.align(Alignment.BottomCenter))
            Note(Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = 8.dp))
        }
    }
}
/** Holds the light until what should have it is there; without it the system picks something by itself. */
@Composable private fun Anchor(page: Page) {
    val f = remember { FocusRequester() }
    Box(Modifier.size(1.dp).focusRequester(f).focusable(page.want))
    LaunchedEffect(page, page.want) { withFrameNanos { }; if (page.want) runCatching { f.requestFocus() } }
}
private val icons: List<ImageVector> = listOf(Icons.Rounded.Home, Icons.Rounded.Search, Icons.Rounded.VideoLibrary, Icons.Rounded.Settings)
private fun names() = listOf(L("الرئيسية", "Home"), L("بحث", "Search"), L("مكتبتي", "Library"), L("الإعدادات", "Settings"))
private fun open(n: Int) { Nav.stack.clear(); Nav.tab = n; Nav.relight() }

/** The phone's tabs: a strip of glass that floats over the page. */
@Composable private fun Bar(mod: Modifier) {
    Box(mod.fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Ink.bg.copy(alpha = 0.92f)))).navigationBarsPadding().padding(horizontal = 18.dp).padding(top = 26.dp, bottom = 10.dp)) {
        CompositionLocalProvider(LocalPage provides remember { Page {} }) {
            Row(Modifier.fillMaxWidth().widthIn(max = 460.dp).align(Alignment.Center).glass(RoundedCornerShape(30.dp)).background(Ink.bg.copy(alpha = 0.55f)).padding(6.dp)) {
                names().forEachIndexed { n, s ->
                    val on = Nav.tab == n
                    Column(Modifier.weight(1f).press(RoundedCornerShape(24.dp), label = s) { open(n) }.clip(RoundedCornerShape(24.dp)).background(if (on) Color.White.copy(alpha = 0.16f) else Color.Transparent).padding(vertical = 7.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        Icon(icons[n], 24.dp, if (on) Color.White else Ink.dim); T(s, 11, 700, if (on) Color.White else Ink.dim, 1)
                    }
                }
            }
        }
    }
}
/** The television's tabs, at the side where reading begins: small signs, and with the remote among them their names as well. */
@Composable private fun Rail() {
    CompositionLocalProvider(LocalPage provides remember { Page {} }) {
        var open by remember { mutableStateOf(false) }; val now = remember { FocusRequester() }
        val wide by animateDpAsState(if (open) 236.dp else 76.dp, tween(220, easing = FastOutSlowInEasing), label = "rail")
        val dark by animateFloatAsState(if (open) 1f else 0f, tween(220), label = "rail")
        val bg = Ink.bg; val l = listOf(bg.copy(alpha = 0.97f * dark), bg.copy(alpha = 0.86f * dark), Color.Transparent)
        Box(Modifier.fillMaxHeight().width(460.dp).background(Brush.horizontalGradient(if (way == LayoutDirection.Rtl) l.reversed() else l)))
        Column(Modifier.fillMaxHeight().width(wide).padding(horizontal = 12.dp, vertical = 30.dp).onFocusChanged { open = it.hasFocus }.focusProperties { onEnter = { now.requestFocus() } }.focusGroup(), Arrangement.spacedBy(8.dp)) {
            val all = names()
            Tab(null, Prefs.shownName, false, open) { Nav.go { ProfileView() } }
            Spacer(Modifier.weight(1f))
            for (n in 0..2) Tab(icons[n], all[n], Nav.tab == n, open, if (Nav.tab == n) Modifier.focusRequester(now) else Modifier) { open(n) }
            if (Prefs.party) Tab(Icons.Rounded.Group, Party.room?.let { L("الغرفة", "Room") + " ${it.members.size + 1}" } ?: L("نتابع سوا", "Watch together"), false, open) { Nav.go { PartyView() } }
            Tab(icons[3], all[3], Nav.tab == 3, open, if (Nav.tab == 3) Modifier.focusRequester(now) else Modifier) { open(3) }
            Spacer(Modifier.weight(1f))
        }
    }
}
@Composable private fun Tab(i: ImageVector?, s: String, on: Boolean, open: Boolean, mod: Modifier = Modifier, go: () -> Unit) {
    var hot by remember { mutableStateOf(false) }; val ink = if (hot) Color.Black else if (on || open) Color.White else Color.White.copy(alpha = 0.66f)
    Row(mod.fillMaxWidth().onFocusChanged { hot = it.isFocused }.press(CircleShape, s, grow = 1.02f, label = s, ring = false, on = go).height(52.dp).clip(CircleShape).background(if (hot) Color.White else if (on) Color.White.copy(alpha = 0.17f) else Color.Transparent), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(52.dp), Alignment.Center) { if (i == null) MyAvatar(40.dp) else Icon(i, 25.dp, ink) }
        if (open) T(s, 17, 700, ink, 1, mod = Modifier.padding(start = 4.dp, end = 12.dp))
    }
}
/** What the others in the room just did. */
@Composable fun Note(mod: Modifier) { if (Party.note.isNotEmpty()) Box(mod.padding(horizontal = 20.dp).glass().padding(horizontal = 18.dp, vertical = 11.dp)) { T(Party.note, 14, 700, lines = 2) } }

/** For the checks that run on GitHub: opens a screen by itself. */
object Probe {
    fun run(i: android.content.Intent) {
        fun item(k: String) = i.getStringExtra(k)?.split("/")?.takeIf { it.size == 2 }?.let { Item(it[1], it[0], it[1]) }
        i.getStringExtra("lang")?.let { Prefs.lang = it; Prefs.arabic = it == "ar" }
        Nav.stack.clear(); Nav.tab = i.getIntExtra("tab", 0); Stage.play = null
        when (i.getStringExtra("screen")) { "profile" -> Nav.go { ProfileView() }; "party" -> Nav.go { PartyView() }; "subs" -> Nav.go { SubSettings() }; "signin" -> Nav.go { SignInView() }; "service" -> Nav.go { ServiceView(0) }; "addons" -> Nav.go { AddonsView() } }
        item("open")?.let { t -> Nav.go { DetailView(t) } }
        Ui.launch {
            i.getStringExtra("addon")?.let { android.util.Log.i("rustemio", "add-on ${Store.install(it)}") }
            i.getStringExtra("room")?.let { Party.start(if (it == "new") null else it) }
            item("play")?.let { Stage.play = Stage.Play(it, i.getStringExtra("video") ?: it.id, "") }
            i.getStringExtra("film")?.let { u ->
                val t = Item("tt0063350", "movie", "Night of the Living Dead")
                val j = if (u.startsWith("http")) json("url" to u, "name" to "Test 1080p") else json("infoHash" to u, "name" to "Test 1080p", "sources" to listOf("tracker:udp://tracker.opentrackr.org:1337/announce", "tracker:udp://explodie.org:6969/announce").json())
                Stage.play = Stage.Play(t, t.id, "", source = Source.of(J(j), "Test"))
            }
        }
    }
}
