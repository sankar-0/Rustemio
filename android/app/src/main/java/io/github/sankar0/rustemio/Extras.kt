package io.github.sankar0.rustemio

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale

/** Arabic names, words and posters, from the TMDB add-on that Rustemio for Windows uses too. */
class Ar(val name: String, val desc: String, val poster: String, val bg: String, val logo: String, val imdb: String, val genres: List<String>, /** by "season:episode": name, words, picture */ val episodes: Map<String, List<String>>)
object Arabic {
    const val ADDON = "https://tmdb.elfhosted.com/%7B%22language%22%3A%22ar-SA%22%7D"
    private val made = HashMap<String, Ar>()
    private val asked = HashMap<String, CompletableDeferred<Ar?>>()
    /** Where TMDB has no Arabic it answers in the language of the work; a name nobody here can read is no help. */
    fun readable(s: String) = if (s.any { it.code in 0x3040..0x30ff || it.code in 0x3400..0x9fff || it.code in 0xac00..0xd7af }) "" else s
    fun known(id: String): Ar? = made[id]
    /** To be asked from the main thread. */
    suspend fun get(type: String, id: String): Ar? {
        if (!(id.startsWith("tt") || id.startsWith("tmdb:")) || (type != "movie" && type != "series")) return null
        made[id]?.let { return it }
        asked[id]?.let { return it.await() }
        val d = CompletableDeferred<Ar?>(); asked[id] = d
        // Goes on by itself, as more than one card may wait for it.
        Ui.launch {
            val a = try { fetch(type, id) } catch (_: Exception) { null }
            asked.remove(id); if (made.size > 800) made.clear(); if (a != null) made[id] = a
            d.complete(a)
        }
        return d.await()
    }
    private suspend fun fetch(type: String, id: String): Ar? = withContext(Dispatchers.IO) {
        val file = Files.at("ar-${id.replace(':', '_')}.json", cache = true)
        var t = if (Files.age(file) < 14 * 86400) Files.read(file) else null
        if (t == null) { t = Net.text("$ADDON/meta/$type/${Net.enc(id)}.json") ?: return@withContext null; if (!J.of(t)["meta"].exists) return@withContext null; Files.write(file, t) }
        val m = J.of(t)["meta"]
        Ar(readable(m["name"].s), m["description"].s, m["poster"].s.replace("/w500/", "/w342/"), m["background"].s.replace("/original/", "/w1280/"), m["logo"].s, m["imdb_id"].s, (if (m["genres"].exists) m["genres"] else m["genre"]).a.map { it.s },
            m["videos"].a.associate { "${it["season"].i}:${it["episode"].i}" to listOf(readable(it["name"].s), it["overview"].s, it["thumbnail"].s) })
    }
}

