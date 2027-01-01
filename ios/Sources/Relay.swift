import Foundation
import Network
import CryptoKit
import CommonCrypto

/// The same road as in src/relay.rs: two public relays (MQTT) at once, and everything sealed with a key made from the
/// room's code, which the relays never see.
struct Seal {
    private let key: SymmetricKey
    let topic: String
    static let letters = Array("ABCDEFGHJKMNPQRSTUVWXYZ23456789")
    static func newCode() -> String { var g = SystemRandomNumberGenerator(); return String((0..<10).map { _ in letters.randomElement(using: &g)! }) }
    static func show(_ c: String) -> String { c.count == 10 ? "\(c.prefix(5))-\(c.suffix(5))" : c }
    /// The code in what was typed, or in a whole invitation.
    static func find(_ s: String) -> String? {
        func tidy(_ w: String) -> String? { let c = w.filter { $0 != "-" }.uppercased(); return c.count == 10 && c.allSatisfy { letters.contains($0) } ? c : nil }
        let words = s.split { !($0.isASCII && ($0.isLetter || $0.isNumber)) && $0 != "-" }.map(String.init)
        return words.filter { $0.contains("-") }.compactMap(tidy).first ?? tidy(s.filter { !$0.isWhitespace })
    }
    /// Slow on purpose: see the Windows side.
    init?(_ code: String) {
        var k = [UInt8](repeating: 0, count: 32)
        let salt = Array("rustemio party 1".utf8)
        guard CCKeyDerivationPBKDF(CCPBKDFAlgorithm(kCCPBKDF2), code, code.utf8.count, salt, salt.count, CCPseudoRandomAlgorithm(kCCPRFHmacAlgSHA256), 300_000, &k, 32) == kCCSuccess else { return nil }
        key = SymmetricKey(data: SHA256.hash(data: k + Array("key".utf8)))
        topic = "rustemio/party/" + SHA256.hash(data: k + Array("topic".utf8)).prefix(16).map { String(format: "%02x", $0) }.joined()
    }
    func close(_ d: Data) -> Data? {
        guard let b = try? AES.GCM.seal(d, using: key) else { return nil }
        return Data(b.nonce) + b.tag + b.ciphertext
    }
    func open(_ d: Data) -> Data? {
        let d = Data(d)
        guard d.count >= 29, let n = try? AES.GCM.Nonce(data: d[0..<12]), let b = try? AES.GCM.SealedBox(nonce: n, ciphertext: d[28...], tag: d[12..<28]) else { return nil }
        return try? AES.GCM.open(b, using: key)
    }
}

final class Line {
    private let relays: [Relay]
    /// `got` is called on the main thread with every message that opens, and with nothing when a relay has been reached.
    init(_ seal: Seal, got: @escaping (Data?) -> Void) { relays = ["broker.emqx.io", "broker.hivemq.com"].map { Relay($0, seal, got) }; relays.forEach { $0.start() } }
    func send(_ d: Data) { relays.forEach { $0.send(d) } }
    func stop() { relays.forEach { $0.stop() } }
    func wake() { relays.forEach { $0.wake() } }
}

private final class Relay {
    private let host: String, seal: Seal, got: (Data?) -> Void
    private let queue = DispatchQueue(label: "relay")
    private var c: NWConnection?
    private var buf = Data(), up = false, over = false, wait = 1.0, heard = Date(), pings: DispatchSourceTimer?

    init(_ h: String, _ s: Seal, _ g: @escaping (Data?) -> Void) { host = h; seal = s; got = g }
    private static func packet(_ kind: UInt8, _ body: Data) -> Data {
        var d = Data([kind]), n = body.count
        repeat { let b = UInt8(n % 128); n /= 128; d.append(n > 0 ? b | 128 : b) } while n > 0
        return d + body
    }
    private static func text(_ s: String) -> Data { Data([UInt8(s.utf8.count >> 8), UInt8(s.utf8.count & 255)]) + Data(s.utf8) }

