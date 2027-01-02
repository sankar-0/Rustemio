import SwiftUI

struct SettingsView: View {
    @EnvironmentObject var prefs: Prefs
    @EnvironmentObject var store: Store
    private static let langs = ["ara", "eng", "jpn", "kor", "tur", "fre", "ger", "spa", "ita", "hin"]
    var body: some View {
        List {
            Section { NavigationLink { ProfileView() } label: { HStack(spacing: 14) { MyAvatar(size: 58); VStack(alignment: .leading, spacing: 3) { Text(prefs.shownName).font(Ink.f(.title3, .heavy)); Text(L("غيّر الاسم والصورة", "Change name and picture")).font(Ink.f(.caption)).foregroundStyle(Ink.dim) } } } }.listRowBackground(Ink.card)
            Section(L("حساب ستريميو", "Stremio account")) {
                if store.signedIn {
                    Label(store.email.isEmpty ? L("مسجل دخولك", "Signed in") : store.email, systemImage: "person.crop.circle.fill")
                    Button(L("تسجيل الخروج", "Sign out"), role: .destructive) { store.signOut() }
                } else { NavigationLink { SignInView() } label: { Label(L("تسجيل الدخول", "Sign in"), systemImage: "person.crop.circle.badge.plus") } }
            }.listRowBackground(Ink.card)
            Section(L("الواجهة", "Interface")) {
                Picker(L("اللغة", "Language"), selection: $prefs.lang) { Text("العربية").tag("ar"); Text("English").tag("en") }
                Toggle(L("أسماء وبوسترات عربية", "Arabic names and posters"), isOn: $prefs.arabic)
                Picker(L("ثيم التطبيق", "Theme"), selection: $prefs.theme) { ForEach(Ink.themes, id: \.0) { t in Text(L(t.1, t.2)).tag(t.0) } }
                Toggle(L("المشاهدة المشتركة", "Watch together"), isOn: $prefs.party).onChange(of: prefs.party) { on in if !on { Party.shared.leave() } }
            }.listRowBackground(Ink.card)
            Section(L("الصفحات", "Pages")) {
                Toggle(L("صف المنصات", "Services row"), isOn: $prefs.services)
                Toggle(L("صفوف الأنمي", "Anime rows"), isOn: $prefs.anime)
                Toggle(L("سلاسل الأفلام", "Film collections"), isOn: $prefs.sets)
                Toggle(L("طاقم العمل", "Cast"), isOn: $prefs.cast)
                Toggle(L("أعمال مشابهة", "Similar titles"), isOn: $prefs.similar)
                Toggle(L("وين ينعرض", "Where to watch"), isOn: $prefs.offers)
            }.listRowBackground(Ink.card)
            Section(L("التشغيل", "Playback")) {
                quality(L("جودة الأفلام", "Quality of films"), $prefs.quality, false)
                quality(L("جودة المسلسلات", "Quality of series"), $prefs.qualitySeries, true)
                quality(L("جودة الأنمي والكرتون", "Quality of anime and cartoons"), $prefs.qualityAnime, true)
                Picker(L("لغة الصوت", "Audio language"), selection: $prefs.audioLang) { Text(L("مثل ما هي في الملف", "As the file has it")).tag(""); ForEach(Self.langs, id: \.self) { Text(Lang.name($0)).tag($0) } }
                Toggle(L("نفس المصدر اللي تابعت منه", "The source you last watched from"), isOn: $prefs.sameSource)
                Toggle(L("زر تخطي المقدمة والنهاية", "Skip intro and credits button"), isOn: $prefs.skip)
                if prefs.skip { Toggle(L("تخطَّ المقدمة تلقائياً", "Skip the intro by itself"), isOn: $prefs.autoSkip) }
                Toggle(L("املأ الشاشة بالصورة", "Fill the screen"), isOn: $prefs.fill)
                Toggle(L("اختيار أفضل مصدر تلقائياً", "Pick the best source by itself"), isOn: $prefs.auto)
                Toggle(L("تشغيل التورنت", "Play torrents"), isOn: $prefs.torrents)
                if prefs.torrents { Toggle(L("التورنت على بيانات الجوال", "Torrents on mobile data"), isOn: $prefs.cellular) }
                Toggle(L("الحلقة التالية تلقائياً", "Next episode by itself"), isOn: $prefs.nextEpisode)
            }.listRowBackground(Ink.card)
            Section { NavigationLink { SubSettings() } label: { Label(L("الترجمة والذكاء الاصطناعي", "Subtitles and AI"), systemImage: "captions.bubble.fill") } }.listRowBackground(Ink.card)
            Section { NavigationLink { AddonsView() } label: { LabeledContent { Text("\(store.addons.count)") } label: { Label(L("الإضافات", "Add-ons"), systemImage: "puzzlepiece.extension.fill") } } }.listRowBackground(Ink.card)
            Section {} footer: { Text("Rustemio \(Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "") · iOS").frame(maxWidth: .infinity) }
        }
        // A white switch would hide its own white knob.
        .toggleStyle(SwitchToggleStyle(tint: Color(red: 0.42, green: 0.46, blue: 0.56)))
        .scrollContentBackground(.hidden).background(Ink.bg.ignoresSafeArea())
        .navigationTitle(L("الإعدادات", "Settings"))
    }
    private func quality(_ s: String, _ v: Binding<Int>, _ same: Bool) -> some View { Picker(s, selection: v) { if same { Text(L("مثل الأفلام", "Same as films")).tag(0) }; Text("4K").tag(2160); Text("1080p").tag(1080); Text("720p").tag(720); Text("480p").tag(480) } }
}

