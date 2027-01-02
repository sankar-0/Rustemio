import CoreText
import SwiftUI
import Security

/// JSON that is read without a type for every answer: what is missing is simply empty.
struct J {
    let v: Any?
    init(_ v: Any?) { self.v = v is NSNull ? nil : v }
    init(data: Data) { self.init(try? JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed])) }
    subscript(k: String) -> J { J((v as? [String: Any])?[k]) }
    subscript(i: Int) -> J { let l = v as? [Any] ?? []; return J(l.indices.contains(i) ? l[i] : nil) }
    var s: String { (v as? String) ?? (v as? NSNumber)?.stringValue ?? "" }
    var d: Double { (v as? NSNumber)?.doubleValue ?? Double((v as? String) ?? "") ?? 0 }
    var i: Int { Int(exactly: d.rounded()) ?? 0 }
    var b: Bool { (v as? NSNumber)?.boolValue ?? false }
    var a: [J] { (v as? [Any] ?? []).map { J($0) } }
    var dict: [String: Any] { v as? [String: Any] ?? [:] }
    var exists: Bool { v != nil }
}

enum Net {
    static let session: URLSession = {
        let c = URLSessionConfiguration.default
        c.urlCache = URLCache(memoryCapacity: 24 << 20, diskCapacity: 300 << 20)
        c.timeoutIntervalForRequest = 15
        c.httpMaximumConnectionsPerHost = 8
        c.httpAdditionalHeaders = ["User-Agent": "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Rustemio/0.1"]
        return URLSession(configuration: c)
    }()
    static func get(_ url: String, timeout: TimeInterval = 15, fresh: Bool = false) async -> J? {
        guard let u = URL(string: url) else { return nil }
        var r = URLRequest(url: u, timeoutInterval: timeout)
        if fresh { r.cachePolicy = .reloadIgnoringLocalCacheData }
        guard let (d, a) = try? await session.data(for: r), (200..<300).contains((a as? HTTPURLResponse)?.statusCode ?? 0) else { return nil }
        let j = J(data: d)
        return j.exists ? j : nil
    }
    static func text(_ url: String) async -> String? {
        guard let u = URL(string: url), let (d, a) = try? await session.data(from: u), (a as? HTTPURLResponse)?.statusCode == 200 else { return nil }
        return String(decoding: d, as: UTF8.self)
    }
    static func post(_ url: String, _ body: Any, timeout: TimeInterval = 20) async -> J? {
        guard let u = URL(string: url), let b = try? JSONSerialization.data(withJSONObject: body) else { return nil }
        var r = URLRequest(url: u, timeoutInterval: timeout)
        r.httpMethod = "POST"; r.httpBody = b
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        guard let (d, a) = try? await session.data(for: r), (200..<300).contains((a as? HTTPURLResponse)?.statusCode ?? 0) else { return nil }
        return J(data: d)
    }
    private static let plain = CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_.!~*'()")
    static func enc(_ s: String) -> String { s.addingPercentEncoding(withAllowedCharacters: plain) ?? s }
}

