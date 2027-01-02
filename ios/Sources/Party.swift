import SwiftUI

/// Watching together, as src/party.rs does it: everybody plays their own source and the room keeps them on the same
/// second. The room has one state that everyone holds a copy of; whoever changes it last has the say.
struct PartyMedia: Codable, Equatable { var ty = "", id = "", video = "", title = ""; func same(_ o: PartyMedia?) -> Bool { id == o?.id && video == o?.video } }
/// A direct link is never passed on, as it may belong to somebody's account: only the film's number and the file's name are.
struct PartyShare: Codable, Equatable {
    var hash = "", file: Int?, name = "", res = 0
    init(_ s: Source) { hash = Self.hash(in: s); name = s.file; if s.torrent { file = s.url.range(of: "file=[0-9]+", options: .regularExpression).flatMap { Int(s.url[$0].dropFirst(5)) } }; res = s.res }
    static func hash(in s: Source) -> String { s.url.range(of: "(?<![0-9a-fA-F])[0-9a-fA-F]{40}(?![0-9a-fA-F])", options: .regularExpression).map { s.url[$0].lowercased() } ?? "" }
    /// The same torrent, where no add-on of ours has it.
    var made: Source? { var j: [String: Any] = ["infoHash": hash, "name": res > 0 ? "\(res)p" : "", "behaviorHints": ["filename": name]]; if let file { j["fileIdx"] = file }; return Source(J(j), addon: L("الغرفة", "The room")) }
    func fits(_ s: Source) -> Bool { hash.isEmpty ? !name.isEmpty && s.file == name : Self.hash(in: s) == hash.lowercased() && (name.isEmpty || s.file.isEmpty || s.file == name) }
}
struct PartyState: Codable {
    var rev: UInt64 = 0, by: UInt64 = 0
    var media: PartyMedia?, src: PartyShare?
    var play = true, pos = 0.0, speed = 1.0
    var host: UInt64 = 0, lock = false, past: [UInt64] = []
    func beats(_ o: PartyState) -> Bool { (rev, by) > (o.rev, o.by) }
}
enum PartyHere: String, Codable { case away = "Away", busy = "Busy", watching = "Watching" }
private struct Packet: Codable {
    struct Line: Codable {
        var no: UInt64, text: String
        init(no: UInt64, text: String) { self.no = no; self.text = text }
        init(from d: Decoder) throws { var c = try d.unkeyedContainer(); no = try c.decode(UInt64.self); text = try c.decode(String.self) }
        func encode(to e: Encoder) throws { var c = e.unkeyedContainer(); try c.encode(no); try c.encode(text) }
    }
    var id: UInt64, seq: UInt64, name: String, avatar: Int?, avatar_url: String?, rtt: Double, here: PartyHere, run: Bool, st: PartyState, said: [Line], bye: Bool
}

