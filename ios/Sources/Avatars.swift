import SwiftUI
import PhotosUI

/// Pictures of a profile, the same as in src/avatars.rs: coloured faces, a library sorted by title, and one's own photo.
enum Avatars {
    static let own = 255, library = 254, paints = 12, faces = 72
    struct Item: Identifiable, Hashable { let name: String, url: String, title: String; var id: String { url } }
    struct Section: Identifiable { let title: String, cat: Int, items: [Item]; var id: String { "\(title)|\(cat)" } }
    /// Others may send only pictures from the places that the library uses.
    static func safe(_ u: String) -> Bool {
        guard u.count < 600, let c = URLComponents(string: u), c.scheme == "https", c.port == nil, c.user == nil, let h = c.host else { return false }
        return ["s4.anilist.co", "static.tvmaze.com", "images.metahub.space", "image.tmdb.org", "eapi.pcloud.com"].contains(h)
    }
    static var ownFile: URL { Files.url("avatar.jpg") }
    private static let raw: J = J(data: Bundle.main.url(forResource: "avatars", withExtension: "json").flatMap { try? Data(contentsOf: $0) } ?? Data())
    static let sections: [Section] = [Section(title: L("الأشهر", "Most famous"), cat: 0, items: raw["stars"].a.map { Item(name: $0[0].s, url: $0[1].s, title: $0[2].s) })]
        + raw["sections"].a.map { s in let t = s["title"].s; return Section(title: t, cat: s["cat"].i, items: s["items"].a.map { Item(name: $0[0].s, url: $0[1].s, title: t) }) }
    private static let arabic: [(String, String)] = raw["arabic"].a.map { (fold($0[0].s), $0[1].s) }
    private static func fold(_ s: String) -> String {
        var t = s.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
        for (a, b) in [("أ", "ا"), ("إ", "ا"), ("آ", "ا"), ("ة", "ه"), ("ى", "ي")] { t = t.replacingOccurrences(of: a, with: b) }
        return t.trimmingCharacters(in: .whitespaces)
    }
    /// The name itself, its words, and then the title it is from. Arabic is looked up by its English names.
    static func find(_ q: String) -> [Item] {
        let k = fold(q), asked = [k] + arabic.filter { $0.0 == k || (k.count > 2 && $0.0.hasPrefix(k)) }.map { fold($0.1) }
        func grade(_ text: String, _ a: String) -> Int {
            let t = fold(text)
            if t == a { return 3 }; if t.hasPrefix(a) { return 2 }
            let has = t.split { !$0.isLetter && !$0.isNumber }
            return a.split(separator: " ").allSatisfy { w in has.contains { $0.hasPrefix(w) } } ? 1 : 0
        }
        var out: [(Item, Int)] = []
        for s in sections {
            let t = asked.map { grade(s.title, $0) }.max() ?? 0
            for i in s.items { let n = asked.map { grade(i.name, $0) }.max() ?? 0, v = max(n * 2, t * 2 - 1); if v > 0 { out.append((i, v)) } }
        }
        var seen = Set<String>()
        return out.enumerated().sorted { ($0.element.1, -$0.offset) > ($1.element.1, -$1.offset) }.map(\.element.0).filter { seen.insert($0.url).inserted }.prefix(300).map { $0 }
    }
    /// Characters that the library does not have.
    static func online(_ q: String) async -> [Item] {
        let g = "query($s:String){Page(perPage:18){characters(search:$s,sort:FAVOURITES_DESC){name{full} image{large} media(perPage:1,sort:POPULARITY_DESC){nodes{title{english romaji}}}}}}"
        return await Net.post("https://graphql.anilist.co", ["query": g, "variables": ["s": q]])?["data"]["Page"]["characters"].a.map {
            let t = $0["media"]["nodes"][0]["title"]
            return Item(name: $0["name"]["full"].s, url: $0["image"]["large"].s, title: t["english"].s.isEmpty ? t["romaji"].s : t["english"].s)
        }.filter { safe($0.url) && !$0.url.contains("default") } ?? []
    }
}

