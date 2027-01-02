package io.github.sankar0.rustemio

import android.content.Context
import android.net.ConnectivityManager
import android.util.Log
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.util.Locale

/** The library made from `android/engine`. */
object Native {
    init { System.loadLibrary("rustemio") }
    @JvmStatic external fun start(context: Context, dir: String): String
}
/** Torrents, played from an address on the device itself. Nothing of them stays once the player is closed. */
object Engine {
    class Ready(val url: String, val name: String, val size: Double)
    class Trouble(text: String) : Exception(text)
    private var base: Deferred<String>? = null
    private var turn = 0
    private suspend fun address(): String? {
        val b = base ?: Ui.async(Dispatchers.IO) { try { Native.start(app, app.cacheDir.path) } catch (e: Throwable) { Log.e("rustemio", "engine", e); "" } }.also { base = it }
        return b.await().ifEmpty { null }
    }
    /** Subtitles and the pages around a title, which the engine has from Rustemio for Windows. */
    suspend fun ask(what: String, body: JSONObject, timeout: Double = 30.0): J? = address()?.let { Net.post("$it/$what", body, timeout) }
    suspend fun about(what: String, vararg body: Pair<String, Any?>): J? = ask(what, json(*body).put("en", Prefs.lang != "ar"), 40.0)

    /** The player whose film it is: one that is on its way out does not take the film from the next. */
    private var whose: Any? = null
    suspend fun open(s: Source, who: Any): Ready {
        whose = who
        val net = app.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        if (!Prefs.cellular && net.isActiveNetworkMetered) throw Trouble(L("التورنت مسموح على الواي فاي بس، تقدر تغيّرها من الإعدادات", "Torrents are for Wi-Fi only; Settings can change that"))
        val n = ++turn; val path = s.url.removePrefix("torrent:"); val hash = path.substringBefore('?')
        val b = address() ?: throw Trouble(L("محرك التورنت ما اشتغل", "The torrent engine did not start"))
        val j = Net.get("$b/open/$hash?turn=$n&${path.substringAfter('?', "")}", 70.0, true) ?: throw Trouble(L("ما لقينا أحد يعطينا هذا التورنت", "Nobody is giving this torrent"))
        // The system keeps a little for itself.
        if (j["size"].d > app.cacheDir.usableSpace - 400e6) { close(who); throw Trouble(L("مساحة الجهاز ما تكفي هذا المصدر", "There is no room on this device for this source")) }
        return Ready("$b/play/$hash/${j["file"].i}", j["name"].s, j["size"].d)
    }
    /** How it is coming along, in a few words. */
    suspend fun words(s: Source): String {
        val j = address()?.let { Net.get("$it/stats/${s.info}", 3.0, true) } ?: return ""
        if (j["state"].s == "looking") return L("ندوّر أحد عنده الفيلم…", "Looking for people who have it…")
        return "${j["peers"].i}${L(" متصل", " connected")}  ·  \u2066${String.format(Locale.ROOT, "%.1f MB/s", j["speed"].d)}\u2069"
    }
    fun take(who: Any) { whose = who; close(who) }
    fun close(who: Any) { if (whose !== who) return; val n = ++turn; if (base != null) Ui.launch { address()?.let { Net.get("$it/only/${"0".repeat(40)}?turn=$n", 10.0, true) } } }
}
