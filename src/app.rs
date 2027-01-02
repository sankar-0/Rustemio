//! Application state: input, navigation, view caches built from stremio-core, and shared widgets.
use crate::{ar, env::*, gfx::*, icons, lang, img::Images, model::*, player::Pl, search, server::Server};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, rc::Rc, sync::mpsc, time::Instant};
use stremio_core::{
    models::{
        catalogs_with_extra, common::Loadable, meta_details,
    },
    runtime::{Env, msg::{Action, ActionCatalogsWithExtra, ActionCtx, ActionLoad, Event}},
    types::{
        addon::{AggrRequest, Descriptor, ExtraValue, ResourcePath, ResourceRequest},
        library::LibraryItem,
        profile::Settings,
        resource::{MetaItemPreview, PosterShape, Stream, StreamSource},
    },
};
use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

pub const BG: C = C(0x050506, 1.);
pub const PANEL: C = C(0x101012, 1.);
pub const HI: C = C(0xffffff, 1.);
pub const MUTED: C = C(0xa3a3ab, 1.);
pub const DIM: C = C(0x74747d, 1.);
pub const LINE: C = C(0xffffff, 0.1);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Page { Home, Discover, Library, Calendar, Addons, Settings, Search, Details, List }
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Field { Search, AddonUrl, AddonSearch, TmdbKey, MdblistKey, AiKey, Cue, Email, Pass, PartyName, PartyCode, PartyChat, ProfileName, FriendCode, AvatarSearch }
#[derive(Clone, PartialEq)]
pub enum Modal { None, Login, Addon, Party, Avatar, Account, Friends, Ask(String, Rc<Descriptor>),
    /// Add-ons used before signing in that the account does not have.
    Keep(Rc<Vec<Descriptor>>),
}
/// Signing in: through the browser instead of here, waiting for an answer, turned down.
#[derive(Default)]
pub struct Login { pub web: bool, pub busy: bool, pub bad: bool,
    /// Add-ons and settings from before.
    pub before: Option<(Vec<Descriptor>, Settings)>,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Cfg {
    /// Tallest resolution the automatic picker goes for.
    pub quality: u32,
    pub movie_quality: u32,
    pub series_quality: u32,
    pub anime_quality: u32,
    /// Torrent profile: 0 balanced, 1 fast, 2 fastest.
    pub torrent: u8,
    pub arabic: bool,
    pub tmdb_key: String,
    pub scale: u32,
    pub volume: f64,
    pub auto_fallback: bool,
    /// Last playback needed the torrent server, so start it at the first sign of intent.
    pub torrents: bool,
    pub theme: String,
    /// Prepare the episode before the click: 0 off, 1 on hover, 2 as soon as the page opens.
    pub preload: u8,
    /// How long the automatic picker waits for better sources, ms.
    pub pick: u32,
    /// Read-ahead while playing, MiB.
    pub buffer: u32,
    pub cache_gb: u32,
    pub poster: u32,
    pub look: crate::design::Look,
    pub motion: bool,
    pub start: u8,
    pub sub: crate::subs::SubStyle,
    /// 0 a button, 1 skips by itself, 2 off.
    pub skip: u8,
    /// Offer a plain 85 s jump when the intro is not known.
    pub jump: bool,
    /// "ar" or "en".
    pub lang: String,
    /// Window when opened: 0 normal, 1 maximized, 2 full screen.
    pub open: u8,
    pub on_top: bool,
    /// Highlight colour; 0 is the theme's.
    pub accent: u32,
    pub titles: bool,
    pub speed: f64,
    pub auto_full: bool,
    /// Picture: 0 fit, 1 fill, 2 stretch.
    pub fit: u8,
    pub fine: bool,
    /// Seconds before the player's controls hide.
    pub hide: u8,
    pub wheel_vol: bool,
    pub vol_max: u32,
    pub even: bool,
    /// Leave out [music] and the like.
    pub no_sdh: bool,
    /// Wait on the first picture until a subtitle is picked.
    pub ask_sub: bool,
    /// Where subtitles are taken from, best first: add-on ids, and "embedded" for the file's own.
    pub sub_order: Vec<String>,
    /// The single favourite of an older version; it opens the list above.
    pub sub_from: String,
    /// Show the sources instead of taking the best one.
    pub ask_src: bool,
    /// ...except for a title already watched, which goes on from the source it had.
    pub same_src: bool,
    /// Sources beside a film from the start, not only after pressing play.
    pub src_first: bool,
    /// Play button on posters; without it a click always opens the details.
    pub card_play: bool,
    pub services: bool, pub sets: bool, pub set_row: bool, pub cast: bool, pub similar: bool, pub offers: bool,
    /// Whose streaming services "where to watch" lists.
    pub country: String,
    /// Tell about updates; beta ones too; and the version the user has put off.
    pub up_note: bool, pub beta: bool, pub up_seen: String,
    /// The file's English subtitle turned into Arabic: 0 off, 1 offered in the menu, 2 by itself.
    pub ai_sub: u8,
    /// Open stremio:// links, which is what "Install" on the add-on sites is.
    pub links: bool,
    /// File in data/fonts that subtitles can be written in.
    pub sub_font: String,
    /// The user's own Gemini key, for translations that follow the conversation.
    pub ai_key: String,
    /// The streaming server runs from the start, and likely titles begin to load before they are opened.
    pub quick: bool,
    /// Facts about a source with signs, instead of the add-on's own text.
    pub src_tidy: bool,
    /// A source that is too slow is replaced by itself.
    pub swap: bool,
    /// The list of sources goes from the fastest to the slowest instead of by quality.
    pub by_speed: bool,
    /// Quality last picked by hand from the list; that is what gets prepared next time.
    pub picked: u32,
    pub lucky: bool,
    /// Sources that carry the wanted sound go first.
    pub src_lang: bool,
    pub anime: bool,
    /// Sources of the posters near the pointer are connected ahead.
    pub greet: bool,
    /// Files squeezed too far are left for last; and the steps between close colours are smoothed.
    pub no_thin: bool, pub smooth: bool,
    /// Panels of glass that bend what is behind them: 0 off, 1 clear, 2 frosted.
    pub glass: u8,
    /// An add-on's subtitle is moved onto the times of the one inside the film.
    pub auto_sync: bool,
    /// Seconds every subtitle comes later than its time; earlier when below zero.
    pub sub_shift: f64,
    /// Background colour made by the user: hue, strength, brightness; no brightness leaves it to the theme.
    pub paint: [f32; 3],
    /// Rows of the home page: their order, the hidden ones, and those with the other shape of card.
    pub rows: Vec<String>, pub rows_off: Vec<String>, pub rows_alt: Vec<String>,
    /// The same for the main menu.
    pub nav: Vec<String>, pub nav_off: Vec<String>,
    pub mine: Vec<crate::studio::Style>,
    /// Button for the interface editor on the home page.
    pub pen: bool,
    /// Watching together; what the others write shown over the film; the name they see and the number that tells members apart.
    pub party: bool, pub party_pop: bool, pub party_same: bool, pub party_name: String, pub party_id: u64,
    /// Show what is playing on Discord Rich Presence.
    pub discord: bool,
    /// MDBList API key for multi-source ratings (IMDb, RT, Metacritic, Trakt, Letterboxd).
    pub mdblist_key: String,
    /// Custom Arabic and English UI font filenames in data/fonts/.
    pub ui_font_ar: String, pub ui_font_en: String,
    /// Enable custom CSS overrides from data/custom.css.
    pub css_on: bool,
    /// A wave of colour when the whole page changes; light on edges, buttons and pictures that are loading.
    pub sweep: bool, pub gleam: bool,
    /// Local profile display name, built-in avatar index (0..8, or 255 for custom image), unique friend code, and appear-offline toggle.
    pub profile_name: String, pub avatar: u8, pub friend_code: String, pub appear_offline: bool,
    pub avatar_url: String,
}
impl Default for Cfg {
    fn default() -> Self { Cfg { quality: 1080, movie_quality: 0, series_quality: 0, anime_quality: 1080, torrent: 1, arabic: false, tmdb_key: String::new(), scale: 100, volume: 100., auto_fallback: true, torrents: false, theme: "midnight".into(), preload: 2, pick: 400, buffer: 80, cache_gb: 2, poster: 100, look: Default::default(), motion: true, start: 0, sub: Default::default(), skip: 0, jump: false, lang: "en".into(), open: 0, on_top: false, accent: 0, titles: true, speed: 1., auto_full: false, fit: 0, fine: false, hide: 3, wheel_vol: true, vol_max: 150, even: false, no_sdh: false, ask_sub: false, sub_order: vec![], sub_from: String::new(), ask_src: false, same_src: true, src_first: false, card_play: false, services: true, sets: true, set_row: true, cast: true, similar: true, offers: true, country: "SA".into(), up_note: true, beta: false, up_seen: String::new(), ai_sub: 1, links: true, sub_font: String::new(), ai_key: String::new(), quick: true, src_tidy: true, swap: true, by_speed: true, picked: 0, lucky: true, src_lang: true, anime: true, greet: true, no_thin: true, smooth: true, glass: 1, auto_sync: true, sub_shift: 0., paint: [0.; 3], rows: vec![], rows_off: vec![], rows_alt: vec![], nav: vec![], nav_off: vec![], mine: vec![], pen: true, party: true, party_pop: true, party_same: true, party_name: String::new(), party_id: 0, discord: false, mdblist_key: String::new(), ui_font_ar: String::new(), ui_font_en: String::new(), css_on: true, sweep: true, gleam: true, profile_name: String::new(), avatar: 0, avatar_url: String::new(), friend_code: String::new(), appear_offline: false } }
}

#[derive(Default, Debug)]
pub struct Card {
    pub id: String, pub ty: String, pub name: String, pub poster: Option<String>, pub bg: Option<String>, pub desc: String,
    pub info: String, pub rating: String, pub aspect: f32, pub progress: f32, pub watched: bool, pub badge: usize, pub video: Option<String>,
}
#[derive(Clone, Default)]
pub struct Row { pub key: String, pub title: String, pub cards: Rc<Vec<Rc<Card>>>, pub loading: bool, pub more: Option<ResourceRequest>, pub index: usize }

pub struct Ep {
    pub id: String, pub season: u32, pub ep: u32, pub name: String, pub desc: String, pub thumb: Option<String>,
    pub date: Option<chrono::DateTime<chrono::Utc>>, pub watched: bool, pub progress: f32,
}
#[derive(Clone)]
pub struct Src { pub stream: Stream, pub req: Option<ResourceRequest>, pub addon: String, pub title: String, pub desc: String, pub score: f32, pub playable: bool, pub res: u32,
    /// The wanted sound: 1 in it, 0 unknown, -1 most likely not.
    pub tongue: i8,
    /// Squeezed so far that it shows.
    pub thin: bool }
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Fav {
    pub id: String, pub ty: String, pub name: String,
    pub poster: Option<String>, pub bg: Option<String>,
    pub year: String, pub rating: String,
}

#[derive(Default)]
pub struct Det {
    pub ty: String, pub id: String, pub name: String, pub poster: Option<String>, pub bg: Option<String>, pub logo: Option<String>, pub desc: String, pub year: String,
    pub runtime: String, pub rating: String, pub genres: Vec<String>, pub cast: Vec<String>, pub trailer: Option<Stream>,
    pub seasons: Vec<u32>, pub eps: Vec<Rc<Ep>>, pub ready: bool, pub failed: bool, pub in_library: bool, pub watched: bool,
    pub resume: Option<String>, pub offset: u64, pub video: Option<String>, pub srcs: Rc<Vec<Src>>, pub pending: usize, pub addons_asked: usize,
    pub meta_req: Option<ResourceRequest>, pub liked: bool,
}

impl Cfg {
    fn preferred_quality(&self, ty: &str, anime: bool) -> u32 {
        let quality = if anime { self.anime_quality } else if ty == "movie" { self.movie_quality } else { self.series_quality };
        [quality, self.quality].into_iter().find(|q| matches!(q, 720 | 1080 | 2160)).unwrap_or(1080)
    }
}

type Hit = (R, Rc<dyn Fn(&mut App)>);
type Slider = (R, Rc<dyn Fn(&mut App, f32, bool)>);
pub type Job = Box<dyn FnOnce(&mut App) + Send>;

pub struct App {
    pub party: Option<crate::party::Room>, pub party_asked: bool, pub party_shut: bool, pub party_invite_open: bool, pub face: Option<usize>, pub web_party: Option<crate::webparty::WebParty>,
    pub addons: crate::addons::Store,
    pub discord: crate::discord::Discord, pub discord_last: Option<crate::discord::Presence>,
    /// The letter of a key that opened a field does not go into it.
    pub eat: bool,
    pub g: Gfx, pub img: Images, pub core: CoreHandle, core_rx: mpsc::Receiver<CoreMsg>, pub server: Server,
    pub hwnd: HWND, pub video: HWND, pub cfg: Cfg,
    pub page: Page, pub stack: Vec<(Page, Option<(String, String)>)>, pub modal: Modal, pub pl: Option<Pl>, pub mpv: Option<crate::mpv::Mpv>, pub mpv_idle: Instant, pub warmed: String, pub race: Option<crate::race::Race>, pub cues: HashMap<String, Option<Rc<Vec<crate::subs::Cue>>>>, pub cue_q: String, pub cue_jump: bool, pub style_len: f32, pub pre: Option<crate::player::Pre>, pub intent: Option<(String, Instant)>, pub resting: Option<(String, String, String, Instant)>, pub srcs_at: Option<(String, Instant)>, pub set_len: f32, pub cache_mb: Option<u64>,
    pub mouse: (f32, f32), pub press: Option<(f32, f32)>, pub wheel: f32, pub shift: bool, pub focus: Option<Field>, pub sel_all: bool,
    pub texts: HashMap<Field, String>, hits: Vec<Hit>, pub sliders: Vec<Slider>, drag: Option<Slider>, clip: Vec<R>,
    pub anims: HashMap<u64, f32>, pub scrolls: HashMap<String, (f32, f32)>, pub dt: f32, last: Instant, pub t0: Instant, pub animating: bool, pub dirty: bool, pub in_modal: bool,
    hover_card: Option<(String, Instant, bool)>, card_seen: bool,
    pub rows: Vec<Row>, pub ar_rows: Vec<Row>, pub cont: Rc<Vec<Rc<Card>>>, pub search_rows: Vec<Row>, pub found: Vec<Rc<Card>>, pub story: Vec<Rc<Card>>, pub story_on: u8, pub story_first: bool, pub looking: bool, pub art_at: Option<(String, Instant)>, pub query: String, search_at: Option<Instant>,
    pub disc: Rc<Vec<Rc<Card>>>, pub lib: Rc<Vec<Rc<Card>>>, pub det: Det, pub season: u32, pub show_src: bool,
    pub hero: usize, pub hero_at: Instant, addons_seen: Vec<url::Url>, pub toasts: Vec<(String, Instant)>, pub turn: Option<crate::motion::Turn>, pub sweep: Option<crate::motion::Sweep>, pub up: crate::update::Updates,
    pub login: Login, warm_home: bool, pub sorted: Option<(Instant, (String, usize, u32), Vec<Src>)>, pub no_cursor: bool, pub studio: bool, pub studio_tab: u8, pub studio_more: bool, pub studio_len: f32, pub undo: Vec<crate::studio::Style>, in_studio: bool, pub mood: [f32; 3], pub mood_k: f32, pub mood_want: Option<u32>, seen_page: (Page, String), page_at: Instant, pub over: Vec<(R, f32)>, pub over_sent: String, pub over_at: Instant, pub film_glass: Option<bool>, pub revived: Option<Instant>, pub src_over: Option<(usize, StreamSource)>, pub swaps: Option<(String, u8)>, pub warms: Vec<crate::race::Warm>,
    /// Where the pointer last really moved to, and when it last moved at all.
    still: (f32, f32), still_at: Instant,
    pub tx: mpsc::Sender<Job>, jobs: mpsc::Receiver<Job>,
    pub link_poll: Option<Instant>, pub fullscreen: Option<windows::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT>, pub active: bool, pub addons_tab: u8, pub quit: bool, pub set_tab: u8, pub want_full: bool, pub full_ours: bool, pub sure: bool, pub last_hash: Option<String>, play_at: Option<(String, String, String, u64)>,
    pub extra: crate::pages::Extra, pub lists: HashMap<String, crate::pages::Listing>, pub list: String, pub sets: Rc<Vec<Rc<Card>>>, pub sets_asked: bool, pub moved: Instant, pub greets: Vec<crate::race::Greet>, pub greet_at: Instant, pub on_screen: Vec<(String, String, f32, f32)>, ahead: Vec<(String, String, Option<String>)>, ahead_of: std::collections::HashSet<String>, ahead_at: Instant, pub anime: [Rc<Vec<Rc<Card>>>; 2], pub anime_at: Option<Instant>, pub det_len: f32, pub src_q: u32, pub src_menu: bool, pub src_rest: Option<(String, Instant)>, pub sub_drag: Option<(String, f32)>, pub sub_top: f32, pub origin: (String, &'static str), pub played: HashMap<String, crate::pages::Last>,
    pub favs: Vec<Fav>, pub lib_favs: bool, pub ep_grid: bool,
    pub css: crate::css::Overrides, css_check: Instant,
    pub friends: crate::friends::FriendsHub,
    pub avatars: crate::avatars::AvatarPicker,
    pub popup: crate::glass::Popup,
    pub mpv_starting: bool,
    pub glass_loaded: bool,
    pub mdblist: (String, Vec<crate::mdblist::Score>),
}

/// Where the drop beside the search field is.
fn whole_orb(a: R) -> R { r(a.x, a.y, a.h, a.h) }
pub fn key(s: &str, i: usize) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    (s, i).hash(&mut h);
    h.finish()
}
pub fn ty_ar(t: &str) -> &str {
    lang::tl(match t { "movie" => "أفلام", "series" => "مسلسلات", "channel" => "قنوات", "tv" => "تلفزيون", "anime" => "أنمي", "other" => "أخرى", "all" => "الكل", t => t })
}
pub fn tr(s: &str) -> String {
    if lang::en() { return match s { "None" => "All", "genre" => "Genre", s => s }.to_string() }
    match s {
        "Popular" | "Top" => "الأكثر رواجًا", "New" => "الجديد", "Featured" => "مختارات", "Trending" => "الرائج", "Last videos" => "آخر المقاطع", // ar
        "Action" => "أكشن", "Adventure" => "مغامرة", "Animation" => "رسوم متحركة", "Biography" => "سيرة ذاتية", "Comedy" => "كوميديا", "Crime" => "جريمة", // ar
        "Documentary" => "وثائقي", "Drama" => "دراما", "Family" => "عائلي", "Fantasy" => "خيال", "History" => "تاريخي", "Horror" => "رعب", "Music" => "موسيقى", // ar
        "Mystery" => "غموض", "Romance" => "رومانسي", "Sci-Fi" => "خيال علمي", "Sport" => "رياضة", "Thriller" => "إثارة", "War" => "حربي", "Western" => "غربي", // ar
        "Reality-TV" => "واقع", "Talk-Show" => "حواري", "Game-Show" => "مسابقات", "None" => "الكل", "genre" => "التصنيف", s => s, // ar
    }.to_string()
}
fn row_title(name: &str, ty: &str) -> String {
    if lang::en() { return match ty { "movie" | "series" => format!("{name} {}", ty_ar(ty).to_lowercase()), _ => format!("{name} · {}", ty_ar(ty)) } }
    let m = match ty { "movie" => "أفلام", "series" => "مسلسلات", _ => return format!("{} · {}", tr(name), ty_ar(ty)) }; // ar
    match name {
        "Popular" => format!("{m} رائجة"), "New" => format!("{m} جديدة"), "Featured" => format!("{m} مختارة"), // ar
        _ => format!("{} · {m}", tr(name)),
    }
}
pub fn date_ar(d: chrono::DateTime<chrono::Utc>) -> String {
    use chrono::Datelike;
    let d = d.with_timezone(&chrono::Local);
    format!("{} {} {}", d.day(), lang::tl(MONTHS[d.month0() as usize]), d.year())
}
pub const MONTHS: [&str; 12] = ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"];
fn runtime_ar(s: &str) -> String {
    let (mut h, mut m, mut n) = (0, 0, 0u32);
    for c in s.chars() { match c { '0'..='9' => n = n * 10 + c as u32 - 48, 'h' => { h = n; n = 0 } 'm' => { m = n; n = 0 } _ => {} } }
    if h == 0 && m == 0 { m = n; }
    let t = h * 60 + m;
    if lang::en() { return match (t / 60, t % 60) { (0, 0) => String::new(), (0, m) => format!("{m} min"), (h, 0) => format!("{h} h"), (h, m) => format!("{h} h {m} min") } }
    match (t / 60, t % 60) { (0, 0) => String::new(), (0, m) => format!("{m} د"), (h, 0) => format!("{h} س"), (h, m) => format!("{h} س {m} د") } // ar
}

fn small(u: &str) -> String { u.replace("/poster/medium/", "/poster/small/").replace("/background/large/", "/background/medium/") }
fn card_of(m: &MetaItemPreview) -> Card {
    Card {
        id: m.id.clone(), ty: m.r#type.clone(), name: m.name.clone(), poster: m.poster.as_ref().map(|u| small(u.as_str())),
        bg: m.background.as_ref().map(|u| small(u.as_str())).or_else(|| m.id.starts_with("tt").then(|| format!("https://images.metahub.space/background/medium/{}/img", m.id))),
        desc: m.description.clone().unwrap_or_default(), info: m.release_info.clone().unwrap_or_default(),
        rating: m.links.iter().find(|l| l.category == "imdb").map(|l| l.name.clone()).unwrap_or_default(),
        aspect: match m.poster_shape { PosterShape::Square => 1., PosterShape::Landscape => 1.77, _ => 0.675 }, ..Default::default()
    }
}
fn card_lib(m: &LibraryItem, badge: usize) -> Card {
    Card {
        id: m.id.clone(), ty: m.r#type.clone(), name: m.name.clone(), poster: m.poster.as_ref().map(|u| small(u.as_str())),
        aspect: match m.poster_shape { PosterShape::Square => 1., PosterShape::Landscape => 1.77, _ => 0.675 },
        progress: if m.state.time_offset > 0 { m.progress() as f32 / 100. } else { 0. }, watched: m.watched(), badge, video: m.state.video_id.clone(), ..Default::default()
    }
}

/// Number following any of the markers ("👤 123").
pub fn num_after(s: &str, marks: &[&str]) -> Option<f32> {
    marks.iter().find_map(|m| {
        let rest = s.split(m).nth(1)?.trim_start_matches([' ', ':', '\u{fe0f}']);
        let n: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        n.parse().ok()
    })
}
pub fn order_subs(cfg: &Cfg, addons: &[stremio_core::types::addon::Descriptor]) -> Vec<(String, String)> {
    let mut v = vec![("embedded".to_string(), crate::lang::tl("مدمجة في الملف").to_string())];
    if cfg.ai_sub == 2 { v.push(("ai".into(), crate::lang::tl("الذكاء الاصطناعي").to_string())); }
    for a in addons.iter().filter(|a| a.manifest.resources.iter().any(|r| r.name() == "subtitles")) { if v.iter().all(|x| x.0 != a.manifest.id) { v.push((a.manifest.id.clone(), a.manifest.name.clone())); } }
    let place = |id: &str| cfg.sub_order.iter().position(|o| o == id);
    // Orders from before the translation had a place of its own: it follows what is in the file.
    let rank = |id: &String| if cfg.sub_order.is_empty() { ((*id != cfg.sub_from) as usize, 0) } else if id == "ai" && place("ai").is_none() { (place("embedded").unwrap_or(0), 1) } else { (place(id).unwrap_or(usize::MAX), 0) };
    v.sort_by_key(|x| rank(&x.0));
    v
}
/// Lines of the picture as the source's name gives them; 0 when it does not say.
pub fn lines_of(s: &Stream) -> u32 {
    let of = |t: &str| {
        let t = t.to_lowercase();
        let has = |k: &[&str]| k.iter().any(|k| t.contains(k));
        // A bare "4k" comes last: "4K remaster 1080p" is a 1080p file.
        if has(&["2160"]) { 2160 } else if has(&["1440"]) { 1440 } else if has(&["1080", "fhd"]) { 1080 } else if has(&["720"]) { 720 } else if has(&["480p", "480i", "360p", "576p", "dvdrip"]) { 480 } else if has(&["4k", "uhd"]) { 2160 } else { 0 }
    };
    let n = of(s.name.as_deref().unwrap_or(""));
    if n > 0 { n } else { of(&format!("{} {}", s.behavior_hints.filename.as_deref().unwrap_or(""), s.description.as_deref().unwrap_or(""))) }
}
/// Minutes in "24 min", "1h 45min", "2 h".
pub fn minutes_of(s: &str) -> Option<f32> {
    let (mut all, mut n) = (0., String::new());
    for c in s.to_lowercase().chars() {
        if c.is_ascii_digit() { n.push(c) } else if !n.is_empty() && c.is_alphabetic() { all += n.parse::<f32>().ok()? * if c == 'h' { 60. } else { 1. }; n.clear(); }
    }
    if let Ok(x) = n.parse::<f32>() { all += x; }
    (all > 1.).then_some(all)
}
/// Higher = tried earlier: the wanted quality first, then what is expected to start sooner.
pub fn score(s: &Stream, quality: u32) -> (f32, bool) {
    let text = format!("{} {} {}", s.name.as_deref().unwrap_or(""), s.description.as_deref().unwrap_or(""), s.behavior_hints.filename.as_deref().unwrap_or("")).to_lowercase();
    let base = match &s.source {
        StreamSource::Url { url } if matches!(url.scheme(), "http" | "https") => 220.,
        StreamSource::Url { .. } | StreamSource::Rar { .. } | StreamSource::Zip { .. } | StreamSource::Zip7 { .. } | StreamSource::Nzb { .. } => 60.,
        StreamSource::Torrent { .. } => match num_after(&text, &["👤", "👥", "seeders", "seeds", "seed"]) { Some(n) => 45. * (n + 1.).log10().min(2.8) - if n < 3. { 60. } else { 0. }, None => 25. },
        StreamSource::YouTube { .. } => 150.,
        _ => return (-1000., false),
    };
    let has = |k: &[&str]| k.iter().any(|k| text.contains(k));
    let res = match lines_of(s) { 0 => 700, n => n };
    // Enough to pass any number of seeds, but not a source that nobody shares.
    let fit = if res == quality { 300. } else if res > quality { 30. } else { 240. * res as f32 / quality as f32 };
    let gb = num_after(&text, &["💾"]).map(|n| if text.contains(" mb") && !text.contains(" gb") { n / 1024. } else { n }).unwrap_or(0.);
    let mut v = base + fit - gb.min(30.) * 1.5;
    if has(&["hdcam", "camrip", " cam ", "telesync", "hdts", ".ts.", "cam-rip"]) { v -= 200.; }
    if has(&["⚡", "[rd+]", "[tb+]", "[pm+]", "[ad+]", "cached"]) { v += 60.; }
    if has(&["3d "]) { v -= 80.; }
    // Russian or Ukrainian dubs that carry nothing else.
    if (has(&["🇷🇺", "🇺🇦"]) || text.chars().filter(|c| ('а'..='я').contains(c)).count() > 3) && !has(&["🇬🇧", "🇺🇸", "dual", "multi", "eng", "original"]) { v -= 150.; }
    (v, true)
}

impl App {
    fn anime_for(&self, ty: &str, id: &str, genres: &[String]) -> bool {
        ty.eq_ignore_ascii_case("anime")
            || ["kitsu:", "mal:", "anilist:", "anidb:"].iter().any(|p| id.starts_with(p))
            || self.anime.iter().any(|row| row.iter().any(|c| c.id == id))
            || genres.iter().any(|g| g.eq_ignore_ascii_case("anime") || g == "أنمي")
            || (self.origin.0 == id && self.origin.1 == "jpn"
                && genres.iter().any(|g| g.eq_ignore_ascii_case("animation") || g == "رسوم متحركة")) // ar
    }

