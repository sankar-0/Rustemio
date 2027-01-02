import SwiftUI
import AVFoundation

struct Track: Identifiable {
    let id: Int, kind: String, title: String, lang: String, on: Bool, external: Bool, codec: String, forced: Bool, src: Int
    /// Pictures of text, which only the video engine can show.
    var drawn: Bool { ["pgs", "dvd_sub", "dvb_sub", "vobsub", "xsub"].contains { codec.contains($0) } }
    var label: String { lang.isEmpty ? (title.isEmpty ? "#\(id)" : title) : title.isEmpty ? Lang.name(lang) : "\(Lang.name(lang)) · \(title)" }
}

@MainActor final class PlayerModel: ObservableObject {
    @Published var play: Stage.Play
    @Published var at = 0.0
    @Published var all = 0.0
    @Published var ahead = 0.0
    @Published var paused = false
    @Published var waiting = true
    @Published var shown = false
    @Published var error = ""
    @Published var tracks: [Track] = []
    @Published var subs: [Subtitle] = []
    @Published var sub = ""
    @Published var delay = 0.0
    @Published var speed = 1.0
    @Published var source: Source?
    /// Lines of an add-on's file, or those that the translation has so far.
    @Published private(set) var lines: [Cue] = []
    /// What the subtitle inside the film says now, and what it has said.
    @Published private(set) var raw = ""
    private var seen: [Cue] = []
    /// A file that stands in for the lines inside the film, while they are being laid on it.
    @Published private var stand: (Subtitle, [Cue])?
    @Published private(set) var fitted = false
    @Published private(set) var syncing = false
    /// How the translation is coming along; empty when there is nothing to say.
    @Published private(set) var aiNote = ""
    private enum Want { case any, off, ai, file(Subtitle), track }
    private var want = Want.any
    private var work: Task<Void, Never>?
    private var job = 0
    private var subsDone = false, native: Bool?
    /// Where the engine can read the film by itself.
    private var film: String?
    private var chaptered = Segs(), known = Segs(), leapt = Set<Double>()
    private var segs: Segs { chaptered.or(known) }
    private var marking: Task<Void, Never>?
    /// How a torrent is coming along, while there is nothing to see.
    @Published var note = ""
    private var opening: Task<Void, Never>?
    private var resumed = 0
    let mpv = Mpv()
    private var found = Found()
    private var tried = Set<String>()
    /// A source that the user has picked is never changed for another.
    private var own = false
    private var saved = 0.0
    private var heardAt = 0.0, starved = false, seeking = false
    private var choosing: Task<Void, Never>?
    private var guardian: Task<Void, Never>?
    private var fetching: Task<Void, Never>?

