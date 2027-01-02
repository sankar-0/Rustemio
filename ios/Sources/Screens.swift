import SwiftUI

/// A poster with its name; in Arabic where there is one.
struct CardView: View {
    let item: Item
    var width: CGFloat = 118
    @EnvironmentObject var prefs: Prefs
    @State private var ar: Ar?
    private var name: String { if let n = ar?.name, !n.isEmpty { return n }; return item.name }
    private var poster: String {
        if let p = ar?.poster, !p.isEmpty { return p }
        return item.poster.isEmpty && item.id.hasPrefix("tt") ? "https://images.metahub.space/poster/medium/\(item.id)/img" : item.poster
    }
    var body: some View {
        VStack(spacing: 7) {
            Pic(url: poster, width: width).frame(width: width, height: width * 1.5)
                .overlay(alignment: .bottom) {
                    if item.progress > 0 {
                        GeometryReader { g in
                            ZStack(alignment: .leading) { Capsule().fill(.white.opacity(0.3)); Capsule().fill(.white).frame(width: g.size.width * item.progress) }
                        }.frame(height: 3).padding(8)
                    }
                }
                .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(.white.opacity(0.08)))
            Text(name).font(Ink.f(.footnote, .semibold)).lineLimit(1).frame(width: width)
        }
        .contentShape(Rectangle())
        .task(id: "\(item.id)\(prefs.arabic)") { ar = prefs.arabic ? await Arabic.shared.get(item.type, item.id) : nil }
    }
}

struct RowView: View {
    let title: String
    let items: [Item]
    var away: ((Item) -> Void)?
    var body: some View {
        if !items.isEmpty {
            VStack(alignment: .leading, spacing: 12) {
                Text(title).font(Ink.f(.title3, .heavy)).padding(.horizontal, 18)
                ScrollView(.horizontal, showsIndicators: false) {
                    LazyHStack(alignment: .top, spacing: 12) {
                        ForEach(items) { i in
                            NavigationLink(value: i) { CardView(item: i) }.buttonStyle(.plain)
                                .contextMenu { if let away { Button(role: .destructive) { away(i) } label: { Label(L("شيله من الصف", "Remove from row"), systemImage: "xmark") } } }
                        }
                    }.padding(.horizontal, 18)
                }
            }
        }
    }
}
/// A list of an add-on, asked for when it comes near.
struct CatalogRow: View {
    let catalog: Addon.Catalog
    @State private var items: [Item]?
    var body: some View {
        Group {
            if let items { RowView(title: catalog.title, items: items) } else { Color.clear.frame(height: 220) }
        }.task { if items == nil { items = await catalog.load() } }
    }
}

struct HomeView: View {
    @EnvironmentObject var store: Store
    @EnvironmentObject var prefs: Prefs
    @State private var hero: [Item] = []
    @State private var anime: [[Item]] = [[], []]
    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 28) {
                Hero(items: hero)
                RowView(title: L("أكمل المشاهدة", "Continue watching"), items: store.going) { store.dismiss($0) }
                if prefs.services { ServicesRow() }
                ForEach(Array(lists.prefix(2))) { CatalogRow(catalog: $0) }
                if prefs.anime {
                    RowView(title: L("أنمي", "Anime"), items: anime[0])
                    RowView(title: L("أفلام أنمي", "Anime films"), items: anime[1])
                }
                if prefs.sets { SetsRow() }
                ForEach(Array(lists.dropFirst(2))) { CatalogRow(catalog: $0) }
            }.padding(.bottom, 30)
        }
        .background(Ink.bg.ignoresSafeArea()).ignoresSafeArea(edges: .top)
        .toolbar(.hidden, for: .navigationBar)
        .overlay(alignment: .top) { HomeTop() }
        .refreshable { await store.refresh(); await load() }
        .task(id: store.addons.count) { await load() }
        .task(id: prefs.anime) { if prefs.anime { anime = await Anime.rows() } }
    }
    private var lists: [Addon.Catalog] { Array(store.addons.flatMap(\.catalogs).filter { $0.type == "movie" || $0.type == "series" }.prefix(14)) }
    private func load() async {
        guard let c = lists.first else { return }
        async let a = c.load()
        let second = lists.first { $0.type != c.type }
        async let b = second?.load() ?? []
        let (x, y) = await (a, b)
        let mixed = zip(x, y).flatMap { [$0, $1] } + (y.isEmpty ? x : [])
        let good = mixed.filter { !$0.bg.isEmpty && !$0.desc.isEmpty }
        if !good.isEmpty { hero = Array(good.prefix(7)) }
    }
}

