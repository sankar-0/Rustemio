import Foundation
import Network

/// Torrents, played from an address on the phone itself. Nothing of them stays once the player is closed.
@MainActor final class Engine {
    static let shared = Engine()
    struct Ready { let url: String, name: String, size: Double }
    struct Trouble: Error { let text: String }
    private var base: Task<String?, Never>?
    private var turn = 0
    private let net = NWPathMonitor()
    private init() { net.start(queue: DispatchQueue(label: "net")) }

    private func address() async -> String? {
        if base == nil {
            let dir = Files.url("t", cache: true).deletingLastPathComponent().path
            base = Task.detached { rustemio_engine_start(dir).map { String(cString: $0) } }
        }
        return await base!.value
    }
    /// Subtitles and the pages around a title, which the engine has from Rustemio for Windows.
    func ask(_ what: String, _ body: [String: Any], timeout: TimeInterval = 30) async -> J? {
        guard let b = await address() else { return nil }
        return await Net.post("\(b)/\(what)", body, timeout: timeout)
    }
    /// What may be started now; nil when it may.
    func no(_ s: Source) -> String? {
        guard s.torrent else { return nil }
        if !Prefs.shared.cellular, net.currentPath.isExpensive { return L("التورنت مسموح على الواي فاي بس، تقدر تغيّرها من الإعدادات", "Torrents are for Wi-Fi only; Settings can change that") }
        return nil
    }
    static var room: Double { Double((try? Files.url("t", cache: true).deletingLastPathComponent().resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey]).volumeAvailableCapacityForImportantUsage) ?? 0) }

    func open(_ s: Source) async throws -> Ready {
        if let n = no(s) { throw Trouble(text: n) }
        turn += 1
        let n = turn, path = s.url.dropFirst("torrent:".count).split(separator: "?", maxSplits: 1)
        guard let b = await address(), let hash = path.first else { throw Trouble(text: L("محرك التورنت ما اشتغل", "The torrent engine did not start")) }
        guard let j = await Net.get("\(b)/open/\(hash)?turn=\(n)&" + (path.count > 1 ? path[1] : ""), timeout: 70, fresh: true) else { throw Trouble(text: L("ما لقينا أحد يعطينا هذا التورنت", "Nobody is giving this torrent")) }
        // The system keeps a little for itself.
        if j["size"].d > Engine.room - 500_000_000 { close(); throw Trouble(text: L("مساحة الجوال ما تكفي هذا المصدر", "There is no room on the phone for this source")) }
        return Ready(url: "\(b)/play/\(hash)/\(j["file"].i)", name: j["name"].s, size: j["size"].d)
    }
    /// How it is coming along, in a few words.
    func words(_ s: Source) async -> String {
        guard let b = await address() else { return "" }
        let j = await Net.get("\(b)/stats/\(PartyShare.hash(in: s))", timeout: 3, fresh: true) ?? J(nil)
        if j["state"].s == "looking" { return L("ندوّر أحد عنده الفيلم…", "Looking for people who have it…") }
        return String(j["peers"].i) + L(" متصل", " connected") + "  ·  " + "\u{2066}" + String(format: "%.1f MB/s", j["speed"].d) + "\u{2069}"
    }
    func close() {
        turn += 1
        guard base != nil else { return }
        let n = turn
        Task { if let b = await address() { _ = await Net.get("\(b)/only/\(String(repeating: "0", count: 40))?turn=\(n)", timeout: 10, fresh: true) } }
    }
    func wake() { if base != nil { rustemio_engine_wake() } }
}
