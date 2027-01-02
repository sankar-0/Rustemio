import SwiftUI

/// Arabic names, words and posters, from the TMDB add-on that Rustemio for Windows uses too.
struct Ar: Codable {
    var name = "", desc = "", poster = "", bg = "", logo = "", imdb = ""
    var genres: [String] = []
    var episodes: [String: [String]] = [:]
}
actor Arabic {
    static let shared = Arabic()
    static let addon = "https://tmdb.elfhosted.com/%7B%22language%22%3A%22ar-SA%22%7D"
    private var made: [String: Ar] = [:]
    private var asked: [String: Task<Ar?, Never>] = [:]

    /// Where TMDB has no Arabic it answers in the language of the work; a name nobody here can read is no help.
    static func readable(_ s: String) -> String { s.unicodeScalars.contains { (0x3040...0x30ff).contains($0.value) || (0x3400...0x9fff).contains($0.value) || (0xac00...0xd7af).contains($0.value) } ? "" : s }

    func get(_ type: String, _ id: String) async -> Ar? {
        guard id.hasPrefix("tt") || id.hasPrefix("tmdb:"), type == "movie" || type == "series" else { return nil }
        if let a = made[id] { return a }
        if let t = asked[id] { return await t.value }
        let t = Task { () -> Ar? in
            let file = Files.url("ar-\(id.replacingOccurrences(of: ":", with: "_")).json", cache: true)
            if Files.age(file) < 14 * 86400, let d = try? Data(contentsOf: file), let a = try? JSONDecoder().decode(Ar.self, from: d) { return a }
            guard let m = await Net.get("\(Self.addon)/meta/\(type)/\(Net.enc(id)).json")?["meta"], m.exists else { return nil }
            var a = Ar()
            a.name = Self.readable(m["name"].s); a.desc = m["description"].s; a.logo = m["logo"].s; a.imdb = m["imdb_id"].s
            a.poster = m["poster"].s.replacingOccurrences(of: "/w500/", with: "/w342/"); a.bg = m["background"].s.replacingOccurrences(of: "/original/", with: "/w1280/")
            a.genres = (m["genres"].exists ? m["genres"] : m["genre"]).a.map(\.s)
            for e in m["videos"].a { a.episodes["\(e["season"].i):\(e["episode"].i)"] = [Self.readable(e["name"].s), e["overview"].s, e["thumbnail"].s] }
            if let d = try? JSONEncoder().encode(a) { try? d.write(to: file, options: .atomic) }
            return a
        }
        asked[id] = t
        let a = await t.value
        asked[id] = nil
        if made.count > 800 { made.removeAll() }
        if let a { made[id] = a }
        return a
    }
}

/// Anime that people watch these days and then the best known of all, from AniList; the add-ons speak IMDb's numbers.
enum Anime {
    static func rows() async -> [[Item]] {
        let file = Files.url("anime.json", cache: true)
        let kept = { (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode([[Item]].self, from: $0) } }
        if Files.age(file) < 6 * 3600, let k = kept() { return k }
        if let r = await famous() { if let d = try? JSONEncoder().encode(r) { try? d.write(to: file, options: .atomic) }; return r }
        return kept() ?? [[], []]
    }
    /// The name of the whole series, for an entry that is one season of it.
    static func whole(_ n: String) -> String {
        let cuts = [" season ", " 2nd season", " 3rd season", " second season", " final season", " part ", " cour "].compactMap { n.range(of: $0, options: .caseInsensitive)?.lowerBound }.filter { n.distance(from: n.startIndex, to: $0) > 2 }
        return String(n[..<(cuts.min() ?? n.endIndex)]).trimmingCharacters(in: CharacterSet(charactersIn: ": -")).replacingOccurrences(of: " (TV)", with: "")
    }
    private static func famous() async -> [[Item]]? {
        let q = """
        fragment f on Media{id title{romaji english} startDate{year} bannerImage coverImage{extraLarge}}
        {now:Page(perPage:50){media(type:ANIME,format_in:[TV,ONA],sort:TRENDING_DESC,isAdult:false,popularity_greater:100000,status_not:NOT_YET_RELEASED){...f}}
        top:Page(perPage:50){media(type:ANIME,format_in:[TV,ONA],sort:POPULARITY_DESC,isAdult:false){...f}}
        filmnow:Page(perPage:10){media(type:ANIME,format:MOVIE,sort:TRENDING_DESC,isAdult:false,popularity_greater:100000,status_not:NOT_YET_RELEASED){...f}}
        film:Page(perPage:50){media(type:ANIME,format:MOVIE,sort:POPULARITY_DESC,isAdult:false){...f}}}
        """
        guard let d = await Net.post("https://graphql.anilist.co", ["query": q])?["data"], d.exists else { return nil }
        let shows = Array(d["now"]["media"].a.prefix(24)) + d["top"]["media"].a, films = d["filmnow"]["media"].a + d["film"]["media"].a
        let ids = Array(Set((shows + films).map { $0["id"].i }))
        var imdb: [Int: String] = [:]
        for at in stride(from: 0, to: ids.count, by: 90) {
            for e in await Net.post("https://arm.haglund.dev/api/v2/ids", ids[at..<min(at + 90, ids.count)].map { ["anilist": $0] })?.a ?? [] where e["imdb"].s.hasPrefix("tt") { imdb[e["anilist"].i] = e["imdb"].s }
        }
        func row(_ list: [J], _ type: String) -> [Item] {
            var out: [(Item, Int)] = []
            for m in list {
                guard let id = imdb[m["id"].i] else { continue }
                let year = m["startDate"]["year"].i, name = m["title"]["english"].s.isEmpty ? m["title"]["romaji"].s : m["title"]["english"].s
                var i = Item(id: id, type: type, name: type == "series" ? whole(name) : name)
                i.poster = m["coverImage"]["extraLarge"].s; i.bg = m["bannerImage"].s; i.year = year > 0 ? "\(year)" : ""
                // Seasons of one series are one card, which looks like the first of them.
                if let k = out.firstIndex(where: { $0.0.id == id }) { if year < out[k].1 { out[k] = (i, year) } } else { out.append((i, year)) }
            }
            return out.map(\.0)
        }
        let r = [row(shows, "series"), row(films, "movie")]
        return r.allSatisfy { $0.count >= 10 } ? r : nil
    }
    /// What MyAnimeList's members give it; of a series, its first season.
    static func score(_ type: String, _ id: String) async -> String {
        guard let list = await Net.get("https://arm.haglund.dev/api/v2/imdb?id=\(id)")?.a.filter({ $0["myanimelist"].i > 0 }) else { return "" }
        let film = type == "movie"
        func rank(_ e: J) -> (Int, Int, Int) { ((e["media"].s == "MOVIE") == film ? 0 : 1, e["thetvdb-season"].exists ? max(0, e["thetvdb-season"].i - 1) : 0, e["myanimelist"].i) }
        guard let e = list.min(by: { rank($0) < rank($1) }), let page = await Net.text("https://myanimelist.net/anime/\(e["myanimelist"].i)"),
              let at = page.range(of: "score-label"), let open = page[at.upperBound...].firstIndex(of: ">") else { return "" }
        let v = page[page.index(after: open)...].prefix { $0 != "<" }.trimmingCharacters(in: .whitespacesAndNewlines)
        return Double(v) != nil ? v : ""
    }
}

