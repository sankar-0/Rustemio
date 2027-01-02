import SwiftUI

/// What surrounds a title: its people, the films it belongs with, others like it, and where it is shown.
struct Around {
    struct Person: Identifiable { let id = UUID(); let name: String, role: String, photo: String }
    struct Offer: Identifiable { let id = UUID(); let name: String, icon: String, url: URL }
    var cast: [Person] = [], set: [Item] = [], setName = "", like: [Item] = [], at: [Offer] = []
    static func items(_ j: J) -> [Item] { j.a.compactMap { Item(meta: $0) } }
    @MainActor static func ask(_ what: String, _ body: [String: Any]) async -> J? { await Engine.shared.ask(what, body.merging(["en": Prefs.shared.lang != "ar"]) { a, _ in a }, timeout: 40) }
}
struct AroundView: View {
    let item: Item
    @EnvironmentObject var prefs: Prefs
    @State private var a = Around()
    var body: some View {
        VStack(alignment: .leading, spacing: 26) {
            if prefs.offers, !a.at.isEmpty {
                VStack(alignment: .leading, spacing: 12) {
                    Text(L("وين ينعرض", "Where to watch")).font(.title3.weight(.heavy)).padding(.horizontal, 18)
                    ScrollView(.horizontal, showsIndicators: false) { HStack(spacing: 10) { ForEach(a.at) { o in Link(destination: o.url) { HStack(spacing: 9) { Pic(url: o.icon, width: 34).frame(width: 34, height: 34).clipShape(RoundedRectangle(cornerRadius: 8)); Text(o.name).font(.subheadline.weight(.bold)) }.padding(8).padding(.trailing, 6).background(Ink.card, in: RoundedRectangle(cornerRadius: 14)) } } }.padding(.horizontal, 18) }
                }
            }
            if prefs.cast, !a.cast.isEmpty {
                VStack(alignment: .leading, spacing: 12) {
                    Text(L("طاقم العمل", "Cast")).font(.title3.weight(.heavy)).padding(.horizontal, 18)
                    ScrollView(.horizontal, showsIndicators: false) { LazyHStack(alignment: .top, spacing: 14) { ForEach(a.cast) { p in NavigationLink { PersonView(name: p.name) } label: {
                        VStack(spacing: 5) { Pic(url: p.photo, width: 76).frame(width: 76, height: 76).clipShape(Circle()); Text(p.name).font(.caption.weight(.bold)).lineLimit(1); Text(p.role).font(.caption2).foregroundStyle(Ink.dim).lineLimit(1) }.frame(width: 88)
                    }.buttonStyle(.plain) } }.padding(.horizontal, 18) }
                }
            }
            if prefs.similar { RowView(title: a.setName, items: a.set); RowView(title: L("أعمال مشابهة", "More like this"), items: a.like) }
        }
        .task(id: item.id) {
            guard item.id.hasPrefix("tt"), prefs.cast || prefs.similar || prefs.offers else { return }
            let about: [String: Any] = ["type": item.type, "id": item.id], market = about.merging(["name": item.name, "country": "SA"]) { x, _ in x }
            async let one = Around.ask("about", about)
            async let two = Around.ask("market", market)
            if let j = await one {
                a.cast = j["cast"].a.prefix(25).map { Around.Person(name: $0["name"].s, role: $0["role"].s, photo: $0["photo"].s) }
                a.set = Around.items(j["set"]["items"]); a.setName = j["set"]["name"].s
            }
            if let j = await two {
                a.like = Around.items(j["like"])
                a.at = j["at"].a.compactMap { o in URL(string: o["url"].s).flatMap { $0.scheme == "https" ? Around.Offer(name: o["name"].s, icon: o["icon"].s, url: $0) : nil } }
            }
        }
    }
}
struct PersonView: View {
    let name: String
    @State private var films: [Item] = []
    @State private var shows: [Item] = []
    @State private var done = false
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                if !done { ProgressView().frame(maxWidth: .infinity).padding(60) } else if films.isEmpty && shows.isEmpty { Text(L("ما لقينا أعماله", "Nothing found")).foregroundStyle(Ink.dim).frame(maxWidth: .infinity).padding(60) }
                if !films.isEmpty { Text(L("أفلام", "Movies")).font(.title3.weight(.heavy)).padding(.horizontal, 18); Grid(items: films) }
                if !shows.isEmpty { Text(L("مسلسلات", "Series")).font(.title3.weight(.heavy)).padding(.horizontal, 18); Grid(items: shows) }
            }.padding(.vertical, 14)
        }
        .background(Ink.bg.ignoresSafeArea()).navigationTitle(name).navigationBarTitleDisplayMode(.inline)
        .task { guard !done else { return }; let j = await Around.ask("person", ["name": name]); films = Around.items(j?["films"] ?? J(nil)); shows = Around.items(j?["shows"] ?? J(nil)); done = true }
    }
}