    init(_ p: Stage.Play) {
        play = p
        Party.shared.player = self
        mpv.news = { [weak self] n in MainActor.assumeIsolated { self?.heard(n) } }
    }
    func begin(_ l: MetalLayer) {
        let p = Prefs.shared
        mpv.start(l, ["sub-font-size": "\(Int(p.subSize * 2))", "sid": p.subs ? "auto" : "no", "slang": "\(Lang.short(p.subLang)),\(p.subLang)", "alang": p.audioLang.isEmpty ? "" : "\(Lang.short(p.audioLang)),\(p.audioLang)", "panscan": p.fill ? "1" : "0"])
        open()
    }
    private func open() {
        resumed = 0; error = ""; shown = false; waiting = true; at = 0; all = 0; ahead = 0; tried = []; found = Found(); subs = []; sub = ""
        want = .any; known = Segs(); marking?.cancel()
        marking = Task {
            let v = play.video.split(separator: ":")
            guard Prefs.shared.skip, play.item.type == "series", v.count == 3, let a = Int(v[1]), let b = Int(v[2]) else { return }
            let s = await Segs.find(String(v[0]), a, b); if !Task.isCancelled { known = s }
        }
        choosing?.cancel(); own = play.source != nil; starved = false; seeking = false
        // Opened from a room there is only a number: the rest comes from the add-ons.
        if play.item.type == "series", play.episodes.isEmpty {
            let want = play
            Task {
                let d = DetailModel(want.item); await d.load()
                guard play.id == want.id, let e = d.episodes.first(where: { $0.id == want.video }) else { return }
                play.episodes = d.episodes; play.label = e.label; play.item = d.item; play.item.name = want.item.name
            }
        } else if play.item.poster.isEmpty {
            let want = play
            Task { let d = DetailModel(want.item); await d.load(); if play.id == want.id { play.item = d.item; play.item.name = want.item.name } }
        }
        if let s = play.source { start(s) }
        choosing = Task {
            // The wanted quality starts the moment it is found; anything else waits a little for it.
            let begun = Date()
            for await f in Sources.find(play.item.type, play.video, anime: play.item.drawn) {
                if Task.isCancelled { return }
                found = f
                // In a room the same file as the others have comes first.
                if !own, tried.isEmpty, let s = Party.shared.share(play), !s.hash.isEmpty || !s.name.isEmpty {
                    if let b = f.list.first(where: s.fits) { start(b); continue }
                    if Date().timeIntervalSince(begun) < 5 { continue }
                }
                if !own, tried.isEmpty, Prefs.shared.sameSource, Party.shared.room == nil, let b = Same.pick(f.list, for: play.item.id, want: Prefs.shared.wanted(play.item.type, anime: play.item.drawn)) { start(b); continue }
                if !own, tried.isEmpty, let b = f.list.first, b.score >= 100 || Date().timeIntervalSince(begun) > 2.5 { start(b) }
            }
            if Task.isCancelled { return }
            if !own && tried.isEmpty { if let b = Party.shared.share(play).flatMap({ s in found.list.first(where: s.fits) ?? s.made }) ?? found.list.first { start(b) } else { fail(SourcesSheet.none(found.torrents)) } }
        }
    }
    func choose(_ s: Source) { keep(); let t = at; own = true; start(s, from: t > 5 ? t : nil) }
    private func start(_ s: Source, from: Double? = nil) {
        #if DEBUG
        print("source", s.url)
        #endif
        source = s; tried.insert(s.url); error = ""; shown = false; waiting = true; saved = Date().timeIntervalSince1970
        var place = from ?? Party.shared.from(play) ?? Store.shared.place(play.item.id, play.video)
        #if DEBUG
        if UserDefaults.standard.double(forKey: "at") > 0 { place = UserDefaults.standard.double(forKey: "at") }
        #endif
        mpv.run("change-list", "http-header-fields", "clr", "")
        for (k, v) in s.headers where !(k + v).contains(where: \.isNewline) { mpv.run("change-list", "http-header-fields", "append", "\(k): \(v)") }
        mpv.set("start", place > 5 ? "\(place)" : "none")
        // People who share are slower to answer than a server is.
        mpv.set("network-timeout", s.torrent ? "120" : "20")
        work?.cancel(); stopAI(); lines = []; raw = ""; seen = []; stand = nil; fitted = false; sub = ""; subs = []; subsDone = false; chaptered = Segs(); leapt = []
        film = s.torrent || !s.headers.isEmpty ? nil : s.url
        set(delay: 0)
        if case .off = want { mpv.set("sid", "no"); sub = "no" } else { mpv.set("sid", Prefs.shared.subs ? "auto" : "no") }
        opening?.cancel(); note = ""
        if s.torrent {
            mpv.run("stop")
            opening = Task {
                let words = Task { while !Task.isCancelled { let w = await Engine.shared.words(s); if !Task.isCancelled { note = shown && !waiting ? "" : w }; try? await Task.sleep(nanoseconds: 1_000_000_000) } }
                defer { words.cancel() }
                do {
                    let r = try await Engine.shared.open(s)
                    if Task.isCancelled { return }
                    film = r.url; mpv.run("loadfile", r.url, "replace"); mpv.set("pause", "no")
                    while !Task.isCancelled { try? await Task.sleep(nanoseconds: 1_000_000_000) }
                } catch { if !Task.isCancelled { next(after: (error as? Engine.Trouble)?.text ?? "") } }
            }
        } else { Engine.shared.close(); mpv.run("loadfile", s.url, "replace"); mpv.set("pause", "no") }
        guardian?.cancel()
        guardian = Task { try? await Task.sleep(nanoseconds: s.torrent ? 35_000_000_000 : 20_000_000_000); if !Task.isCancelled && !shown && !own { next(after: L("المصدر ما يرد", "The source does not answer")) } }
        fetching?.cancel()
        fetching = Task {
            let l = await Subtitles.find(play.item.type, play.video, s)
            if !Task.isCancelled { subs = l; subsDone = true; pickSub() }
        }
    }
    private func next(after why: String) {
        if !own, tried.count < 6, let s = found.list.first(where: { !tried.contains($0.url) }) { start(s) } else { fail(why) }
    }
    private func fail(_ s: String) { guardian?.cancel(); opening?.cancel(); note = ""; error = s; waiting = false }