/// The sign-in lives in the system's keychain and nowhere else.
enum Keychain {
    private static func base(_ name: String) -> [String: Any] { [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: "rustemio", kSecAttrAccount as String: name] }
    static func read(_ name: String = "stremio") -> String? {
        var q = base(name); q[kSecReturnData as String] = true
        var out: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let d = out as? Data else { return nil }
        return String(data: d, encoding: .utf8)
    }
    static func write(_ s: String?, _ name: String = "stremio") {
        SecItemDelete(base(name) as CFDictionary)
        guard let s else { return }
        var q = base(name)
        q[kSecValueData as String] = Data(s.utf8)
        q[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        SecItemAdd(q as CFDictionary, nil)
    }
}

enum Files {
    static func url(_ name: String, cache: Bool = false) -> URL {
        let dir = FileManager.default.urls(for: cache ? .cachesDirectory : .applicationSupportDirectory, in: .userDomainMask)[0]
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir.appendingPathComponent(name)
    }
    static func age(_ u: URL) -> TimeInterval {
        guard let d = (try? FileManager.default.attributesOfItem(atPath: u.path))?[.modificationDate] as? Date else { return .infinity }
        return Date().timeIntervalSince(d)
    }
}

/// What the user has set.
final class Prefs: ObservableObject {
    static let shared = Prefs()
    private let d = UserDefaults.standard
    @Published var lang: String { didSet { d.set(lang, forKey: "lang") } }
    @Published var arabic: Bool { didSet { d.set(arabic, forKey: "arabic") } }
    @Published var party: Bool { didSet { d.set(party, forKey: "party") } }
    @Published var nick: String { didSet { d.set(nick, forKey: "nick") } }
    @Published var face: Int { didSet { d.set(face, forKey: "face") } }
    @Published var picture: String { didSet { d.set(picture, forKey: "picture") } }
    @Published var photoStamp = 0
    /// Never from the account's address: this name goes out to parties.
    var shownName: String { let n = nick.trimmingCharacters(in: .whitespaces); return n.isEmpty ? L("زائر", "Guest") : n }
    @Published var torrents: Bool { didSet { d.set(torrents, forKey: "torrents") } }
    /// Asked from any thread.
    static var torrentsOn: Bool { UserDefaults.standard.bool(forKey: "torrents") }
    @Published var cellular: Bool { didSet { d.set(cellular, forKey: "cellular") } }
    @Published var anime: Bool { didSet { d.set(anime, forKey: "anime") } }
    @Published var quality: Int { didSet { d.set(quality, forKey: "quality") } }
    @Published var auto: Bool { didSet { d.set(auto, forKey: "auto") } }
    @Published var nextEpisode: Bool { didSet { d.set(nextEpisode, forKey: "nextEpisode") } }
    @Published var subs: Bool { didSet { d.set(subs, forKey: "subs") } }
    @Published var subLang: String { didSet { d.set(subLang, forKey: "subLang") } }
    @Published var subSize: Double { didSet { d.set(subSize, forKey: "subSize") } }
    // Subtitles
    @AppStorage("ai") var ai = true
    /// "none": when there is no Arabic; "always"; "never": only when it is picked.
    @AppStorage("aiWhen") var aiWhen = "none"
    @AppStorage("autoSync") var autoSync = true
    @AppStorage("subShift") var subShift = 0.0
    @AppStorage("quietNotes") var quietNotes = false
    @AppStorage("ass") var ass = false
    @AppStorage("subPos") var subPos = 22.0
    @AppStorage("subEdge") var subEdge = 1.5
    @AppStorage("subColor") var subColor = 0
    @AppStorage("subBox") var subBox = false
    @AppStorage("subFont") var subFont = ""
    // Playing
    @AppStorage("audioLang") var audioLang = ""
    @AppStorage("skip") var skip = true
    @AppStorage("autoSkip") var autoSkip = false
    @AppStorage("sameSource") var sameSource = true
    @AppStorage("fill") var fill = false
    /// 0 stands for the quality of films.
    @AppStorage("qualitySeries") var qualitySeries = 0
    @AppStorage("qualityAnime") var qualityAnime = 0
    // Pages
    @AppStorage("cast") var cast = true
    @AppStorage("similar") var similar = true
    @AppStorage("offers") var offers = true
    @AppStorage("services") var services = true
    @AppStorage("sets") var sets = true
    @AppStorage("theme") var theme = "midnight"
    func wanted(_ type: String, anime: Bool) -> Int { anime && qualityAnime > 0 ? qualityAnime : type == "series" && qualitySeries > 0 ? qualitySeries : quality }

    private init() {
        d.register(defaults: ["lang": Locale.preferredLanguages.first?.hasPrefix("ar") == true ? "ar" : "en", "party": true, "torrents": true, "cellular": true, "anime": true, "quality": 1080, "auto": true, "nextEpisode": true, "subs": true, "subLang": "ara", "subSize": 22.0])
        let l = d.string(forKey: "lang") ?? "ar"
        d.register(defaults: ["arabic": l == "ar"])
        // A face of their own from the first day.
        if d.object(forKey: "face") == nil { d.set(Int.random(in: 0..<72), forKey: "face") }
        torrents = d.bool(forKey: "torrents"); cellular = d.bool(forKey: "cellular")
        party = d.bool(forKey: "party"); nick = d.string(forKey: "nick") ?? ""; face = d.integer(forKey: "face"); picture = d.string(forKey: "picture") ?? ""
        lang = l; arabic = d.bool(forKey: "arabic"); anime = d.bool(forKey: "anime"); quality = d.integer(forKey: "quality")
        auto = d.bool(forKey: "auto"); nextEpisode = d.bool(forKey: "nextEpisode"); subs = d.bool(forKey: "subs"); subLang = d.string(forKey: "subLang") ?? "ara"; subSize = d.double(forKey: "subSize")
    }
}
func L(_ ar: String, _ en: String) -> String { Prefs.shared.lang == "ar" ? ar : en }

// ---------------------------------------------------------------- looks

enum Ink {
    static let themes: [(String, String, String, Color)] = [("midnight", "منتصف الليل", "Midnight", Color(red: 0.027, green: 0.031, blue: 0.043)), ("black", "أسود كامل", "Pure black", .black), ("slate", "رمادي", "Slate", Color(red: 0.085, green: 0.09, blue: 0.105)), ("navy", "كحلي", "Navy", Color(red: 0.03, green: 0.055, blue: 0.13)), ("plum", "بنفسجي غامق", "Plum", Color(red: 0.08, green: 0.04, blue: 0.11)), ("forest", "أخضر غامق", "Forest", Color(red: 0.025, green: 0.075, blue: 0.06)), ("wine", "عنابي", "Wine", Color(red: 0.1, green: 0.028, blue: 0.045))]
    static var bg: Color { themes.first { $0.0 == Prefs.shared.theme }?.3 ?? themes[0].3 }
    static let card = Color.white.opacity(0.07)
    static let dim = Color.white.opacity(0.6)