struct Face: View {
    let n: Int
    private static let paints: [(UInt32, UInt32, UInt32)] = [
        (0xff5a5f, 0xc81d32, 0xffffff), (0x4f9dff, 0x1b55d6, 0xffffff), (0xffd94a, 0xf0b400, 0x2a2108), (0x3ecf8e, 0x0d8a58, 0xffffff),
        (0xa67bff, 0x6231d8, 0xffffff), (0xff7fb8, 0xd8337f, 0xffffff), (0x3fd6e0, 0x0c8da0, 0xffffff), (0xb7e04a, 0x74a512, 0x1c260a),
        (0x6e7bff, 0x3137b8, 0xffffff), (0xe06bea, 0x9423a6, 0xffffff), (0xaab4c4, 0x5f6b80, 0xffffff), (0x4a4f5e, 0x1d2029, 0xffffff)]
    private static func color(_ c: UInt32) -> Color { Color(red: Double(c >> 16) / 255, green: Double(c >> 8 & 255) / 255, blue: Double(c & 255) / 255) }
    var body: some View {
        Canvas { g, size in
            let rad = min(size.width, size.height) / 2, mid = CGPoint(x: size.width / 2, y: size.height / 2), p = Self.paints[max(0, n) % 12], ink = Self.color(p.2), dark = Self.color(0x14151a)
            func at(_ x: Double, _ y: Double) -> CGPoint { CGPoint(x: mid.x + x * rad, y: mid.y + y * rad) }
            func box(_ x: Double, _ y: Double, _ w: Double, _ h: Double) -> CGRect { CGRect(origin: at(x, y), size: CGSize(width: w * rad, height: h * rad)) }
            func dot(_ x: Double, _ y: Double, _ k: Double) { g.fill(Path(ellipseIn: box(x - k, y - k, 2 * k, 2 * k)), with: .color(ink)) }
            func line(_ a: (Double, Double), _ b: (Double, Double), _ c: (Double, Double), _ d: (Double, Double), _ w: Double) {
                var q = Path(); q.move(to: at(a.0, a.1)); q.addCurve(to: at(d.0, d.1), control1: at(b.0, b.1), control2: at(c.0, c.1))
                g.stroke(q, with: .color(ink), style: StrokeStyle(lineWidth: w * rad, lineCap: .round))
            }
            func smile() { line((-0.4, 0.2), (-0.22, 0.52), (0.24, 0.54), (0.44, 0.14), 0.11) }
            func shut(_ x: Double) { line((x - 0.13, -0.12), (x - 0.08, -0.27), (x + 0.08, -0.27), (x + 0.13, -0.12), 0.09) }
            g.fill(Path(ellipseIn: box(-1, -1, 2, 2)), with: .linearGradient(Gradient(colors: [Self.color(p.0), Self.color(p.1)]), startPoint: at(-1, -1), endPoint: at(-0.5, 1)))
            switch max(0, n) / 12 % 6 {
            case 0: dot(-0.33, -0.18, 0.105); dot(0.33, -0.18, 0.105); smile()
            case 1:
                dot(-0.33, -0.2, 0.105); dot(0.33, -0.2, 0.105)
                var q = Path(); q.move(to: at(-0.44, 0.12)); q.addCurve(to: at(0.44, 0.12), control1: at(-0.2, 0.17), control2: at(0.2, 0.17)); q.addCurve(to: at(-0.44, 0.12), control1: at(0.42, 0.72), control2: at(-0.42, 0.72))
                g.fill(q, with: .color(ink))
            case 2: dot(-0.33, -0.18, 0.105); line((0.2, -0.17), (0.28, -0.2), (0.38, -0.2), (0.47, -0.17), 0.09); smile()
            case 3: shut(-0.33); shut(0.33); line((-0.26, 0.2), (-0.14, 0.42), (0.14, 0.42), (0.26, 0.2), 0.11)
            case 4:
                for x in [-0.33, 0.33] { g.fill(Path(roundedRect: box(x - 0.25, -0.34, 0.5, 0.34), cornerRadius: 0.13 * rad), with: .color(dark)); g.fill(Path(roundedRect: box(x - 0.16, -0.27, 0.14, 0.05), cornerRadius: 0.025 * rad), with: .color(.white.opacity(0.55))) }
                g.fill(Path(roundedRect: box(-0.6, -0.32, 1.2, 0.07), cornerRadius: 0.03 * rad), with: .color(dark))
                line((-0.22, 0.34), (-0.05, 0.42), (0.18, 0.4), (0.34, 0.2), 0.11)
            default: dot(-0.33, -0.16, 0.13); dot(0.33, -0.16, 0.13); dot(0, 0.32, 0.15)
            }
        }
        // They look the same way in both languages.
        .environment(\.layoutDirection, .leftToRight)
    }
}
struct AvatarView: View {
    let face: Int, url: String, name: String, size: CGFloat, own: Bool
    var body: some View {
        Group {
            if own, face == Avatars.own, let i = UIImage(contentsOfFile: Avatars.ownFile.path) { Image(uiImage: i).resizable().scaledToFill() }
            else if !url.isEmpty { Pic(url: url, width: size) }
            // A photo of their own is on their phone only: a face stands in for it.
            else { Face(n: face >= Avatars.library ? Int(name.unicodeScalars.reduce(0) { $0 &+ $1.value } % 72) : face) }
        }.frame(width: size, height: size).clipShape(Circle())
    }
}
struct MyAvatar: View {
    let size: CGFloat
    @EnvironmentObject var prefs: Prefs
    var body: some View { AvatarView(face: prefs.face, url: prefs.picture, name: prefs.shownName, size: size, own: true).id(prefs.photoStamp) }
}