    private func heard(_ n: Mpv.News) {
        switch n {
        case .number("time-pos", let v):
            at = v; heardAt = Party.now
            if !shown { shown = true; waiting = false; guardian?.cancel(); if let s = source { Same.keep(s, for: play.item.id, want: Prefs.shared.wanted(play.item.type, anime: play.item.drawn)) } }
            if Prefs.shared.skip, Prefs.shared.autoSkip, Party.shared.room == nil, let s = skip, s.auto, leapt.insert(s.to).inserted { seek(to: s.to) }
            if Date().timeIntervalSince1970 - saved > 30 { keep() }
        case .number("duration", let v): all = v
        case .number("demuxer-cache-time", let v): ahead = v
        case .number: break
        case .flag("pause", let v): paused = v; UIApplication.shared.isIdleTimerDisabled = !v
        case .flag(let n, let v):
            if n == "seeking" { seeking = v } else { starved = v }
            if shown { waiting = starved || seeking }
        case .tracks(let s):
            tracks = J(data: Data(s.utf8)).a.map { Track(id: $0["id"].i, kind: $0["type"].s, title: $0["title"].s, lang: $0["lang"].s, on: $0["selected"].b, external: $0["external"].b, codec: $0["codec"].s, forced: $0["forced"].b, src: $0["src-id"].exists ? $0["src-id"].i : -1) }
            let now = tracks.first { $0.kind == "sub" && $0.on }
            let keep = now.map { $0.drawn || $0.external || (Prefs.shared.ass && $0.codec.contains("ass")) } ?? false
            if native != keep { native = keep; raw = ""; mpv.set("sub-visibility", keep ? "yes" : "no") }
            pickSub()
        case .text(let s):
            raw = native == true ? "" : s.trimmingCharacters(in: .whitespacesAndNewlines)
            if !raw.isEmpty, seen.last?.text != raw { let t = place - delay - Prefs.shared.subShift; seen.append(Cue(at: t, end: t + 3, text: raw)); if seen.count > 400 { seen.removeFirst(100) } }
        case .chapters(let s): chaptered = Segs.chapters(s)
        case .loaded: pickSub()
        case .failed(let s): next(after: L("المصدر ما اشتغل", "The source did not play") + " (\(s))")
        case .ended:
            // Broken off long before its end is not the end: it goes on from there.
            if let s = source, shown, all > 0, at < all - max(60, all * 0.1), resumed < 5 { resumed += 1; start(s, from: max(6, at)); return }
            keep(at: all)
            if let e = following, Prefs.shared.nextEpisode { go(e) } else { Stage.shared.play = nil }
        }
    }
    // ---------------------------------------------------------------- subtitles