@MainActor final class Party: ObservableObject {
    static let shared = Party()
    struct Member: Identifiable { let id: UInt64; var name: String, avatar: Int, url: String, here: PartyHere, seen: Double }
    struct Said: Identifiable { let id = UUID(); let by: UInt64, name: String, text: String, at: Double, no: UInt64 }
    final class Room {
        let code: String, me: UInt64
        var line: Line?, seal: Seal?, st = PartyState(), anchor = 0.0, run = false, here = PartyHere.away, opener = false, joining: Double?, was = false, owed = false, lost = false, idle: Double?
        var last: PartyMedia?, members: [Member] = [], seqs: [UInt64: UInt64] = [:], seq: UInt64 = 0, sent = 0.0, flying: [(UInt64, Double)] = []
        var rtt = 0.0, heard: Double?, since = Party.now, pushed = 0.0, sought = 0.0, nudge = 1.0, chat: [Said] = [], unread = 0, mine: [(UInt64, String, Double)] = []
        init(_ c: String, _ m: UInt64) { code = c; me = m; anchor = Party.now }
        var at: Double { st.pos + (run ? (Party.now - anchor) * st.speed : 0) }
        func set(at t: Double) { st.pos = max(0, t); anchor = Party.now }
        var hostHere: Bool { st.host == me || members.contains { $0.id == st.host } }
        func may(_ id: UInt64) -> Bool { !st.lock || id == st.host || !hostHere }
        var waits: [String] { members.filter { $0.here == .busy && !st.past.contains($0.id) }.map(\.name) + (here == .busy && !st.past.contains(me) ? [""] : []) }
        /// Whose clock counts: the host's, or the first by number of those watching.
        var leader: UInt64? {
            let on = members.filter { $0.here == .watching }.map(\.id) + (here == .watching ? [me] : [])
            return on.contains(st.host) ? st.host : on.min()
        }
        /// Nobody has the title open: it is over at once for whoever closes it last, and after a while for the others.
        func over(_ open: Bool) -> Bool {
            guard st.media != nil, !open, joining == nil, members.allSatisfy({ $0.here == .away }) else { idle = nil; return false }
            let since = idle ?? Party.now; idle = since
            return may(me) && Party.now - since > (was ? 1.5 : 20)
        }
        func clear() { st.media = nil; st.src = nil; st.play = true; st.past = []; opener = false; was = false; idle = nil; owed = false; set(at: 0) }
        var linked: Bool { heard.map { Party.now - $0 < 9 } ?? false }
    }
    nonisolated static var now: Double { ProcessInfo.processInfo.systemUptime }
    private(set) var room: Room?
    @Published var note = ""
    weak var player: PlayerModel?
    private var clock: Timer?
    private var noted = 0.0

    private func dirty() { objectWillChange.send() }
    private func say(_ s: String) { note = s; noted = Self.now }
    private static func clean(_ s: String, _ n: Int) -> String { String(s.unicodeScalars.filter { !CharacterSet.controlCharacters.contains($0) }.map(Character.init).prefix(n)).trimmingCharacters(in: .whitespaces) }
    private var me: UInt64 {
        let d = UserDefaults.standard
        if let v = d.string(forKey: "partyId").flatMap(UInt64.init), v > 0 { return v }
        let v = UInt64.random(in: 0...UInt64.max) >> 11 | 1
        d.set("\(v)", forKey: "partyId"); return v
    }

    // ---------------------------------------------------------------- the room

    /// Opens a room, or enters one by its code.
    func start(_ code: String? = nil) {
        leave()
        let r = Room(code ?? Seal.newCode(), me)
        if code == nil {
            r.st.rev = 1; r.st.by = r.me; r.st.host = r.me
            // Whoever opens a room while watching brings the film along.
            if let p = player, let m = media {
                r.st.media = m; r.st.pos = p.place; r.st.play = !p.paused || !p.shown; r.st.speed = p.speed; r.st.src = p.source.map(PartyShare.init); r.opener = !p.shown
            }
        }
        r.last = media; room = r; dirty()
        Task {
            let c = r.code
            guard let s = await Task.detached(operation: { Seal(c) }).value, room === r else { return }
            r.seal = s
            r.line = Line(s) { [weak self, weak r] m in MainActor.assumeIsolated { if let self, let r, self.room === r { self.got(m) } } }
        }
        clock = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { _ in MainActor.assumeIsolated { Party.shared.tick() } }
    }
    func leave() {
        guard let r = room else { return }
        send(bye: true); r.line?.stop(); room = nil; clock?.invalidate(); clock = nil
        if let p = player {
            if r.nudge != 1 { p.mpv.set("speed", "\(p.speed)") }
            // Nobody is waited for any more.
            if p.shown, p.paused, r.st.play, !r.run { p.mpv.set("pause", "no") }
        }
        dirty()
    }
    func wake() { room?.line?.wake() }
    private func send(bye: Bool = false) {
        guard let r = room else { return }
        r.seq = max(r.seq + 1, UInt64(Date().timeIntervalSince1970 * 1000)); r.sent = Self.now
        r.mine.removeAll { Self.now - $0.2 > 40 }
        var st = r.st; st.pos = r.at
        let p = Packet(id: r.me, seq: r.seq, name: Self.clean(Prefs.shared.shownName, 24), avatar: Prefs.shared.face, avatar_url: Prefs.shared.picture, rtt: r.rtt, here: r.here, run: r.run, st: st, said: r.mine.suffix(4).map { Packet.Line(no: $0.0, text: $0.1) }, bye: bye)
        if let j = try? JSONEncoder().encode(p), let m = r.seal?.close(j) {
            r.line?.send(m)
            r.flying.append((r.seq, r.sent)); if r.flying.count > 20 { r.flying.removeFirst() }
        }
    }
    private func changed() { guard let r = room else { return }; r.st.rev += 1; r.st.by = r.me; send(); dirty() }