/// What each streaming service has.
struct ServicesRow: View {
    /// In the order the engine knows them by.
    static let all: [(String, Color)] = [("Netflix", Color(red: 0.9, green: 0.04, blue: 0.08)), ("Disney+", Color(red: 0.07, green: 0.3, blue: 0.8)), ("Prime Video", Color(red: 0, green: 0.55, blue: 0.85)), ("Apple TV+", Color(white: 0.55)), ("Max", Color(red: 0.25, green: 0.2, blue: 0.9)), ("OSN+", Color(red: 0.75, green: 0.1, blue: 0.45)), ("Shahid", Color(red: 0.1, green: 0.7, blue: 0.55)), ("Hulu", Color(red: 0.1, green: 0.8, blue: 0.45)), ("Crunchyroll", Color(red: 0.5, green: 0.48, blue: 0.56)), ("STARZ", Color(red: 0.1, green: 0.5, blue: 0.5)), ("AMC+", Color(red: 0.35, green: 0.4, blue: 0.45))]
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(L("المنصات", "Services")).font(.title3.weight(.heavy)).padding(.horizontal, 18)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 11) {
                    ForEach(Self.all.indices, id: \.self) { i in
                        NavigationLink { ServiceView(i: i) } label: {
                            Text(Self.all[i].0).font(.headline.weight(.black)).frame(width: 138, height: 76)
                                .background(LinearGradient(colors: [Self.all[i].1.opacity(0.55), Self.all[i].1.opacity(0.12)], startPoint: .topLeading, endPoint: .bottomTrailing), in: RoundedRectangle(cornerRadius: 16, style: .continuous))
                                .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).stroke(.white.opacity(0.12)))
                        }.buttonStyle(.plain)
                    }
                }.padding(.horizontal, 18)
            }
        }
    }
}
struct ServiceView: View {
    let i: Int
    @State private var series = false
    @State private var items: [Item] = []
    @State private var next: String? = ""
    @State private var busy = false
    var body: some View {
        ScrollView {
            Picker("", selection: $series) { Text(L("أفلام", "Movies")).tag(false); Text(L("مسلسلات", "Series")).tag(true) }.pickerStyle(.segmented).padding(.horizontal, 16).padding(.bottom, 8)
            Grid(items: items)
            if busy { ProgressView().padding(40) } else if items.isEmpty { Text(L("ما جانا شي من هذه المنصة الآن", "Nothing came from this service now")).foregroundStyle(Ink.dim).padding(50) }
            else if next != nil { Button { Task { await more() } } label: { Text(L("المزيد", "More")).font(.headline).padding(.horizontal, 30).padding(.vertical, 12).glass(Capsule()) }.padding(24) }
        }
        .background(Ink.bg.ignoresSafeArea()).navigationTitle(ServicesRow.all[i].0).navigationBarTitleDisplayMode(.inline)
        .task(id: series) { items = []; next = ""; busy = false; await more() }
    }
    private func more() async {
        guard !busy, let from = next else { return }
        busy = true
        let kind = series, j = await Around.ask("service", ["i": i, "series": series, "after": from])
        // The other kind was chosen meanwhile.
        guard kind == series, !Task.isCancelled else { return }
        let have = Set(items.map(\.id))
        items += Around.items(j?["items"] ?? J(nil)).filter { !have.contains($0.id) }
        next = j.flatMap { $0["next"].exists ? $0["next"].s : nil }; busy = false
    }
}
/// Films that belong together, like all of Harry Potter.
struct SetsRow: View {
    private static var kept: [String: [Item]] = [:]
    @EnvironmentObject var prefs: Prefs
    @State private var items: [Item] = []
    var body: some View {
        Group {
            if items.isEmpty { Color.clear.frame(height: 1) } else {
                VStack(alignment: .leading, spacing: 12) {
                    Text(L("سلاسل الأفلام", "Film collections")).font(.title3.weight(.heavy)).padding(.horizontal, 18)
                    ScrollView(.horizontal, showsIndicators: false) {
                        LazyHStack(spacing: 12) {
                            ForEach(items) { i in
                                NavigationLink { SetView(item: i) } label: {
                                    Pic(url: i.bg, width: 220).frame(width: 220, height: 124)
                                        .overlay(LinearGradient(colors: [.clear, .black.opacity(0.8)], startPoint: .center, endPoint: .bottom))
                                        .overlay(alignment: .bottomLeading) { Text(i.name).font(.subheadline.weight(.heavy)).lineLimit(1).padding(11) }
                                        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                                }.buttonStyle(.plain)
                            }
                        }.padding(.horizontal, 18)
                    }
                }
            }
        }
        .task(id: prefs.lang) {
            if let k = Self.kept[prefs.lang] { items = k; return }
            let got = Around.items(await Around.ask("sets", [:])?["items"] ?? J(nil))
            if !got.isEmpty { Self.kept[prefs.lang] = got; items = got }
        }
    }
}
struct SetView: View {
    let item: Item
    @State private var items: [Item] = []
    @State private var done = false
    var body: some View {
        ScrollView { if !done { ProgressView().padding(60) }; Grid(items: items).padding(.vertical, 14) }
            .background(Ink.bg.ignoresSafeArea()).navigationTitle(item.name).navigationBarTitleDisplayMode(.inline)
            .task { guard !done else { return }; items = Around.items(await Around.ask("about", ["type": "movie", "id": item.id])?["set"]["items"] ?? J(nil)); done = true }
    }
}
