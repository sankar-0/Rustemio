package io.github.sankar0.rustemio

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.security.SecureRandom
import kotlin.math.abs

/** Watching together, as src/party.rs does it: everybody plays their own source and the room keeps them on the same
 * second. The room has one state that everyone holds a copy of; whoever changes it last has the say. */
data class PartyMedia(val ty: String, val id: String, val video: String, val title: String) {
    fun same(o: PartyMedia?) = id == o?.id && video == o.video
    fun json() = json("ty" to ty, "id" to id, "video" to video, "title" to title)
    companion object { fun of(j: J) = if (j.exists) PartyMedia(j["ty"].s, j["id"].s, j["video"].s, j["title"].s) else null }
}
/** A direct link is never passed on, as it may belong to somebody's account: only the film's number and the file's name are. */
data class PartyShare(val hash: String, val file: Int?, val name: String, val res: Int) {
    constructor(s: Source) : this(s.info, if (s.torrent) Regex("file=(\\d+)").find(s.url)?.groupValues?.get(1)?.toIntOrNull() else null, s.file, s.res)
    fun json(): JSONObject = json("hash" to hash, "name" to name, "res" to res).also { if (file != null) it.put("file", file) }
    /** The same torrent, where no add-on of ours has it. */
    val made: Source? get() = Source.of(J(json("infoHash" to hash, "name" to if (res > 0) "${res}p" else "", "behaviorHints" to json("filename" to name)).also { if (file != null) it.put("fileIdx", file) }), L("الغرفة", "The room"))
    fun fits(s: Source) = if (hash.isEmpty()) name.isNotEmpty() && s.file == name else s.info == hash.lowercase() && (name.isEmpty() || s.file.isEmpty() || s.file == name)
    companion object { fun of(j: J) = if (j.exists) PartyShare(j["hash"].s, if (j["file"].exists) j["file"].i else null, j["name"].s, j["res"].i) else null }
}
class PartyState(var rev: Long = 0, var by: Long = 0, var media: PartyMedia? = null, var src: PartyShare? = null, var play: Boolean = true, var pos: Double = 0.0, var speed: Double = 1.0, var host: Long = 0, var lock: Boolean = false, var past: List<Long> = emptyList()) {
    fun beats(o: PartyState) = rev > o.rev || (rev == o.rev && by > o.by)
    fun json(at: Double): JSONObject = json("rev" to rev, "by" to by, "media" to media?.json(), "src" to src?.json(), "play" to play, "pos" to at, "speed" to speed, "host" to host, "lock" to lock, "past" to JSONArray(past))
    companion object { fun of(j: J) = PartyState(j["rev"].l, j["by"].l, PartyMedia.of(j["media"]), PartyShare.of(j["src"]), j["play"].b, j["pos"].d, j["speed"].d, j["host"].l, j["lock"].b, j["past"].a.map { it.l }) }
}
enum class Here(val key: String) { AWAY("Away"), BUSY("Busy"), WATCHING("Watching") }

object Party {
    class Member(val id: Long, val name: String, val avatar: Int, val url: String, val here: Here, val seen: Double)
    class Said(val by: Long, val name: String, val text: String, val at: Double, val no: Long)
    private class Mine(val no: Long, val text: String, val at: Double)
    class Room(val code: String, val me: Long) {
        var line: Line? = null; var seal: Seal? = null; var st = PartyState(); var anchor = now; var run = false; var here = Here.AWAY; var opener = false; var joining: Double? = null; var was = false; var owed = false; var lost = false; var idle: Double? = null
        var last: PartyMedia? = null; var members = listOf<Member>(); val seqs = HashMap<Long, Long>(); var seq = 0L; var sent = 0.0; val flying = ArrayDeque<Pair<Long, Double>>()
        var rtt = 0.0; var heard: Double? = null; val since = now; var pushed = 0.0; var sought = 0.0; var nudge = 1.0; var chat = listOf<Said>(); var unread = 0; internal val mine = ArrayList<Any>()
        val at: Double get() = st.pos + if (run) (now - anchor) * st.speed else 0.0
        fun set(t: Double) { st.pos = maxOf(0.0, t); anchor = now }
        val hostHere get() = st.host == me || members.any { it.id == st.host }
        fun may(id: Long) = !st.lock || id == st.host || !hostHere
        val waits: List<String> get() = members.filter { it.here == Here.BUSY && it.id !in st.past }.map { it.name } + if (here == Here.BUSY && me !in st.past) listOf("") else emptyList()
        /** Whose clock counts: the host's, or the first by number of those watching. */
        val leader: Long? get() { val on = members.filter { it.here == Here.WATCHING }.map { it.id } + if (here == Here.WATCHING) listOf(me) else emptyList(); return if (st.host in on) st.host else on.minOrNull() }
        /** Nobody has the title open: it is over at once for whoever closes it last, and after a while for the others. */
        fun over(open: Boolean): Boolean {
            if (st.media == null || open || joining != null || members.any { it.here != Here.AWAY }) { idle = null; return false }
            val s = idle ?: now; idle = s
            return may(me) && now - s > if (was) 1.5 else 20.0
        }
        fun clear() { st.media = null; st.src = null; st.play = true; st.past = emptyList(); opener = false; was = false; idle = null; owed = false; set(0.0) }
        val linked get() = heard?.let { now - it < 9 } ?: false
    }
    val now: Double get() = SystemClock.elapsedRealtime() / 1000.0
    private var rev by mutableIntStateOf(0)
    private var held: Room? = null
    /** Read by screens, which are drawn anew with every change in it. */
    val room: Room? get() { rev; return held }
    var note by mutableStateOf("")
    var player: PlayerModel? = null
    private var clock: Job? = null
    private var noted = 0.0
    private fun dirty() { rev++ }
    private fun say(s: String) { note = s; noted = now }
    private fun clean(s: String, n: Int) = s.filter { !it.isISOControl() }.take(n).trim()
    private val me: Long by lazy { Prefs.raw.getLong("partyId", 0).takeIf { it > 0 } ?: ((SecureRandom().nextLong() ushr 11) or 1).also { Prefs.raw.edit().putLong("partyId", it).apply() } }