    /// The wanted language: inside the film first, from the add-ons where it is not, and else translated.
    private func pickSub() {
        let p = Prefs.shared
        guard sub.isEmpty, tracks.contains(where: { $0.kind == "video" || $0.kind == "audio" }) else { return }
        // What the user picked holds when the source changes.
        switch want {
        case .file(let s): use(s); return
        case .ai: if canAI || subsDone { useAI() }; return
        case .off: return
        case .any, .track: break
        }
        guard p.subs else { return }
        let arabic = p.ai && Lang.short(p.subLang) == "ar"
        if arabic, p.aiWhen == "always", canAI || !subsDone { if canAI { useAI() }; return }
        if tracks.contains(where: { $0.kind == "sub" && Lang.same($0.lang, p.subLang) && !$0.external && !$0.forced }) { return }
        if let s = subs.first(where: { Lang.same($0.lang, p.subLang) }) { use(s) } else if arabic, subsDone, p.aiWhen == "none", canAI { useAI() }
    }
    /// An add-on's file: read by us, so that it can be moved, searched and dressed.
    func use(_ s: Subtitle) {
        work?.cancel(); stopAI(); want = .file(s); sub = s.id; lines = []; raw = ""; stand = nil; fitted = false; seen = []
        mpv.set("sid", "no")
        work = Task {
            syncing = true; defer { if !Task.isCancelled { syncing = false } }
            let l = Cue.list(await Engine.shared.ask("cues", ["sub": s.url], timeout: 50)?["cues"] ?? J(nil))
            if Task.isCancelled { return }
            // A kind that we do not know is left to the video engine.
            guard !l.isEmpty else { mpv.run("sub-add", s.url, "select", s.addon, Lang.short(s.lang)); return }
            lines = l; syncing = false
            await fit(s)
        }
    }
    /// Any subtitle inside the film is said at the right moments; the add-on's is laid on its times.
    private func fit(_ s: Subtitle) async {
        guard Prefs.shared.autoSync else { return }
        for _ in 0..<240 { if shown && at > 1 && film != nil { break }; try? await Task.sleep(nanoseconds: 500_000_000); if Task.isCancelled { return } }
        guard let film, tracks.contains(where: { $0.kind == "sub" && !$0.external }) else { return }
        let j = await Engine.shared.ask("sync", ["film": film, "sub": s.url], timeout: 90)
        // Whoever has moved it by hand meanwhile keeps what they set.
        guard !Task.isCancelled, sub == s.id, delay == 0, let j, j["cues"].exists else { return }
        lines = Cue.list(j["cues"]); fitted = true
    }
    private var english: Track? {
        func part(_ t: Track) -> Int { let n = t.title.lowercased(); return t.forced || ["forced", "sign", "song"].contains { n.contains($0) } ? 2 : n.contains("sdh") ? 1 : 0 }
        return tracks.filter { $0.kind == "sub" && !$0.external && !$0.drawn && Lang.same($0.lang, "eng") }.min { part($0) < part($1) }
    }
    var canAI: Bool { english != nil && film != nil || subs.contains { Lang.same($0.lang, "eng") } }
    func useAI() {
        work?.cancel(); stopAI(); want = .ai; sub = "ai"; lines = []; raw = ""; stand = nil; fitted = false; seen = []
        mpv.set("sid", "no")
        aiNote = L("الترجمة تتجهز…", "Translating…")
        work = Task {
            // Both the film's own lines and a file from the add-ons, for when those cannot be read.
            for _ in 0..<60 { if canAI && (subsDone || english != nil && film != nil) { break }; try? await Task.sleep(nanoseconds: 300_000_000); if Task.isCancelled { return } }
            var ask: [String: Any] = ["title": play.item.name, "t": place, "key": Keychain.read("gemini") ?? "", "sub": subs.first { Lang.same($0.lang, "eng") }?.url ?? "", "film": film ?? ""]
            if let e = english, let n = tracks.filter({ $0.kind == "sub" && !$0.external }).firstIndex(where: { $0.id == e.id }) { ask["nth"] = n; ask["src"] = e.src }
            guard let n = await Engine.shared.ask("ai", ask)?["job"].i, n > 0 else { if !Task.isCancelled { aiNote = L("الترجمة ما اشتغلت", "The translation did not start") }; return }
            if Task.isCancelled { return }
            job = n
            var badKey = false
            while !Task.isCancelled {
                let t = place - delay - Prefs.shared.subShift
                if let j = await Engine.shared.ask("ai-at", ["job": n, "t": t, "loaded": ahead], timeout: 10), !Task.isCancelled {
                    if j["over"].b { return }
                    let l = Cue.list(j["cues"]); if l != lines { lines = l }
                    badKey = badKey || j["badKey"].b
                    if j["from"].s == "none" { aiNote = L("ما لقينا ترجمة إنجليزية نترجم منها", "There is no English subtitle to translate") }
                    else if j["fails"].i > 2 { aiNote = L("خدمة الترجمة ما ترد الآن، نحاول…", "The translation service does not answer, trying…") }
                    else if badKey { aiNote = L("مفتاح Gemini غير صحيح، نستخدم الترجمة العادية", "The Gemini key is wrong; using the plain translation") }
                    else { aiNote = l.isEmpty && at < 1 ? L("الترجمة تتجهز…", "Translating…") : "" }
                }
                try? await Task.sleep(nanoseconds: 900_000_000)
            }
        }
    }
    private func stopAI() { aiNote = ""; if job > 0 { let n = job; job = 0; Task { _ = await Engine.shared.ask("ai-stop", ["job": n], timeout: 5) } } }
    /// What is to be read on the screen at this moment.
    func words() -> String {
        guard shown else { return "" }
        let t = place - delay - Prefs.shared.subShift
        let s = lines.isEmpty ? (sub == "own" || sub.isEmpty ? raw : "") : lines.filter { $0.at <= t && t < $0.end }.map(\.text).joined(separator: "\n")
        return Prefs.shared.quietNotes ? Cue.spoken(s) : s
    }
    /// Lines to pick from. Those inside the film are only known once they have passed, so a file in the same language stands in.
    var syncLines: [Cue] { !lines.isEmpty ? lines : stand?.1 ?? seen }
    func readLines() {
        guard lines.isEmpty, stand == nil, !syncing, let t = tracks.first(where: { $0.kind == "sub" && $0.on }) else { return }
        let files = subs.filter { Lang.same($0.lang, t.lang) }.prefix(3)
        syncing = true
        Task {
            defer { syncing = false }
            for f in files { let l = Cue.list(await Engine.shared.ask("cues", ["sub": f.url], timeout: 50)?["cues"] ?? J(nil)); if !l.isEmpty { if lines.isEmpty { stand = (f, l) }; return } }
        }
    }
    /// "This line was said at that moment."
    func lay(_ c: Cue, on t: Double) {
        if lines.isEmpty, let (f, l) = stand { work?.cancel(); stopAI(); mpv.set("sid", "no"); want = .file(f); sub = f.id; lines = l; raw = ""; stand = nil }
        set(delay: t - c.at - Prefs.shared.subShift)
    }
    func use(track t: Track?, kind: String) {
        if kind == "sub" { work?.cancel(); stopAI(); lines = []; raw = ""; stand = nil; fitted = false; want = t == nil ? .off : .track; sub = t == nil ? "no" : "own" }
        mpv.set(kind == "sub" ? "sid" : "aid", t.map { "\($0.id)" } ?? "no")
    }
    func shift(_ d: Double) { set(delay: delay + d) }
    func set(delay d: Double) { delay = (d * 100).rounded() / 100; mpv.set("sub-delay", "\(delay + Prefs.shared.subShift)") }
    func fill() { let on = !Prefs.shared.fill; Prefs.shared.fill = on; mpv.set("panscan", on ? "1" : "0") }
    /// The button of this moment: what it says, and where it leads.
    var skip: (label: String, to: Double, auto: Bool)? {
        guard shown, Prefs.shared.skip else { return nil }
        if let r = segs.recap, r.contains(at), r.upperBound - at > 1.5 { return (L("تخطَّ الملخص", "Skip recap"), r.upperBound, true) }
        if let r = segs.intro, r.contains(at), r.upperBound - at > 1.5 { return (L("تخطَّ المقدمة", "Skip intro"), r.upperBound, true) }
        return nil
    }
    /// The credits are running and there is an episode after this one.
    var ending: Bool { Prefs.shared.skip && shown && all > 300 && following != nil && at >= min(segs.outro ?? .infinity, all - 35) }
    func pace(_ v: Double) { guard Party.shared.change({ $0.speed = v }) else { return }; speed = v; mpv.set("speed", "\(v)") }
    func toggle() { if Party.shared.pause() { return }; mpv.set("pause", paused ? "no" : "yes") }
    func seek(to t: Double) { if Party.shared.change({ $0.pos = t }) { leap(to: t) } }
    func jump(_ d: Double) { guard shown else { return }; seek(to: max(0, min(all, place + d))) }
    /// Without telling the room.
    func leap(to t: Double) { at = t; heardAt = Party.now; seeking = true; waiting = true; mpv.run("seek", "\(t)", "absolute") }
    /// Where the film is now: its time comes a few times in a second only.
    var place: Double { at + (paused || waiting || !shown ? 0 : min(0.5, Party.now - heardAt) * speed) }

