package io.github.sankar0.rustemio

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.net.URI
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

/** A film or a series as lists show it. */
data class Item(val id: String, val type: String, val name: String, val poster: String = "", val bg: String = "", val logo: String = "", val desc: String = "", val year: String = "", val rating: String = "", val genres: List<String> = emptyList(),
    /** Part of it that was watched, and which episode. */ val progress: Double = 0.0, val video: String = "") {
    /** Anime and other cartoons. */
    val drawn: Boolean get() = genres.any { it == "Animation" || it == "Anime" || it == "رسوم متحركة" }
    fun json() = json("id" to id, "type" to type, "name" to name, "poster" to poster, "background" to bg, "logo" to logo, "description" to desc, "releaseInfo" to year, "imdbRating" to rating, "genres" to genres.json())
    companion object {
        fun of(m: J, t: String = ""): Item? {
            val id = m["imdb_id"].s.takeIf { it.startsWith("tt") } ?: m["id"].s
            if (id.isEmpty()) return null
            return Item(id, m["type"].s.ifEmpty { t }, m["name"].s, m["poster"].s, m["background"].s, m["logo"].s, m["description"].s, m["releaseInfo"].s.ifEmpty { m["year"].s }, m["imdbRating"].s, (if (m["genres"].exists) m["genres"] else m["genre"]).a.map { it.s })
        }
    }
}

class Addon(val url: String, val manifest: J) {
    val name: String get() = manifest["name"].s
    private val base get() = url.replace("/manifest.json", "")
    fun supports(resource: String, type: String, id: String): Boolean = manifest["resources"].a.any { r ->
        val types = (if (r["types"].exists) r["types"] else manifest["types"]).a.map { it.s }
        val starts = (if (r["idPrefixes"].exists) r["idPrefixes"] else manifest["idPrefixes"]).a.map { it.s }
        (if (r["name"].exists) r["name"].s else r.s) == resource && type in types && (starts.isEmpty() || starts.any { id.startsWith(it) })
    }
    fun link(resource: String, type: String, id: String, extra: List<Pair<String, String>> = emptyList()): String =
        "$base/$resource/${Net.enc(type)}/${Net.enc(id)}${if (extra.isEmpty()) "" else "/" + extra.joinToString("&") { "${it.first}=${Net.enc(it.second)}" }}.json"
    inner class Catalog(val type: String, val key: String, val name: String) {
        val id get() = "$url|$type|$key"
        val title: String get() {
            val kind = if (type == "movie") L("أفلام", "Movies") else if (type == "series") L("مسلسلات", "Series") else type
            val known = mapOf("Popular" to L("الأشهر", "Popular"), "New" to L("جديد", "New"), "Featured" to L("مميزة", "Featured"))
            return "$kind · ${known[name] ?: name.ifEmpty { this@Addon.name }}"
        }
        suspend fun load(search: String? = null): List<Item> = Net.get(link("catalog", type, key, if (search == null) emptyList() else listOf("search" to search)))?.get("metas")?.a?.mapNotNull { Item.of(it, type) } ?: emptyList()
    }
    val catalogs: List<Catalog> by lazy { lists(null) }
    val searches: List<Catalog> by lazy { lists("search") }
    /** Lists that open without being asked anything, or only for [required]. */
    private fun lists(required: String?) = manifest["catalogs"].a.mapNotNull { c ->
        val must = c["extra"].a.filter { it["isRequired"].b }.map { it["name"].s } + c["extraRequired"].a.map { it.s }
        val can = c["extra"].a.map { it["name"].s } + c["extraSupported"].a.map { it.s }
        if (if (required != null) required in can && must.all { it == required } else must.isEmpty()) Catalog(c["type"].s, c["id"].s, c["name"].s) else null
    }
}

/** The Stremio account: sign-in, add-ons and library. */
object Store {
    private const val API = "https://api.strem.io/api/"
    private val first = listOf("https://v3-cinemeta.strem.io/manifest.json", "https://opensubtitles-v3.strem.io/manifest.json")
    private var key: String? = Vault.read()
    var signedIn by mutableStateOf(key != null); private set
    var email by mutableStateOf(Prefs.raw.getString("email", "") ?: ""); private set
    var addons by mutableStateOf(J.of(Files.read(Files.at("addons.json"))).a.map { Addon(it["transportUrl"].s, it["manifest"]) }); private set
    var library by mutableStateOf<Map<String, JSONObject>>(J.of(Files.read(Files.at("library.json"))).a.associate { it["_id"].s to it.o }); private set
    var busy by mutableStateOf(false)
    var error by mutableStateOf("")