// ---------------------------------------------------------------- sources

struct Source: Identifiable {
    let id = UUID()
    let url: String
    let addon: String
    let title: String
    let res: Int
    let score: Int
    let headers: [String: String]
    let file: String
    let hash: String
    let size: Double
    let seeds: Int
    /// What an add-on says of sources that are alike from one episode to the next.
    let group: String
    var torrent: Bool { url.hasPrefix("torrent:") }

    init?(_ s: J, addon: String, want: Int? = nil) {
        let info = s["infoHash"].s.lowercased()
        if s["url"].s.hasPrefix("http") { url = s["url"].s } else {
            guard Prefs.torrentsOn, info.count == 40, info.allSatisfy(\.isHexDigit) else { return nil }
            let tr = s["sources"].a.map(\.s).filter { $0.hasPrefix("tracker:") }.prefix(20).map { "&tr=" + Net.enc(String($0.dropFirst(8))) }.joined()
            url = "torrent:\(info)?file=" + (s["fileIdx"].exists ? "\(s["fileIdx"].i)" : "") + tr
        }
        self.addon = addon
        let hints = s["behaviorHints"]
        group = hints["bingeGroup"].s
        file = hints["filename"].s; hash = hints["videoHash"].s
        headers = hints["proxyHeaders"]["request"].dict.compactMapValues { $0 as? String }
        title = [s["name"].s, s["title"].s.isEmpty ? s["description"].s : s["title"].s].filter { !$0.isEmpty }.joined(separator: "\n")
        let words = title
        func number(_ p: String) -> String? { words.range(of: p, options: .regularExpression).map { String(words[$0]) } }
        seeds = number("👤\\s*\\d+").flatMap { Int($0.filter(\.isNumber)) } ?? -1
        let said = number("💾\\s*[\\d.]+\\s*[GMT]B") ?? ""
        let told = (Double(said.filter { $0.isNumber || $0 == "." }) ?? 0) * (said.contains("TB") ? 1e12 : said.contains("GB") ? 1e9 : 1e6)
        size = hints["videoSize"].d > 0 ? hints["videoSize"].d : told
        let low = (title + " " + file).lowercased()
        func has(_ w: String...) -> Bool { w.contains { low.contains($0) } }
        res = has("2160", "4k", "uhd") ? 2160 : has("1440") ? 1440 : has("1080") ? 1080 : has("720") ? 720 : has("480", "576", "360") ? 480 : 0
        let want = want ?? Prefs.shared.quality
        var v = res == 0 ? 20 : res == want ? 100 : res < want ? 70 - (want - res) / 40 : 45 - (res - want) / 60
        if has("⚡", "[rd+]", "[tb+]", "[pm+]", "[ad+]", "cached") { v += 60 }
        // Made with a camera in a cinema.
        if has("cam", "telesync", "hdts") && !has("camera", "cameron", "campaign") { v -= 80 }
        if has("download]", "uncached") { v -= 90 }
        if s["url"].s.isEmpty {
            // What many people have comes quickly, and a smaller file sooner than a large one.
            v += seeds < 0 ? -15 : seeds == 0 ? -70 : seeds < 5 ? -30 : seeds < 20 ? -10 : min(8, seeds / 40)
            let gb = size / 1e9
            v -= gb > 20 ? 40 : gb > 8 ? 18 : gb > 4 ? 6 : 0
        }
        score = v
    }
}
struct Found { var list: [Source] = []; var torrents = 0 }

