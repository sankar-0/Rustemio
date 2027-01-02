package io.github.sankar0.rustemio

import android.app.Application
import android.app.UiModeManager
import android.content.Context
import android.content.SharedPreferences
import android.content.res.Configuration
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import coil3.ImageLoader
import coil3.SingletonImageLoader
import coil3.disk.DiskCache
import coil3.disk.directory
import coil3.memory.MemoryCache
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.crossfade
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import okhttp3.Cache
import okhttp3.Call
import okhttp3.Callback
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import java.io.File
import java.io.IOException
import java.net.URLEncoder
import java.security.KeyStore
import java.util.Locale
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.coroutines.resume
import kotlin.math.abs
import kotlin.properties.ReadWriteProperty
import kotlin.random.Random
import kotlin.reflect.KProperty

lateinit var app: Application
/** Everything that screens look at is changed on the main thread. */
val Ui = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
/** A remote control and a screen across the room. */
val TV: Boolean by lazy {
    val m = app.getSystemService(Context.UI_MODE_SERVICE) as UiModeManager
    m.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION || app.packageManager.hasSystemFeature("android.software.leanback") || (BuildConfig.PROBE && Files.at("as-tv").exists())
}

class App : Application(), SingletonImageLoader.Factory {
    override fun onCreate() { super.onCreate(); app = this }
    override fun newImageLoader(context: coil3.PlatformContext) = ImageLoader.Builder(context)
        .components { add(OkHttpNetworkFetcherFactory(callFactory = { Net.plain })) }
        .memoryCache { MemoryCache.Builder().maxSizePercent(context, 0.2).build() }
        .diskCache { DiskCache.Builder().directory(File(cacheDir, "pictures")).maxSizeBytes(250L shl 20).build() }
        .crossfade(180).build()
}

/** JSON that is read without a type for every answer: what is missing is simply empty. */
class J(x: Any?) {
    val v: Any? = if (x === JSONObject.NULL) null else x
    operator fun get(k: String) = J((v as? JSONObject)?.opt(k))
    operator fun get(i: Int) = J((v as? JSONArray)?.opt(i))
    val s: String get() = when (v) { is String -> v; is Double -> if (v % 1.0 == 0.0 && abs(v) < 1e15) v.toLong().toString() else v.toString(); is Number -> v.toString(); else -> "" }
    val d: Double get() = (v as? Number)?.toDouble() ?: (v as? String)?.toDoubleOrNull() ?: 0.0
    val i: Int get() = d.let { if (abs(it) < 2e9) Math.round(it).toInt() else 0 }
    val l: Long get() = (v as? Number)?.toLong() ?: (v as? String)?.toLongOrNull() ?: 0L
    val b: Boolean get() = v as? Boolean ?: ((v as? Number)?.toInt() == 1)
    val a: List<J> get() = (v as? JSONArray)?.let { x -> List(x.length()) { J(x.opt(it)) } } ?: emptyList()
    val o: JSONObject get() = v as? JSONObject ?: JSONObject()
    val exists: Boolean get() = v != null
    companion object { fun of(s: String?): J = try { J(s?.let { JSONTokener(it).nextValue() }) } catch (_: Exception) { J(null) } }
}
fun json(vararg p: Pair<String, Any?>) = JSONObject().apply { for ((k, v) in p) put(k, v ?: JSONObject.NULL) }
fun List<Any>.json() = JSONArray().also { a -> forEach { a.put(it) } }