    private suspend fun ask(path: String, body: JSONObject) = Net.post(API + path, body)
    suspend fun refresh() {
        val key = key
        if (key != null) coroutineScope {
            val a = async { ask("addonCollectionGet", json("type" to "AddonCollectionGet", "authKey" to key, "update" to true)) }
            val l = async { ask("datastoreGet", json("authKey" to key, "collection" to "libraryItem", "ids" to JSONArray(), "all" to true)) }
            val got = a.await(); val lib = l.await()
            if (Store.key != key) return@coroutineScope
            // A sign-in that Stremio has ended.
            if (got?.get("error")?.get("code")?.i == 1) { signOut(); return@coroutineScope }
            val list = got?.get("result")?.get("addons")?.a ?: emptyList()
            if (list.isNotEmpty()) addons = list.map { Addon(it["transportUrl"].s, it["manifest"]) }.let { n -> n + own().filter { o -> n.none { it.url == o.url } } }
            val r = lib?.get("result")
            if (r?.v is JSONArray) {
                val all = r.a.associate { it["_id"].s to it.o }.toMutableMap()
                // What was watched here while the net was away is newer than what comes back.
                for ((id, mine) in library) if (mine.optString("_mtime") > (all[id]?.optString("_mtime") ?: "")) all[id] = mine
                library = all
            }
        } else {
            val got = coroutineScope { first.map { u -> async { Net.get(u)?.let { Addon(u, it) } } }.mapNotNull { it.await() } }
            if (got.size == first.size || (got.isNotEmpty() && addons.isEmpty())) addons = got + own()
        }
        save()
    }
    private fun save() {
        val a = addons; val l = library.values.toList()
        Ui.launch(Dispatchers.IO) { synchronized(this@Store) {
            Files.write(Files.at("addons.json"), a.map { json("transportUrl" to it.url, "manifest" to it.manifest.o) }.json().toString())
            Files.write(Files.at("library.json"), l.json().toString())
        } }
    }

    // ---------------------------------------------------------------- account

    suspend fun signIn(mail: String, word: String): Boolean {
        busy = true; error = ""
        try {
            val j = ask("login", json("type" to "Login", "email" to mail, "password" to word, "facebook" to false))
            val k = j?.get("result")?.get("authKey")?.s ?: ""
            if (k.isEmpty()) { error = if (j == null) L("ما فيه اتصال", "No connection") else L("الإيميل أو كلمة المرور غير صحيحة", "Wrong email or password"); return false }
            enter(k, j!!["result"]["user"]["email"].s.ifEmpty { mail })
            return true
        } finally { busy = false }
    }
    private suspend fun enter(k: String, mail: String) {
        key = k; Vault.write(k); email = mail; signedIn = true; library = emptyMap()
        Prefs.raw.edit().putString("email", mail).apply()
        refresh()
    }
    class Link(val url: String, val code: String, val qr: String)
    /** For accounts made with Google, Apple or Facebook, and for televisions: a page to open on any device, and then waiting for it. */
    suspend fun link(): Link? {
        val r = Net.get("https://link.stremio.com/api/v2/create?type=Create", fresh = true)?.get("result")
        val u = r?.get("link")?.s ?: ""
        val host = try { URI(u).host ?: "" } catch (_: Exception) { "" }
        if (r == null || !(host == "stremio.com" || host.endsWith(".stremio.com"))) { error = L("ما فيه اتصال", "No connection"); return null }
        return Link(u, r["code"].s, r["qrcode"].s.takeIf { it.startsWith("https://link.stremio.com/") || it.startsWith("data:image/") } ?: "")
    }
    suspend fun waitFor(code: String): Boolean {
        repeat(150) {
            delay(2000)
            val k = Net.get("https://link.stremio.com/api/v2/read?type=Read&code=${Net.enc(code)}", fresh = true)?.get("result")?.get("authKey")?.s ?: ""
            if (k.isNotEmpty()) { enter(k, ask("getUser", json("type" to "GetUser", "authKey" to k))?.get("result")?.get("email")?.s ?: ""); return true }
        }
        return false
    }
    fun signOut() {
        key?.let { k -> Ui.launch { ask("logout", json("type" to "Logout", "authKey" to k)) } }
        key = null; Vault.write(null); signedIn = false; email = ""; library = emptyMap(); addons = own()
        Prefs.raw.edit().remove("email").apply()
        save(); Ui.launch { refresh() }
    }

    // ---------------------------------------------------------------- add-ons of this device