/** Anime that people watch these days and then the best known of all, from AniList; the add-ons speak IMDb's numbers. */
object Anime {
    suspend fun rows(): List<List<Item>> = withContext(Dispatchers.IO) {
        val file = Files.at("anime.json", cache = true)
        fun kept() = J.of(Files.read(file)).a.map { r -> r.a.mapNotNull { Item.of(it) } }.takeIf { it.size == 2 }
        if (Files.age(file) < 6 * 3600) kept()?.let { return@withContext it }
        famous()?.also { r -> Files.write(file, r.map { l -> l.map { it.json() }.json() }.json().toString()) } ?: kept() ?: listOf(emptyList(), emptyList())
    }
    /** The name of the whole series, for an entry that is one season of it. */
    private fun whole(n: String): String {
        val cut = listOf(" season ", " 2nd season", " 3rd season", " second season", " final season", " part ", " cour ").map { n.indexOf(it, ignoreCase = true) }.filter { it > 2 }.minOrNull() ?: n.length
        return n.substring(0, cut).trim(':', ' ', '-').replace(" (TV)", "")
    }
    private suspend fun famous(): List<List<Item>>? {
        val q = """
        fragment f on Media{id title{romaji english} startDate{year} bannerImage coverImage{extraLarge}}
        {now:Page(perPage:50){media(type:ANIME,format_in:[TV,ONA],sort:TRENDING_DESC,isAdult:false,popularity_greater:100000,status_not:NOT_YET_RELEASED){...f}}
        top:Page(perPage:50){media(type:ANIME,format_in:[TV,ONA],sort:POPULARITY_DESC,isAdult:false){...f}}
        filmnow:Page(perPage:10){media(type:ANIME,format:MOVIE,sort:TRENDING_DESC,isAdult:false,popularity_greater:100000,status_not:NOT_YET_RELEASED){...f}}
        film:Page(perPage:50){media(type:ANIME,format:MOVIE,sort:POPULARITY_DESC,isAdult:false){...f}}}
        """.trimIndent()
        val d = Net.post("https://graphql.anilist.co", json("query" to q))?.get("data")?.takeIf { it.exists } ?: return null
        val shows = d["now"]["media"].a.take(24) + d["top"]["media"].a; val films = d["filmnow"]["media"].a + d["film"]["media"].a
        val imdb = HashMap<Int, String>()
        for (part in (shows + films).map { it["id"].i }.distinct().chunked(90)) for (e in Net.post("https://arm.haglund.dev/api/v2/ids", part.map { json("anilist" to it) }.json())?.a ?: emptyList()) if (e["imdb"].s.startsWith("tt")) imdb[e["anilist"].i] = e["imdb"].s
        fun row(list: List<J>, type: String): List<Item> {
            val out = LinkedHashMap<String, Pair<Item, Int>>()
            for (m in list) {
                val id = imdb[m["id"].i] ?: continue
                val year = m["startDate"]["year"].i; val name = m["title"]["english"].s.ifEmpty { m["title"]["romaji"].s }
                val i = Item(id, type, if (type == "series") whole(name) else name, m["coverImage"]["extraLarge"].s, m["bannerImage"].s, year = if (year > 0) "$year" else "")
                // Seasons of one series are one card, which looks like the first of them.
                val old = out[id]; if (old == null || year < old.second) out[id] = i to year
            }
            return out.values.map { it.first }
        }
        return listOf(row(shows, "series"), row(films, "movie")).takeIf { r -> r.all { it.size >= 10 } }
    }
    /** What MyAnimeList's members give it; of a series, its first season. */
    suspend fun score(type: String, id: String): String {
        val film = type == "movie"
        val e = (Net.get("https://arm.haglund.dev/api/v2/imdb?id=$id")?.a ?: return "").filter { it["myanimelist"].i > 0 }
            .minWithOrNull(compareBy({ if ((it["media"].s == "MOVIE") == film) 0 else 1 }, { if (it["thetvdb-season"].exists) maxOf(0, it["thetvdb-season"].i - 1) else 0 }, { it["myanimelist"].i })) ?: return ""
        val page = Net.text("https://myanimelist.net/anime/${e["myanimelist"].i}") ?: return ""
        val v = page.substringAfter("score-label", "").substringAfter('>', "").substringBefore('<').trim()
        return if (v.toDoubleOrNull() != null) v else ""
    }
}

// ---------------------------------------------------------------- sources

