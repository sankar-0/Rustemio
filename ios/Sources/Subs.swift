import SwiftUI
import CoreText
import UniformTypeIdentifiers

/// A line of a subtitle, and when it is said.
struct Cue: Equatable {
    let at: Double, end: Double, text: String
    static func list(_ j: J) -> [Cue] { j.a.map { Cue(at: $0[0].d, end: $0[1].d, text: $0[2].s) } }
    /// Without what is there for those who cannot hear: [music], (sighs), JOHN:
    static func spoken(_ s: String) -> String {
        s.replacingOccurrences(of: "\\[[^\\]]*\\]|\\([^)]*\\)|♪[^♪\\n]*♪?", with: "", options: .regularExpression)
            .split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { l in l.contains { $0.isLetter || $0.isNumber } }.joined(separator: "\n")
    }
    /// Letters that people write in more than one way are one.
    static func plain(_ s: String) -> String {
        var t = s.lowercased().folding(options: .diacriticInsensitive, locale: nil)
        for (a, b) in [("أ", "ا"), ("إ", "ا"), ("آ", "ا"), ("ى", "ي"), ("ة", "ه"), ("ؤ", "و"), ("ئ", "ي"), ("ـ", "")] { t = t.replacingOccurrences(of: a, with: b) }
        return t
    }
}

/// How subtitles look. They are drawn by the app, so every kind looks the same.
enum Look {
    static let colors: [(String, String, Color)] = [("أبيض", "White", .white), ("أصفر", "Yellow", Color(red: 1, green: 0.88, blue: 0.3)), ("رمادي", "Grey", Color(white: 0.78)), ("سماوي", "Cyan", Color(red: 0.55, green: 0.9, blue: 1)), ("أخضر", "Green", Color(red: 0.6, green: 1, blue: 0.62))]
    static let fonts = ["", "thmanyah", "Geeza Pro", "Damascus", "Al Nile", "Farah", "Baghdad", "Mishafi", "Avenir Next"]
    private static var own: URL { Files.url("subtitle-font") }
    /// The user's own font is known to this app alone, and only while it runs.
    @discardableResult static func load() -> String? {
        guard let d = try? Data(contentsOf: own), let p = CGDataProvider(data: d as CFData), let f = CGFont(p), let n = f.postScriptName as String? else { return nil }
        CTFontManagerRegisterGraphicsFont(f, nil)
        return n
    }
    static func bring(_ u: URL) -> Bool {
        let may = u.startAccessingSecurityScopedResource(); defer { if may { u.stopAccessingSecurityScopedResource() } }
        guard let d = try? Data(contentsOf: u), d.count < 40 << 20, let p = CGDataProvider(data: d as CFData), CGFont(p) != nil, (try? d.write(to: own, options: .atomic)) != nil, let n = load() else { return false }
        Prefs.shared.subFont = n
        return true
    }
    static func font(_ size: Double) -> Font {
        let n = Prefs.shared.subFont
        if n == "thmanyah", let f = Ink.face(.bold) { return .custom(f, fixedSize: size) }
        return n.isEmpty || n == "thmanyah" ? .system(size: size, weight: .semibold) : .custom(n, fixedSize: size).weight(.semibold)
    }
}
struct SubText: View {
    let text: String
    /// Height of the picture, which the size goes by.
    let tall: Double
    @EnvironmentObject var prefs: Prefs
    var body: some View {
        let ar = text.unicodeScalars.contains { (0x600...0x6ff).contains($0.value) }
        let way = ar ? "\u{2067}" : "\u{2066}"
        let said = text.split(separator: "\n").map { way + String($0) + "\u{2069}" }.joined(separator: "\n")
        let color = Look.colors[min(max(0, prefs.subColor), Look.colors.count - 1)].2
        let e = prefs.subEdge
        let t = Text(said).font(Look.font(max(12, prefs.subSize * tall / 360))).multilineTextAlignment(.center).lineSpacing(2)
        ZStack {
            if e > 0 { ForEach(0..<8, id: \.self) { i in let w = Double(i) * .pi / 4; t.foregroundStyle(.black).offset(x: cos(w) * e, y: sin(w) * e) } }
            t.foregroundStyle(color)
        }
        .accessibilityElement(children: .ignore).accessibilityLabel(text)
        .padding(.horizontal, prefs.subBox ? 12 : 0).padding(.vertical, prefs.subBox ? 5 : 0)
        .background(.black.opacity(prefs.subBox ? 0.62 : 0), in: RoundedRectangle(cornerRadius: 9))
    }
}
/// The line of this moment, over the film.
struct SubLayer: View {
    @ObservedObject var m: PlayerModel
    let tall: Double
    let raised: Bool
    @EnvironmentObject var prefs: Prefs
    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.1)) { _ in
            let s = m.words()
            VStack { Spacer(); if !s.isEmpty { SubText(text: s, tall: tall) } }.frame(maxWidth: .infinity)
        }
        .padding(.horizontal, 70).padding(.bottom, max(prefs.subPos, raised ? 74 : 0)).allowsHitTesting(false)
    }
}

