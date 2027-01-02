import UIKit
import Libmpv

/// MoltenVK sets the size to 1x1 for a moment, which would flicker; and the switch to HDR works from the main thread only.
final class MetalLayer: CAMetalLayer {
    override var drawableSize: CGSize {
        get { super.drawableSize }
        set { if newValue.width > 1 && newValue.height > 1 { super.drawableSize = newValue } }
    }
    override var wantsExtendedDynamicRangeContent: Bool {
        get { super.wantsExtendedDynamicRangeContent }
        set { if Thread.isMainThread { super.wantsExtendedDynamicRangeContent = newValue } else { DispatchQueue.main.async { super.wantsExtendedDynamicRangeContent = newValue } } }
    }
}

/// mpv itself. Everything is asked on a queue of its own, so that the main thread never waits for it.
final class Mpv {
    enum News { case number(String, Double), flag(String, Bool), tracks(String), text(String), chapters(String), loaded, ended, failed(String) }
    private var h: OpaquePointer?
    private var layer: MetalLayer?
    private var started = false
    private var last: Double = -1
    private let queue = DispatchQueue(label: "mpv", qos: .userInitiated)
    /// Called on the main thread.
    var news: ((News) -> Void)?

    /// What is asked before there is a place to draw waits for it.
    init() { queue.suspend() }

    func start(_ l: MetalLayer, _ options: [String: String]) {
        guard !started else { return }
        started = true; layer = l
        defer { queue.resume() }
        guard let m = mpv_create() else { news?(.failed("mpv")); return }
        mpv_set_option(m, "wid", MPV_FORMAT_INT64, &layer)
        var all = ["vo": "gpu-next", "gpu-api": "vulkan", "gpu-context": "moltenvk", "video-rotate": "no", "idle": "yes", "keep-open": "no",
                   "cache": "yes", "demuxer-max-bytes": "150MiB", "demuxer-max-back-bytes": "30MiB", "demuxer-readahead-secs": "60", "network-timeout": "20",
                   "sub-font": "Geeza Pro", "sub-bold": "yes", "sub-border-size": "2.4", "sub-ass-override": "scale", "subs-fallback": "no", "sub-auto": "no", "sub-visibility": "no"]
        #if targetEnvironment(simulator)
        all["hwdec"] = "no"
        #else
        all["hwdec"] = "videotoolbox"
        #endif
        // This build of mpv does not look at certificates unless it is told to, and has none of its own.
        if let p = Bundle.main.path(forResource: "cacert", ofType: "pem") { all["tls-ca-file"] = p; all["tls-verify"] = "yes" }
        for (k, v) in all.merging(options, uniquingKeysWith: { $1 }) {
            let e = mpv_set_option_string(m, k, v)
            if e < 0 { print("mpv option \(k): \(String(cString: mpv_error_string(e)))") }
        }
        #if DEBUG
        mpv_request_log_messages(m, "warn")
        #endif
        guard mpv_initialize(m) >= 0 else { mpv_terminate_destroy(m); news?(.failed("mpv")); return }
        for n in ["time-pos", "duration", "demuxer-cache-time"] { mpv_observe_property(m, 0, n, MPV_FORMAT_DOUBLE) }
        for n in ["pause", "paused-for-cache", "seeking"] { mpv_observe_property(m, 0, n, MPV_FORMAT_FLAG) }
        for n in ["track-list", "sub-text", "chapter-list"] { mpv_observe_property(m, 0, n, MPV_FORMAT_NONE) }
        h = m
        // Kept alive until `close`, whatever the screen does.
        mpv_set_wakeup_callback(m, { c in if let c { Unmanaged<Mpv>.fromOpaque(c).takeUnretainedValue().wake() } }, Unmanaged.passRetained(self).toOpaque())
    }
    func close() {
        news = nil
        if !started { started = true; queue.resume(); return }
        queue.async { [self] in
            guard let m = h else { return }
            h = nil
            mpv_set_wakeup_callback(m, nil, nil)
            mpv_terminate_destroy(m)
            DispatchQueue.main.async { self.layer = nil }
            Unmanaged.passUnretained(self).release()
        }
    }
    func run(_ args: String...) {
        queue.async { [self] in
            guard let h else { return }
            var c: [UnsafePointer<CChar>?] = args.map { UnsafePointer(strdup($0)) } + [nil]
            let e = mpv_command(h, &c)
            for p in c { free(UnsafeMutablePointer(mutating: p)) }
            if e < 0 { print("mpv \(args.first ?? ""): \(String(cString: mpv_error_string(e)))") }
        }
    }
    func set(_ name: String, _ value: String) { queue.async { [self] in if let h { mpv_set_property_string(h, name, value) } } }

    private func wake() { queue.async { [self] in drain() } }
    private func tell(_ n: News) { DispatchQueue.main.async { self.news?(n) } }
    private func drain() {
        while let h, let e = mpv_wait_event(h, 0)?.pointee, e.event_id != MPV_EVENT_NONE {
            switch e.event_id {
            case MPV_EVENT_PROPERTY_CHANGE:
                guard let p = e.data?.assumingMemoryBound(to: mpv_event_property.self).pointee else { continue }
                let name = String(cString: p.name)
                if let what = [ "track-list": News.tracks, "sub-text": News.text, "chapter-list": News.chapters ][name] {
                    let s = mpv_get_property_string(h, name)
                    tell(what(s.map { String(cString: $0) } ?? "")); if let s { mpv_free(s) }
                } else if p.format == MPV_FORMAT_DOUBLE, let v = p.data?.assumingMemoryBound(to: Double.self).pointee {
                    // Every frame has its time; the screen needs a few in a second.
                    if name == "time-pos" { if abs(v - last) < 0.2 { continue }; last = v }
                    tell(.number(name, v))
                } else if p.format == MPV_FORMAT_FLAG, let v = p.data?.assumingMemoryBound(to: Int32.self).pointee { tell(.flag(name, v != 0)) }
            case MPV_EVENT_FILE_LOADED: last = -1; tell(.loaded)
            case MPV_EVENT_END_FILE:
                guard let f = e.data?.assumingMemoryBound(to: mpv_event_end_file.self).pointee else { continue }
                if f.reason == MPV_END_FILE_REASON_ERROR { tell(.failed(String(cString: mpv_error_string(f.error)))) } else if f.reason == MPV_END_FILE_REASON_EOF { tell(.ended) }
            case MPV_EVENT_LOG_MESSAGE:
                if let m = e.data?.assumingMemoryBound(to: mpv_event_log_message.self).pointee { print("mpv [\(String(cString: m.prefix))] \(String(cString: m.text))", terminator: "") }
            default: break
            }
        }
    }
}