class Source private constructor(val url: String, val addon: String, val title: String, val res: Int, val score: Int, val headers: Map<String, String>, val file: String, val hash: String, val size: Double, /** What an add-on says of sources that are alike from one episode to the next. */ val group: String) {
    val torrent: Boolean get() = url.startsWith("torrent:")
    /** The film's own number, where the address has one. */
    val info: String get() = HEX.find(url)?.value?.lowercase() ?: ""
    val label: String get() = if (res == 2160) "4K" else if (res > 0) "${res}p" else ""
    companion object {
        private val HEX = Regex("(?<![0-9a-fA-F])[0-9a-fA-F]{40}(?![0-9a-fA-F])")
        private val SEEDS = Regex("👤\\s*(\\d+)"); private val SIZE = Regex("💾\\s*([\\d.]+)\\s*([GMT])B")
        fun of(s: J, addon: String, want: Int = Prefs.quality): Source? {
            val info = s["infoHash"].s.lowercase(); val direct = s["url"].s.startsWith("http")
            val url = if (direct) s["url"].s else {
                if (!Prefs.torrents || info.length != 40 || !info.all { it in '0'..'9' || it in 'a'..'f' }) return null
                "torrent:$info?file=" + (if (s["fileIdx"].exists) "${s["fileIdx"].i}" else "") + s["sources"].a.map { it.s }.filter { it.startsWith("tracker:") }.take(20).joinToString("") { "&tr=" + Net.enc(it.drop(8)) }
            }
            val hints = s["behaviorHints"]; val file = hints["filename"].s
            val title = listOf(s["name"].s, s["title"].s.ifEmpty { s["description"].s }).filter { it.isNotEmpty() }.joinToString("\n")
            val seeds = SEEDS.find(title)?.groupValues?.get(1)?.toIntOrNull() ?: -1
            val told = SIZE.find(title)?.let { (it.groupValues[1].toDoubleOrNull() ?: 0.0) * when (it.groupValues[2]) { "T" -> 1e12; "G" -> 1e9; else -> 1e6 } } ?: 0.0
            val size = hints["videoSize"].d.takeIf { it > 0 } ?: told
            val low = "$title $file".lowercase(Locale.ROOT)
            fun has(vararg w: String) = w.any { it in low }
            val res = if (has("2160", "4k", "uhd")) 2160 else if (has("1440")) 1440 else if (has("1080")) 1080 else if (has("720")) 720 else if (has("480", "576", "360")) 480 else 0
            var v = if (res == 0) 20 else if (res == want) 100 else if (res < want) 70 - (want - res) / 40 else 45 - (res - want) / 60
            if (has("⚡", "[rd+]", "[tb+]", "[pm+]", "[ad+]", "cached")) v += 60
            // Made with a camera in a cinema.
            if (has("cam", "telesync", "hdts") && !has("camera", "cameron", "campaign")) v -= 80
            if (has("download]", "uncached")) v -= 90
            if (!direct) {
                // What many people have comes quickly, and a smaller file sooner than a large one.
                v += if (seeds < 0) -15 else if (seeds == 0) -70 else if (seeds < 5) -30 else if (seeds < 20) -10 else minOf(8, seeds / 40)
                val gb = size / 1e9; v -= if (gb > 20) 40 else if (gb > 8) 18 else if (gb > 4) 6 else 0
            }
            val h = hints["proxyHeaders"]["request"].o
            return Source(url, addon, title, res, v, h.keys().asSequence().associateWith { h.optString(it) }.filter { (k, x) -> (k + x).none { it < ' ' || it.code > 126 } }, file, hints["videoHash"].s, size, hints["bingeGroup"].s)
        }
    }
}
class Found(val list: List<Source> = emptyList(), val torrents: Int = 0)
object Sources {
    /** Every add-on is asked at once; what arrives is shown at once. */
    fun find(type: String, video: String, anime: Boolean = false): Flow<Found> {
        val want = Prefs.wanted(type, anime); val asks = Store.addons.filter { it.supports("stream", type, video) }
        return channelFlow {
            val turn = Mutex(); var all = Found()
            for (a in asks) launch(Dispatchers.Default) {
                val s = Net.get(a.link("stream", type, video), 20.0)?.get("streams")?.a ?: emptyList()
                val l = s.mapNotNull { Source.of(it, a.name, want) }; val n = s.count { it["infoHash"].s.isNotEmpty() && it["url"].s.isEmpty() }
                turn.withLock { all = Found((all.list + l).distinctBy { it.url }.sortedByDescending { it.score }, all.torrents + n); send(all) }
            }
        }
    }
    fun none(torrents: Int) = if (torrents > 0 && !Prefs.torrents) L("كل المصادر ($torrents) تورنت، والتورنت مطفي. شغّله من الإعدادات.", "All $torrents sources are torrents, and torrents are off. Turn them on in Settings.")
        else L("ما فيه مصادر. ضيف إضافة مصادر من الإعدادات.", "No sources. Install an add-on that gives them from Settings.")
}
/** The source that a title was last watched from. */
object Same {
    private fun all() = J.of(Prefs.raw.getString("sameSources", null)).o
    fun keep(s: Source, id: String, want: Int) { var a = all(); if (a.length() > 300) a = JSONObject(); a.put(id, JSONArray().put(s.addon).put(s.group).put(s.url).put("$want")); Prefs.raw.edit().putString("sameSources", a.toString()).apply() }
    /** Another wish for the quality since then begins anew. */
    fun pick(l: List<Source>, id: String, want: Int): Source? {
        val k = J(all().optJSONArray(id)).a.map { it.s }; if (k.size != 4 || k[3] != "$want") return null
        return l.firstOrNull { it.url == k[2] } ?: if (k[1].isEmpty()) null else l.firstOrNull { it.addon == k[0] && it.group == k[1] }
    }
}

