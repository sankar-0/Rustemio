package io.github.sankar0.rustemio

import android.app.ActivityManager
import android.content.Context
import android.view.SurfaceView
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.text.Cue as Seen
import androidx.media3.common.text.CueGroup
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.extractor.DefaultExtractorsFactory
import io.github.anilbeesetti.nextlib.media3ext.ffdecoder.FfmpegSubtitleExtractorsFactory
import io.github.anilbeesetti.nextlib.media3ext.ffdecoder.NextRenderersFactory
import io.github.anilbeesetti.nextlib.media3ext.renderer.subtitleDelayMilliseconds
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.util.concurrent.TimeUnit
import kotlin.math.abs

/** What is asked to be played. The player covers everything else. */
object Stage {
    class Play(val item: Item, val video: String, val label: String, val episodes: List<Episode> = emptyList(), val source: Source? = null) { val id = next++; companion object { private var next = 1 } }
    private var now by mutableStateOf<Play?>(null)
    var play: Play? get() = now; set(v) { now = v; if (v == null) Nav.relight() }
}
/** A line of a subtitle, and when it is said. */
data class Cue(val at: Double, val end: Double, val text: String) {
    companion object {
        fun list(j: J?) = j?.a?.map { Cue(it[0].d, it[1].d, it[2].s) } ?: emptyList()
        private val notes = Regex("\\[[^\\]]*\\]|\\([^)]*\\)|♪[^♪\\n]*♪?")
        /** Without what is there for those who cannot hear: [music], (sighs). */
        fun spoken(s: String) = s.replace(notes, "").split("\n").map { it.trim() }.filter { l -> l.any { it.isLetterOrDigit() } }.joinToString("\n")
        private val marks = Regex("\\p{Mn}+")
        /** Letters that people write in more than one way are one. */
        fun plain(s: String): String {
            val t = java.text.Normalizer.normalize(s.lowercase(java.util.Locale.ROOT), java.text.Normalizer.Form.NFD).replace(marks, "")
            return buildString { for (c in t) when (c) { 'ى' -> append('ي'); 'ة' -> append('ه'); 'ـ' -> {}; else -> append(c) } }
        }
    }
}
class Track(val id: String, val sub: Boolean, val title: String, val lang: String, val on: Boolean, val codec: String, val forced: Boolean, val src: Int, val group: Tracks.Group, val at: Int) {
    /** Pictures of text, which only the video engine can show. */
    val drawn get() = codec in listOf(MimeTypes.APPLICATION_PGS, MimeTypes.APPLICATION_VOBSUB, MimeTypes.APPLICATION_DVBSUBS)
    val label get() = if (lang.isEmpty()) title.ifEmpty { "#$id" } else if (title.isEmpty()) Lang.name(lang) else "${Lang.name(lang)} · $title"
}

class PlayerModel(first: Stage.Play) : Player.Listener {
    var play by mutableStateOf(first); private set
    var at by mutableDoubleStateOf(0.0); private set
    var all by mutableDoubleStateOf(0.0); private set
    var ahead by mutableDoubleStateOf(0.0); private set
    var paused by mutableStateOf(false); private set
    var waiting by mutableStateOf(true); private set
    var shown by mutableStateOf(false); private set
    var error by mutableStateOf(""); private set
    var tracks by mutableStateOf(listOf<Track>()); private set
    var subs by mutableStateOf(listOf<Subtitle>()); private set
    var sub by mutableStateOf(""); private set
    var delay by mutableDoubleStateOf(0.0); private set
    var speed by mutableDoubleStateOf(1.0)
    var source by mutableStateOf<Source?>(null); private set
    /** Width to height of the picture. */
    var shape by mutableFloatStateOf(16f / 9); private set
    /** Lines of an add-on's file, or those that the translation has so far. */
    var lines by mutableStateOf(listOf<Cue>()); private set
    /** What the subtitle inside the film says now, its pictures, and what it has said. */
    private var raw by mutableStateOf("")
    var pictures by mutableStateOf(listOf<Seen>()); private set
    private val seen = ArrayList<Cue>()
    /** A file that stands in for the lines inside the film, while they are being laid on it. */
    private var stand by mutableStateOf<Pair<Subtitle, List<Cue>>?>(null)
    var fitted by mutableStateOf(false); private set
    var syncing by mutableStateOf(false); private set
    /** How the translation is coming along; empty when there is nothing to say. */
    var aiNote by mutableStateOf(""); private set
    /** How a torrent is coming along, while there is nothing to see. */
    var note by mutableStateOf(""); private set
    private sealed interface Want { object Any : Want; object Off : Want; object Ai : Want; object Inside : Want; class File(val s: Subtitle) : Want }
    private var want: Want = Want.Any
    private var work: Job? = null; private var job = 0L
    private var subsDone = false
    /** Where the engine can read the film by itself. */
    private var film: String? = null
    private var segs by mutableStateOf(Segs()); private val leapt = HashSet<Double>()
    private var marking: Job? = null; private var opening: Job? = null; private var choosing: Job? = null; private var guardian: Job? = null; private var fetching: Job? = null
    private val ticking: Job
    private var resumed = 0
    private var found = Found()
    private val tried = HashSet<String>()
    /** A source that the user has picked is never changed for another. */
    private var own = false
    private var saved = 0L
    private var hls = false
    private val client = Net.plain.newBuilder().readTimeout(25, TimeUnit.SECONDS).build()
    /** People who share are slower to answer than a server is. */
    private val patient = client.newBuilder().readTimeout(120, TimeUnit.SECONDS).build()
    val exo: ExoPlayer