    func start() { queue.async { self.connect() } }
    /// After the phone was asleep the connection may be dead without having said so.
    func wake() { queue.async { if Date().timeIntervalSince(self.heard) > 15 { self.wait = 1; self.fail(self.c) } } }
    private func connect() {
        guard !over else { return }
        buf = Data(); up = false; heard = Date()
        let c = NWConnection(host: NWEndpoint.Host(host), port: 8883, using: .tls)
        self.c = c
        c.stateUpdateHandler = { [weak self, weak c] s in
            guard let self, let c, c === self.c else { return }
            switch s {
            case .ready:
                let hello = Self.text("MQTT") + Data([4, 2, 0, 40]) + Self.text("r" + String(UInt64.random(in: 1...UInt64.max), radix: 16))
                c.send(content: Self.packet(0x10, hello) + Self.packet(0x82, Data([0, 1]) + Self.text(self.seal.topic) + Data([0])), completion: .idempotent)
                self.read(c)
            case .failed, .waiting: self.fail(c)
            default: break
            }
        }
        c.start(queue: queue)
        let t = DispatchSource.makeTimerSource(queue: queue)
        t.schedule(deadline: .now() + 15, repeating: 15)
        t.setEventHandler { [weak self, weak c] in
            guard let self, let c, c === self.c else { return }
            if Date().timeIntervalSince(self.heard) > 50 || !self.up { self.fail(c) } else { c.send(content: Self.packet(0xc0, Data()), completion: .idempotent) }
        }
        pings?.cancel(); pings = t; t.resume()
    }
    private func fail(_ old: NWConnection?) {
        guard let old, old === c else { return }
        c = nil; up = false; pings?.cancel(); pings = nil; old.cancel()
        guard !over else { return }
        queue.asyncAfter(deadline: .now() + wait) { [weak self] in if let self, self.c == nil { self.connect() } }
        wait = min(wait * 2, 20)
    }
    private func read(_ c: NWConnection) {
        c.receive(minimumIncompleteLength: 1, maximumLength: 65536) { [weak self, weak c] d, _, end, e in
            guard let self, let c, c === self.c else { return }
            if let d { self.heard = Date(); self.buf.append(d); if !self.parse() { self.fail(c); return } }
            if end || e != nil { self.fail(c) } else { self.read(c) }
        }
    }
    /// Takes what is complete; false when the relay turns us away.
    private func parse() -> Bool {
        while buf.count >= 2 {
            let b = [UInt8](buf.prefix(5))
            var n = 0, at = 1, whole = false
            while at < b.count { n |= Int(b[at] & 127) << (7 * (at - 1)); at += 1; if b[at - 1] < 128 { whole = true; break } }
            if !whole { return b.count < 5 }
            if n > 65536 { return false }
            guard buf.count >= at + n else { return true }
            let body = Data(buf.dropFirst(at).prefix(n))
            buf = Data(buf.dropFirst(at + n))
            switch b[0] >> 4 {
            case 2: if body.count < 2 || body[1] != 0 { return false }
            case 9:
                if body.count < 3 || body[2] >= 128 { return false }
                up = true; wait = 1; DispatchQueue.main.async { self.got(nil) }
            case 3 where body.count > 2:
                let skip = 2 + (Int(body[0]) << 8 | Int(body[1]))
                if body.count > skip, let m = seal.open(body.dropFirst(skip)) { DispatchQueue.main.async { self.got(m) } }
            default: break
            }
        }
        return true
    }
    func send(_ d: Data) { queue.async { if self.up { self.c?.send(content: Self.packet(0x30, Self.text(self.seal.topic) + d), completion: .idempotent) } } }
    func stop() {
        queue.async {
            self.over = true; self.pings?.cancel()
            // The goodbye goes out first.
            self.c?.send(content: Self.packet(0xe0, Data()), completion: .contentProcessed { _ in self.c?.cancel(); self.c = nil })
        }
    }
}