struct SignInView: View {
    @EnvironmentObject var store: Store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @State private var mail = ""
    @State private var word = ""
    @State private var code = ""
    var body: some View {
        List {
            Section {
                TextField(L("الإيميل", "Email"), text: $mail).textContentType(.username).keyboardType(.emailAddress).textInputAutocapitalization(.never).autocorrectionDisabled()
                SecureField(L("كلمة المرور", "Password"), text: $word).textContentType(.password)
                Button { Task { if await store.signIn(mail.trimmingCharacters(in: .whitespaces), word) { word = ""; dismiss() } } } label: { HStack { Text(L("دخول", "Sign in")).bold(); Spacer(); if store.busy { ProgressView() } } }.disabled(mail.isEmpty || word.isEmpty || store.busy)
            } footer: { Text(L("تروح لستريميو مباشرة وما تنحفظ في الجوال.", "Goes straight to Stremio and is not kept on the phone.")) }.listRowBackground(Ink.card)
            Section {
                Button { Task { if let l = await store.link() { code = l.code; openURL(l.url) } } } label: { Label(L("الدخول من موقع ستريميو", "Sign in on Stremio's site"), systemImage: "safari") }
                if !code.isEmpty { HStack { Text(L("أنتظر موافقتك هناك…", "Waiting for you there…")).foregroundStyle(Ink.dim); Spacer(); Text(code).bold().monospaced() } }
            } footer: { Text(L("للحسابات المسجلة بقوقل أو أبل أو فيسبوك.", "For accounts made with Google, Apple or Facebook.")) }.listRowBackground(Ink.card)
            if !store.error.isEmpty { Text(store.error).foregroundStyle(.red).listRowBackground(Color.clear) }
        }
        .scrollContentBackground(.hidden).background(Ink.bg.ignoresSafeArea())
        .navigationTitle(L("تسجيل الدخول", "Sign in"))
        .task(id: code) { if !code.isEmpty, await store.waitFor(code: code) { dismiss() } }
        .onAppear { store.error = "" }
    }
}

struct AddonsView: View {
    @EnvironmentObject var store: Store
    @State private var link = ""
    @State private var busy = false
    @State private var bad = false
    var body: some View {
        List {
            Section {
                TextField("https://…/manifest.json", text: $link).keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled().environment(\.layoutDirection, .leftToRight)
                Button { Task { busy = true; bad = !(await store.install(link)); if !bad { link = "" }; busy = false } } label: { HStack { Text(L("تثبيت", "Install")).bold(); Spacer(); if busy { ProgressView() } } }.disabled(link.isEmpty || busy)
                if bad { Text(L("الرابط ما هو رابط إضافة", "That is not an add-on")).foregroundStyle(.red) }
            } footer: { Text(L("الصق رابط الإضافة. إضافات الروابط المباشرة والتورنت كلها تشتغل.", "Paste an add-on's link. Both direct links and torrents play.")) }.listRowBackground(Ink.card)
            Section {
                ForEach(store.addons) { a in
                    HStack(spacing: 12) {
                        Pic(url: a.manifest["logo"].s, width: 40).frame(width: 40, height: 40).clipShape(RoundedRectangle(cornerRadius: 9))
                        VStack(alignment: .leading, spacing: 2) { Text(a.name).font(Ink.f(.headline)); Text(a.manifest["description"].s).font(Ink.f(.caption)).foregroundStyle(Ink.dim).lineLimit(2) }
                    }.swipeActions { if store.isOwn(a) { Button(L("حذف", "Remove"), role: .destructive) { store.remove(a) } } }
                }
            }.listRowBackground(Ink.card)
        }
        .scrollContentBackground(.hidden).background(Ink.bg.ignoresSafeArea())
        .navigationTitle(L("الإضافات", "Add-ons"))
    }
}