    fn quality_for(&self, ty: &str, id: &str, genres: &[String]) -> u32 {
        self.cfg.preferred_quality(ty, self.anime_for(ty, id, genres))
    }

    pub fn want_quality_for(&self, ty: &str, id: &str) -> u32 {
        let genres = if self.det.id == id { self.det.genres.as_slice() } else { &[] };
        self.quality_for(ty, id, genres)
    }

    pub fn want_quality(&self) -> u32 {
        self.want_quality_for(&self.det.ty, &self.det.id)
    }

    pub fn auto_resolution(&self, ty: &str, id: &str, res: u32) -> bool {
        let genres = if self.det.id == id { self.det.genres.as_slice() } else { &[] };
        self.cfg.anime_quality == 0 || !self.anime_for(ty, id, genres) || res <= self.want_quality_for(ty, id)
    }

    pub fn new(hwnd: HWND, video: HWND, g: Gfx, mut cfg: Cfg) -> App {
        let license = DATA.join("liquid-glass-LICENSE.txt");
        if !license.exists() { let _ = std::fs::write(license, include_str!("../assets/liquid-glass-LICENSE.txt")); }
        // An order made before these rows existed: they would end up at the very bottom.
        if !cfg.rows.is_empty() && !cfg.rows.iter().any(|r| r == "anime") { let i = cfg.rows.len().min(4); cfg.rows.splice(i..i, ["anime".into(), "animef".into()]); }
        crate::env::trim();
        let (core, core_rx) = start();
        let (tx, jobs) = mpsc::channel();
        *ar::TMDB_KEY.lock().unwrap() = cfg.tmdb_key.clone();
        *crate::mdblist::API_KEY.lock().unwrap() = cfg.mdblist_key.clone();
        if cfg.friend_code.is_empty() {
            cfg.friend_code = crate::friends::FriendsHub::new_code();
            // Everybody starts with a face of their own colour.
            if cfg.avatar_url.is_empty() && cfg.avatar == 0 { cfg.avatar = crate::avatars::first_face(&cfg.friend_code); }
        }
        let css = if cfg.css_on { crate::css::load() } else { Default::default() };
        let now = Instant::now();
        let mut a = App {
            g, img: Images::new(), core, core_rx, server: Server::default(), hwnd, video,
            page: Page::Home, stack: vec![], modal: Modal::None, pl: None, mpv: None, mpv_idle: now, warmed: String::new(), race: None, cues: HashMap::new(), cue_q: String::new(), cue_jump: false, style_len: 470., pre: None, intent: None, resting: None, srcs_at: None, set_len: 600., cache_mb: None,
            mouse: (-1., -1.), press: None, wheel: 0., shift: false, focus: None, sel_all: false,
            texts: HashMap::from([
                (Field::TmdbKey, cfg.tmdb_key.clone()),
                (Field::MdblistKey, cfg.mdblist_key.clone()),
                (Field::AiKey, cfg.ai_key.clone()),
                (Field::ProfileName, if !cfg.profile_name.is_empty() { cfg.profile_name.clone() } else { cfg.party_name.clone() }),
            ]), hits: vec![], sliders: vec![], drag: None, clip: vec![],
            anims: HashMap::new(), scrolls: HashMap::new(), dt: 0.016, last: now, t0: now, animating: false, dirty: true, in_modal: false,
            party: None, party_asked: false, party_shut: false, party_invite_open: false, face: None, web_party: None, addons: Default::default(), discord: crate::discord::Discord::new(), discord_last: None, eat: false, hover_card: None, card_seen: false,
            rows: vec![], ar_rows: vec![], cont: Default::default(), search_rows: vec![], found: vec![], story: vec![], story_on: 0, story_first: false, looking: false, art_at: None, query: String::new(), search_at: None,
            disc: Default::default(), lib: Default::default(), det: Det::default(), season: 1, show_src: false,
            hero: 0, hero_at: now, addons_seen: vec![], toasts: vec![], turn: None, sweep: None, up: Default::default(), login: Login::default(), warm_home: false, sorted: None, no_cursor: false, studio: false, studio_tab: 0, studio_more: false, studio_len: 0., undo: vec![], in_studio: false, mood: [0.; 3], mood_k: 0., mood_want: None, seen_page: (Page::Home, String::new()), page_at: now, over: vec![], over_sent: String::new(), over_at: now, film_glass: None, revived: None, src_over: None, swaps: None, warms: vec![], still: (-1., -1.), still_at: now, tx, jobs, link_poll: None, fullscreen: None, active: true, addons_tab: 1, quit: false, set_tab: 7, want_full: false, full_ours: false, sure: false, last_hash: None, cfg,
            extra: Default::default(), lists: HashMap::new(), list: String::new(), sets: Default::default(), sets_asked: false, moved: now, greets: vec![], greet_at: now, on_screen: vec![], ahead: vec![], ahead_of: Default::default(), ahead_at: now, anime: Default::default(), anime_at: None, det_len: 780., src_q: 0, src_menu: false, src_rest: None, sub_drag: None, sub_top: 0., origin: Default::default(), played: load("sources").ok().flatten().unwrap_or_default(),
            favs: load("favorites").ok().flatten().unwrap_or_default(), lib_favs: false, ep_grid: true,
            css, css_check: now, friends: crate::friends::FriendsHub::new(), avatars: Default::default(), popup: Default::default(), mpv_starting: false, glass_loaded: false, mdblist: Default::default(),
            play_at: std::env::var("RUSTEMIO_PLAY").ok().and_then(|s| { let v: Vec<&str> = s.split(' ').collect(); Some((v.first()?.to_string(), v.get(1)?.to_string(), v.get(2)?.to_string(), v.get(3)?.parse().ok()?)) }),
        };
        a.load_board();
        a.rebuild(&[CoreField::ContinueWatching, CoreField::Library]);
        if a.cfg.arabic { a.load_arabic_rows(); }
        a.core.send(Action::Ctx(ActionCtx::PullNotifications));
        if a.core.read().ctx.profile.auth.is_some() {
            for x in [ActionCtx::PullUserFromAPI { token: None }, ActionCtx::PullAddonsFromAPI, ActionCtx::SyncLibraryWithAPI] { a.core.send(Action::Ctx(x)); }
        }
        a
    }
    pub fn save_cfg(&self) { store("rustemio", serde_json::to_vec_pretty(&self.cfg).ok()); }
    pub fn spawn<F: futures::Future<Output = Job> + Send + 'static>(&self, f: F) {
        let tx = self.tx.clone();
        RT.spawn(async move { let _ = tx.send(f.await); wake(); });
    }
    pub fn say(&mut self, s: impl Into<String>) {
        let s = s.into();
        // The same again takes the place of the one on show.
        self.toasts.retain(|t| t.0 != s);
        self.toasts.push((s, Instant::now()));
        if self.toasts.len() > 3 { self.toasts.remove(0); }
        self.dirty = true;
    }
    pub fn settings(&mut self, f: impl FnOnce(&mut Settings)) {
        let mut s = self.core.read().ctx.profile.settings.clone();
        f(&mut s);
        self.core.send(Action::Ctx(ActionCtx::UpdateSettings(s)));
    }