    // ---------------------------------------------------------------- the room

    /** Opens a room, or enters one by its code. */
    fun start(code: String? = null) {
        leave()
        val r = Room(code ?: Seal.newCode(), me)
        if (code == null) {
            r.st.rev = 1; r.st.by = r.me; r.st.host = r.me
            // Whoever opens a room while watching brings the film along.
            val p = player; val m = media
            if (p != null && m != null) { r.st.media = m; r.st.pos = p.place; r.st.play = !p.paused || !p.shown; r.st.speed = p.speed; r.st.src = p.source?.let { PartyShare(it) }; r.opener = !p.shown }
        }
        r.last = media; held = r; dirty()
        Ui.launch {
            val s = withContext(Dispatchers.Default) { Seal(r.code) }
            if (held !== r) return@launch
            r.seal = s; r.line = Line(s) { if (held === r) got(it) }
        }
        clock = Ui.launch { while (isActive) { delay(100); tick() } }
    }
    fun leave() {
        val r = held ?: return
        send(true); r.line?.stop(); held = null; clock?.cancel(); clock = null
        player?.let { p ->
            if (r.nudge != 1.0) p.pace()
            // Nobody is waited for any more.
            if (p.shown && p.paused && r.st.play && !r.run) p.hold(false)
        }
        dirty()
    }
    fun wake() { held?.line?.wake() }
    private fun send(bye: Boolean = false) {
        val r = held ?: return
        r.seq = maxOf(r.seq + 1, System.currentTimeMillis()); r.sent = now
        r.mine.removeAll { now - (it as Mine).at > 40 }
        val said = JSONArray(); for (l in r.mine.takeLast(4)) said.put(JSONArray().put((l as Mine).no).put(l.text))
        val seal = r.seal ?: return
        val p = json("id" to r.me, "seq" to r.seq, "name" to clean(Prefs.shownName, 24), "avatar" to Prefs.face, "avatar_url" to Prefs.picture, "rtt" to r.rtt, "here" to r.here.key, "run" to r.run, "st" to r.st.json(r.at), "said" to said, "bye" to bye)
        r.line?.send(seal.close(p.toString().toByteArray()))
        r.flying.addLast(r.seq to r.sent); if (r.flying.size > 20) r.flying.removeFirst()
    }
    private fun changed() { val r = held ?: return; r.st.rev++; r.st.by = r.me; send(); dirty() }
    private val media: PartyMedia? get() = player?.play?.let { PartyMedia(it.item.type, it.item.id, it.video, it.item.name) }
    /** The room's own title is open here. */
    val on: Boolean get() = held?.st?.media?.same(media) ?: false
    /** Where [p] starts when the room is already watching it, and the source the others have. */
    fun from(p: Stage.Play): Double? { val r = held ?: return null; if (r.opener || r.st.media?.id != p.item.id || r.st.media?.video != p.video) return null; return if (r.at > 5) r.at - 1 else 0.0 }
    fun share(p: Stage.Play): PartyShare? = if (from(p) == null) null else held?.st?.src
    /** A change by the user, passed on to everyone. False when it may not be made. */
    fun change(f: (PartyState) -> Unit): Boolean {
        val r = held ?: return true
        if (!on) return true
        if (!r.may(r.me)) { say(L("التحكم عند صاحب الغرفة", "The host has the controls")); return false }
        if (r.opener) return true
        r.set(r.at); f(r.st); r.set(r.st.pos)
        changed(); return true
    }
    /** Pausing in a room: what counts is what the room does, as this member may only be waiting. */
    fun pause(): Boolean { val r = held ?: return false; if (!on || r.opener) return false; if (change { it.play = !it.play }) tick(); return true }
    fun goOn() {
        val r = held ?: return
        if (!r.may(r.me)) return say(L("التحكم عند صاحب الغرفة", "The host has the controls"))
        r.set(r.at); r.st.past = (r.st.past + r.members.filter { it.here == Here.BUSY }.map { it.id }).distinct(); changed()
    }
    fun lock() { val r = held ?: return; if (r.st.host != r.me) return; r.set(r.at); r.st.lock = !r.st.lock; changed() }
    fun write(s: String) {
        val t = clean(s, 300); val r = held ?: return; if (t.isEmpty()) return
        val no = maxOf(System.currentTimeMillis(), ((r.mine.lastOrNull() as Mine?)?.no ?: 0) + 1)
        r.mine.add(Mine(no, t, now)); r.chat = r.chat + Said(r.me, Prefs.shownName, t, now, no); send(); dirty()
    }
    fun read() { val r = held ?: return; if (r.unread > 0) { r.unread = 0; dirty() } }
    /** Opens the room's title here. */
    fun follow() {
        val r = held ?: return; val m = r.st.media ?: return; if (on) return
        r.joining = now; r.last = m; r.opener = false
        val play = Stage.Play(Item(m.id, m.ty, m.title), m.video, "")
        player?.change(play) ?: run { Stage.play = play }
    }