    private var media: PartyMedia? { player.map { PartyMedia(ty: $0.play.item.type, id: $0.play.item.id, video: $0.play.video, title: $0.play.item.name) } }
    /// The room's own title is open here.
    var on: Bool { room?.st.media.map { $0.same(media) } ?? false }
    /// Where `p` starts when the room is already watching it, and the source the others have.
    func from(_ p: Stage.Play) -> Double? { guard let r = room, !r.opener, r.st.media?.id == p.item.id, r.st.media?.video == p.video else { return nil }; return r.at > 5 ? r.at - 1 : 0 }
    func share(_ p: Stage.Play) -> PartyShare? { from(p) == nil ? nil : room?.st.src }
    /// A change by the user, passed on to everyone. False when it may not be made.
    func change(_ f: (inout PartyState) -> Void) -> Bool {
        guard let r = room, on else { return true }
        guard r.may(r.me) else { say(L("التحكم عند صاحب الغرفة", "The host has the controls")); return false }
        if r.opener { return true }
        var s = r.st; s.pos = r.at; f(&s)
        r.set(at: s.pos); r.st.play = s.play; r.st.speed = s.speed
        changed(); return true
    }
    /// Pausing in a room: what counts is what the room does, as this member may only be waiting.
    func pause() -> Bool { guard let r = room, on, !r.opener else { return false }; if change({ $0.play.toggle() }) { tick() }; return true }
    func goOn() {
        guard let r = room else { return }
        guard r.may(r.me) else { return say(L("التحكم عند صاحب الغرفة", "The host has the controls")) }
        r.set(at: r.at)
        for m in r.members where m.here == .busy && !r.st.past.contains(m.id) { r.st.past.append(m.id) }
        changed()
    }
    func lock() { guard let r = room, r.st.host == r.me else { return }; r.st.lock.toggle(); r.set(at: r.at); changed() }
    func write(_ s: String) {
        let s = Self.clean(s, 300)
        guard let r = room, !s.isEmpty else { return }
        let no = max(UInt64(Date().timeIntervalSince1970 * 1000), (r.mine.last?.0 ?? 0) + 1)
        r.mine.append((no, s, Self.now)); r.chat.append(Said(by: r.me, name: Prefs.shared.shownName, text: s, at: Self.now, no: no)); send(); dirty()
    }
    func read() { if let r = room, r.unread > 0 { r.unread = 0; dirty() } }

