package io.github.sankar0.rustemio

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

private val voices = listOf("ara", "eng", "jpn", "kor", "tur", "fre", "ger", "spa", "ita", "hin")
@Composable fun SettingsView() {
    fun q(same: Boolean) = (if (same) listOf(0 to L("مثل الأفلام", "Same as films")) else emptyList()) + listOf(2160 to "4K", 1080 to "1080p", 720 to "720p", 480 to "480p")
    Sheet(L("الإعدادات", "Settings"), about = L("حسابك، والواجهة، والتشغيل، والترجمة", "Your account, the interface, playback and subtitles")) {
        item {
            val s = RoundedCornerShape(22.dp)
            Row(Modifier.fillMaxWidth().press(s, "me", true, 1.012f) { Nav.go { ProfileView() } }.clip(s).background(Ink.card).padding(14.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) { MyAvatar(58.dp); Column { T(Prefs.shownName, 20, 800, lines = 1); T(L("غيّر الاسم والصورة", "Change name and picture"), 13, color = Ink.dim) } }
        }
        group(L("حساب ستريميو", "Stremio account"), rows = if (Store.signedIn) listOf(
            { Go(Store.email.ifEmpty { L("مسجل دخولك", "Signed in") }, Icons.Rounded.AccountCircle) { } },
            { var sure by remember { mutableStateOf(false) }; Go(if (sure) L("متأكد؟ اضغط مرة ثانية", "Sure? Press again") else L("تسجيل الخروج", "Sign out"), Icons.Rounded.Logout, color = Ink.red) { if (sure) Store.signOut() else sure = true } })
            else listOf { Go(L("تسجيل الدخول", "Sign in"), Icons.Rounded.PersonAdd) { Nav.go { SignInView() } } })
        group(L("الواجهة", "Interface"), rows = listOf(
            { Choose(L("اللغة", "Language"), Prefs.lang, listOf("ar" to "العربية", "en" to "English")) { Prefs.lang = it } },
            { Switch(L("أسماء وبوسترات عربية", "Arabic names and posters"), Prefs.arabic) { Prefs.arabic = it } },
            { Choose(L("ثيم التطبيق", "Theme"), Prefs.theme, Ink.themes.map { it.key to L(it.ar, it.en) }) { Prefs.theme = it } },
            { Switch(L("المشاهدة المشتركة", "Watch together"), Prefs.party) { Prefs.party = it; if (!it) Party.leave() } }))
        group(L("الصفحات", "Pages"), rows = listOf(
            { Switch(L("صف المنصات", "Services row"), Prefs.services) { Prefs.services = it } },
            { Switch(L("صفوف الأنمي", "Anime rows"), Prefs.anime) { Prefs.anime = it } },
            { Switch(L("سلاسل الأفلام", "Film collections"), Prefs.sets) { Prefs.sets = it } },
            { Switch(L("طاقم العمل", "Cast"), Prefs.cast) { Prefs.cast = it } },
            { Switch(L("أعمال مشابهة", "Similar titles"), Prefs.similar) { Prefs.similar = it } },
            { Switch(L("وين ينعرض", "Where to watch"), Prefs.offers) { Prefs.offers = it } }))
        group(L("التشغيل", "Playback"), rows = buildList {
            add { Choose(L("جودة الأفلام", "Quality of films"), Prefs.quality, q(false)) { Prefs.quality = it } }
            add { Choose(L("جودة المسلسلات", "Quality of series"), Prefs.qualitySeries, q(true)) { Prefs.qualitySeries = it } }
            add { Choose(L("جودة الأنمي والكرتون", "Quality of anime and cartoons"), Prefs.qualityAnime, q(true)) { Prefs.qualityAnime = it } }
            add { Choose(L("لغة الصوت", "Audio language"), Prefs.audioLang, listOf("" to L("مثل ما هي في الملف", "As the file has it")) + voices.map { it to Lang.name(it) }) { Prefs.audioLang = it } }
            add { Switch(L("نفس المصدر اللي تابعت منه", "The source you last watched from"), Prefs.sameSource) { Prefs.sameSource = it } }
            add { Switch(L("زر تخطي المقدمة والنهاية", "Skip intro and credits button"), Prefs.skip) { Prefs.skip = it } }
            if (Prefs.skip) add { Switch(L("تخطَّ المقدمة تلقائياً", "Skip the intro by itself"), Prefs.autoSkip) { Prefs.autoSkip = it } }
            add { Switch(L("املأ الشاشة بالصورة", "Fill the screen"), Prefs.fill) { Prefs.fill = it } }
            add { Switch(L("اختيار أفضل مصدر تلقائياً", "Pick the best source by itself"), Prefs.auto) { Prefs.auto = it } }
            add { Switch(L("تشغيل التورنت", "Play torrents"), Prefs.torrents) { Prefs.torrents = it } }
            if (Prefs.torrents && !TV) add { Switch(L("التورنت على بيانات الجوال", "Torrents on mobile data"), Prefs.cellular) { Prefs.cellular = it } }
            add { Switch(L("الحلقة التالية تلقائياً", "Next episode by itself"), Prefs.nextEpisode) { Prefs.nextEpisode = it } }
        })
        group("", rows = listOf({ Go(L("الترجمة والذكاء الاصطناعي", "Subtitles and AI"), Icons.Rounded.Subtitles) { Nav.go { SubSettings() } } }, { Go(L("الإضافات", "Add-ons"), Icons.Rounded.Extension, "${Store.addons.size}") { Nav.go { AddonsView() } } }))
        item { T("Rustemio ${BuildConfig.VERSION_NAME} · Android", 13, color = Ink.dim, align = TextAlign.Center, mod = Modifier.fillMaxWidth().padding(14.dp)) }
    }
}
@Composable fun SignInView() {
    var mail by remember { mutableStateOf("") }; var word by remember { mutableStateOf("") }; var link by remember { mutableStateOf<Store.Link?>(null) }
    val ctx = LocalContext.current
    LaunchedEffect(Unit) { Store.error = ""; if (TV) link = Store.link() }
    LaunchedEffect(link) { link?.let { if (Store.waitFor(it.code)) { word = ""; Nav.back() } } }
    fun go() { if (mail.isNotBlank() && word.isNotEmpty() && !Store.busy) Ui.launch { if (Store.signIn(mail.trim(), word)) { word = ""; Nav.back() } } }
    Sheet(L("تسجيل الدخول", "Sign in")) {
        // With a remote it is easier to sign in on the phone.
        if (TV) item { Row(Modifier.fillMaxWidth().background(Ink.card, RoundedCornerShape(22.dp)).padding(20.dp), Arrangement.spacedBy(22.dp), Alignment.CenterVertically) {
            val l = link
            if (l != null && l.qr.isNotEmpty()) Pic(l.qr, Modifier.size(170.dp).clip(RoundedCornerShape(14.dp)).background(Color.White).padding(8.dp), ContentScale.Fit, Color.White) else if (l == null) Box(Modifier.size(170.dp), Alignment.Center) { Spin() }
            Column(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) { T(L("الأسهل: من جوالك", "Easiest: from your phone"), 20, 800); T(L("صوّر المربع بالجوال، أو افتح الموقع واكتب الكود، ووافق من حسابك. التلفزيون يدخل لحاله.", "Scan the square with your phone, or open the site and enter the code, then approve. The television signs in by itself."), 15, color = Ink.dim); if (l != null) { T("link.stremio.com", 16, 700, ltr = true); T(l.code, 30, 900, mono = true, ltr = true) } }
        } }
        item { Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Field(mail, L("الإيميل", "Email"), key = "mail", first = true, ltr = true, kind = KeyboardType.Email, done = ImeAction.Next) { mail = it }
            Field(word, L("كلمة المرور", "Password"), key = "word", secret = true, ltr = true, after = ::go) { word = it }
            if (Store.error.isNotEmpty()) T(Store.error, 14, color = Ink.red)
            MainPill(if (Store.busy) L("لحظة…", "One moment…") else L("دخول", "Sign in"), mod = Modifier.fillMaxWidth(), key = "go") { go() }
            T(L("تروح لستريميو مباشرة وما تنحفظ في الجهاز.", "Goes straight to Stremio and is not kept on the device."), 12, color = Ink.dim)
        } }
        if (!TV) group("", L("للحسابات المسجلة بقوقل أو أبل أو فيسبوك.", "For accounts made with Google, Apple or Facebook."), listOf({ Go(L("الدخول من موقع ستريميو", "Sign in on Stremio's site"), Icons.Rounded.Language, link?.code ?: "", if (link != null) L("أنتظر موافقتك هناك…", "Waiting for you there…") else "") { Ui.launch { Store.link()?.let { l -> link = l; runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(l.url))) } } } } }))
    }
}
@Composable fun AddonsView() {
    var link by remember { mutableStateOf("") }; var busy by remember { mutableStateOf(false) }; var bad by remember { mutableStateOf(false) }; var ask by remember { mutableStateOf<Addon?>(null) }
    fun go() { if (link.isNotBlank() && !busy) Ui.launch { busy = true; bad = !Store.install(link); if (!bad) link = ""; busy = false } }
    Sheet(L("الإضافات", "Add-ons"), about = L("منها تجي المصادر والقوائم. اللي في حسابك تجي لحالها.", "Sources and lists come from these. Those of your account come by themselves.")) {
        item { Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Field(link, "https://…/manifest.json", key = "link", first = true, ltr = true, kind = KeyboardType.Uri, after = ::go) { link = it; bad = false }
            if (bad) T(L("الرابط ما هو رابط إضافة", "That is not an add-on"), 14, color = Ink.red)
            MainPill(if (busy) L("لحظة…", "One moment…") else L("تثبيت", "Install"), mod = Modifier.fillMaxWidth(), key = "install") { go() }
            T(L("الصق رابط الإضافة. وإذا سجلت دخولك تجي إضافات حسابك كلها لحالها.", "Paste an add-on's link. When you sign in, all the add-ons of your account come by themselves."), 12, color = Ink.dim)
        } }
        items(Store.addons) { a ->
            val s = RoundedCornerShape(18.dp); val own = Store.isOwn(a)
            Row(Modifier.fillMaxWidth().press(s, a.url, grow = 1.012f) { if (own) ask = a }.clip(s).background(Ink.card).padding(12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Pic(a.manifest["logo"].s, Modifier.size(42.dp).clip(RoundedCornerShape(10.dp)), ContentScale.Fit)
                Column(Modifier.weight(1f)) { T(a.name, 16, 700, lines = 1); T(a.manifest["description"].s, 12, color = Ink.dim, lines = 2) }; if (own) Icon(Icons.Rounded.MoreHoriz, color = Ink.dim)
            }
        }
    }
    ask?.let { a -> Panel(a.name, { ask = null }) { item { Pick(L("حذف الإضافة", "Remove add-on"), icon = Icons.Rounded.Delete, first = true) { Store.remove(a); ask = null } } } }
}