struct ProfileView: View {
    @EnvironmentObject var prefs: Prefs
    @State private var cat = 0
    @State private var text = ""
    @State private var found: [Avatars.Item] = []
    @State private var sections: [Avatars.Section] = []
    @State private var open: String?
    @State private var photo: PhotosPickerItem?
    private var tabs: [(Int, String)] { [(0, L("الكل", "All")), (1, L("وجوه", "Faces")), (2, L("أنمي", "Anime")), (3, L("مسلسلات", "Series")), (4, L("أفلام", "Movies")), (5, L("كرتون", "Cartoons")), (6, L("ألعاب", "Games")), (7, L("أخرى", "Other"))] }
    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 20) {
                VStack(spacing: 14) {
                    MyAvatar(size: 112)
                    TextField(L("اسمك", "Your name"), text: $prefs.nick).font(Ink.f(.title2, .heavy)).multilineTextAlignment(.center).submitLabel(.done).padding(.vertical, 12).background(Ink.card, in: Capsule())
                        .onChange(of: prefs.nick) { s in if s.count > 24 { prefs.nick = String(s.prefix(24)) } }
                    PhotosPicker(selection: $photo, matching: .images) { Label(L("صورة من الجوال", "A photo of yours"), systemImage: "photo").font(Ink.f(.subheadline, .bold)).padding(.horizontal, 18).padding(.vertical, 11).glass(Capsule()) }
                }.padding(.horizontal, 18).padding(.top, 10)
                HStack { Image(systemName: "magnifyingglass").foregroundStyle(Ink.dim); TextField(L("دوّر شخصية أو عمل", "Character or title"), text: $text).autocorrectionDisabled() }.padding(13).background(Ink.card, in: Capsule()).padding(.horizontal, 18)
                if text.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) { ForEach(tabs, id: \.0) { k, n in Button { cat = k; open = nil } label: { Text(n).font(Ink.f(.subheadline, .bold)).foregroundStyle(cat == k ? .black : .white).padding(.horizontal, 15).padding(.vertical, 9).background(cat == k ? AnyShapeStyle(.white) : AnyShapeStyle(Ink.card), in: Capsule()) } } }.padding(.horizontal, 18)
                    }
                    if cat == 0 || cat == 1 { faces }
                    if cat != 1 { ForEach(sections.filter { cat == 0 || $0.cat == cat }) { row($0) } }
                } else if found.isEmpty { Text(L("ما لقينا شي بهذا الاسم", "Nothing found")).foregroundStyle(Ink.dim).frame(maxWidth: .infinity).padding(30) } else { grid(found) }
            }.padding(.bottom, 30)
        }
        .scrollDismissesKeyboard(.immediately)
        .background(Ink.bg.ignoresSafeArea())
        .navigationTitle(L("حسابي", "My profile")).navigationBarTitleDisplayMode(.inline)
        .task { sections = await Task.detached { Avatars.sections }.value }
        .task(id: text) {
            let q = text.trimmingCharacters(in: .whitespaces)
            guard !q.isEmpty else { found = []; return }
            try? await Task.sleep(nanoseconds: 250_000_000); if Task.isCancelled { return }
            let mine = await Task.detached { Avatars.find(q) }.value
            if Task.isCancelled { return }; found = mine
            guard q.count > 1 else { return }
            let more = await Avatars.online(q)
            if !Task.isCancelled { found += more.filter { m in !mine.contains { $0.url == m.url } } }
        }
        .onChange(of: photo) { p in Task { if let d = try? await p?.loadTransferable(type: Data.self), let i = UIImage(data: d) { keep(i) } } }
    }
    private func keep(_ i: UIImage) {
        let side = 480.0, k = side / min(i.size.width, i.size.height), w = i.size.width * k, h = i.size.height * k
        let f = UIGraphicsImageRendererFormat(); f.scale = 1
        let small = UIGraphicsImageRenderer(size: CGSize(width: side, height: side), format: f).image { _ in i.draw(in: CGRect(x: (side - w) / 2, y: (side - h) / 2, width: w, height: h)) }
        guard (try? small.jpegData(compressionQuality: 0.85)?.write(to: Avatars.ownFile, options: .atomic)) != nil else { return }
        prefs.picture = ""; prefs.face = Avatars.own; prefs.photoStamp += 1
    }
    private var faces: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(L("وجوه", "Faces")).font(Ink.f(.title3, .heavy)).padding(.horizontal, 18)
            let all = (0..<Avatars.faces).map { k in k < 12 ? k + 12 * (k % 6) : k }.reduce(into: [Int]()) { if !$0.contains($1) { $0.append($1) } }
            if cat == 1 { LazyVGrid(columns: [GridItem(.adaptive(minimum: 68), spacing: 12)], spacing: 12) { ForEach(0..<Avatars.faces, id: \.self) { face($0) } }.padding(.horizontal, 18) }
            else { ScrollView(.horizontal, showsIndicators: false) { LazyHStack(spacing: 12) { ForEach(all.prefix(24), id: \.self) { face($0) } }.padding(.horizontal, 18) }.frame(height: 72) }
        }
    }
    private func face(_ n: Int) -> some View {
        Button { prefs.picture = ""; prefs.face = n } label: { Face(n: n).frame(width: 68, height: 68).overlay(Circle().stroke(.white, lineWidth: prefs.picture.isEmpty && prefs.face == n ? 3 : 0)) }.accessibilityLabel(L("وجه", "Face") + " \(n + 1)")
    }
    private func tile(_ i: Avatars.Item) -> some View {
        Button { prefs.face = Avatars.library; prefs.picture = i.url } label: { Pic(url: i.url, width: 72).frame(width: 68, height: 68).clipShape(Circle()).overlay(Circle().stroke(.white, lineWidth: prefs.picture == i.url ? 3 : 0)) }.accessibilityLabel(i.name)
    }
    private func grid(_ l: [Avatars.Item]) -> some View { LazyVGrid(columns: [GridItem(.adaptive(minimum: 68), spacing: 12)], spacing: 12) { ForEach(l) { tile($0) } }.padding(.horizontal, 18) }
    private func row(_ s: Avatars.Section) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Button { withAnimation { open = open == s.id ? nil : s.id } } label: { HStack { Text(s.title).font(Ink.f(.title3, .heavy)); Spacer(); if s.items.count > 5 { Text("\(s.items.count)").foregroundStyle(Ink.dim); Image(systemName: open == s.id ? "chevron.up" : "chevron.down").foregroundStyle(Ink.dim) } } }.buttonStyle(.plain).padding(.horizontal, 18)
            if open == s.id { grid(s.items) } else { ScrollView(.horizontal, showsIndicators: false) { LazyHStack(spacing: 12) { ForEach(s.items) { tile($0) } }.padding(.horizontal, 18) }.frame(height: 72) }
        }
    }
}

/// Titles with a heart. They stay on this phone, as they stay on the computer in Rustemio for Windows.
@MainActor final class Hearts: ObservableObject {
    static let shared = Hearts()
    @Published private(set) var all: [Item] = (try? Data(contentsOf: Files.url("hearts.json"))).flatMap { try? JSONDecoder().decode([Item].self, from: $0) } ?? []
    func has(_ i: Item) -> Bool { all.contains { $0.id == i.id } }
    func toggle(_ i: Item) {
        if has(i) { all.removeAll { $0.id == i.id } } else { var i = i; i.progress = 0; i.video = ""; all.insert(i, at: 0) }
        if let d = try? JSONEncoder().encode(all) { try? d.write(to: Files.url("hearts.json"), options: .atomic) }
    }
}
