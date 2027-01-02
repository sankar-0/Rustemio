import SwiftUI
import AVFoundation

final class AppDelegate: NSObject, UIApplicationDelegate {
    /// Films lie down, the rest stands.
    func application(_ a: UIApplication, didFinishLaunchingWithOptions o: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        // A server that hangs up while something is being written to it must not end the app.
        signal(SIGPIPE, SIG_IGN)
        #if DEBUG
        signal(SIGPIPE) { _ in var t = Array("== signal 13, ignored\n".utf8); write(2, &t, t.count) }
        for s in [SIGSEGV, SIGBUS, SIGABRT, SIGILL, SIGTRAP, SIGTERM] {
            signal(s) { n in
                var t = Array("== signal \(n)\n".utf8); write(2, &t, t.count)
                var f = [UnsafeMutableRawPointer?](repeating: nil, count: 64)
                backtrace_symbols_fd(&f, backtrace(&f, 64), 2)
                signal(n, SIG_DFL); raise(n)
            }
        }
        #endif
        Look.load()
        return true
    }
    static var turn: UIInterfaceOrientationMask = UIDevice.current.userInterfaceIdiom == .pad ? .all : .portrait
    func application(_ a: UIApplication, supportedInterfaceOrientationsFor w: UIWindow?) -> UIInterfaceOrientationMask { Self.turn }
    @MainActor static func orient(_ m: UIInterfaceOrientationMask) {
        guard UIDevice.current.userInterfaceIdiom != .pad else { return }
        turn = m
        guard let s = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first else { return }
        for w in s.windows { w.rootViewController?.setNeedsUpdateOfSupportedInterfaceOrientations() }
        s.requestGeometryUpdate(.iOS(interfaceOrientations: m)) { _ in }
    }
}

@main struct RustemioApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var prefs = Prefs.shared
    @StateObject private var store = Store.shared
    @StateObject private var stage = Stage.shared
    @StateObject private var hearts = Hearts.shared
    @Environment(\.scenePhase) private var phase
    var body: some Scene {
        WindowGroup {
            let _ = Ink.dress()
            Root()
                .font(Ink.f(.body))
                .environmentObject(prefs).environmentObject(store).environmentObject(stage).environmentObject(hearts)
                .environment(\.layoutDirection, prefs.lang == "ar" ? .rightToLeft : .leftToRight)
                .environment(\.locale, Locale(identifier: prefs.lang))
                .preferredColorScheme(.dark).tint(.white)
                .id(prefs.lang)
        }
        .onChange(of: phase) { p in if p == .active { Engine.shared.wake(); Party.shared.wake(); Task { await store.refresh() } } }
    }
}

/// What is asked to be played. The player covers everything else.
@MainActor final class Stage: ObservableObject {
    static let shared = Stage()
    struct Play: Identifiable { let id = UUID(); var item: Item; let video: String; var label: String; var episodes: [Episode] = []; var source: Source? }
    @Published var play: Play?
}

struct Root: View {
    @EnvironmentObject var stage: Stage
    @EnvironmentObject var prefs: Prefs
    @State private var tab = Root.start
    @State private var path: [Item] = []
    private static var start: Int {
        #if DEBUG
        return UserDefaults.standard.integer(forKey: "tab")
        #else
        return 0
        #endif
    }
    var body: some View {
        TabView(selection: $tab) {
            NavigationStack(path: $path) { HomeView().goes() }.tabItem { Label(L("الرئيسية", "Home"), systemImage: "house.fill") }.tag(0)
            NavigationStack { SearchView().goes() }.tabItem { Label(L("بحث", "Search"), systemImage: "magnifyingglass") }.tag(1)
            NavigationStack { LibraryView().goes() }.tabItem { Label(L("مكتبتي", "Library"), systemImage: "books.vertical.fill") }.tag(2)
            NavigationStack {
                #if DEBUG
                if UserDefaults.standard.string(forKey: "screen") == "profile" { ProfileView() } else if UserDefaults.standard.string(forKey: "screen") == "party" { PartyView() } else if UserDefaults.standard.string(forKey: "screen") == "subs" { SubSettings() } else if UserDefaults.standard.string(forKey: "screen") == "service" { ServiceView(i: 0) } else if UserDefaults.standard.string(forKey: "screen") == "around" { ScrollView { AroundView(item: Item(id: "tt0241527", type: "movie", name: "Harry Potter and the Sorcerer's Stone")) } } else { SettingsView() }
                #else
                SettingsView()
                #endif
            }.tabItem { Label(L("الإعدادات", "Settings"), systemImage: "gearshape.fill") }.tag(3)
        }
        .overlay(alignment: .top) { PartyNote() }
        .fullScreenCover(item: $stage.play) { PlayerView(play: $0) }
        #if DEBUG
        .task {
            setvbuf(stdout, nil, _IONBF, 0)
            if let a = UserDefaults.standard.string(forKey: "addon") { print("add-on", await Store.shared.install(a)) }
            Probe.run { path = [$0] }
        }
        #endif
    }
}
extension View {
    func goes() -> some View { navigationDestination(for: Item.self) { DetailView(item: $0) } }
}

#if DEBUG
/// For the checks that run on GitHub: opens a screen by itself.
@MainActor enum Probe {
    static func run(_ open: (Item) -> Void) {
        func item(_ k: String) -> Item? {
            guard let p = UserDefaults.standard.string(forKey: k)?.split(separator: "/"), p.count == 2 else { return nil }
            return Item(id: String(p[1]), type: String(p[0]), name: String(p[1]))
        }
        if let c = UserDefaults.standard.string(forKey: "room") { Party.shared.start(c == "new" ? nil : c) }
        if let i = item("open") { open(i) }
        if let i = item("play") { Stage.shared.play = Stage.Play(item: i, video: UserDefaults.standard.string(forKey: "video") ?? i.id, label: "") }
        if let u = UserDefaults.standard.string(forKey: "film") {
            let i = Item(id: "tt0063350", type: "movie", name: "Night of the Living Dead")
            Stage.shared.play = Stage.Play(item: i, video: i.id, label: "", source: Source(J(["url": u, "name": "Test 1080p"]), addon: "Test"))
        }
    }
}
#endif