    init {
        val mb = (app.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager).largeMemoryClass
        val load = DefaultLoadControl.Builder().setBufferDurationsMs(20_000, 180_000, 700, 1_800).setTargetBufferBytes((mb / 3).coerceIn(40, 160) shl 20).setPrioritizeTimeOverSizeThresholds(false).build()
        exo = ExoPlayer.Builder(app, NextRenderersFactory(app).setExtensionRendererMode(DefaultRenderersFactory.EXTENSION_RENDERER_MODE_ON).setEnableDecoderFallback(true)).setLoadControl(load)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(), true).setHandleAudioBecomingNoisy(true).build()
        exo.addListener(this)
        Party.player = this
        ticking = Ui.launch { while (isActive) { beat(); delay(250) } }
        open()
    }
    private fun open() {
        resumed = 0; error = ""; shown = false; waiting = true; at = 0.0; all = 0.0; ahead = 0.0; tried.clear(); found = Found(); subs = emptyList(); sub = ""
        want = Want.Any; segs = Segs(); marking?.cancel(); choosing?.cancel(); own = play.source != null
        val p = play
        marking = Ui.launch {
            val v = p.video.split(":")
            if (Prefs.skip && p.item.type == "series" && v.size == 3) Segs.find(v[0], v[1].toIntOrNull() ?: return@launch, v[2].toIntOrNull() ?: return@launch).let { segs = it }
        }
        // Opened from a room there is only a number: the rest comes from the add-ons.
        if ((p.item.type == "series" && p.episodes.isEmpty()) || p.item.poster.isEmpty()) Ui.launch {
            val d = DetailModel(p.item); d.load()
            if (play === p) play = Stage.Play(d.item.copy(name = p.item.name), p.video, d.episodes.firstOrNull { it.id == p.video }?.label ?: p.label, d.episodes, p.source)
        }
        p.source?.let { start(it) }
        choosing = Ui.launch {
            // The wanted quality starts the moment it is found; anything else waits a little for it.
            val begun = Party.now; val best = Prefs.wanted(p.item.type, p.item.drawn)
            Sources.find(p.item.type, p.video, p.item.drawn).collect { f ->
                found = f
                if (own || tried.isNotEmpty()) return@collect
                // In a room the same file as the others have comes first.
                val s = Party.share(p)
                if (s != null && (s.hash.isNotEmpty() || s.name.isNotEmpty())) {
                    val b = f.list.firstOrNull { s.fits(it) }; if (b != null) return@collect start(b)
                    if (Party.now - begun < 5) return@collect
                }
                if (Prefs.sameSource && Party.room == null) Same.pick(f.list, p.item.id, best)?.let { return@collect start(it) }
                f.list.firstOrNull()?.let { if (it.score >= 100 || Party.now - begun > 2.5) start(it) }
            }
            if (!own && tried.isEmpty()) { val s = Party.share(p); val b = s?.let { x -> found.list.firstOrNull { x.fits(it) } ?: x.made } ?: found.list.firstOrNull(); if (b != null) start(b) else fail(Sources.none(found.torrents)) }
        }
    }
    fun choose(s: Source) { keep(); val t = at; own = true; start(s, if (t > 5) t else null) }
    private fun start(s: Source, from: Double? = null) {
        source = s; tried.add(s.url); error = ""; shown = false; waiting = true; saved = System.currentTimeMillis(); hls = false
        val place = from ?: Party.from(play) ?: Store.place(play.item.id, play.video)
        work?.cancel(); stopAI(); lines = emptyList(); raw = ""; pictures = emptyList(); seen.clear(); stand = null; fitted = false; syncing = false; sub = ""; subs = emptyList(); subsDone = false; leapt.clear(); tracks = emptyList()
        film = if (s.torrent || s.headers.isNotEmpty()) null else s.url
        set(0.0)
        if (want == Want.Off) sub = "no"
        val lang = listOf(Lang.short(Prefs.subLang)); val voice = if (Prefs.audioLang.isEmpty()) emptyList() else listOf(Lang.short(Prefs.audioLang))
        exo.trackSelectionParameters = exo.trackSelectionParameters.buildUpon().clearOverrides().setPreferredTextLanguages(*lang.toTypedArray()).setPreferredAudioLanguages(*voice.toTypedArray())
            .setTrackTypeDisabled(C.TRACK_TYPE_AUDIO, false).setTrackTypeDisabled(C.TRACK_TYPE_TEXT, want == Want.Off || !Prefs.subs).build()
        opening?.cancel(); note = ""
        if (s.torrent) {
            exo.stop(); exo.clearMediaItems()
            opening = Ui.launch {
                launch { while (isActive) { val w = Engine.words(s); note = if (shown && !waiting) "" else w; delay(1000) } }
                try { val r = Engine.open(s, this@PlayerModel); film = r.url; load(r.url, emptyMap(), place, true) } catch (e: Engine.Trouble) { next(e.message ?: "") }
            }
        } else { Engine.take(this); load(s.url, s.headers, place, false) }
        guardian?.cancel()
        guardian = Ui.launch { delay(if (s.torrent) 45_000 else 20_000); if (!shown && !own) next(L("المصدر ما يرد", "The source does not answer")) }
        fetching?.cancel()
        fetching = Ui.launch { subs = Subtitles.find(play.item.type, play.video, s); subsDone = true; pickSub() }
    }
    private fun load(url: String, headers: Map<String, String>, place: Double, torrent: Boolean) {
        val net = OkHttpDataSource.Factory(if (torrent) patient else client).setUserAgent(Net.AGENT).setDefaultRequestProperties(headers)
        val kinds = DefaultExtractorsFactory()
        val make = (if (Prefs.ass) DefaultMediaSourceFactory(app, FfmpegSubtitleExtractorsFactory(kinds)) else DefaultMediaSourceFactory(app, kinds)).setDataSourceFactory(DefaultDataSource.Factory(app, net))
        val m = MediaItem.Builder().setUri(url).apply { if (hls) setMimeType(MimeTypes.APPLICATION_M3U8) }.build()
        exo.setMediaSource(make.createMediaSource(m), if (place > 5) (place * 1000).toLong() else C.TIME_UNSET)
        exo.playbackParameters = PlaybackParameters(speed.toFloat()); exo.prepare(); exo.play()
    }
    private fun next(why: String) { val s = if (!own && tried.size < 6) found.list.firstOrNull { it.url !in tried } else null; if (s != null) start(s) else fail(why) }
    private fun fail(s: String) { guardian?.cancel(); opening?.cancel(); note = ""; exo.stop(); error = s; waiting = false }

    // ---------------------------------------------------------------- what the player says

    override fun onPlaybackStateChanged(s: Int) {
        if (error.isNotEmpty() || exo.mediaItemCount == 0) return
        if (s == Player.STATE_READY) {
            if (!shown) { shown = true; guardian?.cancel(); source?.let { Same.keep(it, play.item.id, Prefs.wanted(play.item.type, play.item.drawn)) }; pickSub() }
            waiting = false; beat()
        } else if (s == Player.STATE_BUFFERING) waiting = true
        else if (s == Player.STATE_ENDED) {
            beat()
            // Broken off long before its end is not the end: it goes on from there.
            val src = source
            if (src != null && shown && all > 0 && at < all - maxOf(60.0, all * 0.1) && resumed < 5) { resumed++; start(src, maxOf(6.0, at)); return }
            keep(all)
            val e = following; if (e != null && Prefs.nextEpisode) go(e) else Stage.play = null
        }
    }
    override fun onPlayWhenReadyChanged(on: Boolean, reason: Int) { paused = !on }
    override fun onVideoSizeChanged(v: VideoSize) { if (v.width > 0 && v.height > 0) shape = v.width * v.pixelWidthHeightRatio / v.height }
    override fun onPlayerError(e: PlaybackException) {
        val s = source
        // An address may not say that it is a list of pieces.
        if (!hls && s != null && !s.torrent && e.errorCode == PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED) { hls = true; return load(s.url, s.headers, Store.place(play.item.id, play.video), false) }
        if (shown && s != null && resumed < 5 && e.errorCode in 2000..2999) { resumed++; start(s, maxOf(6.0, at)); return }
        next(L("المصدر ما اشتغل", "The source did not play") + " (${e.errorCodeName.removePrefix("ERROR_CODE_").lowercase().replace('_', ' ')})")
    }
    override fun onTracksChanged(t: Tracks) {
        tracks = t.groups.flatMapIndexed { g, group -> if (group.type != C.TRACK_TYPE_AUDIO && group.type != C.TRACK_TYPE_TEXT) emptyList() else (0 until group.length).map { n ->
            val f: Format = group.getTrackFormat(n)
            Track("$g.$n", group.type == C.TRACK_TYPE_TEXT, f.label ?: "", f.language?.takeIf { it != "und" } ?: "", group.isTrackSelected(n), if (f.sampleMimeType == MimeTypes.APPLICATION_MEDIA3_CUES) f.codecs ?: "" else f.sampleMimeType ?: "", f.selectionFlags and C.SELECTION_FLAG_FORCED != 0, f.id?.toIntOrNull() ?: -1, group, n)
        } }
        if (!t.isEmpty) pickSub()
    }
    override fun onCues(c: CueGroup) {
        pictures = c.cues.filter { it.bitmap != null }
        raw = c.cues.mapNotNull { it.text?.toString()?.trim() }.filter { it.isNotEmpty() }.distinct().joinToString("\n")
        if (raw.isNotEmpty() && seen.lastOrNull()?.text != raw) { val t = place - delay - Prefs.subShift; seen.add(Cue(t, t + 3, raw)); if (seen.size > 400) seen.subList(0, 100).clear() }
    }
    private fun beat() {
        if (exo.mediaItemCount == 0 || !shown) return
        at = place; exo.duration.let { if (it != C.TIME_UNSET && it > 0) all = it / 1000.0 }; ahead = exo.bufferedPosition / 1000.0
        val s = skip; if (s != null && Prefs.autoSkip && Party.room == null && leapt.add(s.second)) seek(s.second)
        if (System.currentTimeMillis() - saved > 30_000) keep()
    }

    // ---------------------------------------------------------------- subtitles

    private fun inside(t: Track?) { exo.trackSelectionParameters = exo.trackSelectionParameters.buildUpon().clearOverridesOfType(C.TRACK_TYPE_TEXT).setTrackTypeDisabled(C.TRACK_TYPE_TEXT, t == null).apply { if (t != null) setOverrideForType(TrackSelectionOverride(t.group.mediaTrackGroup, t.at)) }.build() }
    /** The wanted language: inside the film first, from the add-ons where it is not, and else translated. */
    private fun pickSub() {
        if (sub.isNotEmpty() || tracks.isEmpty()) return
        // What the user picked holds when the source changes.
        when (val w = want) { is Want.File -> return use(w.s); Want.Ai -> { if (canAI || subsDone) useAI(); return }; Want.Off -> return; else -> {} }
        if (!Prefs.subs) return
        val arabic = Prefs.ai && Lang.short(Prefs.subLang) == "ar"
        if (arabic && Prefs.aiWhen == "always" && (canAI || !subsDone)) { if (canAI) useAI(); return }
        if (tracks.any { it.sub && Lang.same(it.lang, Prefs.subLang) && !it.forced }) return
        val s = subs.firstOrNull { Lang.same(it.lang, Prefs.subLang) }
        if (s != null) use(s) else if (arabic && subsDone && Prefs.aiWhen == "none" && canAI) useAI()
    }
    private fun renew(w: Want, name: String) { work?.cancel(); stopAI(); want = w; sub = name; lines = emptyList(); raw = ""; pictures = emptyList(); stand = null; fitted = false; syncing = false; seen.clear() }
    /** An add-on's file: read by us, so that it can be moved, searched and dressed. */
    fun use(s: Subtitle) {
        renew(Want.File(s), s.id); inside(null)
        work = Ui.launch {
            syncing = true
            lines = Cue.list(Engine.ask("cues", json("sub" to s.url), 50.0)?.get("cues")); syncing = false
            if (lines.isNotEmpty()) fit(s)
        }
    }
    /** Any subtitle inside the film is said at the right moments; the add-on's is laid on its times. */
    private suspend fun fit(s: Subtitle) {
        if (!Prefs.autoSync) return
        for (n in 0 until 240) { if (shown && at > 1 && film != null) break; delay(500) }
        val f = film ?: return; if (tracks.none { it.sub }) return
        val j = Engine.ask("sync", json("film" to f, "sub" to s.url), 90.0) ?: return
        // Whoever has moved it by hand meanwhile keeps what they set.
        if (sub != s.id || delay != 0.0 || !j["cues"].exists) return
        lines = Cue.list(j["cues"]); fitted = true
    }
    private val english: Track? get() = tracks.filter { it.sub && !it.drawn && Lang.same(it.lang, "eng") }.minByOrNull { t -> val n = t.title.lowercase(); if (t.forced || listOf("forced", "sign", "song").any { it in n }) 2 else if ("sdh" in n) 1 else 0 }
    val canAI: Boolean get() = (english != null && film != null) || subs.any { Lang.same(it.lang, "eng") }
    fun useAI() {
        renew(Want.Ai, "ai"); inside(null)
        aiNote = L("الترجمة تتجهز…", "Translating…")
        work = Ui.launch {
            // Both the film's own lines and a file from the add-ons, for when those cannot be read.
            for (n in 0 until 60) { if (canAI && (subsDone || (english != null && film != null))) break; delay(300) }
            val ask: JSONObject = json("title" to play.item.name, "t" to place, "key" to (Vault.read("gemini") ?: ""), "sub" to (subs.firstOrNull { Lang.same(it.lang, "eng") }?.url ?: ""), "film" to (film ?: ""))
            english?.let { e -> ask.put("nth", tracks.filter { it.sub }.indexOfFirst { it.id == e.id }).put("src", e.src) }
            val n = Engine.ask("ai", ask)?.get("job")?.l ?: 0
            if (n <= 0) { aiNote = L("الترجمة ما اشتغلت", "The translation did not start"); return@launch }
            job = n; var bad = false
            while (isActive) {
                val j = Engine.ask("ai-at", json("job" to n, "t" to place - delay - Prefs.subShift, "loaded" to ahead), 10.0)
                if (j != null) {
                    if (j["over"].b) return@launch
                    val l = Cue.list(j["cues"]); if (l != lines) lines = l
                    bad = bad || j["badKey"].b
                    aiNote = if (j["from"].s == "none") L("ما لقينا ترجمة إنجليزية نترجم منها", "There is no English subtitle to translate") else if (j["fails"].i > 2) L("خدمة الترجمة ما ترد الآن، نحاول…", "The translation service does not answer, trying…")
                        else if (bad) L("مفتاح Gemini غير صحيح، نستخدم الترجمة العادية", "The Gemini key is wrong; using the plain translation") else if (l.isEmpty() && at < 1) L("الترجمة تتجهز…", "Translating…") else ""
                }
                delay(900)
            }
        }
    }
    private fun stopAI() { aiNote = ""; val n = job; job = 0; if (n > 0) Ui.launch { Engine.ask("ai-stop", json("job" to n), 5.0) } }
    /** What is to be read on the screen at this moment. */
    fun words(): String {
        if (!shown) return ""
        val t = place - delay - Prefs.subShift
        val s = if (lines.isEmpty()) (if (sub == "own" || sub.isEmpty()) raw else "") else lines.filter { it.at <= t && t < it.end }.joinToString("\n") { it.text }
        return if (Prefs.quietNotes) Cue.spoken(s) else s
    }
    /** Lines to pick from. Those inside the film are only known once they have passed, so a file in the same language stands in. */
    val syncLines: List<Cue> get() = lines.ifEmpty { stand?.second ?: seen.toList() }
    fun readLines() {
        if (lines.isNotEmpty() || stand != null || syncing) return
        val t = tracks.firstOrNull { it.sub && it.on } ?: return
        syncing = true
        Ui.launch { try { for (f in subs.filter { Lang.same(it.lang, t.lang) }.take(3)) { val l = Cue.list(Engine.ask("cues", json("sub" to f.url), 50.0)?.get("cues")); if (l.isNotEmpty()) { if (lines.isEmpty()) stand = f to l; break } } } finally { syncing = false } }
    }
    /** "This line was said at that moment." */
    fun lay(c: Cue, on: Double) {
        val s = stand
        if (lines.isEmpty() && s != null) { renew(Want.File(s.first), s.first.id); inside(null); lines = s.second }
        set(on - c.at - Prefs.subShift)
    }
    fun use(t: Track?) { renew(if (t == null) Want.Off else Want.Inside, if (t == null) "no" else "own"); inside(t) }
    fun hear(t: Track) { exo.trackSelectionParameters = exo.trackSelectionParameters.buildUpon().setOverrideForType(TrackSelectionOverride(t.group.mediaTrackGroup, t.at)).build() }
    fun shift(d: Double) = set(delay + d)
    fun set(d: Double) { delay = Math.round(d * 100) / 100.0; exo.subtitleDelayMilliseconds = ((delay + Prefs.subShift) * 1000).toLong() }

    // ---------------------------------------------------------------- the film

    /** The button of this moment: what it says, and where it leads. */
    val skip: Pair<String, Double>? get() {
        if (!shown || !Prefs.skip) return null
        segs.recap?.let { if (at in it && it.endInclusive - at > 1.5) return L("تخطَّ الملخص", "Skip recap") to it.endInclusive }
        segs.intro?.let { if (at in it && it.endInclusive - at > 1.5) return L("تخطَّ المقدمة", "Skip intro") to it.endInclusive }
        return null
    }
    /** The credits are running and there is an episode after this one. */
    val ending: Boolean get() = Prefs.skip && shown && all > 300 && following != null && at >= minOf(segs.outro ?: Double.MAX_VALUE, all - 35)
    /** Sets the speed that is wished for, a little off it where a room asks for that. */
    fun pace(nudge: Double = 1.0) { exo.playbackParameters = PlaybackParameters((speed * nudge).toFloat()) }
    fun run(v: Double) { if (Party.change { it.speed = v }) { speed = v; pace() } }
    fun hold(on: Boolean) { exo.playWhenReady = !on }
    fun toggle() { if (!Party.pause()) hold(!paused) }
    fun seek(t: Double) { if (Party.change { it.pos = t }) leap(t) }
    fun jump(d: Double) { if (shown) seek((place + d).coerceIn(0.0, maxOf(0.0, all - 1))) }
    /** Without telling the room. */
    fun leap(t: Double) { at = t; waiting = true; exo.seekTo((t * 1000).toLong()); if (exo.playbackState == Player.STATE_READY) waiting = false }
    val place: Double get() = if (shown) exo.currentPosition / 1000.0 else at
    val following: Episode? get() { val k = play.episodes.indexOfFirst { it.id == play.video }; val e = if (k < 0) null else play.episodes.getOrNull(k + 1); return if (e == null || e.season == 0 || e.soon) null else e }
    fun go(e: Episode) = change(Stage.Play(play.item, e.id, e.label, play.episodes))
    fun change(p: Stage.Play) { keep(); exo.stop(); exo.clearMediaItems(); opening?.cancel(); note = ""; source = null; play = p; open() }
    fun keep(t: Double = at) { saved = System.currentTimeMillis(); if (shown) Store.watched(play.item, play.video, t, all, following?.id) }
    fun show(v: SurfaceView) = exo.setVideoSurfaceView(v)
    fun close() {
        keep(); work?.cancel(); stopAI(); if (Party.player === this) Party.player = null
        listOf(marking, choosing, guardian, fetching, opening, ticking).forEach { it?.cancel() }
        exo.removeListener(this); exo.release(); Engine.close(this)
    }
}