class Subtitle(val id: String, val url: String, val lang: String, val addon: String)
object Subtitles {
    suspend fun find(type: String, video: String, src: Source): List<Subtitle> = coroutineScope {
        val extra = buildList { if (src.hash.isNotEmpty()) add("videoHash" to src.hash); if (src.size > 0) add("videoSize" to "${src.size.toLong()}"); if (src.file.isNotEmpty()) add("filename" to src.file) }
        Store.addons.filter { it.supports("subtitles", type, video) }.mapIndexed { n, a -> async {
            (Net.get(a.link("subtitles", type, video, extra))?.get("subtitles")?.a ?: emptyList()).filter { it["url"].s.startsWith("http") }.mapIndexed { k, s -> Subtitle("$n.$k", s["url"].s, s["lang"].s.lowercase(Locale.ROOT), a.name) }
        } }.flatMap { it.await() }
    }
}
object Lang {
    private val two = mapOf("ara" to "ar", "eng" to "en", "jpn" to "ja", "fre" to "fr", "fra" to "fr", "ger" to "de", "deu" to "de", "spa" to "es", "ita" to "it", "tur" to "tr", "kor" to "ko", "chi" to "zh", "zho" to "zh", "rus" to "ru", "por" to "pt", "pob" to "pt", "hin" to "hi", "urd" to "ur", "per" to "fa", "fas" to "fa", "ind" to "id", "dut" to "nl", "nld" to "nl", "swe" to "sv", "pol" to "pl")
    fun short(s: String): String { val l = s.lowercase(Locale.ROOT); return two[l] ?: l.take(2) }
    fun same(a: String, b: String) = a.isNotEmpty() && short(a) == short(b)
    fun name(s: String): String = if (s.isEmpty() || s == "und") L("غير معروفة", "Unknown") else Locale(short(s)).getDisplayLanguage(Locale(Prefs.lang)).ifEmpty { s }
}

/** Where the intro, the recap and the credits are. */
class Segs(val intro: ClosedRange<Double>? = null, val recap: ClosedRange<Double>? = null, val outro: Double? = null) {
    companion object {
        /** From two open community databases. */
        suspend fun find(id: String, season: Int, n: Int): Segs = coroutineScope {
            if (!id.startsWith("tt")) return@coroutineScope Segs()
            val q = "imdb_id=$id&season=$season&episode=$n"
            val a = async { Net.get("https://api.introdb.app/segments?$q", 8.0) }; val b = async { Net.get("https://api.theintrodb.org/v2/media?$q", 8.0) }
            fun one(j: J?, k: String): J { val v = j?.get(k) ?: J(null); return if (v.v is JSONArray) v[0] else v }
            fun part(v: J): ClosedRange<Double>? { val s = v["start_ms"].d / 1000; val e = v["end_ms"].d / 1000; return if (v["end_ms"].exists && e - s > 4 && e - s < 400) s..e else null }
            fun start(v: J): Double? = (v["start_ms"].d / 1000).takeIf { it > 60 }
            val x = a.await(); val y = b.await()
            Segs(part(one(x, "intro")) ?: part(one(y, "intro")), part(one(x, "recap")) ?: part(one(y, "recap")), start(one(x, "outro")) ?: start(one(y, "credits")))
        }
    }
}