    /// Thmanyah, in which Arabic is written. It is put into the app after it is built; without it the phone's own stands in.
    private static let faces: [String] = ["medium", "bold", "black"].compactMap { w in
        guard let u = Bundle.main.url(forResource: w, withExtension: "otf", subdirectory: "fonts") else { return nil }
        CTFontManagerRegisterFontsForURL(u as CFURL, .process, nil)
        guard let d = (CTFontManagerCreateFontDescriptorsFromURL(u as CFURL) as? [CTFontDescriptor])?.first else { return nil }
        return CTFontDescriptorCopyAttribute(d, kCTFontNameAttribute) as? String
    }
    static func face(_ w: Font.Weight) -> String? {
        guard faces.count == 3 else { return nil }
        return w == .heavy || w == .black ? faces[2] : w == .semibold || w == .bold ? faces[1] : faces[0]
    }
    static func f(_ s: Font.TextStyle, _ w: Font.Weight? = nil) -> Font {
        let w = w ?? (s == .headline ? .semibold : .regular)
        guard Prefs.shared.lang == "ar", let n = face(w) else { return .system(s).weight(w) }
        let size: [Font.TextStyle: CGFloat] = [.largeTitle: 34, .title: 28, .title2: 22, .title3: 20, .headline: 17, .body: 17, .callout: 16, .subheadline: 15, .footnote: 13, .caption: 12, .caption2: 11]
        return .custom(n, size: size[s] ?? 17, relativeTo: s)
    }
    static func f(size: CGFloat, _ w: Font.Weight) -> Font { Prefs.shared.lang == "ar" ? face(w).map { .custom($0, fixedSize: size) } ?? .system(size: size, weight: w) : .system(size: size, weight: w) }
    /// The parts that the system draws: the names of pages, the tabs and the switches between lists.
    static func dress() {
        func a(_ size: CGFloat, _ w: Font.Weight) -> [NSAttributedString.Key: Any]? {
            guard Prefs.shared.lang == "ar", let n = face(w), let f = UIFont(name: n, size: size) else { return nil }
            return [.font: f]
        }
        UINavigationBar.appearance().titleTextAttributes = a(18, .bold)
        UINavigationBar.appearance().largeTitleTextAttributes = a(34, .black)
        UITabBarItem.appearance().setTitleTextAttributes(a(11, .bold), for: .normal)
        UISegmentedControl.appearance().setTitleTextAttributes(a(14, .bold), for: .normal)
    }
}
struct Glass<S: Shape>: ViewModifier {
    let shape: S
    @ViewBuilder func body(content: Content) -> some View {
        if #available(iOS 26.0, *) { content.glassEffect(.regular.interactive(), in: shape) }
        else { content.background(.ultraThinMaterial, in: shape).overlay(shape.stroke(.white.opacity(0.14), lineWidth: 0.7)) }
    }
}
extension View {
    func glass<S: Shape>(_ s: S) -> some View { modifier(Glass(shape: s)) }
}

/// A picture from the net, made no larger than it is shown and kept in memory.
struct Pic: View {
    let url: String
    var width: CGFloat = 400
    @State private var image: UIImage?
    private static let kept: NSCache<NSString, UIImage> = { let c = NSCache<NSString, UIImage>(); c.totalCostLimit = 120 << 20; return c }()
    private var key: NSString { "\(Int(width))|\(url)" as NSString }
    var body: some View {
        ZStack {
            Color.white.opacity(0.05)
            if let i = image ?? Self.kept.object(forKey: key) { Image(uiImage: i).resizable().scaledToFill().transition(.opacity) }
        }
        .task(id: url) { await load() }
    }
    private func load() async {
        if let i = Self.kept.object(forKey: key) { image = i; return }
        image = nil
        guard !url.isEmpty, let u = URL(string: url), let (d, _) = try? await Net.session.data(from: u) else { return }
        let px = width * UIScreen.main.scale
        let made = await Task.detached(priority: .userInitiated) { () -> UIImage? in
            guard let s = CGImageSourceCreateWithData(d as CFData, [kCGImageSourceShouldCache: false] as CFDictionary),
                  let c = CGImageSourceCreateThumbnailAtIndex(s, 0, [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: px * 1.5] as CFDictionary) else { return nil }
            return UIImage(cgImage: c)
        }.value
        guard !Task.isCancelled, let made else { return }
        Self.kept.setObject(made, forKey: key, cost: Int(made.size.width * made.size.height * 4))
        withAnimation(.easeOut(duration: 0.2)) { image = made }
    }
}