    private var ownLinks: Set<String>
        get() = Prefs.raw.getStringSet("ownAddons", emptySet())!!.toSet()
        set(v) = Prefs.raw.edit().putStringSet("ownAddons", v).apply()
    private fun own() = addons.filter { it.url in ownLinks }
    fun isOwn(a: Addon) = a.url in ownLinks
    suspend fun install(link: String): Boolean {
        var u = link.trim().replace("stremio://", "https://")
        if (!u.startsWith("http")) u = "https://$u"
        if (!u.endsWith("/manifest.json")) u = u.trimEnd('/') + "/manifest.json"
        if (addons.any { it.url == u }) return true
        val m = Net.get(u, fresh = true)
        if (m == null || m["id"].s.isEmpty() || !m["resources"].exists) return false
        ownLinks += u; addons = addons + Addon(u, m); save()
        return true
    }
    fun remove(a: Addon) { ownLinks -= a.url; addons = addons.filter { it.url != a.url }; save() }

    // ---------------------------------------------------------------- library

    private val now: String get() = SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", Locale.ROOT).apply { timeZone = TimeZone.getTimeZone("UTC") }.format(Date())
    private fun item(j: J): Item {
        val s = j["state"]; val all = s["duration"].d
        return Item(j["_id"].s, j["type"].s, j["name"].s, j["poster"].s, progress = if (all > 0) minOf(1.0, s["timeOffset"].d / all) else 0.0, video = s["video_id"].s)
    }
    private fun sorted(keep: (J) -> Boolean, by: (J) -> String) = library.values.map { J(it) }.filter { it["type"].s != "other" && keep(it) }.sortedByDescending(by).map { item(it) }
    val going: List<Item> get() = sorted({ (!it["removed"].b || it["temp"].b) && it["state"]["timeOffset"].d > 0 }, { it["state"]["lastWatched"].s }).take(60)
    val saved: List<Item> get() = sorted({ !it["removed"].b && !it["temp"].b }, { it["_mtime"].s })
    fun has(id: String): Boolean { val j = J(library[id]); return j.exists && !j["removed"].b && !j["temp"].b }
    /** Where to go on, in seconds. */
    fun place(id: String, video: String): Double {
        val s = J(library[id])["state"]
        return if (s["video_id"].s != video || (s["duration"].d > 0 && s["timeOffset"].d / s["duration"].d >= 0.95)) 0.0 else s["timeOffset"].d / 1000
    }
    fun lastVideo(id: String) = J(library[id])["state"]["video_id"].s
    /** A copy, to be changed and put back. */
    private fun entry(i: Item): JSONObject = library[i.id]?.let { JSONObject(it.toString()) } ?: json("_id" to i.id, "name" to i.name, "type" to i.type, "poster" to i.poster, "posterShape" to "poster", "removed" to true, "temp" to true, "_ctime" to now, "_mtime" to now,
        "state" to json("lastWatched" to now, "timeWatched" to 0, "timeOffset" to 0, "overallTimeWatched" to 0, "timesWatched" to 0, "flaggedWatched" to 0, "duration" to 0, "video_id" to null, "watched" to null, "noNotif" to false),
        "behaviorHints" to json("defaultVideoId" to null, "featuredVideoId" to null, "hasScheduledVideos" to false))
    private fun put(raw: JSONObject) {
        raw.put("_mtime", now)
        library = library + (raw.getString("_id") to raw); save()
        key?.let { k -> val body = json("authKey" to k, "collection" to "libraryItem", "changes" to JSONArray().put(raw)); Ui.launch { ask("datastorePut", body) } }
    }
    fun toggle(i: Item) { val on = has(i.id); put(entry(i).put("removed", on).put("temp", false)) }
    /** Forgets how far a title was watched, so that it leaves the row. */
    fun dismiss(i: Item) { if (library[i.id] == null) return; val raw = entry(i); raw.optJSONObject("state")?.put("timeOffset", 0); put(raw) }
    /** Keeps the place in a film. Past nine tenths it counts as seen and a series goes on to [next]. */
    fun watched(i: Item, video: String, at: Double, all: Double, next: String?) {
        if (all <= 60 || at <= 0) return
        val raw = entry(i); val s = raw.optJSONObject("state") ?: JSONObject()
        s.put("lastWatched", now).put("duration", (all * 1000).toLong()).put("video_id", video).put("timeOffset", (at * 1000).toLong())
        if (at > all * 0.9) { if (next != null) s.put("video_id", next).put("timeOffset", 1) else s.put("timeOffset", 0).put("timesWatched", s.optInt("timesWatched") + 1) }
        put(raw.put("state", s))
    }
}

/** Titles with a heart. They stay on this device, as they stay on the computer in Rustemio for Windows. */
object Hearts {
    private val file = Files.at("hearts.json")
    var all by mutableStateOf(J.of(Files.read(file)).a.mapNotNull { Item.of(it) }); private set
    fun has(id: String) = all.any { it.id == id }
    fun toggle(i: Item) { all = if (has(i.id)) all.filter { it.id != i.id } else listOf(i) + all; val t = all.map { it.json() }.json().toString(); Ui.launch(Dispatchers.IO) { Files.write(file, t) } }
}