    private fun got(d: ByteArray?) {
        val r = held ?: return
        if (d == null) return send()
        val now = now; val p = J.of(String(d)); val id = p["id"].l; val seq = p["seq"].l
        val here = Here.entries.firstOrNull { it.key == p["here"].s }; if (id == 0L || here == null) return
        if (id == r.me) {
            // Our own, back from the relay: that tells how long the way is.
            val i = r.flying.indexOfFirst { it.first == seq }
            if (i >= 0) { val t = now - r.flying[i].second; repeat(i + 1) { r.flying.removeFirst() }; r.rtt = if (r.heard == null) t else r.rtt * 0.7 + t * 0.3; val first = !r.linked; r.heard = now; if (first) dirty() }
            return
        }
        // Everything comes twice, once from each relay.
        if (seq <= (r.seqs[id] ?: -1)) return
        r.seqs[id] = seq
        val name = clean(p["name"].s, 24).ifEmpty { L("ضيف", "Guest") }; val old = r.members.firstOrNull { it.id == id }
        try {
            if (p["bye"].b) { if (old != null) { r.members = r.members - old; say(L("$name طلع من الغرفة", "$name left the party")) }; return }
            val fresh = old == null; val m = Member(id, name, p["avatar"].i, p["avatar_url"].s.takeIf { Avatars.safe(it) } ?: "", here, now)
            if (old != null) r.members = r.members.map { if (it.id == id) m else it } else { if (r.members.size >= 30) return; r.members = r.members + m }
            for (l in p["said"].a.take(4)) {
                val t = clean(l[1].s, 300); val no = l[0].l
                if (t.isEmpty() || r.chat.any { it.by == id && it.no >= no }) continue
                r.chat = (r.chat + Said(id, name, t, now, no)).takeLast(200); r.unread++
            }
            // Where the sender is by now.
            val late = ((r.rtt + p["rtt"].d.coerceIn(0.0, 3.0)) / 2).coerceIn(0.0, 3.0)
            val st = PartyState.of(p["st"]); if (!st.pos.isFinite() || !st.speed.isFinite() || !p["st"].exists) return
            val run = p["run"].b; st.speed = st.speed.coerceIn(0.25, 3.0)
            val pos = maxOf(0.0, st.pos) + if (run) late * st.speed else 0.0
            if (st.beats(r.st)) {
                if (r.st.lock && st.by != r.st.host && r.hostHere) { if (fresh) send(); return }
                val o = r.st; val was = r.at
                r.st = st; r.set(pos); r.opener = false
                val sm = st.media; val other = sm != null && !(o.media?.same(sm) ?: false)
                val n = r.members.firstOrNull { it.id == st.by }?.name
                if (o.rev > 0 && sm != null && n != null) {
                    if (other) say(L("$n شغّل ${sm.title}", "$n started ${sm.title}"))
                    else if (o.play != st.play) say(if (st.play) L("$n كمّل", "$n resumed") else L("$n وقّف", "$n paused"))
                    else if (abs(pos - was) > 3 && o.speed == st.speed && o.past == st.past && o.lock == st.lock) say(L("$n انتقل إلى ${time(pos)}", "$n jumped to ${time(pos)}"))
                }
                if (other || sm == null) { r.owed = other; r.was = false; r.idle = null; r.lost = !other && r.last != null && r.last == o.media }
            } else if (st.rev == r.st.rev && st.by == r.st.by && here == Here.WATCHING && r.leader == id && run == r.run && abs(pos - r.at) > 0.05) r.set(pos)
            // A room keeps what was last watched in it: somebody who comes in later is only taken along when it is still on.
            if (here != Here.AWAY && r.owed) { r.owed = false; follow() }
            if (fresh) { if (now - r.since > 3) say(L("$name دخل الغرفة", "$name joined the party")); send() }
        } finally { dirty() }
    }

