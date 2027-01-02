import SwiftUI

struct Episode: Identifiable, Hashable {
    let id: String
    let season: Int
    let number: Int
    var name: String
    var desc: String
    var thumb: String
    let date: Date?
    var label: String { L("م\(season) ح\(number)", "S\(season) E\(number)") }
}

@MainActor final class DetailModel: ObservableObject {
    @Published var item: Item
    @Published var ar: Ar?
    @Published var episodes: [Episode] = []
    @Published var runtime = ""
    @Published var mal = ""
    @Published var ready = false
    init(_ i: Item) { item = i }

    var name: String { if let n = ar?.name, !n.isEmpty { return n }; return item.name }
    var desc: String { if let n = ar?.desc, !n.isEmpty { return n }; return item.desc }
    var bg: String { if let n = ar?.bg, !n.isEmpty { return n }; return item.bg }
    var logo: String { if let n = ar?.logo, !n.isEmpty { return n }; return item.logo }
    var genres: [String] { if let g = ar?.genres, !g.isEmpty { return g }; return item.genres }
    var seasons: [Int] { Array(Set(episodes.map(\.season))).sorted { ($0 == 0 ? 999 : $0) < ($1 == 0 ? 999 : $1) } }

    private static func date(_ s: String) -> Date? {
        let f = ISO8601DateFormatter(); f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = f.date(from: s) { return d }
        f.formatOptions = [.withInternetDateTime]; return f.date(from: s)
    }
    func load() async {
        guard !ready else { return }
        // The add-ons for streams speak IMDb's numbers.
        if item.id.hasPrefix("tmdb:"), let a = await Arabic.shared.get(item.type, item.id), a.imdb.hasPrefix("tt") { item.id = a.imdb }
        let (type, id) = (item.type, item.id)
        async let arabic = Prefs.shared.arabic ? Arabic.shared.get(type, id) : nil
        for a in Store.shared.addons where a.supports("meta", type, id) {
            guard let m = await Net.get(a.link("meta", type, id))?["meta"], var i = Item(meta: m, type: type) else { continue }
            i.id = id
            if i.poster.isEmpty { i.poster = item.poster }
            if i.bg.isEmpty { i.bg = item.bg }
            item = i; runtime = m["runtime"].s
            episodes = m["videos"].a.compactMap { v in
                let n = v["episode"].exists ? v["episode"].i : v["number"].i
                guard !v["id"].s.isEmpty else { return nil }
                return Episode(id: v["id"].s, season: v["season"].i, number: n, name: v["name"].s.isEmpty ? v["title"].s : v["name"].s, desc: v["overview"].s.isEmpty ? v["description"].s : v["overview"].s, thumb: v["thumbnail"].s, date: Self.date(v["released"].s))
            }.sorted { ($0.season == 0 ? 999 : $0.season, $0.number) < ($1.season == 0 ? 999 : $1.season, $1.number) }
            break
        }
        ready = true
        if let a = await arabic {
            ar = a
            for k in episodes.indices { if let e = a.episodes["\(episodes[k].season):\(episodes[k].number)"] {
                if !e[0].isEmpty { episodes[k].name = e[0] }; if !e[1].isEmpty { episodes[k].desc = e[1] }; if episodes[k].thumb.isEmpty { episodes[k].thumb = e[2] }
            } }
        }
        if id.hasPrefix("tt"), item.genres.contains(where: { $0 == "Animation" || $0 == "Anime" }) { mal = await Anime.score(type, id) }
    }
    /// The episode to go on with.
    var next: Episode? {
        if let e = episodes.first(where: { $0.id == Store.shared.lastVideo(item.id) }) { return e }
        return episodes.first { $0.season > 0 } ?? episodes.first
    }
}

struct DetailView: View {
    @StateObject private var m: DetailModel
    @EnvironmentObject var store: Store
    @EnvironmentObject var prefs: Prefs
    @EnvironmentObject var hearts: Hearts
    @State private var season = -1
    @State private var pick: Target?
    struct Target: Identifiable { let id: String; let label: String }
    init(item: Item) { _m = StateObject(wrappedValue: DetailModel(item)) }