    /// Opens the room's title here.
    func follow() {
        guard let r = room, let m = r.st.media, !on else { return }
        r.joining = Self.now; r.last = m; r.opener = false
        let play = Stage.Play(item: Item(id: m.id, type: m.ty, name: m.title), video: m.video, label: "")
        if let p = player { p.change(play); return }
        // A sheet that is open would stand in the player's way.
        let root = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first?.rootViewController }.first
        if root?.presentedViewController != nil { root?.dismiss(animated: false); DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { Stage.shared.play = play } } else { Stage.shared.play = play }
    }

    private func got(_ d: Data?) {
        guard let r = room else { return }
        guard let d else { return send() }
        let now = Self.now
        guard let p = try? JSONDecoder().decode(Packet.self, from: d) else { return }
        if p.id == r.me {
            // Our own, back from the relay: that tells how long the way is.
            if let i = r.flying.firstIndex(where: { $0.0 == p.seq }) {
                let way = now - r.flying[i].1; r.flying.removeSubrange(...i)
                r.rtt = r.heard == nil ? way : r.rtt * 0.7 + way * 0.3
                let first = !r.linked; r.heard = now; if first { dirty() }
            }
            return
        }
        // Everything comes twice, once from each relay.
        if let s = r.seqs[p.id], p.seq <= s { return }
        r.seqs[p.id] = p.seq
        let name = { let n = Self.clean(p.name, 24); return n.isEmpty ? L("ضيف", "Guest") : n }()
        defer { dirty() }
        if p.bye { if r.members.contains(where: { $0.id == p.id }) { r.members.removeAll { $0.id == p.id }; say(L("\(name) طلع من الغرفة", "\(name) left the party")) }; return }
        let url = p.avatar_url.flatMap { Avatars.safe($0) ? $0 : nil } ?? "", m = Member(id: p.id, name: name, avatar: p.avatar ?? 0, url: url, here: p.here, seen: now)
        let k = r.members.firstIndex { $0.id == p.id }, fresh = k == nil
        if let k { r.members[k] = m } else { if r.members.count >= 30 { return }; r.members.append(m) }
        for l in p.said.prefix(4) {
            let t = Self.clean(l.text, 300)
            if t.isEmpty || r.chat.contains(where: { $0.by == p.id && $0.no >= l.no }) { continue }
            r.chat.append(Said(by: p.id, name: name, text: t, at: now, no: l.no)); if r.chat.count > 200 { r.chat.removeFirst() }
            r.unread += 1
        }
        // Where the sender is by now.
        let late = min(3, max(0, (r.rtt + min(3, max(0, p.rtt))) / 2))
        var st = p.st
        guard st.pos.isFinite, st.speed.isFinite else { return }
        st.speed = min(3, max(0.25, st.speed))
        let pos = max(0, st.pos) + (p.run ? late * st.speed : 0)
        if st.beats(r.st) {
            if r.st.lock && st.by != r.st.host && r.hostHere { if fresh { send() }; return }
            let old = r.st, was = r.at
            r.st = st; r.set(at: pos); r.opener = false
            let other = st.media != nil && !(old.media.map { $0.same(st.media) } ?? false)
            if old.rev > 0, st.media != nil, let n = r.members.first(where: { $0.id == st.by })?.name {
                if other { say(L("\(n) شغّل \(st.media!.title)", "\(n) started \(st.media!.title)")) }
                else if old.play != st.play { say(st.play ? L("\(n) كمّل", "\(n) resumed") : L("\(n) وقّف", "\(n) paused")) }
                else if abs(pos - was) > 3, old.speed == st.speed, old.past == st.past, old.lock == st.lock { say(L("\(n) انتقل إلى \(PlayerView.time(pos))", "\(n) jumped to \(PlayerView.time(pos))")) }
            }
            if other || st.media == nil { r.owed = other; r.was = false; r.idle = nil; r.lost = !other && r.last != nil && r.last == old.media }
        } else if st.rev == r.st.rev, st.by == r.st.by, p.here == .watching, r.leader == p.id, p.run == r.run, abs(pos - r.at) > 0.05 { r.set(at: pos) }
        // A room keeps what was last watched in it: somebody who comes in later is only taken along when it is still on.
        if p.here != .away, r.owed { r.owed = false; follow() }
        if fresh { if now - r.since > 3 { say(L("\(name) دخل الغرفة", "\(name) joined the party")) }; send() }
    }

    private func tick() {
        guard let r = room else { return }
        let now = Self.now
        if !note.isEmpty, now - noted > 4 { note = "" }
        let n = r.members.count; r.members.removeAll { now - $0.seen > 12 }; if r.members.count != n { dirty() }
        let cur = media, on = on, failed = player.map { !$0.error.isEmpty } ?? false
        if on { r.was = true }
        // Something else was opened here: the room goes along.
        if let cur, !cur.same(r.last) || (r.lost && !failed && r.may(r.me)) {
            r.last = cur; r.lost = false
            if !on && r.joining == nil {
                if r.may(r.me) {
                    r.st.media = cur; r.st.play = true; r.opener = true; r.st.past = []; r.st.src = nil; r.set(at: 0); r.here = .busy
                    changed()
                } else { say(L("صاحب الغرفة هو اللي يختار، وأنت تتابع هذا لحالك", "The host chooses; you are watching this on your own")) }
                return
            }
        }
        if cur == nil { r.last = nil }
        if r.over(on) { r.clear(); changed(); return }
        if on || r.joining.map({ now - $0 > 60 }) ?? false { r.joining = nil }
        var here = PartyHere.away
        if let p = player, on { here = !p.error.isEmpty ? .away : !p.shown || p.waiting ? .busy : .watching } else if r.joining != nil { here = .busy }
        let moved = here != r.here; r.here = here
        if on, r.opener, let s = player?.source.map(PartyShare.init), r.st.src != s { r.st.src = s; changed() }
        if on, r.opener, here == .watching, let p = player {
            // Found its place; from here on the room has a time.
            r.opener = false; r.st.speed = p.speed; r.set(at: p.place); changed()
        } else if moved { send(); dirty() }
        let run = r.st.play && r.st.media != nil && r.waits.isEmpty && !r.opener
        if run != r.run { r.set(at: r.at); r.run = run; dirty() }
        if now - r.sent > (r.st.media != nil ? 2 : 4) { send() }
        if on { keep(r) }
    }
    /// Keeps the player here on the room's second.
    private func keep(_ r: Room) {
        guard let p = player, !r.opener, p.shown else { return }
        let now = Self.now
        if p.speed != r.st.speed { p.speed = r.st.speed; r.nudge = 0 }
        if p.paused == r.run { if now - r.pushed > 0.4 { r.pushed = now; p.mpv.set("pause", r.run ? "no" : "yes") }; return }
        if r.here != .watching { return }
        let t = r.at, d = p.place - t
        if abs(d) > (r.run ? 1.3 : 0.4) {
            if now - r.sought > 1.5, p.all <= 0 || t < p.all - 3 { r.sought = now; p.leap(to: t + (r.run ? 0.2 : 0)) }
            return
        }
        guard r.run else { return }
        var want = 1.0
        // The one who sets the time just plays; the others go a little faster or slower.
        if r.leader == r.me { if abs(d) > 0.03 { r.set(at: p.place) } } else if !(abs(d) < 0.04 || (r.nudge == 1 && abs(d) < 0.12)) { want = 1 - min(0.12, max(-0.12, d * 0.3)) }
        if abs(want - r.nudge) > 0.004 || (want == 1 && r.nudge != 1) { r.nudge = want; p.mpv.set("speed", String(format: "%.3f", p.speed * want)) }
        #if DEBUG
        if now - r.sent < 0.1 { print(String(format: "party: %.0f at %.3f, %+.3f s off, pace %.3f, way %.0f ms", Date().timeIntervalSince1970 * 1000, p.place, d, want, r.rtt * 1000)) }
        #endif
    }
}