    private fun tick() {
        val r = held ?: return; val now = now
        if (note.isNotEmpty() && now - noted > 4) note = ""
        if (r.members.any { now - it.seen > 12 }) { r.members = r.members.filter { now - it.seen <= 12 }; dirty() }
        val cur = media; val on = on; val p = player; val failed = p != null && p.error.isNotEmpty()
        if (on) r.was = true
        // Something else was opened here: the room goes along.
        if (cur != null && (!cur.same(r.last) || (r.lost && !failed && r.may(r.me)))) {
            r.last = cur; r.lost = false
            if (!on && r.joining == null) {
                if (r.may(r.me)) { r.st.media = cur; r.st.play = true; r.opener = true; r.st.past = emptyList(); r.st.src = null; r.set(0.0); r.here = Here.BUSY; changed() }
                else say(L("صاحب الغرفة هو اللي يختار، وأنت تتابع هذا لحالك", "The host chooses; you are watching this on your own"))
                return
            }
        }
        if (cur == null) r.last = null
        if (r.over(on)) { r.clear(); changed(); return }
        if (on || (r.joining?.let { now - it > 60 } ?: false)) r.joining = null
        val here = if (p != null && on) (if (failed) Here.AWAY else if (!p.shown || p.waiting) Here.BUSY else Here.WATCHING) else if (r.joining != null) Here.BUSY else Here.AWAY
        val moved = here != r.here; r.here = here
        if (on && r.opener) { val s = p?.source?.let { PartyShare(it) }; if (s != null && r.st.src != s) { r.st.src = s; changed() } }
        if (on && r.opener && here == Here.WATCHING && p != null) {
            // Found its place; from here on the room has a time.
            r.opener = false; r.st.speed = p.speed; r.set(p.place); changed()
        } else if (moved) { send(); dirty() }
        val run = r.st.play && r.st.media != null && r.waits.isEmpty() && !r.opener
        if (run != r.run) { r.set(r.at); r.run = run; dirty() }
        if (now - r.sent > if (r.st.media != null) 2 else 4) send()
        if (on) keep(r)
    }
    /** Keeps the player here on the room's second. */
    private fun keep(r: Room) {
        val p = player ?: return; if (r.opener || !p.shown) return
        val now = now
        if (p.speed != r.st.speed) { p.speed = r.st.speed; r.nudge = 0.0 }
        if (p.paused == r.run) { if (now - r.pushed > 0.4) { r.pushed = now; p.hold(!r.run) }; return }
        if (r.here != Here.WATCHING) return
        val t = r.at; val d = p.place - t
        if (abs(d) > if (r.run) 1.3 else 0.4) { if (now - r.sought > 1.5 && (p.all <= 0 || t < p.all - 3)) { r.sought = now; p.leap(t + if (r.run) 0.2 else 0.0) }; return }
        if (!r.run) return
        // The one who sets the time just plays; the others go a little faster or slower.
        var want = 1.0
        if (r.leader == r.me) { if (abs(d) > 0.03) r.set(p.place) } else if (!(abs(d) < 0.04 || (r.nudge == 1.0 && abs(d) < 0.12))) want = 1 - (d * 0.3).coerceIn(-0.12, 0.12)
        if (abs(want - r.nudge) > 0.01 || (want == 1.0 && r.nudge != 1.0)) { r.nudge = want; p.pace(want) }
    }
}
fun time(t: Double): String { val s = maxOf(0.0, t).toInt(); return if (s >= 3600) String.format(java.util.Locale.ROOT, "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) else String.format(java.util.Locale.ROOT, "%d:%02d", s / 60, s % 60) }