object Net {
    const val AGENT = "Mozilla/5.0 (Linux; Android 14) Rustemio/0.1"
    val plain: OkHttpClient = OkHttpClient.Builder().connectTimeout(10, TimeUnit.SECONDS).readTimeout(20, TimeUnit.SECONDS)
        .dispatcher(okhttp3.Dispatcher().apply { maxRequestsPerHost = 10 })
        .addInterceptor { c -> c.proceed(if (c.request().header("User-Agent") == null) c.request().newBuilder().header("User-Agent", AGENT).build() else c.request()) }.build()
    private val kept: OkHttpClient by lazy { plain.newBuilder().cache(Cache(File(app.cacheDir, "http"), 80L shl 20)).build() }
    private suspend fun call(r: Request, timeout: Double, fresh: Boolean): String? = suspendCancellableCoroutine { k ->
        val ms = (timeout * 1000).toLong()
        val c = (if (fresh) plain else kept).newBuilder().readTimeout(ms, TimeUnit.MILLISECONDS).callTimeout(ms + 5000, TimeUnit.MILLISECONDS).build().newCall(r)
        k.invokeOnCancellation { c.cancel() }
        c.enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) { if (BuildConfig.PROBE) android.util.Log.w("rustemio", "${r.url.host}${r.url.encodedPath.takeLast(40)}: $e"); if (k.isActive) k.resume(null) }
            override fun onResponse(call: Call, response: Response) {
                val t = try { response.use { if (it.isSuccessful) it.body.string() else null } } catch (_: Exception) { null }
                if (k.isActive) k.resume(t)
            }
        })
    }
    private fun ask(url: String) = try { Request.Builder().url(url) } catch (_: IllegalArgumentException) { null }
    suspend fun text(url: String, timeout: Double = 15.0, fresh: Boolean = false): String? = ask(url)?.let { call(it.build(), timeout, fresh) }
    suspend fun get(url: String, timeout: Double = 15.0, fresh: Boolean = false): J? { val t = text(url, timeout, fresh) ?: return null; return withContext(Dispatchers.Default) { J.of(t).takeIf { it.exists } } }
    suspend fun post(url: String, body: Any, timeout: Double = 20.0): J? {
        val t = ask(url)?.post(body.toString().toRequestBody("application/json".toMediaType()))?.build()?.let { call(it, timeout, true) } ?: return null
        return withContext(Dispatchers.Default) { J.of(t) }
    }
    fun enc(s: String): String = URLEncoder.encode(s, "UTF-8").replace("+", "%20").replace("%7E", "~")
}

object Files {
    fun at(name: String, cache: Boolean = false) = File(if (cache) app.cacheDir else app.filesDir, name)
    fun age(f: File): Long = if (f.exists()) (System.currentTimeMillis() - f.lastModified()) / 1000 else Long.MAX_VALUE
    fun read(f: File): String? = try { f.readText() } catch (_: Exception) { null }
    /** A file is never left half written. */
    fun write(f: File, s: String) { try { val t = File(f.path + ".new"); t.writeText(s); t.renameTo(f) } catch (_: IOException) {} }
}

/** The sign-in is kept under a key that the system holds and never hands out. */
object Vault {
    private val p: SharedPreferences by lazy { app.getSharedPreferences("vault", 0) }
    private fun key(): SecretKey {
        val s = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (s.getKey("rustemio", null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(KeyGenParameterSpec.Builder("rustemio", KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT).setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        }.generateKey()
    }
    fun read(name: String = "stremio"): String? = try {
        p.getString(name, null)?.let { s -> val b = Base64.decode(s, 0); val c = Cipher.getInstance("AES/GCM/NoPadding"); c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, b, 0, 12)); String(c.doFinal(b, 12, b.size - 12)) }
    } catch (_: Exception) { null }
    fun write(s: String?, name: String = "stremio") {
        if (s == null) { p.edit().remove(name).apply(); return }
        try { val c = Cipher.getInstance("AES/GCM/NoPadding"); c.init(Cipher.ENCRYPT_MODE, key()); p.edit().putString(name, Base64.encodeToString(c.iv + c.doFinal(s.toByteArray()), Base64.NO_WRAP)).apply() } catch (_: Exception) {}
    }
}