// ---------------------------------------------------------------- what is seen

struct PartyView: View {
    @ObservedObject private var party = Party.shared
    @EnvironmentObject var prefs: Prefs
    @State private var code = ""
    @State private var text = ""
    @State private var bad = false
    var body: some View {
        ScrollView {
            VStack(spacing: 18) { if let r = party.room { inside(r) } else { outside } }.padding(18)
        }
        .background(Ink.bg.ignoresSafeArea())
        .navigationTitle(L("نتابع سوا", "Watch together")).navigationBarTitleDisplayMode(.inline)
        .onAppear { party.read() }
    }
    private func wide(_ s: String, _ icon: String, main: Bool = false) -> some View {
        Label(s, systemImage: icon).font(Ink.f(.headline)).foregroundStyle(main ? .black : .white).frame(maxWidth: .infinity).padding(.vertical, 15)
            .background { if main { Capsule().fill(.white) } }.modifier(OnlyGlass(on: !main))
    }
    @ViewBuilder private var outside: some View {
        Image(systemName: "person.2.wave.2.fill").font(.system(size: 46)).padding(.top, 30)
        Text(L("الجوال والكمبيوتر يدخلون نفس الغرفة. كل واحد يشغّل من مصادره، والوقت واحد عندكم كلكم.", "Phones and computers share the same rooms. Everyone plays from their own sources, on the same second.")).foregroundStyle(Ink.dim).multilineTextAlignment(.center)
        TextField("ABCDE-FGHJK", text: $code).font(Ink.f(.title2, .heavy).monospaced()).multilineTextAlignment(.center).textInputAutocapitalization(.characters).autocorrectionDisabled().environment(\.layoutDirection, .leftToRight)
            .padding(.vertical, 16).background(Ink.card, in: RoundedRectangle(cornerRadius: 18))
        if bad { Text(L("الكود ناقص أو فيه خطأ", "That code is not complete")).font(Ink.f(.footnote)).foregroundStyle(.red) }
        Button { if let c = Seal.find(code) { bad = false; party.start(c) } else { bad = true } } label: { wide(L("ادخل", "Join"), "arrow.right.circle.fill", main: true) }
        Button { party.start() } label: { wide(L("سوّ غرفة جديدة", "New room"), "plus") }
        Text(L("الدردشة والأسماء واللي تتابعونه كله مشفّر بالكود", "Chat, names and titles are sealed with the code")).font(Ink.f(.footnote)).foregroundStyle(Ink.dim)
    }
    @ViewBuilder private func inside(_ r: Party.Room) -> some View {
        Text(Seal.show(r.code)).font(.system(size: 32, weight: .black, design: .monospaced)).textSelection(.enabled).padding(.top, 10)
        Text(!r.linked ? L("نتصل بالغرفة…", "Connecting…") : r.members.isEmpty ? L("أرسل الكود لأخوياك، وشغّل أي فيلم أو حلقة", "Send the code, then play anything") : L("أي فيلم أو حلقة تشغّلها تنفتح عندكم كلكم", "Whatever you play opens for everyone")).font(Ink.f(.subheadline)).foregroundStyle(Ink.dim).multilineTextAlignment(.center)
        ShareLink(item: L("تعال نتابع سوا في Rustemio. كود الغرفة: ", "Watch with me in Rustemio. Party code: ") + Seal.show(r.code)) { wide(L("أرسل الدعوة", "Invite"), "square.and.arrow.up", main: true) }
        VStack(spacing: 12) {
            person(prefs.shownName + L(" (أنت)", " (you)"), prefs.face, prefs.picture, r.here, r, own: true)
            ForEach(r.members) { person($0.name, $0.avatar, $0.url, $0.here, r, own: false) }
        }.padding(14).background(Ink.card, in: RoundedRectangle(cornerRadius: 20))
        if let m = r.st.media, !party.on { Button { party.follow() } label: { wide(L("ادخل معهم", "Join them") + " · " + m.title, "play.fill", main: true) } }
        VStack(alignment: .leading, spacing: 10) {
            ForEach(r.chat.suffix(40)) { c in (Text(c.name + "  ").bold().foregroundColor(.white.opacity(0.6)) + Text(c.text)).frame(maxWidth: .infinity, alignment: .leading) }
            HStack {
                TextField(L("اكتب رسالة", "Message"), text: $text).onSubmit(post)
                Button(action: post) { Image(systemName: "paperplane.fill") }.accessibilityLabel(L("إرسال", "Send"))
            }
        }.padding(14).background(Ink.card, in: RoundedRectangle(cornerRadius: 20))
        if r.st.host == r.me { Button { party.lock() } label: { wide(r.st.lock ? L("افتح التحكم للكل", "Let everyone control") : L("التحكم لي أنا بس", "Only I control"), r.st.lock ? "lock.open.fill" : "lock.fill") } }
        Button { party.leave() } label: { wide(L("اطلع من الغرفة", "Leave"), "rectangle.portrait.and.arrow.right") }
    }
    private func post() { party.write(text); text = ""; party.read() }
    private func person(_ name: String, _ face: Int, _ url: String, _ h: PartyHere, _ r: Party.Room, own: Bool) -> some View {
        HStack(spacing: 12) {
            AvatarView(face: face, url: url, name: name, size: 40, own: own)
            Text(name).font(Ink.f(.headline)).lineLimit(1); Spacer()
            Text(h == .busy ? L("يحمّل", "Loading") : h == .away ? L("في الغرفة", "In the room") : r.st.play ? L("يتابع", "Watching") : L("موقّف", "Paused")).font(Ink.f(.caption, .semibold)).foregroundStyle(Ink.dim)
        }
    }
}
struct OnlyGlass: ViewModifier { let on: Bool; func body(content: Content) -> some View { if on { content.glass(Capsule()) } else { content } } }