    // ------------------------------------------------------------ loading

    fn load_board(&mut self) {
        self.addons_seen = self.core.read().ctx.profile.addons.iter().map(|a| a.transport_url.clone()).collect();
        self.core.send_to(CoreField::Board, Action::Load(ActionLoad::CatalogsWithExtra(catalogs_with_extra::Selected { r#type: None, extra: vec![] })));
        self.core.send_to(CoreField::Board, Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(0..6)));
    }
    fn load_arabic_rows(&self) {
        for (i, (title, ty, rest)) in [("مسلسلات عربية", "series", "tmdb.language/genre=Arabic"), ("أفلام عربية", "movie", "tmdb.language/genre=Arabic")].into_iter().enumerate() {
            self.spawn(async move {
                let found = ar::catalog(ty, rest).await;
                Box::new(move |a: &mut App| {
                    if found.is_empty() { return }
                    a.ar_rows.push(Row { key: format!("ar{i}"), title: title.into(), cards: Rc::new(found.into_iter().map(ar_card).collect()), index: 900 + i, ..Default::default() });
                    a.ar_rows.sort_by_key(|r| r.index);
                }) as Job
            });
        }
    }
    /// Every place subtitles can come from, id and name, in the user's order; new add-ons go last.
    pub fn sub_places(&self) -> Vec<(String, String)> {
        let c = self.core.read();
        order_subs(&self.cfg, &c.ctx.profile.addons)
    }
    /// Where the user is, for the way back.
    pub fn here(&self) -> (Page, Option<(String, String)>) {
        (self.page, match self.page { Page::Details => Some((self.det.ty.clone(), self.det.id.clone())), Page::List => Some((String::new(), self.list.clone())), _ => None })
    }
    pub fn go(&mut self, p: Page) {
        self.focus = None;
        if p == Page::Search { self.focus = Some(Field::Search); }
        if self.page == p { self.scrolls.insert(format!("{p:?}"), (0., 0.)); return }
        let h = self.here();
        self.stack.push(h);
        if self.stack.len() > 30 { self.stack.remove(0); }
        self.show(p);
    }
    fn show(&mut self, p: Page) {
        self.page = p;
        match p {
            Page::Discover if self.core.read().discover.selected.is_none() => self.core.send_to(CoreField::Discover, Action::Load(ActionLoad::CatalogWithFilters(None))),
            Page::Library => {
                let req = self.core.read().library.selectable.types.first().map(|t| t.request.clone());
                if let Some(request) = req && self.core.read().library.selected.is_none() {
                    self.core.send_to(CoreField::Library, Action::Load(ActionLoad::LibraryWithFilters(stremio_core::models::library_with_filters::Selected { request })));
                }
            }
            Page::Calendar => self.core.send_to(CoreField::Calendar, Action::Load(ActionLoad::Calendar(None))),
            Page::Addons => self.load_addons(),
            _ => {}
        }
    }
    pub fn load_addons(&mut self) {
        use stremio_core::models::installed_addons_with_filters::{InstalledAddonsRequest, Selected};
        self.core.send_to(CoreField::InstalledAddons, Action::Load(ActionLoad::InstalledAddonsWithFilters(Selected { request: InstalledAddonsRequest { r#type: None } })));
        if !self.addons.loaded && !self.addons.loading {
            self.addons_refresh();
        }
    }
    pub fn back(&mut self) {
        if matches!(self.modal, Modal::Account | Modal::Friends) { self.popup.open = false; }
        if self.modal != Modal::None { self.modal = Modal::None; self.link_poll = None; self.focus = None; self.texts.remove(&Field::Pass); return }
        if self.pl.is_some() { self.close_player(); return }
        if std::mem::take(&mut self.studio) { return }
        if self.show_src && self.page == Page::Details && !(self.det.eps.is_empty() && self.cfg.src_first) { self.show_src = false; return }
        let Some((p, d)) = self.stack.pop() else { if self.page != Page::Home { self.show(Page::Home) } return };
        match d { Some((_, key)) if p == Page::List => if self.lists.contains_key(&key) { self.page = p; self.list = key } else { self.back() }, Some((ty, id)) => { self.page = p; self.load_details(&ty, &id, None) } None => self.show(p) }
        self.focus = None;
    }

    pub fn open(&mut self, ty: &str, id: &str, video: Option<String>, play: bool) {
        if ty == "collection" { return self.open_set(id.into()) }
        if id.starts_with("tmdb:") {
            let (ty, id) = (ty.to_string(), id.to_string());
            self.spawn(async move {
                let found = ar::resolve(&ty, &id).await;
                Box::new(move |a: &mut App| match found {
                    Some(tt) => a.open(&ty, &tt, video, play),
                    None => a.say("هذا العنوان غير متوفر حاليًا"),
                }) as Job
            });
            return;
        }
        if self.page != Page::Details {
            let h = self.here();
            self.stack.push(h);
        } else if self.det.id != id {
            self.stack.push((Page::Details, Some((self.det.ty.clone(), self.det.id.clone()))));
        }
        self.page = Page::Details;
        self.focus = None;
        self.load_details(ty, id, video.clone());
        if play { self.play(video); }
    }
    pub fn load_details(&mut self, ty: &str, id: &str, video: Option<String>) {
        if self.cfg.preload > 0 { self.warm_mpv(); }
        if self.det.id != id {
            self.det = Det { ty: ty.into(), id: id.into(), ..Default::default() };
            self.show_src = false;
            self.intent = None;
            self.season = 0;
            for k in ["det", "eps", "src", "cast", "rowxset", "rowxsim"] { self.scrolls.remove(k); }
            if ty == "series" { ar::ensure_episodes(id); }
        }
        let video = video.or_else(|| (ty == "movie").then(|| id.to_string()));
        self.core.send_to(CoreField::MetaDetails, Action::Load(ActionLoad::MetaDetails(meta_details::Selected {
            meta_path: ResourcePath::without_extra("meta", ty, id),
            stream_path: video.map(|v| ResourcePath::without_extra("stream", ty, &v)),
            guess_stream: true,
        })));
        self.rebuild(&[CoreField::MetaDetails]);
    }
    /// Something that decides the order of the sources has changed.
    pub fn again_details(&mut self) { self.sorted = None; self.rebuild(&[CoreField::MetaDetails]); }
    /// Warm the shared HTTP cache for a title the user is about to open.
    pub fn prefetch(&self, ty: &str, id: &str, video: Option<&str>) {
        if ty == "collection" { return }
        if id.starts_with("tmdb:") {
            let (ty, id) = (ty.to_string(), id.to_string());
            RT.spawn(async move { ar::resolve(&ty, &id).await });
            return;
        }
        let mut paths = vec![ResourcePath::without_extra("meta", ty, id)];
        if let Some(v) = video.or((ty == "movie").then_some(id)) { paths.push(ResourcePath::without_extra("stream", ty, v)); }
        let core = self.core.read();
        for p in paths {
            for (_, req) in AggrRequest::AllOfResource(p).plan(&core.ctx.profile.addons) {
                let f = AppEnv::addon_transport(&req.base).resource(&req.path);
                RT.spawn(async move { let _ = f.await; });
            }
        }
    }

    pub fn search_now(&mut self) {
        let q = self.texts.get(&Field::Search).cloned().unwrap_or_default().trim().to_string();
        // Links are opened with Enter, never sent to addons as a search.
        if q == self.query || q.contains("://") || q.starts_with("magnet:") { return }
        self.query = q.clone();
        let turn = search::next_turn();
        self.found.clear();
        self.story.clear();
        (self.story_on, self.story_first, self.looking) = (0, false, !q.is_empty());
        self.scrolls.remove("Search");
        if q.is_empty() { self.search_rows.clear(); return }
        self.core.send_to(CoreField::Search, Action::Load(ActionLoad::CatalogsWithExtra(catalogs_with_extra::Selected { r#type: None, extra: vec![ExtraValue { name: "search".into(), value: q.clone() }] })));
        self.core.send_to(CoreField::Search, Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(0..30)));
        let story = search::is_story(&q);
        if story {
            self.story_on = 1;
            let q = q.clone();
            self.spawn(async move {
                let v = search::by_story(&q, turn).await;
                Box::new(move |a: &mut App| if a.query == q { a.story_on = if v.is_some() { 2 } else { 3 }; a.story = v.unwrap_or_default().into_iter().map(hit_card).collect(); }) as Job
            });
        }
        let tx = self.tx.clone();
        self.spawn(async move {
            let q1 = q.clone();
            let local = tokio::task::spawn_blocking(move || search::known(&q1)).await.unwrap_or_default();
            // What the built-in list knows shows at once; the net adds to it.
            let show = |v: Vec<search::Hit>, q: String, done: bool| Box::new(move |a: &mut App| if a.query == q {
                a.story_first = story && v.first().is_none_or(|h| h.score < 0.85);
                a.found = v.into_iter().map(hit_card).collect();
                a.looking = !done;
            }) as Job;
            let _ = tx.send(show(local.clone(), q.clone(), false));
            wake();
            let all = search::by_name(&q, local).await;
            show(all, q, true)
        });
    }
    /// Enter in the search box: links and magnets open directly.
    pub fn submit_search(&mut self) {
        let q = self.texts.get(&Field::Search).cloned().unwrap_or_default().trim().to_string();
        if q.ends_with("manifest.json") || q.starts_with("stremio://") { self.texts.insert(Field::Search, String::new()); self.ask_addon(&q); }
        else if q.starts_with("magnet:") {
            let u = url::Url::parse(&q).ok();
            let get = |k: &str| u.iter().flat_map(|u| u.query_pairs()).filter(|(n, _)| n == k).map(|(_, v)| v.into_owned()).collect::<Vec<_>>();
            let hash = get("xt").iter().find_map(|x| x.strip_prefix("urn:btih:").map(String::from)).filter(|h| h.len() == 40);
            let name = get("dn").first().cloned().unwrap_or_else(|| "رابط مغناطيسي".into());
            let src: Vec<String> = get("tr").into_iter().map(|t| format!("tracker:{t}")).collect();
            match hash.and_then(|h| serde_json::from_value::<Stream>(serde_json::json!({ "infoHash": h.to_lowercase(), "sources": src, "name": name })).ok()) {
                Some(s) => { self.texts.remove(&Field::Search); self.play_raw(s, name) }
                None => self.say("الرابط المغناطيسي غير صالح"),
            }
        } else if q.starts_with("http") {
            if let Ok(s) = serde_json::from_value::<Stream>(serde_json::json!({ "url": q, "name": q })) { self.texts.remove(&Field::Search); self.play_raw(s, "رابط مباشر".into()); }
        } else { self.search_now(); }
    }
    /// A stremio:// link clicked in the browser. An add-on is only shown; installing it is up to the user.
    pub fn open_link(&mut self, s: &str) {
        if !self.cfg.links { return }
        match crate::links::read(s) {
            crate::links::Link::Addon(u) => {
                if self.pl.as_ref().is_some_and(|p| !p.paused) { self.pause(); }
                self.ask_addon(&u);
            }
            crate::links::Link::Title { ty, id, video } => { self.close_player(); self.modal = Modal::None; self.open(&ty, &id, None, false); if let Some(v) = video { self.pick_source(&v); } }
            crate::links::Link::Nothing => {}
        }
        self.dirty = true;
    }
    pub fn sign_in(&mut self) {
        let get = |f| self.texts.get(&f).map(|s| s.trim().to_string()).unwrap_or_default();
        let (email, password) = (get(Field::Email), self.texts.get(&Field::Pass).cloned().unwrap_or_default());
        if email.is_empty() || password.is_empty() || self.login.busy { return }
        (self.login.busy, self.login.bad, self.focus) = (true, false, None);
        self.enter(stremio_core::types::api::AuthRequest::Login { email, password, facebook: false });
    }
    fn enter(&mut self, how: stremio_core::types::api::AuthRequest) {
        let p = self.core.read().ctx.profile.clone();
        self.login.before = Some((p.addons, p.settings));
        self.core.send(Action::Ctx(ActionCtx::Authenticate(how)));
    }
    pub fn sign_out(&mut self) {
        self.login.before = Some((vec![], self.core.read().ctx.profile.settings.clone()));
        self.core.send(Action::Ctx(ActionCtx::Logout));
    }
    /// The account has its own list of add-ons; settings stay as they were in the app.
    fn signed_in(&mut self) {
        (self.modal, self.link_poll, self.login.busy, self.focus) = (Modal::None, None, false, None);
        self.texts.remove(&Field::Pass);
        let now = self.core.read().ctx.profile.addons.clone();
        let own = now.iter().filter(|a| !a.flags.official).count();
        self.say(crate::lang::pick(format!("دخلت حسابك، ووصلت {own} من إضافاتك"), format!("Signed in. {own} of your add-ons came over")));
        if let Some((old, set)) = self.login.before.take() {
            self.settings(|s| *s = set);
            let left: Vec<Descriptor> = old.into_iter().filter(|a| !a.flags.official && !a.flags.protected && !now.iter().any(|n| n.transport_url == a.transport_url)).collect();
            if !left.is_empty() && !self.core.read().ctx.profile.addons_locked { self.modal = Modal::Keep(Rc::new(left)); }
        }
    }
    /// Anything from the lists on hand.
    pub fn surprise(&mut self) {
        let all: Vec<Rc<Card>> = self.disc.iter().cloned().chain(self.rows.iter().flat_map(|r| r.cards.iter().cloned())).filter(|c| !c.watched && matches!(c.ty.as_str(), "movie" | "series") && c.id != self.det.id).collect();
        if all.is_empty() { return self.say("ما فيه نتائج") }
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let c = all[(n / 100) as usize % all.len()].clone();
        self.open(&c.ty, &c.id, None, false);
    }
    pub fn ask_addon(&mut self, link: &str) {
        let link = link.trim().replace("stremio://", "https://");
        let link = if link.contains("manifest.json") { link } else { format!("{}/manifest.json", link.trim_end_matches('/')) };
        match url::Url::parse(&link) {
            Ok(u) if u.scheme().starts_with("http") => {
                self.core.send_to(CoreField::AddonDetails, Action::Load(ActionLoad::AddonDetails(stremio_core::models::addon_details::Selected { transport_url: u })));
                self.modal = Modal::Addon;
                self.focus = None;
            }
            _ => self.say("رابط الإضافة غير صالح"),
        }
    }

    // ------------------------------------------------------------ core → view caches

    fn rebuild(&mut self, fields: &[CoreField]) {
        let core = self.core.clone();
        let m = core.read();
        let rows = |c: &catalogs_with_extra::CatalogsWithExtra, prefix: &str| -> Vec<Row> {
            c.catalogs.iter().enumerate().filter_map(|(i, pages)| {
                let first = pages.first()?;
                let name = m.ctx.profile.addons.iter().find(|a| a.transport_url == first.request.base)
                    .and_then(|a| a.manifest.catalogs.iter().find(|c| c.id == first.request.path.id && c.r#type == first.request.path.r#type))
                    .and_then(|c| c.name.clone()).unwrap_or_else(|| first.request.path.id.clone());
                let mut cards = vec![];
                let mut loading = false;
                for p in pages {
                    match &p.content {
                        Some(Loadable::Ready(v)) => cards.extend(v.iter().take(40).map(|m| Rc::new(card_of(m)))),
                        Some(Loadable::Err(_)) => {}
                        _ => loading = true,
                    }
                }
                (loading || !cards.is_empty()).then(|| Row { key: format!("{prefix}{i}"), title: if prefix == "s" && matches!(name.as_str(), "Popular" | "Top") { ty_ar(&first.request.path.r#type).to_string() } else { row_title(&name, &first.request.path.r#type) }, cards: Rc::new(cards), loading, more: Some(first.request.clone()), index: i })
            }).collect()
        };
        let mut reload = false;
        for f in fields {
            match f {
                CoreField::Board => { let r = rows(&m.board, "b"); self.rows = r }
                CoreField::Search => { let r = rows(&m.search, "s"); self.search_rows = r }
                CoreField::ContinueWatching => self.cont = Rc::new(m.continue_watching.items.iter().map(|i| Rc::new(card_lib(&i.library_item, i.notifications))).collect()),
                CoreField::Discover => self.disc = Rc::new(m.discover.catalog.iter().filter_map(|p| p.content.as_ref()?.ready()).flatten().map(|x| Rc::new(card_of(x))).collect()),
                CoreField::Library => self.lib = Rc::new(m.library.catalog.iter().map(|i| Rc::new(card_lib(i, 0))).collect()),
                CoreField::MetaDetails => self.build_details(&m),
                CoreField::Ctx => {
                    let same = m.ctx.profile.addons.len() == self.addons_seen.len() && m.ctx.profile.addons.iter().zip(&self.addons_seen).all(|(a, b)| a.transport_url == *b);
                    reload |= !same;
                    if self.page == Page::Details { self.build_details(&m); }
                }
                _ => {}
            }
        }
        drop(m);
        if reload { self.load_board(); }
    }

    fn build_details(&mut self, m: &Core) {
        let d = &m.meta_details;
        let Some(sel) = d.selected.as_ref().filter(|s| s.meta_path.id == self.det.id) else { return };
        let meta = d.meta_items.iter().find_map(|r| r.content.as_ref()?.ready().map(|m| (m, &r.request)));
        let mut n = Det { ty: self.det.ty.clone(), id: self.det.id.clone(), ..Default::default() };
        n.failed = meta.is_none() && !d.meta_items.is_empty() && d.meta_items.iter().all(|r| matches!(r.content, Some(Loadable::Err(_))));
        n.video = sel.stream_path.as_ref().map(|p| p.id.clone());
        if let Some(l) = &d.library_item {
            n.in_library = !l.removed && !l.temp;
            n.watched = l.watched();
            n.resume = l.state.video_id.clone();
            n.offset = l.state.time_offset;
        }
        n.liked = matches!(&d.rating_info, Some(Loadable::Ready(r)) if r.status.is_some());
        if let Some((meta, req)) = meta {
            let p = &meta.preview;
            let cat = |c: &str| p.links.iter().filter(|l| l.category == c).map(|l| l.name.clone()).collect::<Vec<_>>();
            n.ready = true;
            n.name = p.name.clone();
            n.poster = p.poster.as_ref().map(|u| u.to_string());
            n.bg = p.background.as_ref().map(|u| small(u.as_str()));
            n.logo = p.logo.as_ref().map(|u| u.to_string());
            n.desc = p.description.clone().unwrap_or_default();
            n.year = p.release_info.clone().unwrap_or_default();
            n.runtime = p.runtime.as_deref().map(runtime_ar).unwrap_or_default();
            n.rating = cat("imdb").first().cloned().unwrap_or_default();
            n.genres = cat("Genres");
            n.cast = cat("Cast");
            n.trailer = p.trailer_streams.first().cloned();
            n.meta_req = Some(req.clone());
            for v in &meta.videos {
                let (season, ep) = v.series_info.as_ref().map(|s| (s.season, s.episode)).unwrap_or((1, n.eps.len() as u32 + 1));
                if !n.seasons.contains(&season) { n.seasons.push(season); }
                let current = d.library_item.as_ref().filter(|l| l.state.video_id.as_deref() == Some(&v.id) && l.state.duration > 0);
                n.eps.push(Rc::new(Ep {
                    id: v.id.clone(), season, ep, name: v.title.clone(), desc: v.overview.clone().unwrap_or_default(), thumb: v.thumbnail.clone(), date: v.released,
                    watched: d.watched.as_ref().is_some_and(|w| w.get_video(&v.id)),
                    progress: current.map(|l| (l.state.time_offset as f32 / l.state.duration as f32).min(1.)).unwrap_or(0.),
                }));
            }
            // Specials go last.
            n.seasons.sort_by_key(|s| if *s == 0 { u32::MAX } else { *s });
            if n.ty == "movie" && n.eps.len() <= 1 { n.eps.clear(); n.seasons.clear(); }
        }
        let mut srcs = vec![];
        let made = self.made_in();
        let quality = self.quality_for(&n.ty, &n.id, &n.genres);
        let minutes = meta.and_then(|m| m.0.preview.runtime.as_deref().and_then(crate::app::minutes_of)).unwrap_or(if self.det.ty == "movie" { 110. } else { 30. });
        let want = if self.cfg.src_lang { m.ctx.profile.settings.audio_language.clone().unwrap_or_else(|| made.into()) } else { String::new() };
        for r in d.meta_streams.iter().chain(&d.streams) {
            n.addons_asked += 1;
            match &r.content {
                Some(Loadable::Ready(list)) => {
                    let addon = m.ctx.profile.addons.iter().find(|a| a.transport_url == r.request.base).map(|a| a.manifest.name.clone()).unwrap_or_default();
                    for s in list {
                        let (sc, playable) = score(s, quality);
                        // Another language is the last resort; one that was asked for by name goes first. How many share it decides the rest,
                        // or a source nobody has would win for saying the right word.
                        let tongue = crate::about::tongue(s, &want, made);
                        let sc = if !playable { sc } else if tongue < 0 { sc - 250. } else if want != made { sc + 150. * tongue as f32 } else { sc };
                        let title = s.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| addon.clone()).replace('\n', " ");
                        let less = if self.cfg.no_thin { crate::about::squeezed(s, minutes) } else { 0. };
                        let (sc, thin) = (sc - 45. * less.min(3.), less > 0.85);
                        srcs.push(Src { stream: s.clone(), req: Some(r.request.clone()), addon: addon.clone(), title, desc: s.description.clone().unwrap_or_default(), score: sc, playable, res: lines_of(s), tongue, thin });
                    }
                }
                Some(Loadable::Err(_)) => {}
                _ => n.pending += 1,
            }
        }
        // What worked last time goes first.
        if let Some(Loadable::Ready(Some(last))) = d.last_used_stream.as_ref().and_then(|r| r.content.as_ref()) {
            // Unless the quality asked for is on offer and that one falls short of it.
            let q = quality;
            let have = srcs.iter().any(|s| s.playable && s.res == q);
            for s in &mut srcs { if !s.thin && s.stream.is_source_match(last) && (s.res == q || !have) { s.score += 1000.; } }
        }
        srcs.sort_by(|a, b| b.score.total_cmp(&a.score));
        n.srcs = Rc::new(srcs);
        if n.ready && self.season == 0 {
            self.season = n.eps.iter().find(|e| Some(&e.id) == n.resume.as_ref()).map(|e| e.season).or(n.seasons.first().copied()).unwrap_or(1);
        }
        let first = n.ready && !self.det.ready;
        self.det = n;
        // Streams of the likely episode are fetched before anyone presses play.
        if first && self.det.ty != "movie" && let Some(v) = self.next_ep() { self.prefetch(&self.det.ty, &self.det.id, Some(&v)); }
    }
    /// Episode the main button should play.
    pub fn next_ep(&self) -> Option<String> {
        let d = &self.det;
        let now = chrono::Utc::now();
        if let Some(e) = d.eps.iter().find(|e| Some(&e.id) == d.resume.as_ref()) && (!e.watched || d.offset > 0) { return Some(e.id.clone()); }
        let aired = |e: &&Rc<Ep>| e.season > 0 && e.date.is_none_or(|t| t <= now);
        d.eps.iter().filter(aired).find(|e| !e.watched).or_else(|| d.eps.iter().find(aired)).or(d.eps.first()).map(|e| e.id.clone())
    }

    // ------------------------------------------------------------ frame

    pub fn tick(&mut self) {
        if !matches!(self.modal, Modal::Account | Modal::Friends) && self.pl.as_ref().is_none_or(|p| p.menu == crate::player::Menu::None) {
            self.popup.open = false;
        }
        while let Ok(j) = self.jobs.try_recv() { j(self); self.dirty = true; }
        let mut changed: Vec<CoreField> = vec![];
        while let Ok(msg) = self.core_rx.try_recv() {
            self.dirty = true;
            match msg {
                CoreMsg::Changed(f) => for x in f { if !changed.contains(&x) { changed.push(x) } },
                CoreMsg::Event(e) => self.on_event(e),
            }
        }
        if !changed.is_empty() { self.rebuild(&changed); }
        if self.search_at.is_some_and(|t| t.elapsed().as_millis() > 320) { self.search_at = None; self.search_now(); self.dirty = true; }
        if self.addons.search_at.is_some_and(|t| t.elapsed().as_millis() > 320) { self.addons.search_at = None; if self.addons_tab == 1 { self.addons_refresh(); } self.dirty = true; }
        if self.modal == Modal::Avatar && self.avatars.search_at.is_some_and(|t| t.elapsed().as_millis() >= 330) {
            self.avatar_search();
        }
        if self.link_poll.is_some_and(|t| t.elapsed().as_millis() > 2000) { self.poll_link(); }
        // For measuring: RUSTEMIO_PLAY="series tt1 tt1:1:1 4000" plays that, 4 s after the start.
        if let Some(p) = self.play_at.clone() && self.t0.elapsed().as_millis() as u64 > p.3 { self.play_at = None; if p.0 == "url" { self.texts.insert(Field::Search, p.1.clone()); return self.submit_search() } let v = Some(p.2).filter(|v| !v.is_empty()); self.open(&p.0, &p.1, v, true); }
        self.load_sets();
        self.load_anime();
        self.find_origin();
        self.tick_server();
        self.race_tick();
        crate::player::set_lite(!self.core.read().ctx.profile.settings.ass_subtitles_styling);
        self.tick_player();
        self.party_tick();
        self.tick_web_party();
        self.tick_discord();
        self.tick_friends();
        if self.cfg.css_on && self.css_check.elapsed().as_secs() >= 2 {
            self.css_check = Instant::now();
            if crate::css::changed(self.css.mtime) {
                self.css = crate::css::load();
                self.dirty = true;
            }
        }
        self.tick_rescue();
        self.tick_preload();
        self.tick_update();
        self.tick_warm();
        self.tick_ahead();
        self.greet_tick();
        if self.toasts.iter().any(|t| t.1.elapsed().as_secs_f32() > crate::motion::TOAST - 0.2) { self.toasts.retain(|t| t.1.elapsed().as_secs_f32() < crate::motion::TOAST); self.dirty = true; }
        self.sweep_turn(false);
        if self.page == Page::Home && self.pl.is_none() && self.active && self.cfg.look.turn > 0 && self.hero_at.elapsed().as_secs() >= self.cfg.look.turn as u64 { self.hero += 1; self.hero_at = Instant::now(); self.dirty = true; }
        // Hand memory back once nothing has played for a while.
        if self.pl.is_none() {
            if self.mpv.is_some() && self.pre.is_none() && self.mpv_idle.elapsed().as_secs() > 45 { self.mpv = None; }
            if self.server.running() && self.server.last_used.is_some_and(|t| t.elapsed().as_secs() > 180) && !self.quick() { self.server.stop(); }
        }
        if let Some((id, at, done)) = self.hover_card.clone() && !done && at.elapsed().as_millis() > 80 {
            self.hover_card = Some((id.clone(), at, true));
            if let Some((ty, id)) = id.split_once('\n') { self.prefetch(ty, id, None); }
        }
    }
    /// The best answer to a search is most likely the one that was looked for.
    pub fn likely(&self) -> Option<(String, String, Option<String>)> {
        // The film on show is one click away. Only while somebody is at the mouse: it changes every few seconds.
        if self.page == Page::Home && self.cfg.look.hero < 3 && self.cfg.preload == 2 && self.quick() && !self.studio && self.t0.elapsed().as_millis() > 1500 {
            let pick = self.hero_pick();
            let ok = |c: &&Rc<Card>| matches!(c.ty.as_str(), "movie" | "series") && !c.id.starts_with("tmdb:");
            let now = pick.get(self.hero % pick.len().max(1)).filter(ok).filter(|_| self.active && self.moved.elapsed().as_secs() < 3 && self.hero_at.elapsed().as_millis() > 300);
            return now.or_else(|| pick.iter().filter(ok).find(|c| c.id == self.det.id && self.pre.is_some())).map(|c| (c.ty.clone(), c.id.clone(), None));
        }
        if self.page != Page::Search || self.cfg.preload < 2 || !self.quick() || self.search_at.is_some() { return None }
        self.found.first().filter(|c| matches!(c.ty.as_str(), "movie" | "series") && !c.id.starts_with("tmdb:")).map(|c| (c.ty.clone(), c.id.clone(), None))
    }
    /// The card the pointer has stayed on for a moment.
    pub fn hovered(&self) -> Option<(String, String, Option<String>)> {
        let (id, ..) = self.hover_card.as_ref().filter(|h| h.1.elapsed().as_millis() > 90)?;
        let (ty, id) = id.split_once('\n')?;
        (self.quick() && matches!(ty, "movie" | "series") && !id.starts_with("tmdb:")).then(|| (ty.into(), id.into(), None))
    }
    /// An episode on the screen has its sources looked up as well.
    pub fn ep_seen(&mut self, id: &str) { if self.det.id.starts_with("tt") && self.ahead_of.len() < 400 && self.ahead_of.insert(id.into()) { self.ahead.push((self.det.ty.clone(), self.det.id.clone(), Some(id.into()))); } }
    /// Looks up the sources of the posters on the screen, one after the other. Lists only: nothing of a film is fetched.
    /// Later that is one question less, for a series two, between the click and the picture.
    fn tick_ahead(&mut self) {
        if self.ahead.is_empty() || self.pl.is_some() || self.cfg.preload < 2 || !self.quick() || !self.active || self.ahead_at.elapsed().as_millis() < 160 || self.t0.elapsed().as_millis() < 1500 { return }
        self.ahead_at = Instant::now();
        // The first row before the others, and what was scrolled past long ago not at all.
        if self.ahead.len() > 40 { let n = self.ahead.len() - 40; self.ahead.drain(..n); }
        let (ty, id, video) = self.ahead.remove(0);
        let video = if video.is_some() { video } else if ty == "movie" { None } else { Some(self.core.read().ctx.library.items.get(&id).and_then(|l| l.state.video_id.clone()).unwrap_or_else(|| format!("{id}:1:1"))) };
        self.prefetch(&ty, &id, video.as_deref());
    }
    /// The titles most likely to be opened next have their sources looked up right after the start.
    fn tick_warm(&mut self) {
        if self.warm_home || self.cfg.preload == 0 || self.t0.elapsed().as_millis() < 1500 { return }
        if self.quick() { let _ = self.server.ensure(self.cfg.torrent); }
        if self.cont.is_empty() { return }
        self.warm_home = true;
        for c in self.cont.iter().take(3) { self.prefetch(&c.ty, &c.id, c.video.as_deref()); }
        for c in self.cont.clone().iter().take(2) { self.warm_title(&c.ty, &c.id); }
    }
    fn on_event(&mut self, e: Event) {
        match e {
            Event::AddonInstalled { .. } => { self.modal = Modal::None; self.say("تم تثبيت الإضافة"); self.load_addons(); }
            Event::AddonUninstalled { .. } => { self.say("تم حذف الإضافة"); self.load_addons(); }
            Event::UserAuthenticated { .. } => self.signed_in(),
            Event::UserLoggedOut { .. } => { if let Some((_, set)) = self.login.before.take() { self.settings(|s| *s = set); } self.say("تم تسجيل الخروج") }
            Event::Error { error, source } => {
                if matches!(*source, Event::UserAuthenticated { .. }) { (self.login.busy, self.login.bad, self.login.before) = (false, true, None); self.dirty = true; if self.login.web { self.say("ما ضبط الدخول، جرّب بكود جديد"); self.account_web(); } }
                let s = format!("{error:?}");
                eprintln!("core error: {s}");
                if s.contains("AddonAlreadyInstalled") { self.modal = Modal::None; self.say("الإضافة مثبتة من قبل"); }
                else if s.contains("AddonConfigurationRequired") { self.say("هذه الإضافة تحتاج إعدادًا من موقعها أولًا"); }
                else if s.contains("AddonIsProtected") { self.say("إضافة أساسية لا يمكن حذفها"); }
            }
            _ => {}
        }
    }
    fn poll_link(&mut self) {
        use stremio_core::{runtime::msg::ActionLink, types::api::AuthRequest};
        self.link_poll = Some(Instant::now());
        let token = match &self.core.read().auth_link.data { Some(Loadable::Ready(d)) => Some(d.auth_key.clone()), _ => None };
        match token {
            Some(token) => { self.link_poll = None; self.enter(AuthRequest::LoginWithToken { token }); }
            None => self.core.send_to(CoreField::AuthLink, Action::Link(ActionLink::ReadData)),
        }
    }
    pub fn pal(&self) -> Pal {
        let c = &self.cfg;
        let mut p = themed(if self.pl.is_some() && c.theme == "light" { "midnight" } else { &c.theme }, c.accent);
        if c.paint[2] > 0. && c.theme != "light" { let f = |v: f32| crate::studio::hsv(c.paint[0], c.paint[1], c.paint[2] + v); (p.bg, p.panel, p.raise) = (f(0.), f(0.035), f(0.07)); }
        if self.mood_k > 0.01 && self.pl.is_none() {
            let k = self.mood_k * self.mood_now();
            let mix = |a: u32, b: u32| [16, 8, 0].iter().fold(0, |o, s| o << 8 | ((a >> s & 255) as f32 * (1. - k) + (b >> s & 255) as f32 * k).round() as u32);
            if c.theme == "light" { let soft = |v: f32| self.mood.map(|x| (255. - (255. - x) * v) as u32).iter().fold(0, |a, x| a << 8 | x); (p.bg, p.raise) = (mix(p.bg, soft(0.3)), mix(p.raise, soft(0.4))); }
            else { (p.bg, p.panel, p.raise) = (mix(p.bg, self.mood_hex(84.)), mix(p.panel, self.mood_hex(100.)), mix(p.raise, self.mood_hex(118.))); }
        }
        if self.cfg.css_on {
            if let Some(bg) = self.css.bg { p.bg = bg; }
            if let Some(panel) = self.css.panel { p.panel = panel; }
            if let Some(raise) = self.css.raise { p.raise = raise; }
            if let Some(acc) = self.css.accent {
                p.acc = acc;
                let l = 0.2126 * (acc >> 16 & 255) as f32 + 0.7152 * (acc >> 8 & 255) as f32 + 0.0722 * (acc & 255) as f32;
                p.on_acc = if l > 148. { 0x050506 } else { 0xffffff };
            }
            if let Some(text) = self.css.text { p.hi = text; }
            if let Some(muted) = self.css.muted { p.muted = muted; }
        }
        p
    }
    pub fn dragging(&self) -> bool { self.drag.is_some() }
    /// The slider that is being moved.
    pub fn held(&self) -> Option<R> { self.drag.as_ref().map(|d| d.0) }
    /// The button of the mouse is down on it.
    pub fn pressed(&self, a: R) -> bool { let a = self.g.place(a).and(self.clip.last().unwrap()); self.press.is_some_and(|p| a.has(p)) && a.has(self.mouse) }
    /// Titles follow the interface language unless changed afterwards.
    pub fn set_lang(&mut self, l: &str) {
        self.cfg.lang = l.into();
        lang::set(l == "en");
        self.set_arabic(l == "ar");
        self.anims.clear();
        self.rebuild(&[CoreField::Board, CoreField::Search, CoreField::ContinueWatching, CoreField::Discover, CoreField::Library]);
    }
    pub fn set_arabic(&mut self, on: bool) {
        self.cfg.arabic = on;
        self.save_cfg();
        self.ar_rows.clear();
        self.forget_extra();
        self.query.clear();
        if on { self.load_arabic_rows(); }
    }
    /// Anything that needs the timer to keep running while idle.
    pub fn draw(&mut self) -> windows::core::Result<()> {
        // custom.css stands above the settings while drawing; the settings themselves stay as they are.
        let own = (self.cfg.poster, self.cfg.glass, self.cfg.look.space, self.cfg.look.round);
        let put = (self.css.poster.unwrap_or(own.0), self.css.glass.unwrap_or(own.1), self.css.card_gap.unwrap_or(own.2), self.css.radius.unwrap_or(own.3));
        if self.cfg.css_on { (self.cfg.poster, self.cfg.glass, self.cfg.look.space, self.cfg.look.round) = put; }
        let done = self.draw_all();
        if self.cfg.css_on { (self.cfg.poster, self.cfg.glass, self.cfg.look.space, self.cfg.look.round) = own; }
        self.sweep_turn(true);
        done
    }
    fn draw_all(&mut self) -> windows::core::Result<()> {
        let now = Instant::now();
        self.dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;
        self.animating = self.img.pump(&self.g);
        self.dirty = false;
        self.hits.clear();
        self.sliders.clear();
        self.card_seen = false;
        self.on_screen.clear();
        self.in_modal = self.modal != Modal::None;
        if self.page != Page::Home || self.pl.is_some() { self.studio = false; }
        self.follow_mood();
        let clear = self.pl.as_ref().is_some_and(|p| p.visible);
        // The player stays dark under the light theme.
        set_pal(self.pal());
        self.g.mirror((lang::en() && self.pl.is_none()).then_some(self.g.w));
        self.apply_corners();
        self.g.set_straight(self.cfg.look.plain);
        self.g.begin(if clear { C(0, 0.) } else { BG });
        let full = r(0., 0., self.g.w, self.g.h);
        self.clip = vec![full];
        if self.pl.is_some() { self.draw_player(); } else {
            self.glow();
            match self.page {
                Page::Home => self.home(), Page::Discover => self.discover(), Page::Library => self.library(), Page::Calendar => self.calendar(),
                Page::Addons => self.addons(), Page::Settings => self.settings_page(), Page::Search => self.search_page(), Page::Details => self.details(), Page::List => self.list_page(),
            }
            // A new page comes out of the background instead of jumping in.
            let here = (self.page, if self.page == Page::Details { self.det.id.clone() } else { String::new() });
            if self.seen_page != here { (self.seen_page, self.page_at) = (here, Instant::now()); }
            let k = self.page_at.elapsed().as_secs_f32() / 0.24;
            if k < 1. && self.cfg.motion { self.g.fill(full, 0., BG.a((1. - k) * (1. - k))); self.animating = true; }
            self.chrome();
            if self.studio { self.in_studio = true; self.studio_ui(); self.in_studio = false; } else { self.update_card(); }
        }
        self.in_modal = false;
        self.g.mirror(lang::en().then_some(self.g.w));
        if self.modal != Modal::None { self.draw_modal(); }
        if !self.popup.open && self.popup.active() && self.pl.as_ref().is_none_or(|p| !p.visible) { self.g.mirror(None); self.popup_surface(); self.own_picture(); }
        self.draw_party_invite();
        self.draw_toasts();
        self.g.mirror(None);
        self.sweep_draw();
        if !self.card_seen { self.hover_card = None; }
        self.wheel = 0.;
        self.glass_sync();
        self.g.end()
    }

    // ------------------------------------------------------------ widgets

    /// The editor lies over the page, which then does not feel the pointer there.
    fn covered(&self) -> bool { self.studio && !self.in_studio && self.g.place(self.studio_rect()).has(self.mouse) }
    pub fn hov(&self, a: R) -> bool { !self.in_modal && !self.covered() && self.g.place(a.and(self.clip.last().unwrap())).has(self.mouse) && self.drag.is_none() }
    pub fn hit(&mut self, a: R, f: impl Fn(&mut App) + 'static) {
        if self.in_modal { return }
        let a = a.and(self.clip.last().unwrap());
        if a.w > 0. && a.h > 0. { self.hits.push((self.g.place(a), Rc::new(f))); }
    }
    pub fn slider(&mut self, a: R, f: impl Fn(&mut App, f32, bool) + 'static) { let a = a.and(self.clip.last().unwrap()); if !self.in_modal && a.h > 0. { self.sliders.push((self.g.place(a), Rc::new(f))); } }
    pub fn clip(&mut self, a: R) { let a = a.and(self.clip.last().unwrap()); self.clip.push(a); self.g.push_clip(a); }
    pub fn unclip(&mut self) { self.clip.pop(); self.g.pop_clip(); }
    pub fn anim(&mut self, k: u64, target: f32) -> f32 {
        if self.anims.len() > 3000 { self.anims.clear(); }
        let v = self.anims.entry(k).or_insert(target.min(0.).max(0.));
        if !self.cfg.motion { *v = target; }
        *v += (target - *v) * (1. - (-self.dt * 16.).exp());
        if (target - *v).abs() > 0.004 { self.animating = true } else { *v = target }
        *v
    }
    pub fn anims_at(&self, k: u64) -> f32 { self.anims.get(&k).copied().unwrap_or(0.) }
    /// Smooth scrolling; returns the offset for content of length `len` inside `a`.
    pub fn scroll(&mut self, k: &str, a: R, len: f32, horiz: bool) -> f32 {
        let max = (len - if horiz { a.w } else { a.h }).max(0.);
        let over = self.hov(a) && self.wheel != 0. && (self.shift == horiz);
        let e = self.scrolls.entry(k.to_string()).or_default();
        if over { e.1 -= self.wheel * 130.; self.wheel = 0.; }
        e.1 = e.1.clamp(0., max);
        if !self.cfg.motion { e.0 = e.1; }
        e.0 += (e.1 - e.0) * (1. - (-self.dt * 15.).exp());
        if (e.1 - e.0).abs() > 0.3 { self.animating = true } else { e.0 = e.1 }
        e.0
    }
    pub fn scroll_by(&mut self, k: &str, d: f32) { self.scrolls.entry(k.into()).or_default().1 += d; }
    /// Buttons lie on a picture here, so glass has something to bend.
    fn lit(&self) -> bool { self.cfg.glass > 0 && self.pl.is_none() && !self.in_modal && matches!(self.page, Page::Home | Page::Details) }
    pub fn button(&mut self, a: R, icon: &'static str, label: &str, primary: bool, f: impl Fn(&mut App) + 'static) {
        let h = self.hov(a);
        let id = (a.x * 7. + a.y * 1313.) as usize;
        let k = self.anim(key("btn", id), h as u8 as f32);
        // It gives a little under the finger. In steps, as glass is made anew for every size.
        let down = self.pressed(a) && h;
        let down = (self.anim(key("btndown", id), down as u8 as f32) * 3.).round() / 3.;
        let (whole, a) = (a, r(a.x + a.h * 0.045 * down, a.y + a.h * 0.045 * down, a.w - a.h * 0.09 * down, a.h * (1. - 0.09 * down)));
        let (bg, fg) = if primary { (ACC.a(1. - 0.14 * k), ONA) } else { (C(0xffffff, 0.09 + 0.1 * k), HI) };
        if !primary && self.lit() && self.g.refract(a, a.h / 2., if self.cfg.glass == 1 { 1.2 } else { 7. }) { self.g.fill(a, a.h / 2., C(0x101012, 0.3)); self.g.fill(a, a.h / 2., bg); if self.cfg.look.rim { self.g.glow(a, a.h / 2., 0.85 + 0.15 * k); } } else { self.g.fill(a, a.h / 2., bg); }
        let fill = primary && matches!(icon, icons::PLAY | icons::HEART | icons::STAR | icons::MARK);
        if label.is_empty() { self.g.icon(icon, a.x + a.w / 2., a.y + a.h / 2., a.h * 0.44, fg, fill); }
        else if icon.is_empty() { self.g.text(label, a, t(a.h * 0.36, W::Bold, fg).center().mid()); }
        else {
            let st = t(a.h * 0.37, W::Black, fg).mid();
            let (w, _) = self.g.measure(label, a.w, st);
            let x = a.x + (a.w + w + a.h * 0.55) / 2.;
            self.g.icon(icon, x - a.h * 0.2, a.y + a.h / 2., a.h * 0.42, fg, fill);
            self.g.text(label, r(x - a.h * 0.55 - w - 4., a.y, w + 4., a.h), st);
        }
        if primary { if !label.is_empty() { self.shine(a, a.h / 2., key("btnshine", id), h); } } else if self.pl.is_none() { self.rim_light(a, a.h / 2., k); }
        self.hit(whole, f);
    }
    /// A pill sized to its label, laid out from the right edge `x`; returns the next `x`.
    pub fn pill(&mut self, x: f32, y: f32, label: &str, on: bool, f: impl Fn(&mut App) + 'static) -> f32 {
        let (w, _) = self.g.measure(label, 400., t(15., W::Bold, HI));
        let a = r(x - w - 32., y, w + 32., 36.);
        let k = self.hov(a) as u8 as f32;
        self.g.fill(a, 18., if on { ACC } else { C(0xffffff, 0.08 + 0.08 * k) });
        self.g.text(label, a, t(15., W::Bold, if on { ONA } else { HI }).center().mid());
        self.hit(a, f);
        a.x - 8.
    }
    pub fn field(&mut self, f: Field, a: R, hint: &str, icon: &'static str) {
        let on = self.focus == Some(f);
        let look = f == Field::Search;
        // The search field: once something is written, a drop of glass that empties it parts from its end.
        let full = look && self.texts.get(&f).is_some_and(|t| !t.is_empty());
        let part = if look { self.anim(key("orb", 0), full as u8 as f32) } else { 0. };
        let wide = if look { self.anim(key("orb", 1), (on || full) as u8 as f32) } else { 0. };
        let whole = a;
        let a = if look {
            let (grow, gone) = ((wide * 2.).round(), (part * (a.h + 8.) / 4.).round() * 4.);
            r(a.x - grow + gone, a.y - grow / 2., a.w + 2. * grow - gone, a.h + grow)
        } else { a };
        if look && self.cfg.glass > 0 {
            if part > 0.04 {
                // It springs out a little too far and settles.
                let p = part - 1.;
                let d = whole.h * (0.45 + 0.55 * (1. + 2.7 * p * p * p + 1.7 * p * p)).max(0.2);
                let q = r(whole.x + (whole.h - d) / 2., whole.y + (whole.h - d) / 2., (d / 2.).round() * 2., (d / 2.).round() * 2.);
                let h = self.hov(whole_orb(whole));
                if self.g.refract(q, q.w / 2., 1.2) { self.g.fill(q, q.w / 2., C(0x000000, 0.28)); self.g.fill(q, q.w / 2., C(0xffffff, if h { 0.2 } else { 0.07 })); self.g.glow(q, q.w / 2., part); }
                self.g.icon(icons::CLOSE, q.x + q.w / 2., q.y + q.h / 2., q.h * 0.42, HI.a(part), false);
            }
            if self.cfg.look.rim { self.g.shade(a, a.h / 2.); }
            if self.g.refract(a, a.h / 2., if self.cfg.glass == 1 { 1.6 } else { 9. }) {
                self.g.fill(a, a.h / 2., C(0x000000, if self.page == Page::Home { 0.34 } else { 0.1 }));
                self.g.fill(a, a.h / 2., C(0xffffff, 0.06 + 0.04 * wide));
                if self.cfg.look.rim { self.g.glow(a, a.h / 2., 0.85 + 0.15 * wide); }
            } else { self.g.fill(a, a.h / 2., C(0x1c1c20, 0.9)); }
        } else {
            if self.page == Page::Home { self.g.fill(a, a.h / 2., C(0x0a0a0c, 0.72)); }
            self.g.fill(a, a.h / 2., C(0xffffff, if on { 0.14 } else { 0.08 }));
            if on { self.g.stroke(a, a.h / 2., C(0xffffff, 0.55), 1.2); }
        }
        self.g.icon(icon, a.right() - 26., a.y + a.h / 2., 20., if on || full { HI } else { MUTED }, false);
        let mut s = self.texts.get(&f).cloned().unwrap_or_default();
        if f == Field::Pass { s = "•".repeat(s.chars().count()); }
        let inner = r(a.x + 18., a.y, a.w - 62., a.h);
        let st = t(16., W::Medium, HI).body().mid().verbatim();
        if s.is_empty() { self.g.text(hint, inner, T { c: DIM, own: true, ..st }); }
        else {
            // Show the tail when it does not fit.
            let mut shown = s.as_str();
            while self.g.measure(shown, 4000., st).0 > inner.w - 6. && shown.chars().count() > 1 { shown = &shown[shown.char_indices().nth(1).unwrap().0..]; }
            let w = self.g.measure(shown, 4000., st).0;
            if on && self.sel_all { self.g.fill(r(inner.right() - w - 2., a.y + 10., w + 4., a.h - 20.), 3., C(0xffffff, 0.3)); }
            self.g.text(shown, inner, st);
            if on && !self.sel_all {
                let x = if is_arabic(shown) != self.g.mirrored() { inner.right() - w - 3. } else { inner.right() + 1. };
                self.g.fill(r(x, a.y + a.h * 0.28, 1.5, a.h * 0.44), 0., ACC);
            }
        }
        self.hit(a, move |a| { a.sel_all = a.focus != Some(f) && a.texts.get(&f).is_some_and(|t| !t.is_empty()); a.focus = Some(f); if f == Field::Search && a.page != Page::Search { a.go(Page::Search) } });
        if full { self.hit(whole_orb(whole), |a| { a.texts.insert(Field::Search, String::new()); a.focus = Some(Field::Search); a.sel_all = false; a.search_at = Some(Instant::now()); if a.page != Page::Search { a.go(Page::Search); } }); }
    }

    /// Picture of an episode, from whichever address answers; the title's own backdrop stands in until then.
    pub fn thumb(&mut self, ar: Option<String>, own: Option<String>, a: R, rad: f32, px: u32) {
        for u in [ar.filter(|u| !u.is_empty()), own].into_iter().flatten() {
            if let Some((b, f)) = self.img.soon(&u, px) { self.g.image(&b, a, rad, f, false); if f < 1. { self.animating = true; } return }
            if !self.img.late(&u, px) { break }
        }
        if let Some(u) = self.det.bg.clone() && let Some((b, f)) = self.img.get(&u, 1280) { self.g.image(&b, a, rad, 0.45 * f, false); }
    }
    pub fn poster_url(&self, c: &Card) -> (Option<String>, String, bool) {
        if !self.cfg.arabic { return (c.poster.clone(), c.name.clone(), true) }
        match ar::get(&c.ty, &c.id) {
            Some(Some(a)) => (Some(a.poster.clone()).filter(|p| !p.is_empty()).or(c.poster.clone()), if a.name.is_empty() { c.name.clone() } else { a.name.clone() }, true),
            Some(None) => (c.poster.clone(), c.name.clone(), true),
            None => (None, String::new(), false),
        }
    }
    /// Title art for the current language.
    pub fn logo_of(&self, ty: &str, id: &str, own: Option<&String>) -> Option<Option<String>> {
        let other = own.cloned().or_else(|| id.starts_with("tt").then(|| format!("https://images.metahub.space/logo/medium/{id}/img")));
        if self.cfg.arabic { Some(ar::logo(ty, id)?.or(other)) } else { Some(other) }
    }
    /// Draws a title as its own art at the bottom right of `a`. False: write the name instead. Stays empty for a moment while the art loads, so the name does not flash first.
    pub fn title_art(&mut self, id: &str, logo: Option<Option<String>>, a: R, alpha: f32) -> bool { self.title_art_at(id, logo, a, alpha, false, false).is_some() }
    /// The same, half way up `a` when `mid`; gives the height drawn.
    pub fn title_art_at(&mut self, id: &str, logo: Option<Option<String>>, a: R, alpha: f32, mid: bool, center: bool) -> Option<f32> {
        let px = (a.w * self.g.scale).ceil() as u32;
        if let Some(url) = &logo {
            let Some(url) = url else { return None };
            if let Some((b, f)) = self.img.get(url, px) {
                // Art that would vanish on this background, or comes in a box, is no use.
                let light = self.cfg.theme == "light" && self.pl.is_none();
                if b.light < 0. || (if light { b.light > 105. } else { b.light < 50. }) { return None }
                // Long thin art and tall art get about the same weight.
                let k = (a.w / b.w).min(a.h / b.h).min((a.w * a.h * 0.62 / (b.w * b.h)).sqrt());
                let (w, h) = (b.w * k, b.h * k);
                self.g.contain(&b, r(if center { a.x + (a.w - w) / 2. } else { a.right() - w }, if mid { a.y + (a.h - h) / 2. } else { a.bottom() - h }, w, h), f * alpha, false);
                if f < 1. { self.animating = true; }
                return Some(h);
            }
            if self.img.failed(url, px) { return None }
        }
        if self.art_at.as_ref().is_none_or(|x| x.0 != id) { self.art_at = Some((id.into(), Instant::now())); }
        let wait = self.art_at.as_ref().unwrap().1.elapsed().as_millis() < 1500;
        if wait { self.animating = true; }
        wait.then_some(0.)
    }
    /// Poster with title. `a` is the poster itself; the title sits below it.
    pub fn card(&mut self, c: &Rc<Card>, a: R) {
        let whole = r(a.x, a.y, a.w, a.h + 40.);
        let play = self.cfg.card_play && c.ty != "collection";
        if whole.and(self.clip.last().unwrap()).h <= 0. || whole.and(self.clip.last().unwrap()).w <= 0. { return }
        let hov = self.hov(whole);
        let k = self.anim(key(&c.id, a.y as usize / 4000), hov as u8 as f32);
        let (mut url, name, known) = self.poster_url(c);
        // Wide cards use the backdrop.
        let land = a.w > a.h * 1.2 && c.aspect < 1.;
        if land && known {
            let back = self.cfg.arabic.then(|| ar::get(&c.ty, &c.id)).flatten().flatten().map(|a| a.bg.clone()).filter(|b| !b.is_empty()).or(c.bg.clone()).or_else(|| c.id.starts_with("tt").then(|| format!("https://images.metahub.space/background/medium/{}/img", c.id)));
            if let Some(b) = back { url = Some(b); }
        }
        let px = (a.w * self.g.scale * 1.04).ceil() as u32;
        let style = self.cfg.look.hover;
        let lift = if style == 1 { k } else { 0. };
        let low = a;
        let a = r(a.x, a.y - 3. * lift, a.w, a.h);
        self.g.zoom(1. + [0.035, 0.045, 0.][style.min(2) as usize] * k, a);
        if hov || lift > 0.01 {
            let tint = url.as_ref().and_then(|u| self.img.get(u, px)).map(|b| b.0.tint);
            if hov && !matches!(self.page, Page::Details) { self.mood_want = tint.or(self.mood_want); }
            // A glow in the poster's own colour instead of a black shadow.
            if let Some(c) = tint.filter(|_| lift > 0.01) { for i in 1..9 { self.g.fill(r(a.x, a.y + 5., a.w, a.h).grow(i as f32 * 1.8), 10. + i as f32 * 1.8, raw(c).a(0.055 * lift)); } }
        }
        self.g.fill(a, 10., C(0x17171a, 1.));
        let mut missing = known && url.is_none();
        if let Some(u) = &url {
            match self.img.get(u, px) {
                Some((b, f)) => { self.g.image(&b, a, 10., f, false); if f < 1. { self.animating = true; } }
                None => {
                    missing = self.img.failed(u, px);
                    if missing && c.poster.is_some() && c.poster != url && let Some((b, f)) = self.img.get(c.poster.as_ref().unwrap(), px) { self.g.image(&b, a, 10., f, false); missing = false; }
                    else if !missing { self.shimmer(a, 10.); }
                }
            }
        } else if !known { self.dirty = true; self.shimmer(a, 10.); }
        if missing { self.g.text(&name, r(a.x + 10., a.y + 10., a.w - 20., a.h - 20.), t(16., W::Bold, MUTED).center().mid().lines(4)); }
        if k > 0.01 {
            self.g.fill(a, 10., C(0, if play { 0.42 } else { 0.12 } * k));
            if style == 1 {
                self.g.light(a, 10., self.mouse, a.h.max(a.w) * 0.75, raw(0xffffff).a(0.26 * k), true);
                self.g.rim(a, 10., k);
            } else if self.cfg.gleam { self.g.stroke(a, 10., C(0xffffff, 0.3 * k), 1.5); self.g.edge_light(a, 10., self.mouse, C(0xffffff, k), 2.4); } else { self.g.stroke(a, 10., C(0xffffff, k), 2.); }
            if play {
                let (cx, cy) = (a.x + a.w / 2., a.y + a.h / 2.);
                self.g.circle(cx, cy, 25., ACC.a(k));
                self.g.icon(icons::PLAY, cx + 1., cy, 23., ONA.a(k), true);
            }
        }
        if self.cfg.look.edge && k < 0.99 { self.g.stroke(a, 10., C(0xffffff, 0.22 * (1. - k)), 1.); }
        if self.cfg.look.stars && c.badge == 0 && !c.rating.is_empty() {
            let q = r(a.right() - 58., a.y + 8., 50., 23.);
            self.g.fill(q, 9., raw(0).a(0.68));
            self.g.text(&format!("★ {}", c.rating), q, t(12., W::Bold, raw(0xffffff)).center().mid().verbatim());
        }
        if c.progress > 0. {
            let b = r(a.x + 10., a.bottom() - 12., a.w - 20., 4.);
            self.g.fill(b, 2., C(0, 0.6));
            let w = b.w * c.progress.clamp(0.02, 1.);
            self.g.fill(r(b.right() - w, b.y, w, 4.), 2., ACC);
        } else if c.watched {
            self.g.circle(a.x + 18., a.y + 18., 11., ACC);
            self.g.icon(icons::CHECK, a.x + 18., a.y + 18., 14., ONA, false);
        }
        if c.badge > 0 {
            self.g.fill(r(a.right() - 40., a.y + 8., 32., 24.), 12., ACC);
            self.g.text(&format!("+{}", c.badge), r(a.right() - 40., a.y + 8., 32., 24.), t(13., W::Bold, ONA).center().mid());
        }
        // On the screen: it may be opened any moment.
        if c.id.starts_with("tt") && matches!(c.ty.as_str(), "movie" | "series") && !self.on_screen.iter().any(|x| x.1 == c.id) { self.on_screen.push((c.ty.clone(), c.id.clone(), a.x + a.w / 2., a.y + a.h / 2.)); }
        if c.id.starts_with("tt") && matches!(c.ty.as_str(), "movie" | "series") && self.ahead_of.len() < 400 && self.ahead_of.insert(c.id.clone()) { self.ahead.push((c.ty.clone(), c.id.clone(), None)); }
        self.g.unzoom();
        let a = low;
        if self.cfg.titles || hov { self.g.text(&name, r(a.x, a.bottom() + 9., a.w, 26.), t(15., W::Bold, if hov { HI } else { C(0xd6d6da, 1.) }).center()); }
        if hov {
            self.card_seen = true;
            let id = format!("{}\n{}", c.ty, c.id);
            if self.hover_card.as_ref().map(|h| &h.0) != Some(&id) { self.hover_card = Some((id, Instant::now(), false)); }
        }
        let (c1, c2) = (c.clone(), c.clone());
        self.hit(whole, move |a| a.open(&c1.ty, &c1.id, None, false));
        if play { self.hit(r(a.x + a.w / 2. - 27., a.y + a.h / 2. - 27., 54., 54.), move |a| a.open(&c2.ty, &c2.id, None, true)); }
    }

    // ------------------------------------------------------------ input

    pub fn mouse_down(&mut self, p: (f32, f32)) {
        self.press = Some(p);
        // Nobody has to wait for it.
        self.sweep = None;
        if let Some(s) = self.sliders.iter().rev().find(|s| s.0.has(p)).cloned() {
            s.1(self, ((p.0 - s.0.x) / s.0.w).clamp(0., 1.), false);
            self.drag = Some(s);
        }
        self.dirty = true;
    }
    pub fn mouse_move(&mut self, p: (f32, f32)) {
        // Windows repeats the last position now and then, and some mice tremble on the desk: neither is a hand on the mouse.
        let far = (p.0 - self.still.0).abs() + (p.1 - self.still.1).abs();
        if far < 0.5 && self.mouse == p { return }
        let hand = far >= 8.;
        if hand { self.moved = Instant::now(); }
        if hand || self.still_at.elapsed().as_millis() > 600 { self.still = p; }
        self.still_at = Instant::now();
        if !hand && self.cursor_hidden() { return }
        self.mouse = p;
        if let Some(s) = self.drag.clone() { s.1(self, ((p.0 - s.0.x) / s.0.w).clamp(0., 1.), false); }
        self.dirty = true;
        if hand { self.player_moved(); }
    }
    pub fn mouse_up(&mut self, p: (f32, f32)) {
        self.dirty = true;
        if let Some(s) = self.drag.take() { s.1(self, ((p.0 - s.0.x) / s.0.w).clamp(0., 1.), true); self.press = None; return }
        let Some(d) = self.press.take() else { return };
        if (d.0 - p.0).abs() + (d.1 - p.1).abs() > 12. { return }
        self.focus = None;
        if let Some(h) = self.hits.iter().rev().find(|h| h.0.has(p)).cloned() { h.1(self); }
    }
    pub fn over_hit(&self) -> bool { self.hits.iter().rev().find(|h| h.0.has(self.mouse)).is_some_and(|h| h.0.w < self.g.w * 0.8 || h.0.h < 100.) || self.sliders.iter().any(|s| s.0.has(self.mouse)) }
    pub fn char(&mut self, c: char) {
        if std::mem::take(&mut self.eat) { return }
        let Some(f) = self.focus else { return };
        if c.is_control() { return }
        let s = self.texts.entry(f).or_default();
        if std::mem::take(&mut self.sel_all) { s.clear(); }
        s.push(c);
        self.edited(f);
    }
    fn edited(&mut self, f: Field) {
        if f == Field::Search { self.search_at = Some(Instant::now()); }
        if f == Field::AddonSearch { self.addons.search_at = Some(Instant::now()); }
        if f == Field::AvatarSearch { self.avatar_edited(); }
        self.dirty = true;
    }
    pub fn key(&mut self, vk: VIRTUAL_KEY, ctrl: bool) {
        self.eat = false;
        self.dirty = true;
        if let Some(f) = self.focus {
            match vk {
                VK_BACK => {
                    let s = self.texts.entry(f).or_default();
                    if std::mem::take(&mut self.sel_all) { s.clear(); }
                    else if ctrl { let cut = s.trim_end().rfind(' ').map(|i| i + 1).unwrap_or(0); s.truncate(cut); }
                    else { s.pop(); }
                    self.edited(f);
                }
                VK_RETURN => match f {
                    Field::Search => self.submit_search(),
                    Field::AddonUrl => { let u = self.texts.remove(&f).unwrap_or_default(); self.ask_addon(&u); }
                    Field::AddonSearch => { self.addons.search_at = None; if self.addons_tab == 1 { self.addons_refresh(); } self.focus = None; }
                    Field::TmdbKey => self.save_tmdb(),
                    Field::MdblistKey => self.save_mdblist(),
                    Field::AiKey => self.save_ai_key(),
                    Field::Cue => self.focus = None,
                    Field::Email => self.focus = Some(Field::Pass),
                    Field::Pass => self.sign_in(),
                    Field::PartyName => self.focus = None,
                    Field::PartyCode => self.party_enter(),
                    Field::PartyChat => self.party_say(),
                    Field::ProfileName => self.save_profile_name(),
                    Field::FriendCode => self.add_friend(),
                    Field::AvatarSearch => self.avatar_search(),
                },
                VK_TAB if f == Field::Email => self.focus = Some(Field::Pass),
                VK_TAB if f == Field::Pass => self.focus = Some(Field::Email),
                VK_ESCAPE if self.modal == Modal::Avatar => self.back(),
                VK_ESCAPE => self.focus = None,
                VK_A if ctrl => self.sel_all = true,
                VK_V if ctrl => {
                    let clip = crate::clipboard();
                    let s = self.texts.entry(f).or_default();
                    if std::mem::take(&mut self.sel_all) { s.clear(); }
                    s.push_str(clip.lines().next().unwrap_or("").trim());
                    self.edited(f);
                }
                _ => {}
            }
            return;
        }
        if self.modal == Modal::Avatar {
            match vk {
                VK_ESCAPE | VK_BACK => self.back(),
                VK_UP | VK_PRIOR => self.scroll_by("avatars", -230.),
                VK_DOWN | VK_NEXT => self.scroll_by("avatars", 230.),
                _ => {}
            }
            return;
        }
        if vk == VK_F11 || (vk == VK_F && !ctrl && self.pl.is_some()) { crate::toggle_fullscreen(self); return }
        if self.pl.is_some() && self.modal == Modal::None { self.player_key(vk); return }
        match vk {
            VK_ESCAPE if self.fullscreen.is_some() && self.modal == Modal::None => crate::toggle_fullscreen(self),
            VK_ESCAPE | VK_BACK => self.back(),
            VK_F if ctrl => self.go(Page::Search),
            VK_OEM_2 => self.go(Page::Search),
            VK_DOWN | VK_NEXT => self.scroll_by(&self.page_key(), if vk == VK_NEXT { 600. } else { 160. }),
            VK_UP | VK_PRIOR => self.scroll_by(&self.page_key(), if vk == VK_PRIOR { -600. } else { -160. }),
            VK_1 | VK_2 | VK_3 | VK_4 | VK_5 | VK_6 if ctrl => self.go([Page::Home, Page::Discover, Page::Library, Page::Calendar, Page::Addons, Page::Settings][(vk.0 - VK_1.0) as usize]),
            _ => {}
        }
    }
    fn page_key(&self) -> String { match self.page { Page::Details => "det".into(), Page::List => format!("List{}", self.list), p => format!("{p:?}") } }
    pub fn quick(&self) -> bool { self.cfg.quick && self.cfg.torrents && self.cfg.preload > 0 }
    pub fn is_fav(&self, id: &str) -> bool { self.favs.iter().any(|f| f.id == id) }
    pub fn toggle_fav(&mut self) {
        if self.det.id.is_empty() { return }
        let id = self.det.id.clone();
        let now_fav = if let Some(i) = self.favs.iter().position(|f| f.id == id) {
            self.favs.remove(i);
            self.say("حذفناه من المفضلة");
            false
        } else {
            self.favs.insert(0, Fav {
                id: self.det.id.clone(), ty: self.det.ty.clone(), name: self.det.name.clone(),
                poster: self.det.poster.clone(), bg: self.det.bg.clone(),
                year: self.det.year.clone(), rating: self.det.rating.clone(),
            });
            self.say("أضفناه للمفضلة");
            true
        };
        store("favorites", serde_json::to_vec(&self.favs).ok());
        if self.core.read().ctx.profile.auth.is_some() {
            use stremio_core::{runtime::msg::ActionMetaDetails, types::rating::Rating};
            self.core.send_to(CoreField::MetaDetails, Action::MetaDetails(ActionMetaDetails::Rate(now_fav.then_some(Rating::Liked))));
        }
    }
    pub fn profile_name(&self) -> String {
        if !self.cfg.profile_name.trim().is_empty() { return self.cfg.profile_name.trim().to_string(); }
        if !self.cfg.party_name.trim().is_empty() { return self.cfg.party_name.trim().to_string(); }
        // Never from the account's address: this name goes out to friends, to parties and to whoever has a web link.
        crate::lang::tl("زائر").to_string()
    }
    pub fn edit_profile_name(&mut self) {
        self.texts.insert(Field::ProfileName, self.profile_name());
        self.focus = Some(Field::ProfileName);
        self.sel_all = true;
        self.dirty = true;
    }
    pub fn save_profile_name(&mut self) {
        let n = self.texts.get(&Field::ProfileName).cloned().unwrap_or_default().trim().to_string();
        self.cfg.profile_name = n.clone();
        if !n.is_empty() { self.cfg.party_name = n; }
        self.save_cfg();
        self.focus = None;
        self.say("تم الحفظ");
    }
    pub fn add_friend(&mut self) {
        let code = self.texts.get(&Field::FriendCode).cloned().unwrap_or_default();
        let my_code = self.cfg.friend_code.clone();
        let my_name = self.profile_name();
        let my_av = self.cfg.avatar;
        let tx = self.tx.clone();
        match self.friends.send_request(&tx, &code, &my_code, &my_name, my_av, &self.cfg.avatar_url) {
            Ok(_) => {
                self.texts.remove(&Field::FriendCode);
                self.focus = None;
                self.say("تم إرسال طلب الصداقة");
            }
            Err(e) => self.say(e),
        }
    }
    pub fn invite_friend_to_party(&mut self, friend_code: String) {
        if self.party.is_none() {
            self.party_start(None);
        }
        let Some(pcode) = self.party.as_ref().map(|r| r.code.clone()) else { return };
        let title = self.pl.as_ref().map(|p| {
            if !self.det.name.is_empty() { self.det.name.clone() } else { p.title.clone() }
        }).unwrap_or_default();
        let my_code = self.cfg.friend_code.clone();
        let my_name = self.profile_name();
        let my_av = self.cfg.avatar;
        let tx = self.tx.clone();
        self.friends.send_party_invite(&tx, &friend_code, &my_code, &my_name, my_av, &self.cfg.avatar_url, &pcode, &title);
        self.say("تم إرسال الدعوة");
    }
    fn draw_party_invite(&mut self) {
        let Some(inv) = self.friends.invite.clone() else { return };
        let bw = 420f32.min(self.g.w - 40.);
        let b = r((self.g.w - bw) / 2., 22., bw, 76.);
        self.sheet(b, 18., C(0x101014, 0.96));
        self.hit(b, |_| {});
        crate::friends::draw_avatar(&self.g, &mut self.img, r(b.right() - 56., b.y + 16., 44., 44.), inv.from_avatar, &inv.from_avatar_url, &inv.from_name, Some(true), false);
        let line1 = crate::lang::pick(format!("دعوة من {}", inv.from_name), format!("Invite from {}", inv.from_name));
        let line2 = if inv.title.is_empty() {
            crate::lang::tl("يدعوك لغرفة نتابع سوا").to_string()
        } else {
            crate::lang::pick(format!("يشاهد {}", inv.title), format!("Watching {}", inv.title))
        };
        self.g.text(&line1, r(b.x + 152., b.y + 14., b.w - 220., 24.), t(15., W::Black, HI).verbatim());
        self.g.text(&line2, r(b.x + 152., b.y + 40., b.w - 220., 22.), t(13., W::Medium, MUTED).body().verbatim());
        let pcode = inv.party_code.clone();
        self.button(r(b.x + 76., b.y + 20., 68., 36.), "", "ادخل", true, move |a| {
            a.friends.invite = None;
            a.party_start(Some(pcode.clone()));
        });
        self.button(r(b.x + 12., b.y + 20., 58., 36.), "", "رفض", false, |a| {
            a.friends.invite = None;
        });
    }
    pub fn save_mdblist(&mut self) {
        self.cfg.mdblist_key = self.texts.get(&Field::MdblistKey).cloned().unwrap_or_default().trim().to_string();
        *crate::mdblist::API_KEY.lock().unwrap() = self.cfg.mdblist_key.clone();
        self.mdblist = Default::default();
        self.save_cfg();
        self.focus = None;
        self.say("تم الحفظ");
    }
    pub fn open_css(&mut self) {
        let p = crate::css::ensure_template();
        crate::open_text(&p);
    }
    pub fn reload_css(&mut self) {
        self.css = if self.cfg.css_on { crate::css::load() } else { Default::default() };
        self.dirty = true;
        self.say("تم تطبيق تنسيق CSS");
    }
    pub fn clear_css(&mut self) {
        let _ = std::fs::remove_file(crate::css::file_path());
        self.css = Default::default();
        self.dirty = true;
        self.say("تم مسح CSS المخصص");
    }
    pub fn load_mdblist(&mut self) {
        if !self.det.ready || self.mdblist.0 == self.det.id || !self.det.id.starts_with("tt") { return; }
        let (ty, id) = (self.det.ty.clone(), self.det.id.clone());
        let anime = self.anime_for(&ty, &id, &self.det.genres) || self.det.genres.iter().any(|g| g.eq_ignore_ascii_case("animation"));
        self.mdblist = (id.clone(), vec![]);
        self.spawn(async move {
            let scores = crate::mdblist::all(&ty, &id, anime).await;
            Box::new(move |a: &mut App| {
                if a.mdblist.0 == id { a.mdblist.1 = scores; }
            }) as Job
        });
    }
    pub fn tick_web_party(&mut self) {
        let Some(wp) = &self.web_party else { return };
        if self.party.is_none() { self.web_party = None; return; }
        // The whole subtitle file is written out only when it is another one; lines read from the film itself keep coming, and
        // each time the page has to load them again.
        let mut fresh = None;
        let (play, pos, speed, video_url, title, sub) = if let Some(p) = &self.pl {
            let late = p.sub_delay + self.cfg.sub_shift;
            let own = p.own.as_ref().and_then(|(k, _)| self.cues.get(k).and_then(|c| c.as_ref()).map(|c| (k, c)));
            let (is, due) = match (&own, &p.reader) {
                (Some((k, c)), _) => (format!("{k} {} {late:.1}", c.len()), true),
                (_, Some(r)) => (format!("film {} {} {late:.1}", p.stream_url, r.lines.len()), wp.subs.0.is_empty() || wp.subs.1.elapsed().as_secs() >= 20),
                _ => (String::new(), true),
            };
            if due && is != wp.subs.0 {
                let vtt = own.map(|o| crate::webparty::cues_to_vtt(o.1, late)).or_else(|| p.reader.as_ref().map(|r| crate::webparty::cues_to_vtt(&r.lines, late))).unwrap_or_default();
                fresh = Some((is, vtt));
            }
            (!p.paused && p.visible, p.time, p.speed, p.stream_url.clone(), p.title.clone(), p.sub.clone())
        } else {
            if !wp.subs.0.is_empty() { fresh = Some(Default::default()); }
            (false, 0., 1., String::new(), String::new(), String::new())
        };
        let (members, chat) = if let Some(rm) = &self.party {
            let mut m = vec![self.profile_name()];
            m.extend(rm.member_names());
            let c: Vec<(String, String)> = rm.chat.iter().rev().take(40).rev().map(|x| (x.name.clone(), x.text.clone())).collect();
            (m, c)
        } else {
            (vec![], vec![])
        };
        if let Ok(mut sn) = wp.snap.write() {
            if sn.video_url != video_url || sn.title != title || sn.sub != sub { sn.video_revision += 1; }
            if let Some((_, vtt)) = &fresh { sn.sub_vtt = vtt.clone(); sn.sub_revision += 1; }
            sn.title = title;
            sn.sub = sub;
            sn.video_url = video_url;
            sn.play = play;
            sn.pos = pos;
            sn.speed = speed;
            sn.updated_ms = chrono::Utc::now().timestamp_millis();
            sn.members = members;
            sn.chat = chat;
        }
        if let (Some((is, _)), Some(wp)) = (fresh, &mut self.web_party) { wp.subs = (is, Instant::now()); }
    }
    pub fn start_web_party(&mut self) {
        if let Some(wp) = &self.web_party {
            if wp.public_url.is_some() {
                let link = wp.link();
                if crate::copy_text(&link) { self.say("تم نسخ رابط الويب لأخوياك"); }
                return;
            }
            if !wp.failed() {
                self.say("ما زال جاري تجهيز رابط الإنترنت…");
                return;
            }
            self.web_party = None;
        }
        match crate::webparty::WebParty::start(self.tx.clone()) {
            Some(wp) => {
                self.web_party = Some(wp);
                self.say("جاري تجهيز رابط الويب…");
            }
            None => self.say("تعذّر تشغيل خادم الويب"),
        }
    }
    fn tick_friends(&mut self) {
        let code = self.cfg.friend_code.clone();
        let name = self.profile_name();
        let avatar = self.cfg.avatar;
        let offline = self.cfg.appear_offline;
        let watching = self.pl.as_ref().filter(|p| p.visible).map(|p| {
            if !self.det.name.is_empty() { self.det.name.clone() } else { p.title.clone() }
        }).unwrap_or_default();
        let tx = self.tx.clone();
        self.friends.tick(&tx, &code, &name, avatar, &self.cfg.avatar_url, offline, &watching);
    }
    pub fn save_tmdb(&mut self) {
        self.cfg.tmdb_key = self.texts.get(&Field::TmdbKey).cloned().unwrap_or_default().trim().to_string();
        *ar::TMDB_KEY.lock().unwrap() = self.cfg.tmdb_key.clone();
        self.save_cfg();
        self.focus = None;
        self.say("تم الحفظ");
    }
    fn tick_discord(&mut self) {
        let active = self.cfg.discord.then(|| self.pl.as_ref()).flatten()
            .filter(|p| p.visible || matches!(p.phase, crate::player::Phase::Playing));
        let Some(p) = active else {
            if self.discord_last.take().is_some() { self.discord.clear(); }
            return;
        };
        let title = if !self.det.name.is_empty() { self.det.name.clone() } else { p.title.clone() };
        let ep_label = p.want.as_ref().and_then(|w| {
            if let Some(e) = self.det.eps.iter().find(|e| e.id == *w) {
                return Some(format!("S{} E{}", e.season, e.ep));
            }
            let parts: Vec<&str> = w.split(':').collect();
            if parts.len() >= 3 && let (Ok(s), Ok(e)) = (parts[1].parse::<u32>(), parts[2].parse::<u32>()) {
                return Some(format!("S{s} E{e}"));
            }
            None
        });
        let state = match ep_label {
            Some(ep) => if p.paused { format!("{ep} · Paused") } else { ep },
            None => if p.paused { "Paused".into() } else if !self.det.year.is_empty() { format!("Movie · {}", self.det.year) } else { "Movie".into() },
        };
        let poster = self.det.poster.clone()
            .or_else(|| self.det.id.starts_with("tt").then(|| format!("https://images.metahub.space/poster/medium/{}/img", self.det.id)))
            .or_else(|| self.det.bg.clone());
        let now = chrono::Utc::now().timestamp();
        let started_unix = (now - p.time.max(0.) as i64).max(0);
        let pres = crate::discord::Presence { title, state, poster, paused: p.paused, started_unix };
        let changed = match &self.discord_last {
            None => true,
            Some(prev) => {
                prev.title != pres.title
                    || prev.state != pres.state
                    || prev.poster != pres.poster
                    || prev.paused != pres.paused
                    || (!pres.paused && (pres.started_unix - prev.started_unix).abs() > 3)
            }
        };
        if changed {
            self.discord.set(pres.clone());
            self.discord_last = Some(pres);
        }
    }
}

fn hit_card(h: search::Hit) -> Rc<Card> {
    let art = |k: &str| Some(format!("https://images.metahub.space/{k}/{}/img", h.id));
    Rc::new(Card { poster: h.poster.clone().or_else(|| art("poster/small")), bg: art("background/medium"), ty: h.ty.into(), id: h.id, name: h.name, info: h.year, aspect: 0.675, ..Default::default() })
}
fn ar_card((ty, id, a): (String, String, ar::Ar)) -> Rc<Card> {
    Rc::new(Card { id, ty, name: a.name, poster: Some(a.poster).filter(|p| !p.is_empty()), bg: Some(a.bg).filter(|p| !p.is_empty()), desc: a.desc, info: a.year, rating: a.rating, aspect: 0.675, ..Default::default() })
}


#[cfg(test)]
mod tests {
    use super::Cfg;

    #[test]
    fn quality_profiles_keep_the_existing_default_and_prioritize_anime() {
        let old: Cfg = serde_json::from_str(r#"{"quality":2160}"#).unwrap();
        assert_eq!(old.preferred_quality("movie", false), 2160);
        assert_eq!(old.preferred_quality("series", true), 1080);
        let customized = Cfg { movie_quality: 2160, series_quality: 720, ..Cfg::default() };
        assert_eq!(customized.preferred_quality("movie", false), 2160);
        assert_eq!(customized.preferred_quality("series", false), 720);
        assert_eq!(customized.preferred_quality("movie", true), 1080);
    }
}