/** A wish of the user's: kept on the device, and seen at once by every screen that reads it. */
class Pref<T : Any>(private val key: String, private val def: () -> T) : ReadWriteProperty<Any?, T> {
    private val p = app.getSharedPreferences("prefs", 0)
    @Suppress("UNCHECKED_CAST")
    private var now by mutableStateOf(def().let { d -> (when (d) { is Boolean -> p.getBoolean(key, d); is Int -> p.getInt(key, d); is Double -> p.getString(key, null)?.toDoubleOrNull() ?: d; else -> p.getString(key, d as String) ?: d }) as T })
    override fun getValue(thisRef: Any?, property: KProperty<*>) = now
    override fun setValue(thisRef: Any?, property: KProperty<*>, value: T) {
        now = value
        p.edit().apply { when (value) { is Boolean -> putBoolean(key, value); is Int -> putInt(key, value); else -> putString(key, value.toString()) } }.apply()
    }
}
object Prefs {
    val raw: SharedPreferences = app.getSharedPreferences("prefs", 0)
    var lang by Pref("lang") { if (Locale.getDefault().language == "ar") "ar" else "en" }
    var arabic by Pref("arabic") { lang == "ar" }
    var party by Pref("party") { true }
    var nick by Pref("nick") { "" }
    // A face of their own from the first day.
    var face by Pref("face") { Random.nextInt(72) }
    var picture by Pref("picture") { "" }
    var photoStamp by mutableIntStateOf(0)
    /** Never from the account's address: this name goes out to parties. */
    val shownName: String get() = nick.trim().ifEmpty { L("زائر", "Guest") }
    var torrents by Pref("torrents") { true }
    var cellular by Pref("cellular") { true }
    var anime by Pref("anime") { true }
    var quality by Pref("quality") { 1080 }
    var qualitySeries by Pref("qualitySeries") { 0 }
    var qualityAnime by Pref("qualityAnime") { 0 }
    var auto by Pref("auto") { true }
    var nextEpisode by Pref("nextEpisode") { true }
    var audioLang by Pref("audioLang") { "" }
    var skip by Pref("skip") { true }
    var autoSkip by Pref("autoSkip") { false }
    var sameSource by Pref("sameSource") { true }
    var fill by Pref("fill") { false }
    var subs by Pref("subs") { true }
    var subLang by Pref("subLang") { "ara" }
    var subSize by Pref("subSize") { 22.0 }
    var ai by Pref("ai") { true }
    /** "none": when there is no Arabic; "always"; "never": only when it is picked. */
    var aiWhen by Pref("aiWhen") { "none" }
    var autoSync by Pref("autoSync") { true }
    var subShift by Pref("subShift") { 0.0 }
    var quietNotes by Pref("quietNotes") { false }
    var ass by Pref("ass") { false }
    var subPos by Pref("subPos") { 22.0 }
    var subEdge by Pref("subEdge") { 1.5 }
    var subColor by Pref("subColor") { 0 }
    var subBox by Pref("subBox") { false }
    var subFont by Pref("subFont") { "" }
    var cast by Pref("cast") { true }
    var similar by Pref("similar") { true }
    var offers by Pref("offers") { true }
    var services by Pref("services") { true }
    var sets by Pref("sets") { true }
    var theme by Pref("theme") { "midnight" }
    init { if (!raw.contains("face")) face = face }
    fun wanted(type: String, anime: Boolean): Int = if (anime && qualityAnime > 0) qualityAnime else if (type == "series" && qualitySeries > 0) qualitySeries else quality
}
fun L(ar: String, en: String): String = if (Prefs.lang == "ar") ar else en

object Ink {
    class Theme(val key: String, val ar: String, val en: String, val bg: Color)
    val themes = listOf(Theme("midnight", "منتصف الليل", "Midnight", Color(0xFF07080B)), Theme("black", "أسود كامل", "Pure black", Color.Black), Theme("slate", "رمادي", "Slate", Color(0xFF16171B)), Theme("navy", "كحلي", "Navy", Color(0xFF080E21)),
        Theme("plum", "بنفسجي غامق", "Plum", Color(0xFF140A1C)), Theme("forest", "أخضر غامق", "Forest", Color(0xFF06130F)), Theme("wine", "عنابي", "Wine", Color(0xFF1A070B)))
    val bg: Color get() = (themes.firstOrNull { it.key == Prefs.theme } ?: themes[0]).bg
    val card = Color.White.copy(alpha = 0.07f)
    val dim = Color.White.copy(alpha = 0.62f)
    val red = Color(0xFFFF6B6B)
    /** Thmanyah, in which Arabic is written. It is put into the app after it is built; without it the device's own stands in. */
    val thmanyah: FontFamily? by lazy {
        try {
            app.assets.open("fonts/bold.otf").close()
            FontFamily(Font("fonts/medium.otf", app.assets, FontWeight.Medium), Font("fonts/bold.otf", app.assets, FontWeight.Bold), Font("fonts/black.otf", app.assets, FontWeight.Black))
        } catch (_: IOException) { null }
    }
    val face: FontFamily get() = (if (Prefs.lang == "ar") thmanyah else null) ?: FontFamily.Default
}