    var body: some View {
        ScrollView {
            VStack(spacing: 18) {
                VStack(spacing: 14) {
                    TitleArt(name: m.name, logo: m.logo)
                    marks
                    if !m.genres.isEmpty { Text(m.genres.prefix(4).joined(separator: "  ·  ")).font(Ink.f(.footnote, .semibold)).foregroundStyle(Ink.dim) }
                    buttons
                }.padding(.top, 250)
                if !m.desc.isEmpty { Text(m.desc).font(Ink.f(.callout)).foregroundStyle(.white.opacity(0.86)).lineSpacing(4).frame(maxWidth: .infinity, alignment: .leading) }
                if !m.ready { ProgressView().padding(30) }
                if !m.episodes.isEmpty { list }
                if m.ready { AroundView(item: m.item).padding(.horizontal, -18) }
            }.padding(.horizontal, 18).padding(.bottom, 40)
        }
        .background(alignment: .top) {
            GeometryReader { g in Pic(url: m.bg, width: 900).frame(width: g.size.width, height: 430).clipped() }.frame(height: 430)
                .mask(LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black, location: 0.45), .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom)).ignoresSafeArea()
        }
        .background(Ink.bg.ignoresSafeArea())
        .navigationBarTitleDisplayMode(.inline)
        .toolbarBackground(.hidden, for: .navigationBar)
        .task { await m.load(); if season < 0 { season = m.next?.season ?? 1 } }
        .sheet(item: $pick) { t in SourcesSheet(type: m.item.type, video: t.id, anime: m.item.drawn) { s in play(t.id, t.label, s) } }
    }
    private func play(_ video: String, _ label: String, _ s: Source? = nil) {
        // Without the wish for the best one, the list comes first.
        if s == nil && !prefs.auto { pick = Target(id: video, label: label); return }
        var i = m.item; i.name = m.name
        Stage.shared.play = Stage.Play(item: i, video: video, label: label, episodes: m.episodes, source: s)
    }
    private var marks: some View {
        HStack(spacing: 14) {
            if !m.mal.isEmpty { mark("MAL", Color(red: 0.18, green: 0.32, blue: 0.64), .white, m.mal) }
            if !m.item.rating.isEmpty { mark("IMDb", Color(red: 0.96, green: 0.77, blue: 0.09), .black, m.item.rating) }
            if !m.item.year.isEmpty { Text(m.item.year) }
            if !m.runtime.isEmpty { Text(m.runtime) }
        }.font(Ink.f(.subheadline, .bold)).environment(\.layoutDirection, .leftToRight)
    }
    private func mark(_ s: String, _ c: Color, _ ink: Color, _ v: String) -> some View {
        HStack(spacing: 6) { Text(s).font(.system(size: 11, weight: .black)).foregroundStyle(ink).padding(.horizontal, 5).padding(.vertical, 2).background(c, in: RoundedRectangle(cornerRadius: 4)); Text(v) }
    }
    private var target: Target { if let e = m.next { return Target(id: e.id, label: e.label) }; return Target(id: m.item.id, label: "") }
    private var buttons: some View {
        HStack(spacing: 9) {
            Button { play(target.id, target.label) } label: {
                Label([store.place(m.item.id, target.id) > 0 ? L("أكمل", "Resume") : L("شاهد", "Watch"), target.label].filter { !$0.isEmpty }.joined(separator: " "), systemImage: "play.fill").font(Ink.f(.headline)).lineLimit(1).minimumScaleFactor(0.7).foregroundStyle(.black).padding(.horizontal, 20).padding(.vertical, 14).background(.white, in: Capsule())
            }.disabled(!m.ready && m.item.type != "movie")
            round("list.bullet", L("المصادر", "Sources")) { pick = target }
            round(hearts.has(m.item) ? "heart.fill" : "heart", L("المفضلة", "Favorites")) { hearts.toggle(m.item) }
            round(store.has(m.item) ? "checkmark" : "plus", L("مكتبتي", "Library")) { store.toggle(m.item) }
        }
    }
    private func round(_ icon: String, _ name: String, _ go: @escaping () -> Void) -> some View {
        Button(action: go) { Image(systemName: icon).font(Ink.f(.headline)).frame(width: 48, height: 48).glass(Circle()) }.accessibilityLabel(name)
    }
    private var list: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(L("الحلقات", "Episodes")).font(Ink.f(.title3, .heavy))
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(m.seasons, id: \.self) { s in
                        Button { withAnimation { season = s } } label: {
                            Text(s == 0 ? L("حلقات خاصة", "Specials") : L("الموسم \(s)", "Season \(s)")).font(Ink.f(.subheadline, .bold)).foregroundStyle(season == s ? .black : .white).padding(.horizontal, 15).padding(.vertical, 9).background(season == s ? AnyShapeStyle(.white) : AnyShapeStyle(Ink.card), in: Capsule())
                        }
                    }
                }
            }
            LazyVStack(spacing: 14) { ForEach(m.episodes.filter { $0.season == season }) { e in row(e) } }
        }
    }
    private func row(_ e: Episode) -> some View {
        let soon = e.date.map { $0 > Date() } ?? false
        return Button { play(e.id, e.label) } label: {
            HStack(alignment: .top, spacing: 12) {
                Pic(url: e.thumb, width: 140).frame(width: 138, height: 78).clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                VStack(alignment: .leading, spacing: 4) {
                    Text(e.name.isEmpty ? L("الحلقة \(e.number)", "Episode \(e.number)") : e.name).font(Ink.f(.subheadline, .bold)).lineLimit(1)
                    Text([L("الحلقة \(e.number)", "Episode \(e.number)"), e.date.map { $0.formatted(.dateTime.day().month(.wide).year().locale(Locale(identifier: prefs.lang == "ar" ? "ar_SA@calendar=gregorian;numbers=latn" : "en"))) } ?? ""].filter { !$0.isEmpty }.joined(separator: "  ·  ")).font(Ink.f(.caption, .semibold)).foregroundStyle(Ink.dim)
                    Text(e.desc).font(Ink.f(.caption)).foregroundStyle(Ink.dim).lineLimit(2).multilineTextAlignment(.leading)
                }
                Spacer(minLength: 0)
            }.opacity(soon ? 0.5 : 1).contentShape(Rectangle())
        }.buttonStyle(.plain).contextMenu { Button { pick = Target(id: e.id, label: e.label) } label: { Label(L("المصادر", "Sources"), systemImage: "list.bullet") } }
    }
}