enum Sources {
    /// Every add-on is asked at once; what arrives is shown at once.
    @MainActor static func find(_ type: String, _ video: String, anime: Bool = false) -> AsyncStream<Found> {
        let want = Prefs.shared.wanted(type, anime: anime)
        let asks = Store.shared.addons.filter { $0.supports("stream", type, video) }
        return AsyncStream { out in
            let t = Task {
                var all = Found()
                await withTaskGroup(of: Found.self) { g in
                    for a in asks {
                        g.addTask {
                            let s = await Net.get(a.link("stream", type, video), timeout: 20)?["streams"].a ?? []
                            return Found(list: s.compactMap { Source($0, addon: a.name, want: want) }, torrents: s.filter { !$0["infoHash"].s.isEmpty && $0["url"].s.isEmpty }.count)
                        }
                    }
                    for await f in g {
                        all.list = (all.list + f.list).enumerated().sorted { ($0.element.score, -$0.offset) > ($1.element.score, -$1.offset) }.map(\.element)
                        all.torrents += f.torrents
                        out.yield(all)
                    }
                }
                out.finish()
            }
            out.onTermination = { _ in t.cancel() }
        }
    }
}

/// The source that a title was last watched from.
enum Same {
    private static let key = "sameSources"
    static func keep(_ s: Source, for id: String, want: Int) {
        var all = UserDefaults.standard.dictionary(forKey: key) as? [String: [String]] ?? [:]
        if all.count > 300 { all = [:] }
        all[id] = [s.addon, s.group, s.url, "\(want)"]; UserDefaults.standard.set(all, forKey: key)
    }
    /// Another wish for the quality since then begins anew.
    static func pick(_ l: [Source], for id: String, want: Int) -> Source? {
        guard let k = (UserDefaults.standard.dictionary(forKey: key) as? [String: [String]])?[id], k.count == 4, k[3] == "\(want)" else { return nil }
        return l.first { $0.url == k[2] } ?? (k[1].isEmpty ? nil : l.first { $0.addon == k[0] && $0.group == k[1] })
    }
}

struct Subtitle: Identifiable { let id: String; let url: String; let lang: String; let addon: String }
enum Subtitles {
    @MainActor static func find(_ type: String, _ video: String, _ src: Source) async -> [Subtitle] {
        var extra: [(String, String)] = []
        if !src.hash.isEmpty { extra.append(("videoHash", src.hash)) }
        if src.size > 0 { extra.append(("videoSize", "\(Int(src.size))")) }
        if !src.file.isEmpty { extra.append(("filename", src.file)) }
        let asks = Store.shared.addons.filter { $0.supports("subtitles", type, video) }
        let lists = await withTaskGroup(of: (Int, [Subtitle]).self) { g in
            for (n, a) in asks.enumerated() {
                g.addTask {
                    let l = await Net.get(a.link("subtitles", type, video, extra))?["subtitles"].a ?? []
                    return (n, l.filter { $0["url"].s.hasPrefix("http") }.enumerated().map { Subtitle(id: "\(n).\($0.offset)", url: $0.element["url"].s, lang: $0.element["lang"].s.lowercased(), addon: a.name) })
                }
            }
            var all: [(Int, [Subtitle])] = []
            for await l in g { all.append(l) }
            return all
        }
        return lists.sorted { $0.0 < $1.0 }.flatMap(\.1)
    }
}
enum Lang {
    private static let two = ["ara": "ar", "eng": "en", "jpn": "ja", "fre": "fr", "fra": "fr", "ger": "de", "deu": "de", "spa": "es", "ita": "it", "tur": "tr", "kor": "ko", "chi": "zh", "zho": "zh", "rus": "ru", "por": "pt", "pob": "pt", "hin": "hi", "urd": "ur", "per": "fa", "fas": "fa", "ind": "id", "dut": "nl", "nld": "nl", "swe": "sv", "pol": "pl"]
    static func short(_ s: String) -> String { let l = s.lowercased(); return two[l] ?? String(l.prefix(2)) }
    static func same(_ a: String, _ b: String) -> Bool { !a.isEmpty && short(a) == short(b) }
    static func name(_ s: String) -> String { s.isEmpty ? L("غير معروفة", "Unknown") : Locale(identifier: Prefs.shared.lang).localizedString(forLanguageCode: short(s)) ?? s }
}