/// Where the intro, the recap and the credits are.
struct Segs {
    var intro: ClosedRange<Double>?, recap: ClosedRange<Double>?, outro: Double?
    func or(_ o: Segs) -> Segs { Segs(intro: intro ?? o.intro, recap: recap ?? o.recap, outro: outro ?? o.outro) }
    private static func span(_ a: Double, _ b: Double) -> ClosedRange<Double>? { b - a > 4 && b - a < 400 ? a...b : nil }
    /// From two open community databases.
    static func find(_ id: String, _ season: Int, _ n: Int) async -> Segs {
        guard id.hasPrefix("tt") else { return Segs() }
        let q = "imdb_id=\(id)&season=\(season)&episode=\(n)"
        async let a = Net.get("https://api.introdb.app/segments?\(q)", timeout: 8)
        async let b = Net.get("https://api.theintrodb.org/v2/media?\(q)", timeout: 8)
        func one(_ j: J?, _ k: String) -> J { let v = j?[k] ?? J(nil); return v.v is [Any] ? v[0] : v }
        func part(_ v: J) -> ClosedRange<Double>? { v["end_ms"].exists ? span(v["start_ms"].d / 1000, v["end_ms"].d / 1000) : nil }
        func start(_ v: J) -> Double? { let s = v["start_ms"].d / 1000; return s > 60 ? s : nil }
        let (x, y) = await (a, b)
        return Segs(intro: part(one(x, "intro")), recap: part(one(x, "recap")), outro: start(one(x, "outro"))).or(Segs(intro: part(one(y, "intro")), recap: part(one(y, "recap")), outro: start(one(y, "credits"))))
    }
    /// From the names of the file's own chapters.
    static func chapters(_ s: String) -> Segs {
        let c = J(data: Data(s.utf8)).a.map { ($0["time"].d, $0["title"].s.trimmingCharacters(in: .whitespaces).lowercased()) }
        func named(_ t: String, _ k: [String]) -> Bool { k.contains { $0 == t || ($0.count > 3 && t.contains($0)) } }
        func find(_ k: [String]) -> ClosedRange<Double>? { guard let i = c.firstIndex(where: { named($0.1, k) }), c.indices.contains(i + 1) else { return nil }; return span(c[i].0, c[i + 1].0) }
        return Segs(intro: find(["op", "intro", "opening", "main title", "title sequence", "مقدمة"]), recap: find(["recap", "previously"]),
                    outro: c.last { $0.0 > 60 && named($0.1, ["ed", "end", "credits", "ending", "outro"]) }?.0)
    }
}