    var following: Episode? {
        guard let k = play.episodes.firstIndex(where: { $0.id == play.video }), play.episodes.indices.contains(k + 1) else { return nil }
        let e = play.episodes[k + 1]
        return e.season == 0 || (e.date.map { $0 > Date() } ?? false) ? nil : e
    }
    func go(_ e: Episode) { change(Stage.Play(item: play.item, video: e.id, label: e.label, episodes: play.episodes)) }
    func change(_ p: Stage.Play) { keep(); mpv.run("stop"); opening?.cancel(); note = ""; source = nil; play = p; open() }
    func keep(at t: Double? = nil) {
        saved = Date().timeIntervalSince1970
        if shown { Store.shared.watched(play.item, video: play.video, at: t ?? at, of: all, next: following?.id) }
    }
    func close() { keep(); work?.cancel(); stopAI(); marking?.cancel(); if Party.shared.player === self { Party.shared.player = nil }; choosing?.cancel(); guardian?.cancel(); fetching?.cancel(); opening?.cancel(); mpv.close(); Engine.shared.close(); UIApplication.shared.isIdleTimerDisabled = false }
}

private struct Surface: UIViewRepresentable {
    let model: PlayerModel
    final class V: UIView {
        let metal = MetalLayer()
        var ready: ((MetalLayer) -> Void)?
        override func layoutSubviews() {
            super.layoutSubviews()
            guard bounds.width > 1, bounds.height > 1 else { return }
            let k = window?.screen.nativeScale ?? UIScreen.main.nativeScale
            CATransaction.begin(); CATransaction.setDisableActions(true)
            metal.contentsScale = k; metal.frame = bounds
            metal.drawableSize = CGSize(width: bounds.width * k, height: bounds.height * k)
            CATransaction.commit()
            ready?(metal); ready = nil
        }
    }
    func makeUIView(context: Context) -> V {
        let v = V(); v.backgroundColor = .black
        v.metal.framebufferOnly = true; v.metal.backgroundColor = UIColor.black.cgColor
        v.layer.addSublayer(v.metal)
        v.ready = { model.begin($0) }
        return v
    }
    func updateUIView(_ v: V, context: Context) {}
}

struct PlayerView: View {
    @StateObject private var m: PlayerModel
    @EnvironmentObject var prefs: Prefs
    @Environment(\.scenePhase) private var phase
    @State private var bars = true
    @State private var touched = Date()
    @State private var drag: Double?
    @State private var flash = 0
    @State private var sources = false
    @State private var room = false
    @State private var sync = false
    @State private var look = false
    @ObservedObject private var party = Party.shared
    private let clock = Timer.publish(every: 0.5, on: .main, in: .common).autoconnect()
    init(play: Stage.Play) { _m = StateObject(wrappedValue: PlayerModel(play)) }

