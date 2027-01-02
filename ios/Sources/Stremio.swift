import SwiftUI

/// A film or a series as lists show it.
struct Item: Identifiable, Hashable, Codable {
    var id: String
    var type: String
    var name: String
    var poster = ""
    var bg = ""
    var logo = ""
    var desc = ""
    var year = ""
    var rating = ""
    var genres: [String] = []
    /// Part of it that was watched, and which episode.
    var progress: Double = 0
    var video = ""

    /// Anime and other cartoons.
    var drawn: Bool { genres.contains { $0 == "Animation" || $0 == "Anime" || $0 == "رسوم متحركة" } }

    init(id: String, type: String, name: String) { self.id = id; self.type = type; self.name = name }
    init?(meta m: J, type t: String = "") {
        let id = m["imdb_id"].s.hasPrefix("tt") ? m["imdb_id"].s : m["id"].s
        guard !id.isEmpty else { return nil }
        self.init(id: id, type: m["type"].s.isEmpty ? t : m["type"].s, name: m["name"].s)
        poster = m["poster"].s; bg = m["background"].s; logo = m["logo"].s; desc = m["description"].s
        year = m["releaseInfo"].s.isEmpty ? m["year"].s : m["releaseInfo"].s
        rating = m["imdbRating"].s
        genres = (m["genres"].exists ? m["genres"] : m["genre"]).a.map(\.s)
    }
}

struct Addon: Identifiable {
    let url: String
    let manifest: J
    var id: String { url }
    var name: String { manifest["name"].s }
    private var base: String { url.replacingOccurrences(of: "/manifest.json", with: "") }

    func supports(_ resource: String, _ type: String, _ id: String) -> Bool {
        for r in manifest["resources"].a {
            let name = r["name"].exists ? r["name"].s : r.s
            guard name == resource else { continue }
            let types = (r["types"].exists ? r["types"] : manifest["types"]).a.map(\.s)
            let starts = (r["idPrefixes"].exists ? r["idPrefixes"] : manifest["idPrefixes"]).a.map(\.s)
            if types.contains(type) && (starts.isEmpty || starts.contains { id.hasPrefix($0) }) { return true }
        }
        return false
    }
    func link(_ resource: String, _ type: String, _ id: String, _ extra: [(String, String)] = []) -> String {
        let x = extra.map { "\($0.0)=\(Net.enc($0.1))" }.joined(separator: "&")
        return "\(base)/\(resource)/\(Net.enc(type))/\(Net.enc(id))\(x.isEmpty ? "" : "/" + x).json"
    }
    struct Catalog: Identifiable { let addon: Addon; let type: String; let key: String; let name: String; let search: Bool; var id: String { "\(addon.url)|\(type)|\(key)" } }
    var catalogs: [Catalog] { lists(required: nil) }
    var searches: [Catalog] { lists(required: "search") }
    /// Lists that open without being asked anything, or only for `required`.
    private func lists(required: String?) -> [Catalog] {
        manifest["catalogs"].a.compactMap { c in
            let must = c["extra"].a.filter { $0["isRequired"].b }.map { $0["name"].s } + c["extraRequired"].a.map(\.s)
            let can = c["extra"].a.map { $0["name"].s } + c["extraSupported"].a.map(\.s)
            if let required { guard can.contains(required), must.allSatisfy({ $0 == required }) else { return nil } } else if !must.isEmpty { return nil }
            return Catalog(addon: self, type: c["type"].s, key: c["id"].s, name: c["name"].s, search: can.contains("search"))
        }
    }
}
extension Addon.Catalog {
    func load(search: String? = nil) async -> [Item] {
        let j = await Net.get(addon.link("catalog", type, key, search.map { [("search", $0)] } ?? []))
        return j?["metas"].a.compactMap { Item(meta: $0, type: type) } ?? []
    }
    var title: String {
        let kind = type == "movie" ? L("أفلام", "Movies") : type == "series" ? L("مسلسلات", "Series") : type
        let known = ["Popular": L("الأشهر", "Popular"), "New": L("جديد", "New"), "Featured": L("مميزة", "Featured")]
        return "\(kind) · \(known[name] ?? (name.isEmpty ? addon.name : name))"
    }
}

/// The Stremio account: sign-in, add-ons and library.
@MainActor final class Store: ObservableObject {
    static let shared = Store()
    private static let api = "https://api.strem.io/api/"
    private static let first = ["https://v3-cinemeta.strem.io/manifest.json", "https://opensubtitles-v3.strem.io/manifest.json"]

    @Published private(set) var signedIn = false
    @Published private(set) var email = ""
    @Published private(set) var addons: [Addon] = []
    @Published private(set) var library: [String: [String: Any]] = [:]
    @Published var busy = false
    @Published var error = ""
    private var key: String?