/// Lays the subtitle on the film: the line that was just heard is picked from the list, or found by a word of it.
struct SyncSheet: View {
    @ObservedObject var m: PlayerModel
    @EnvironmentObject var prefs: Prefs
    @Environment(\.dismiss) private var dismiss
    @State private var text = ""
    @State private var mark = 0.0
    @State private var held = false
    private func heard() {
        mark = max(0, m.place - (m.paused ? 0 : 0.5))
        // In a room the film belongs to everyone.
        if !m.paused, !Party.shared.on { held = true; m.toggle() }
    }
    var body: some View {
        let all = m.syncLines, q = Cue.plain(text.trimmingCharacters(in: .whitespaces))
        let list = Array(all.enumerated()).filter { q.isEmpty || Cue.plain($0.element.text).contains(q) }
        let near = list.min { abs($0.element.at + m.delay - mark) < abs($1.element.at + m.delay - mark) }?.offset
        NavigationStack {
            ScrollViewReader { go in
                List {
                    Section {
                        HStack(spacing: 8) {
                            step("−0.5", -0.5); step("−0.1", -0.1)
                            VStack(spacing: 1) { Text(String(format: "%+.1f", m.delay)).font(Ink.f(.title3, .heavy).monospacedDigit()).environment(\.layoutDirection, .leftToRight); Text(L("ثانية", "seconds")).font(Ink.f(.caption2)).foregroundStyle(Ink.dim) }.frame(maxWidth: .infinity)
                            step("+0.1", 0.1); step("+0.5", 0.5)
                        }.environment(\.layoutDirection, .leftToRight)
                        HStack {
                            Button { heard(); if let near { withAnimation { go.scrollTo(near, anchor: .center) } } } label: { Label(L("سمعتها الآن", "I just heard it"), systemImage: "ear.fill").bold() }
                            Spacer()
                            Button(L("تصفير", "Reset")) { m.set(delay: 0) }.foregroundStyle(Ink.dim)
                        }.buttonStyle(.borderless)
                    } footer: {
                        Text(m.fitted ? L("الترجمة مضبوطة على توقيت الملف تلقائياً. إذا بقى فرق، اضغط الجملة اللي سمعتها.", "Already laid on the file's own times. If it is still off, tap the line you heard.")
                             : L("بالناقص تجي أبكر، وبالزايد تجي متأخرة. أو اضغط الجملة اللي سمعتها الآن وتنضبط لحالها.", "Minus is sooner, plus is later. Or tap the line you just heard and it falls into place."))
                    }.listRowBackground(Ink.card)
                    Section(L("أسطر الترجمة", "Lines")) {
                        if all.isEmpty { Text(m.syncing ? L("تتحمل الأسطر…", "Loading the lines…") : L("اختر ترجمة أول، أو خل الفيلم يمشي وتطلع أسطره هنا", "Pick a subtitle first, or let the film run and its lines appear here")).foregroundStyle(Ink.dim) }
                        else if list.isEmpty { Text(L("ما فيه سطر بهذه الكلمة", "No line has this word")).foregroundStyle(Ink.dim) }
                        ForEach(list, id: \.offset) { n, c in
                            row(c, n == near).id(n).listRowBackground(n == near ? Color.white.opacity(0.18) : Ink.card)
                        }
                    }.listRowBackground(Ink.card)
                }
                .scrollContentBackground(.hidden)
                .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: L("كلمة من الجملة، مثل: شكرا", "A word of the line, like: thanks"))
                .onAppear { heard(); m.readLines(); show(go) }
                .onChange(of: all.count) { _ in show(go) }
                .onChange(of: mark) { _ in show(go) }
            }
            .navigationTitle(L("المزامنة بالكلمات", "Sync by words")).navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(L("إغلاق", "Close")) { dismiss() } }; ToolbarItem(placement: .primaryAction) { Button { heard() } label: { Label(L("سمعتها الآن", "I just heard it"), systemImage: "ear.fill").labelStyle(.titleAndIcon) } } }
        }
        .onDisappear { if held, m.paused { m.toggle() } }
    }
    private func row(_ c: Cue, _ near: Bool) -> some View {
        Button { m.lay(c, on: mark); dismiss() } label: {
            HStack(alignment: .top, spacing: 12) {
                Text(PlayerView.time(c.at + m.delay)).font(Ink.f(.caption, .bold).monospacedDigit()).foregroundStyle(Ink.dim).frame(width: 56, alignment: .leading)
                Text(c.text.replacingOccurrences(of: "\n", with: " ")).font(Ink.f(.callout, near ? .bold : .regular)).foregroundStyle(.white).frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }
    private func show(_ go: ScrollViewProxy) {
        let t = mark - m.delay
        guard let n = m.syncLines.enumerated().min(by: { abs($0.element.at - t) < abs($1.element.at - t) })?.offset else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) { go.scrollTo(n, anchor: .center) }
    }
    private func step(_ s: String, _ d: Double) -> some View { Button { m.shift(d) } label: { Text(s).font(Ink.f(.subheadline, .bold).monospacedDigit()).frame(width: 54, height: 40).background(Color.white.opacity(0.1), in: Capsule()) }.buttonStyle(.borderless).foregroundStyle(.white) }
}