    var body: some View {
        GeometryReader { g in
            ZStack {
                Color.black
                Surface(model: m)
                SubLayer(m: m, tall: min(g.size.width, g.size.height), raised: bars)
                Color.clear.contentShape(Rectangle())
                    .onTapGesture(count: 2) { p in
                        // The right side is always onwards, as the film itself runs.
                        let d = p.x > g.size.width / 2 ? 1 : -1
                        m.jump(Double(d * 10)); withAnimation(.easeOut(duration: 0.15)) { flash = d }
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { withAnimation { flash = 0 } }
                    }
                    .onTapGesture { withAnimation(.easeOut(duration: 0.2)) { bars.toggle() }; touched = Date() }
                if flash != 0 {
                    Image(systemName: flash > 0 ? "goforward.10" : "gobackward.10").font(.system(size: 40, weight: .bold)).position(x: g.size.width * (flash > 0 ? 0.8 : 0.2), y: g.size.height / 2).allowsHitTesting(false)
                }
                if !m.error.isEmpty { trouble } else if m.waiting { VStack(spacing: 14) { ProgressView().controlSize(.large).tint(.white); if !m.note.isEmpty { Text(m.note).font(Ink.f(.subheadline, .semibold)).monospacedDigit().padding(.horizontal, 14).padding(.vertical, 8).glass(Capsule()) } }.allowsHitTesting(false) }
                if let w = waits { w }
                if !m.aiNote.isEmpty, m.shown, m.error.isEmpty { VStack { Text(m.aiNote).font(Ink.f(.caption, .semibold)).padding(.horizontal, 14).padding(.vertical, 8).glass(Capsule()); Spacer() }.padding(.top, 84).allowsHitTesting(false) }
                if bars || !m.error.isEmpty { controls.transition(.opacity) }
                if m.error.isEmpty { onward }
            }
        }
        .ignoresSafeArea()
        .overlay(alignment: .top) { PartyNote() }
        .overlay(alignment: .bottomLeading) { said }
        .environment(\.layoutDirection, .leftToRight)
        .statusBarHidden().persistentSystemOverlays(.hidden)
        #if DEBUG
        .task {
            guard let s = UserDefaults.standard.string(forKey: "sheet") else { return }
            try? await Task.sleep(nanoseconds: 16_000_000_000)
            if s == "sync" { sync = true } else { look = true }
        }
        #endif
        .onAppear {
            try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .moviePlayback); try? AVAudioSession.sharedInstance().setActive(true)
            AppDelegate.orient(.landscape)
        }
        .onDisappear { m.close(); AppDelegate.orient(.portrait); try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation) }
        .onReceive(clock) { _ in if bars, m.shown, !m.paused, drag == nil, !sources, !room, !sync, !look, Date().timeIntervalSince(touched) > 4 { withAnimation(.easeIn(duration: 0.3)) { bars = false } } }
        .onChange(of: phase) { p in
            // There is nothing to draw on behind other apps.
            if p == .background { m.keep(); m.mpv.set("pause", "yes"); m.mpv.set("vid", "no") } else if p == .active { m.mpv.set("vid", "auto") }
        }
        .sheet(isPresented: $room, onDismiss: { party.read() }) { NavigationStack { PartyView().toolbar { ToolbarItem(placement: .cancellationAction) { Button(L("إغلاق", "Close")) { room = false } } } }.environment(\.layoutDirection, prefs.lang == "ar" ? .rightToLeft : .leftToRight) }
        .sheet(isPresented: $sync) { SyncSheet(m: m).environment(\.layoutDirection, prefs.lang == "ar" ? .rightToLeft : .leftToRight) }
        .sheet(isPresented: $look, onDismiss: { m.set(delay: m.delay) }) { NavigationStack { SubSettings().toolbar { ToolbarItem(placement: .cancellationAction) { Button(L("إغلاق", "Close")) { look = false } } } }.environment(\.layoutDirection, prefs.lang == "ar" ? .rightToLeft : .leftToRight) }
        .simultaneousGesture(MagnificationGesture().onEnded { v in if (v > 1.15) != prefs.fill, v > 1.15 || v < 0.87 { m.fill() } })
        .sheet(isPresented: $sources) { SourcesSheet(type: m.play.item.type, video: m.play.video, anime: m.play.item.drawn) { m.choose($0) }.environment(\.layoutDirection, prefs.lang == "ar" ? .rightToLeft : .leftToRight) }
    }
    /// Who the room waits for.
    private var waits: AnyView? {
        guard party.on, m.shown, !m.waiting, let r = party.room, r.st.play, !r.opener, !r.waits.isEmpty else { return nil }
        return AnyView(VStack(spacing: 12) {
            Text(L("ننتظر ", "Waiting for ") + r.waits.joined(separator: L("، ", ", "))).font(Ink.f(.headline))
            Button { party.goOn() } label: { Text(L("كمّل بدون انتظار", "Go on without them")).font(Ink.f(.subheadline, .bold)).padding(.horizontal, 18).padding(.vertical, 10).glass(Capsule()) }
        }.padding(.top, 190))
    }
    /// The last words of the others, for a few seconds.
    @ViewBuilder private var said: some View {
        if let r = party.room, let c = r.chat.last, c.by != r.me, Party.now - c.at < 8 { Text(c.name + ": " + c.text).font(Ink.f(.subheadline, .semibold)).lineLimit(3).padding(.horizontal, 16).padding(.vertical, 10).glass(RoundedRectangle(cornerRadius: 18)).padding(.leading, 54).padding(.bottom, 84).allowsHitTesting(false) }
    }
    /// Over the intro, and on to the next episode.
    @ViewBuilder private var onward: some View {
        if let s = m.skip { pill(s.label, "forward.fill") { m.seek(to: s.to) } } else if m.ending, let e = m.following { pill(L("الحلقة التالية", "Next episode"), "forward.end.fill") { m.go(e) } }
    }
    private func pill(_ s: String, _ i: String, _ go: @escaping () -> Void) -> some View {
        VStack { Spacer(); HStack { Spacer(); Button(action: go) { Label(s, systemImage: i).font(Ink.f(.headline)).foregroundStyle(.white).padding(.horizontal, 20).padding(.vertical, 13).glass(Capsule()) } } }.padding(.trailing, 56).padding(.bottom, 84)
    }
    private var trouble: some View {
        VStack(spacing: 16) {
            Image(systemName: "exclamationmark.triangle").font(Ink.f(.largeTitle))
            Text(m.error).multilineTextAlignment(.center).frame(maxWidth: 420)
            Button { sources = true } label: { Text(L("المصادر", "Sources")).font(Ink.f(.headline)).padding(.horizontal, 26).padding(.vertical, 12).glass(Capsule()) }
        }.padding(30)
    }
    private func icon(_ s: String, _ name: String, size: CGFloat = 46, _ go: @escaping () -> Void) -> some View {
        Button { touched = Date(); go() } label: { face(s, size) }.accessibilityLabel(name)
    }
    private func face(_ s: String, _ size: CGFloat = 46) -> some View { Image(systemName: s).font(.system(size: size * 0.4, weight: .bold)).frame(width: size, height: size).contentShape(Circle()).glass(Circle()) }

    private var controls: some View {
        VStack {
            HStack(spacing: 12) {
                icon("xmark", L("إغلاق", "Close")) { Stage.shared.play = nil }
                VStack(alignment: .leading, spacing: 2) {
                    Text(m.play.item.name).font(Ink.f(.headline)).lineLimit(1)
                    Text([m.play.label, m.source.map { $0.res == 2160 ? "4K" : $0.res > 0 ? "\($0.res)p" : "" } ?? "", m.source?.addon ?? ""].filter { !$0.isEmpty }.joined(separator: " · ")).font(Ink.f(.caption, .semibold)).foregroundStyle(.white.opacity(0.7)).lineLimit(1)
                }
                Spacer()
                if prefs.party { icon("person.2.fill", L("نتابع سوا", "Watch together")) { room = true }.overlay(alignment: .topTrailing) { if let n = party.room?.unread, n > 0 { Text("\(n)").font(Ink.f(.caption2, .bold)).padding(5).background(.red, in: Circle()) } } }
                subMenu; audioMenu; speedMenu
                icon(prefs.fill ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right", L("ملء الشاشة", "Fill the screen")) { m.fill() }
                icon("list.bullet", L("المصادر", "Sources")) { sources = true }
            }
            Spacer()
            if m.shown {
                HStack(spacing: 46) {
                    icon("gobackward.10", L("رجوع 10 ثواني", "Back 10 seconds"), size: 56) { m.jump(-10) }
                    icon(m.paused ? "play.fill" : "pause.fill", m.paused ? L("تشغيل", "Play") : L("إيقاف", "Pause"), size: 74) { m.toggle() }
                    icon("goforward.10", L("تقديم 10 ثواني", "Forward 10 seconds"), size: 56) { m.jump(10) }
                }.opacity(m.waiting ? 0.25 : 1)
            }
            Spacer()
            HStack(spacing: 14) {
                Text(Self.time(drag ?? m.at)); bar; Text(Self.time(m.all))
                if let e = m.following { Button { m.go(e) } label: { Label(L("التالية", "Next"), systemImage: "forward.end.fill").padding(.horizontal, 15).padding(.vertical, 10).glass(Capsule()) } }
            }.font(Ink.f(.subheadline, .bold).monospacedDigit())
        }
        .foregroundStyle(.white).padding(.horizontal, 54).padding(.vertical, 22)
        .background(LinearGradient(colors: [.black.opacity(0.6), .clear, .clear, .black.opacity(0.7)], startPoint: .top, endPoint: .bottom).allowsHitTesting(false))
    }
    static func time(_ t: Double) -> String { let s = Int(max(0, t)); return s >= 3600 ? String(format: "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) : String(format: "%d:%02d", s / 60, s % 60) }
    private var bar: some View {
        GeometryReader { g in
            let w = g.size.width, part = { (v: Double) in m.all > 0 ? w * min(1, max(0, v / m.all)) : 0 }, x = part(drag ?? m.at)
            ZStack(alignment: .leading) {
                Capsule().fill(.white.opacity(0.22)).frame(height: 6)
                Capsule().fill(.white.opacity(0.3)).frame(width: part(m.ahead), height: 6)
                Capsule().fill(.white).frame(width: x, height: 6)
                Circle().fill(.white).frame(width: drag == nil ? 16 : 24, height: drag == nil ? 16 : 24).offset(x: x - (drag == nil ? 8 : 12))
            }
            .frame(maxHeight: .infinity).contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0).onChanged { v in if m.all > 0 { drag = m.all * min(1, max(0, v.location.x / w)) } }.onEnded { _ in if let d = drag { m.seek(to: d) }; drag = nil; touched = Date() })
        }.frame(height: 34)
    }
    private var subMenu: some View {
        Menu {
            Button { m.use(track: nil, kind: "sub") } label: { Label(L("بدون ترجمة", "Off"), systemImage: m.sub == "no" ? "checkmark" : "") }
            if prefs.ai { Button { m.useAI() } label: { Label(L("عربي بالذكاء الاصطناعي", "Arabic by AI"), systemImage: m.sub == "ai" ? "checkmark" : "sparkles") }.disabled(!m.canAI) }
            let inside = m.tracks.filter { $0.kind == "sub" && !$0.external }
            if !inside.isEmpty { Menu(L("داخل الفيلم", "In the film")) { ForEach(inside) { t in Button { m.use(track: t, kind: "sub") } label: { Label(t.label, systemImage: t.on ? "checkmark" : "") } } } }
            ForEach(langs, id: \.self) { l in
                Menu(Lang.name(l)) {
                    ForEach(Array(m.subs.filter { Lang.short($0.lang) == l }.prefix(20).enumerated()), id: \.element.id) { n, s in
                        Button { m.use(s) } label: { Label(String(n + 1) + " · " + s.addon, systemImage: m.sub == s.id ? "checkmark" : "") }
                    }
                }
            }
            Menu(L("المزامنة", "Timing") + String(format: " %+.1f", m.delay)) {
                Button(L("أأخر شوي", "A little later")) { m.shift(0.1) }
                Button(L("أبكر شوي", "A little sooner")) { m.shift(-0.1) }
                Button(L("تصفير", "Reset")) { m.set(delay: 0) }
            }
            Button { sync = true } label: { Label(L("المزامنة بالكلمات", "Sync by words"), systemImage: "text.magnifyingglass") }
            Button { look = true } label: { Label(L("شكل الترجمة وإعداداتها", "Look and settings"), systemImage: "textformat.size") }
        } label: { face("captions.bubble.fill") }.accessibilityLabel(L("الترجمة", "Subtitles"))
    }
    /// The user's language, English, and then the others.
    private var langs: [String] {
        let all = Set(m.subs.map { Lang.short($0.lang) }), first = [Lang.short(prefs.subLang), "en"]
        return first.enumerated().filter { k, l in all.contains(l) && first.firstIndex(of: l) == k }.map(\.element) + all.subtracting(first).sorted { Lang.name($0) < Lang.name($1) }
    }
    private var audioMenu: some View {
        Menu { ForEach(m.tracks.filter { $0.kind == "audio" }) { t in Button { m.use(track: t, kind: "audio") } label: { Label(t.label, systemImage: t.on ? "checkmark" : "") } } } label: { face("waveform") }.accessibilityLabel(L("الصوت", "Audio"))
    }
    private var speedMenu: some View {
        Menu { ForEach([0.5, 0.75, 1, 1.25, 1.5, 2], id: \.self) { v in Button { m.pace(v) } label: { Label(String(format: "%g×", v), systemImage: m.speed == v ? "checkmark" : "") } } } label: { face("speedometer") }.accessibilityLabel(L("السرعة", "Speed"))
    }
}