    private init() {
        key = Keychain.read(); signedIn = key != nil
        email = UserDefaults.standard.string(forKey: "email") ?? ""
        for a in J(data: (try? Data(contentsOf: Files.url("addons.json"))) ?? Data()).a { addons.append(Addon(url: a["transportUrl"].s, manifest: a["manifest"])) }
        for i in J(data: (try? Data(contentsOf: Files.url("library.json"))) ?? Data()).a { library[i["_id"].s] = i.dict }
    }
    private func ask(_ path: String, _ body: [String: Any]) async -> J? { await Net.post(Self.api + path, body) }

    func refresh() async {
        if let key {
            async let a = ask("addonCollectionGet", ["type": "AddonCollectionGet", "authKey": key, "update": true])
            async let l = ask("datastoreGet", ["authKey": key, "collection": "libraryItem", "ids": [], "all": true])
            let (gotAddons, gotLibrary) = await (a, l)
            // A sign-in that Stremio has ended.
            if gotAddons?["error"]["code"].i == 1 { signOut(); return }
            if let list = gotAddons?["result"]["addons"].a, !list.isEmpty { addons = list.map { Addon(url: $0["transportUrl"].s, manifest: $0["manifest"]) } + own() }
            if let list = gotLibrary?["result"], list.v is [Any] {
                var all: [String: [String: Any]] = [:]
                for i in list.a { all[i["_id"].s] = i.dict }
                // What was watched here while the net was away is newer than what comes back.
                for (id, mine) in library where (mine["_mtime"] as? String ?? "") > (all[id]?["_mtime"] as? String ?? "") { all[id] = mine }
                library = all
            }
        } else {
            var got: [Addon] = []
            for u in Self.first { if let m = await Net.get(u) { got.append(Addon(url: u, manifest: m)) } }
            if !got.isEmpty { addons = got + own() }
        }
        save()
    }
    private func save() {
        let a = addons.map { ["transportUrl": $0.url, "manifest": $0.manifest.dict] as [String: Any] }
        if let d = try? JSONSerialization.data(withJSONObject: a) { try? d.write(to: Files.url("addons.json"), options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication]) }
        if let d = try? JSONSerialization.data(withJSONObject: Array(library.values)) { try? d.write(to: Files.url("library.json"), options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication]) }
    }

    // ---------------------------------------------------------------- account

    func signIn(_ mail: String, _ password: String) async -> Bool {
        busy = true; error = ""; defer { busy = false }
        let j = await ask("login", ["type": "Login", "email": mail, "password": password, "facebook": false])
        let k = j?["result"]["authKey"].s ?? ""
        guard !k.isEmpty else { error = j == nil ? L("ما فيه اتصال", "No connection") : L("الإيميل أو كلمة المرور غير صحيحة", "Wrong email or password"); return false }
        await enter(k, j?["result"]["user"]["email"].s ?? mail)
        return true
    }
    private func enter(_ k: String, _ mail: String) async {
        key = k; Keychain.write(k); email = mail; signedIn = true; library = [:]
        UserDefaults.standard.set(mail, forKey: "email")
        await refresh()
    }
    /// For accounts made with Google, Apple or Facebook: a page to open, and then waiting for it.
    func link() async -> (url: URL, code: String)? {
        let r = await Net.get("https://link.stremio.com/api/v2/create?type=Create", fresh: true)?["result"]
        guard let r, let u = URL(string: r["link"].s), u.host?.hasSuffix("stremio.com") == true else { error = L("ما فيه اتصال", "No connection"); return nil }
        return (u, r["code"].s)
    }
    func waitFor(code: String) async -> Bool {
        for _ in 0..<150 {
            try? await Task.sleep(nanoseconds: 2_000_000_000)
            if Task.isCancelled { return false }
            let k = await Net.get("https://link.stremio.com/api/v2/read?type=Read&code=\(Net.enc(code))", fresh: true)?["result"]["authKey"].s ?? ""
            if !k.isEmpty {
                let mail = await ask("getUser", ["type": "GetUser", "authKey": k])?["result"]["email"].s ?? ""
                await enter(k, mail); return true
            }
        }
        return false
    }
    func signOut() {
        if let key { Task { _ = await ask("logout", ["type": "Logout", "authKey": key]) } }
        key = nil; Keychain.write(nil); signedIn = false; email = ""; library = [:]; addons = []
        UserDefaults.standard.removeObject(forKey: "email")
        save()
        Task { await refresh() }
    }

    // ---------------------------------------------------------------- add-ons of this phone

    private var ownLinks: [String] { get { UserDefaults.standard.stringArray(forKey: "ownAddons") ?? [] } set { UserDefaults.standard.set(newValue, forKey: "ownAddons") } }
    private func own() -> [Addon] { addons.filter { ownLinks.contains($0.url) } }
    func isOwn(_ a: Addon) -> Bool { ownLinks.contains(a.url) }
    func install(_ link: String) async -> Bool {
        var u = link.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "stremio://", with: "https://")
        if !u.hasPrefix("http") { u = "https://" + u }
        if !u.hasSuffix("/manifest.json") { u = u.trimmingCharacters(in: CharacterSet(charactersIn: "/")) + "/manifest.json" }
        guard !addons.contains(where: { $0.url == u }) else { return true }
        guard let m = await Net.get(u, fresh: true), !m["id"].s.isEmpty, m["resources"].exists else { return false }
        ownLinks.append(u); addons.append(Addon(url: u, manifest: m)); save()
        return true
    }
    func remove(_ a: Addon) { ownLinks.removeAll { $0 == a.url }; addons.removeAll { $0.url == a.url }; save() }

    // ---------------------------------------------------------------- library

    private static let clock: ISO8601DateFormatter = { let f = ISO8601DateFormatter(); f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]; return f }()
    private var now: String { Self.clock.string(from: Date()) }

    private func item(_ raw: [String: Any]) -> Item {
        let j = J(raw)
        var i = Item(id: j["_id"].s, type: j["type"].s, name: j["name"].s)
        i.poster = j["poster"].s; i.video = j["state"]["video_id"].s
        let (at, all) = (j["state"]["timeOffset"].d, j["state"]["duration"].d)
        i.progress = all > 0 ? min(1, at / all) : 0
        return i
    }
    private func sorted(_ keep: (J) -> Bool, by k: (J) -> String) -> [Item] {
        library.values.map { J($0) }.filter { $0["type"].s != "other" && keep($0) }.sorted { k($0) > k($1) }.map { item($0.dict) }
    }
    var going: [Item] { sorted({ (!$0["removed"].b || $0["temp"].b) && $0["state"]["timeOffset"].d > 0 }, by: { $0["state"]["lastWatched"].s }) }
    var kept: [Item] { sorted({ !$0["removed"].b && !$0["temp"].b }, by: { $0["_mtime"].s }) }
    func has(_ i: Item) -> Bool { let j = J(library[i.id]); return j.exists && !j["removed"].b && !j["temp"].b }
    /// Where to go on, in seconds.
    func place(_ id: String, _ video: String) -> Double {
        let s = J(library[id])["state"]
        guard s["video_id"].s == video, s["duration"].d <= 0 || s["timeOffset"].d / s["duration"].d < 0.95 else { return 0 }
        return s["timeOffset"].d / 1000
    }
    func lastVideo(_ id: String) -> String { J(library[id])["state"]["video_id"].s }

    private func entry(_ i: Item) -> [String: Any] {
        if let old = library[i.id] { return old }
        return ["_id": i.id, "name": i.name, "type": i.type, "poster": i.poster, "posterShape": "poster", "removed": true, "temp": true, "_ctime": now, "_mtime": now,
                "state": ["lastWatched": now, "timeWatched": 0, "timeOffset": 0, "overallTimeWatched": 0, "timesWatched": 0, "flaggedWatched": 0, "duration": 0, "video_id": NSNull(), "watched": NSNull(), "noNotif": false] as [String: Any],
                "behaviorHints": ["defaultVideoId": NSNull(), "featuredVideoId": NSNull(), "hasScheduledVideos": false] as [String: Any]]
    }
    private func put(_ raw: [String: Any]) {
        var raw = raw; raw["_mtime"] = now
        guard let id = raw["_id"] as? String else { return }
        library[id] = raw; save()
        if let key { Task { _ = await ask("datastorePut", ["authKey": key, "collection": "libraryItem", "changes": [raw]]) } }
    }
    func toggle(_ i: Item) {
        var raw = entry(i); let on = has(i)
        raw["removed"] = on; raw["temp"] = false
        put(raw)
    }
    /// Forgets how far a title was watched, so that it leaves the row.
    func dismiss(_ i: Item) {
        guard var raw = library[i.id], var s = raw["state"] as? [String: Any] else { return }
        s["timeOffset"] = 0; raw["state"] = s; put(raw)
    }
    /// Keeps the place in a film. Past nine tenths it counts as seen and a series goes on to `next`.
    func watched(_ i: Item, video: String, at: Double, of all: Double, next: String?) {
        guard all > 60, at > 0 else { return }
        var raw = entry(i), s = raw["state"] as? [String: Any] ?? [:]
        s["lastWatched"] = now; s["duration"] = Int(all * 1000); s["video_id"] = video; s["timeOffset"] = Int(at * 1000)
        if at > all * 0.9 {
            if let next { s["video_id"] = next; s["timeOffset"] = 1 } else { s["timeOffset"] = 0; s["timesWatched"] = J(s["timesWatched"]).i + 1 }
        }
        raw["state"] = s; put(raw)
    }
}