/// Everything about subtitles that the user may set; opened from Settings and from the player.
struct SubSettings: View {
    @EnvironmentObject var prefs: Prefs
    @State private var key = ""
    @State private var word = ""
    @State private var asking = false
    @State private var font = false
    @State private var brought = ""
    private static let langs = ["ara", "eng", "fre", "ger", "spa", "ita", "tur", "jpn", "kor", "hin", "urd", "ind"]
    var body: some View {
        List {
            Section {
                ZStack { LinearGradient(colors: [Color(red: 0.18, green: 0.2, blue: 0.28), Color(red: 0.05, green: 0.06, blue: 0.09)], startPoint: .top, endPoint: .bottom)
                    SubText(text: L("كذا يطلع شكل الترجمة\nفوق الفيلم", "This is how subtitles look\nover the film"), tall: 360) }.frame(height: 130).listRowInsets(EdgeInsets())
            }
            Section {
                Toggle(L("شغّل الترجمة تلقائياً", "Turn on by itself"), isOn: $prefs.subs)
                Picker(L("لغة الترجمة", "Language"), selection: $prefs.subLang) { ForEach(Self.langs, id: \.self) { Text(Lang.name($0)).tag($0) } }
                Toggle(L("مزامنة تلقائية مع الملف", "Sync with the file by itself"), isOn: $prefs.autoSync)
                Stepper(value: $prefs.subShift, in: -5...5, step: 0.1) { HStack { Text(L("تقديم وتأخير لكل الأعمال", "Sooner or later for everything")); Spacer(); Text(String(format: "%+.1f", abs(prefs.subShift) < 0.05 ? 0 : prefs.subShift)).monospacedDigit().foregroundStyle(Ink.dim).environment(\.layoutDirection, .leftToRight) } }
                Toggle(L("أخفِ أوصاف الأصوات [موسيقى]", "Hide sound notes [music]"), isOn: $prefs.quietNotes)
                Toggle(L("أشكال ترجمة الأنمي الأصلية", "Keep the styles of anime subtitles"), isOn: $prefs.ass)
            }.listRowBackground(Ink.card)
            Section {
                Toggle(L("ترجمة الذكاء الاصطناعي", "AI translation"), isOn: $prefs.ai)
                if prefs.ai {
                    Picker(L("متى تشتغل", "When"), selection: $prefs.aiWhen) { Text(L("إذا ما فيه ترجمة عربية", "When there is no Arabic")).tag("none"); Text(L("دايم أول خيار", "Always first")).tag("always"); Text(L("بس إذا اخترتها", "Only when I pick it")).tag("never") }
                    SecureField(L("مفتاح Gemini (اختياري)", "Gemini key (optional)"), text: $key).textInputAutocapitalization(.never).autocorrectionDisabled().onSubmit { save() }
                    HStack { Button(L("احفظ المفتاح", "Save the key")) { save() }.disabled(asking); Spacer(); if asking { ProgressView() } else { Text(word).font(Ink.f(.caption)).foregroundStyle(Ink.dim) } }
                }
            } footer: { Text(L("تترجم الترجمة الإنجليزية للعربي وأنت تتابع: جمل الترجمة تروح لقوقل، وما يروح معها شي عنك. بمفتاح Gemini حقك تصير أدق لأنها تفهم سياق الكلام، والمفتاح ينحفظ في جوالك بس.", "Turns the English subtitle into Arabic while you watch: its lines go to Google, and nothing about you goes with them. With your own Gemini key it follows the conversation; the key stays on this phone.")) }.listRowBackground(Ink.card)
            Section(L("الشكل", "Look")) {
                slide(L("الحجم", "Size"), $prefs.subSize, 14...40)
                slide(L("الارتفاع", "Height"), $prefs.subPos, 4...150)
                slide(L("الحواف السوداء", "Black edge"), $prefs.subEdge, 0...3, 0.5)
                Picker(L("اللون", "Colour"), selection: $prefs.subColor) { ForEach(Look.colors.indices, id: \.self) { i in Text(L(Look.colors[i].0, Look.colors[i].1)).tag(i) } }
                Toggle(L("خلفية غامقة", "Dark box"), isOn: $prefs.subBox)
                Picker(L("الخط", "Font"), selection: $prefs.subFont) {
                    ForEach(Look.fonts, id: \.self) { Text($0.isEmpty ? L("خط الجوال", "The phone's own") : $0 == "thmanyah" ? L("ثمانية", "Thmanyah") : $0).tag($0) }
                    if !Look.fonts.contains(prefs.subFont) { Text(prefs.subFont).tag(prefs.subFont) }
                }
                Button { font = true } label: { Label(L("ارفع خط من عندك", "Use a font of your own"), systemImage: "textformat") }
                if !brought.isEmpty { Text(brought).font(Ink.f(.footnote)).foregroundStyle(Ink.dim) }
                Button(L("رجّع الشكل الافتراضي", "Back to the default look")) { prefs.subSize = 22; prefs.subPos = 22; prefs.subEdge = 1.5; prefs.subColor = 0; prefs.subBox = false; prefs.subFont = "" }
            }.listRowBackground(Ink.card)
        }
        .toggleStyle(SwitchToggleStyle(tint: Color(red: 0.42, green: 0.46, blue: 0.56)))
        .scrollContentBackground(.hidden).background(Ink.bg.ignoresSafeArea())
        .navigationTitle(L("الترجمة", "Subtitles")).navigationBarTitleDisplayMode(.inline)
        .onAppear { key = Keychain.read("gemini") ?? "" }
        .sheet(isPresented: $font) {
            FilePicker { u in
                font = false
                guard let u else { return }
                brought = Look.bring(u) ? L("تم، الترجمة الآن بخط ", "Done. Subtitles now use ") + Prefs.shared.subFont : L("هذا الملف ما هو خط يقبله الآيفون. اختر ملف ttf أو otf، وإذا كان مضغوط zip فكّه أول من تطبيق الملفات.", "This is not a font that iPhone can use. Pick a ttf or otf file; open a zip in Files first.")
            }.ignoresSafeArea()
        }
    }
    private func slide(_ s: String, _ v: Binding<Double>, _ r: ClosedRange<Double>, _ step: Double = 1) -> some View { VStack(alignment: .leading, spacing: 2) { Text(s); Slider(value: v, in: r, step: step) } }
    private func save() {
        let k = key.trimmingCharacters(in: .whitespacesAndNewlines)
        Keychain.write(k.isEmpty ? nil : k, "gemini")
        guard !k.isEmpty else { word = L("انمسح المفتاح", "Key removed"); return }
        asking = true
        Task {
            let r = await Engine.shared.ask("ai-key", ["key": k], timeout: 40)?["key"].s
            word = r == "ok" ? L("المفتاح شغّال", "The key works") : r == "bad" ? L("المفتاح غير صحيح", "The key is wrong") : L("انحفظ، وما قدرنا نتأكد منه الآن", "Saved; it could not be checked now")
            asking = false
        }
    }
}

/// Files of the phone, of every kind and handed over as a copy: an app that is installed from outside the store is often refused the file itself.
struct FilePicker: UIViewControllerRepresentable {
    let done: (URL?) -> Void
    final class Ear: NSObject, UIDocumentPickerDelegate {
        let done: (URL?) -> Void
        init(_ d: @escaping (URL?) -> Void) { done = d }
        func documentPicker(_ c: UIDocumentPickerViewController, didPickDocumentsAt u: [URL]) { done(u.first) }
        func documentPickerWasCancelled(_ c: UIDocumentPickerViewController) { done(nil) }
    }
    func makeCoordinator() -> Ear { Ear(done) }
    func makeUIViewController(context: Context) -> UIDocumentPickerViewController {
        let c = UIDocumentPickerViewController(forOpeningContentTypes: [.font, .data], asCopy: true)
        c.delegate = context.coordinator
        return c
    }
    func updateUIViewController(_ c: UIDocumentPickerViewController, context: Context) {}
}