struct SourcesSheet: View {
    let type: String, video: String
    var anime = false
    let choose: (Source) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var found = Found()
    @State private var done = false
    var body: some View {
        NavigationStack {
            List {
                ForEach(found.list) { s in
                    Button { dismiss(); DispatchQueue.main.asyncAfter(deadline: .now() + 0.45) { choose(s) } } label: {
                        VStack(alignment: .leading, spacing: 5) {
                            HStack { Text(s.res > 0 ? (s.res == 2160 ? "4K" : "\(s.res)p") : L("جودة غير معروفة", "Unknown quality")).font(Ink.f(.headline)); Spacer(); Text(s.addon).font(Ink.f(.caption)).foregroundStyle(Ink.dim) }
                            Text(s.title).font(Ink.f(.caption)).foregroundStyle(Ink.dim).lineLimit(4)
                        }
                    }.listRowBackground(Ink.card)
                }
                if !done { HStack { Spacer(); ProgressView(); Spacer() }.listRowBackground(Color.clear) }
                else if found.list.isEmpty { Text(Self.none(found.torrents)).foregroundStyle(Ink.dim).listRowBackground(Color.clear) }
                else if found.torrents > 0 { Text(L("فيه \(found.torrents) مصدر تورنت مخفي، شغّل التورنت من الإعدادات", "\(found.torrents) torrents are hidden; turn them on in Settings")).font(Ink.f(.caption)).foregroundStyle(Ink.dim).listRowBackground(Color.clear) }
            }
            .scrollContentBackground(.hidden)
            .navigationTitle(L("المصادر", "Sources")).navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(L("إغلاق", "Close")) { dismiss() } } }
        }
        .presentationDetents([.medium, .large])
        .task { for await f in Sources.find(type, video, anime: anime) { found = f }; done = true }
    }
    static func none(_ torrents: Int) -> String {
        torrents > 0 ? L("كل المصادر (\(torrents)) تورنت، والتورنت مطفي. شغّله من الإعدادات.", "All \(torrents) sources are torrents, and torrents are off. Turn them on in Settings.")
            : L("ما فيه مصادر. ضيف إضافة مصادر من الإعدادات.", "No sources. Install an add-on that gives them from Settings.")
    }
}