/// Oneself and the room, over the picture.
struct HomeTop: View {
    @EnvironmentObject var prefs: Prefs
    @ObservedObject private var party = Party.shared
    var body: some View {
        HStack {
            NavigationLink { ProfileView() } label: { MyAvatar(size: 38).padding(4).glass(Circle()) }.accessibilityLabel(L("حسابي", "My profile"))
            Spacer()
            if prefs.party {
                NavigationLink { PartyView() } label: {
                    HStack(spacing: 7) { Image(systemName: "person.2.fill"); if let r = party.room { Text("\(r.members.count + 1)") } }.font(Ink.f(.subheadline, .bold)).frame(minWidth: 46, minHeight: 46).padding(.horizontal, party.room == nil ? 0 : 12).glass(Capsule())
                }.accessibilityLabel(L("نتابع سوا", "Watch together"))
            }
        }.padding(.horizontal, 16).padding(.top, 4)
    }
}
/// What the others in the room just did.
struct PartyNote: View {
    @ObservedObject private var party = Party.shared
    var body: some View {
        if !party.note.isEmpty { Text(party.note).font(Ink.f(.subheadline, .bold)).lineLimit(2).padding(.horizontal, 18).padding(.vertical, 11).glass(Capsule()).padding(.top, 8).allowsHitTesting(false).transition(.opacity) }
    }
}

/// Titles that take turns at the top. The picture melts into the page below it.
struct Hero: View {
    let items: [Item]
    @EnvironmentObject var prefs: Prefs
    @State private var at = 0
    @State private var ar: [String: Ar] = [:]
    private let clock = Timer.publish(every: 8, on: .main, in: .common).autoconnect()
    private let tall = min(UIScreen.main.bounds.height * 0.62, 560)
    var body: some View {
        ZStack(alignment: .bottom) {
            Color.clear
            if items.indices.contains(at) {
                let i = items[at], a = ar[i.id]
                let bg = (a?.bg).flatMap { $0.isEmpty ? nil : $0 } ?? i.bg
                GeometryReader { g in
                    Pic(url: bg, width: 900).frame(width: g.size.width, height: g.size.height).clipped()
                }
                .mask(LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black, location: 0.5), .init(color: .black.opacity(0.45), location: 0.75), .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom))
                .overlay(LinearGradient(colors: [Ink.bg.opacity(0.55), .clear, .clear, Ink.bg.opacity(0.7)], startPoint: .top, endPoint: .bottom))
                .id(i.id).transition(.opacity)
                VStack(spacing: 12) {
                    TitleArt(name: (a?.name).flatMap { $0.isEmpty ? nil : $0 } ?? i.name, logo: (a?.logo).flatMap { $0.isEmpty ? nil : $0 } ?? i.logo)
                    Text([i.year, i.rating.isEmpty ? "" : "★ \(i.rating)"].filter { !$0.isEmpty }.joined(separator: "  ·  ")).font(Ink.f(.footnote, .bold)).foregroundStyle(Ink.dim)
                    NavigationLink(value: i) {
                        Label(L("شاهد", "Watch"), systemImage: "play.fill").font(Ink.f(.headline)).foregroundStyle(.black).padding(.horizontal, 34).padding(.vertical, 13).background(.white, in: Capsule())
                    }
                    HStack(spacing: 6) { ForEach(items.indices, id: \.self) { n in Capsule().fill(.white.opacity(n == at ? 1 : 0.28)).frame(width: n == at ? 20 : 7, height: 5) } }.padding(.top, 4)
                }.padding(.horizontal, 24).id("t" + i.id).transition(.opacity)
            }
        }
        .frame(height: tall)
        .contentShape(Rectangle())
        .gesture(DragGesture(minimumDistance: 25).onEnded { v in
            guard abs(v.translation.width) > abs(v.translation.height) else { return }
            go((v.translation.width < 0) == (prefs.lang != "ar") ? 1 : -1)
        })
        .onReceive(clock) { _ in go(1) }
        .onChange(of: items.count) { _ in at = 0 }
        .task(id: "\(items.first?.id ?? "")\(prefs.arabic)") {
            ar = [:]
            guard prefs.arabic else { return }
            for i in items { if let a = await Arabic.shared.get(i.type, i.id) { ar[i.id] = a } }
        }
    }
    private func go(_ d: Int) { guard items.count > 1 else { return }; withAnimation(.easeInOut(duration: 0.5)) { at = (at + d + items.count) % items.count } }
}

/// The title as its own art, or written where it has none.
struct TitleArt: View {
    let name: String
    let logo: String
    @State private var image: UIImage?
    var body: some View {
        Group {
            if let image { Image(uiImage: image).resizable().scaledToFit().frame(maxWidth: 270, maxHeight: 110) }
            else { Text(name).font(Ink.f(size: 32, .black)).multilineTextAlignment(.center).lineLimit(2).minimumScaleFactor(0.6) }
        }
        .accessibilityLabel(name)
        .task(id: logo) {
            image = nil
            guard let u = URL(string: logo), let (d, _) = try? await Net.session.data(from: u) else { return }
            image = UIImage(data: d)
        }
    }
}

struct Grid: View {
    let items: [Item]
    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 12)], spacing: 18) {
            ForEach(items) { i in NavigationLink(value: i) { CardView(item: i, width: 108) }.buttonStyle(.plain) }
        }.padding(.horizontal, 16)
    }
}

struct SearchView: View {
    @EnvironmentObject var store: Store
    @EnvironmentObject var prefs: Prefs
    @State private var text = ""
    @State private var found: [Item] = []
    @State private var busy = false
    var body: some View {
        ScrollView {
            if found.isEmpty {
                VStack(spacing: 14) {
                    if busy { ProgressView() } else {
                        Image(systemName: "magnifyingglass").font(Ink.f(.largeTitle)).foregroundStyle(Ink.dim)
                        Text(text.isEmpty ? L("اكتب اسم فيلم أو مسلسل أو أنمي، بالعربي أو الإنجليزي", "Type a film, series or anime") : L("ما لقينا شي بهذا الاسم", "Nothing found")).foregroundStyle(Ink.dim).multilineTextAlignment(.center)
                    }
                }.padding(40).padding(.top, 60).frame(maxWidth: .infinity)
            } else { Grid(items: found).padding(.vertical, 12) }
        }
        .background(Ink.bg.ignoresSafeArea())
        .navigationTitle(L("بحث", "Search"))
        .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: L("اسم الفيلم أو المسلسل", "Film or series"))
        .autocorrectionDisabled()
        .task(id: text) { await look() }
        #if DEBUG
        .onAppear { if let q = UserDefaults.standard.string(forKey: "q") { text = q } }
        #endif
    }
    private func look() async {
        let q = text.trimmingCharacters(in: .whitespaces)
        guard q.count > 1 else { found = []; busy = false; return }
        try? await Task.sleep(nanoseconds: 350_000_000)
        guard !Task.isCancelled else { return }
        busy = true
        // TMDB knows the Arabic names; the add-ons of the user know the rest.
        let lists = store.addons.flatMap(\.searches).filter { $0.type == "movie" || $0.type == "series" }.prefix(8)
        let got = await withTaskGroup(of: (Int, [Item]).self) { g in
            for (n, t) in ["movie", "series"].enumerated() {
                g.addTask { (n, await Net.get("\(Arabic.addon)/catalog/\(t)/tmdb.search/search=\(Net.enc(q)).json")?["metas"].a.compactMap { Item(meta: $0, type: t) } ?? []) }
            }
            for (n, c) in lists.enumerated() { g.addTask { (n + 2, await c.load(search: q)) } }
            var all: [(Int, [Item])] = []
            for await r in g { all.append(r) }
            return all.sorted { $0.0 < $1.0 }.map(\.1)
        }
        guard !Task.isCancelled else { return }
        // The first of each list, then the second of each, and so on; an exact name before all.
        var out: [Item] = [], seen = Set<String>()
        for n in 0..<(got.map(\.count).max() ?? 0) { for l in got where l.indices.contains(n) && seen.insert(l[n].id).inserted { out.append(l[n]) } }
        let exact = out.filter { $0.name.compare(q, options: [.caseInsensitive, .diacriticInsensitive]) == .orderedSame }
        found = exact + out.filter { i in !exact.contains(i) }
        busy = false
    }
}

struct LibraryView: View {
    @EnvironmentObject var store: Store
    @EnvironmentObject var prefs: Prefs
    @EnvironmentObject var hearts: Hearts
    @State private var kind = ""
    var body: some View {
        let all = kind == "heart" ? hearts.all : store.kept.filter { kind.isEmpty || $0.type == kind }
        ScrollView {
            Picker("", selection: $kind) {
                Text(L("الكل", "All")).tag(""); Text(L("أفلام", "Movies")).tag("movie"); Text(L("مسلسلات", "Series")).tag("series"); Text(L("المفضلة ♥", "Favorites ♥")).tag("heart")
            }.pickerStyle(.segmented).padding(.horizontal, 16).padding(.bottom, 8)
            if all.isEmpty {
                Text(kind == "heart" ? L("المفضلة فاضية. اضغط على القلب داخل أي فيلم أو مسلسل", "No favorites yet. Tap the heart on any title") : store.signedIn ? L("مكتبتك فاضية. افتح أي عمل واضغط +", "Nothing here yet. Open a title and tap +") : L("سجّل دخولك من الإعدادات عشان تجي مكتبتك من ستريميو", "Sign in from Settings to bring your Stremio library")).foregroundStyle(Ink.dim).multilineTextAlignment(.center).padding(50)
            } else { Grid(items: all) }
        }
        .background(Ink.bg.ignoresSafeArea())
        .navigationTitle(L("مكتبتي", "Library"))
        #if DEBUG
        .onAppear { if let k = UserDefaults.standard.string(forKey: "kind") { kind = k } }
        #endif
        .refreshable { await store.refresh() }
    }
}
