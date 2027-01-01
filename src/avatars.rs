//! Pictures of a profile: faces in colours that everybody starts with, a library of characters sorted by title, and the search in it.
use crate::{app::*, env::{HTTP, RT}, friends::{custom_avatar_path, draw_status_dot, safe_picture}, gfx::*, lang, search::{alike, squash}};
use serde::Deserialize;
use std::{collections::{HashMap, HashSet}, sync::{LazyLock, mpsc}, time::Instant};
use windows::{Win32::Graphics::Direct2D::{Common::*, *}, core::Interface};
use windows_numerics::Vector2;

// ------------------------------------------------------------ faces

/// Upper and lower colour, and that of the features.
const PAINTS: [(u32, u32, u32); 12] = [
    (0xff5a5f, 0xc81d32, 0xffffff), (0x4f9dff, 0x1b55d6, 0xffffff), (0xffd94a, 0xf0b400, 0x2a2108), (0x3ecf8e, 0x0d8a58, 0xffffff),
    (0xa67bff, 0x6231d8, 0xffffff), (0xff7fb8, 0xd8337f, 0xffffff), (0x3fd6e0, 0x0c8da0, 0xffffff), (0xb7e04a, 0x74a512, 0x1c260a),
    (0x6e7bff, 0x3137b8, 0xffffff), (0xe06bea, 0x9423a6, 0xffffff), (0xaab4c4, 0x5f6b80, 0xffffff), (0x4a4f5e, 0x1d2029, 0xffffff),
];
const MOODS: usize = 6;
const FACES: usize = PAINTS.len() * MOODS;
/// A picture from their own computer.
const OWN: u8 = 255;
/// Stands for no person: a picture of the library.
const LIBRARY: u8 = 254;
pub fn first_face(code: &str) -> u8 { let c = key(code, 3) as usize % PAINTS.len(); (c + PAINTS.len() * (c % MOODS)) as u8 }

type P = (f32, f32);
impl Gfx {
    fn disc(&self, x: f32, y: f32, rad: f32, up: u32, down: u32) {
        let q = self.place(r(x - rad, y - rad, 2. * rad, 2. * rad));
        unsafe {
            let stops = [(0., up), (1., down)].map(|(position, c)| D2D1_GRADIENT_STOP { position, color: raw(c).d2d() });
            let rt: &ID2D1RenderTarget = &self.dc;
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: q.x, Y: q.y }, endPoint: Vector2 { X: q.x + q.w * 0.25, Y: q.bottom() } };
            if let Ok(s) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) && let Ok(b) = self.dc.CreateLinearGradientBrush(&p, None, &s) {
                self.dc.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: q.x + rad, Y: q.y + rad }, radiusX: rad, radiusY: rad }, &b);
            }
        }
    }
    /// A filled shape of curves, as screen points.
    fn blob(&self, from: P, curves: &[[P; 3]], c: u32) -> windows::core::Result<()> {
        let v = |p: P| Vector2 { X: p.0, Y: p.1 };
        unsafe {
            let g = self.dc.GetFactory()?.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(v(from), D2D1_FIGURE_BEGIN_FILLED);
            for k in curves { s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(k[0]), point2: v(k[1]), point3: v(k[2]) }); }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            let b = self.dc.CreateSolidColorBrush(&raw(c).d2d(), None)?;
            self.dc.FillGeometry(&g.cast::<ID2D1Geometry>()?, &b, None);
        }
        Ok(())
    }
    /// One of the faces. They look the same way in both languages.
    fn face(&self, cx: f32, cy: f32, rad: f32, n: usize) {
        let m = self.place(r(cx, cy, 0., 0.)).x;
        let was = self.mirror(None);
        let (up, down, fg) = PAINTS[n % PAINTS.len()];
        self.disc(m, cy, rad, up, down);
        let at = |x: f32, y: f32| (m + x * rad, cy + y * rad);
        let dot = |x: f32, y: f32, k: f32| { let p = at(x, y); self.circle(p.0, p.1, k * rad, raw(fg)); };
        // A line with round ends.
        let line = |p: [P; 4], w: f32| for i in 0..=26 {
            let (t, u) = (i as f32 / 26., 1. - i as f32 / 26.);
            let b = |f: fn(P) -> f32| u * u * u * f(p[0]) + 3. * u * u * t * f(p[1]) + 3. * u * t * t * f(p[2]) + t * t * t * f(p[3]);
            dot(b(|p| p.0), b(|p| p.1), w / 2.);
        };
        let smile = || line([(-0.4, 0.2), (-0.22, 0.52), (0.24, 0.54), (0.44, 0.14)], 0.11);
        let shut = |x: f32| line([(x - 0.13, -0.12), (x - 0.08, -0.27), (x + 0.08, -0.27), (x + 0.13, -0.12)], 0.09);
        match n / PAINTS.len() % MOODS {
            0 => { dot(-0.33, -0.18, 0.105); dot(0.33, -0.18, 0.105); smile(); }
            1 => {
                dot(-0.33, -0.2, 0.105); dot(0.33, -0.2, 0.105);
                let _ = self.blob(at(-0.44, 0.12), &[[at(-0.2, 0.17), at(0.2, 0.17), at(0.44, 0.12)], [at(0.42, 0.72), at(-0.42, 0.72), at(-0.44, 0.12)]], fg);
            }
            2 => { dot(-0.33, -0.18, 0.105); line([(0.2, -0.17), (0.28, -0.2), (0.38, -0.2), (0.47, -0.17)], 0.09); smile(); }
            3 => { shut(-0.33); shut(0.33); line([(-0.26, 0.2), (-0.14, 0.42), (0.14, 0.42), (0.26, 0.2)], 0.11); }
            4 => {
                for x in [-0.33, 0.33] { let p = at(x - 0.25, -0.34); self.fill(r(p.0, p.1, 0.5 * rad, 0.34 * rad), 0.13 * rad, raw(0x14151a)); let p = at(x - 0.16, -0.27); self.fill(r(p.0, p.1, 0.14 * rad, 0.05 * rad), 0.025 * rad, C(0xffffff, 0.55)); }
                let p = at(-0.6, -0.32); self.fill(r(p.0, p.1, 1.2 * rad, 0.07 * rad), 0.03 * rad, raw(0x14151a));
                line([(-0.22, 0.34), (-0.05, 0.42), (0.18, 0.4), (0.34, 0.2)], 0.11);
            }
            _ => { dot(-0.33, -0.16, 0.13); dot(0.33, -0.16, 0.13); dot(0., 0.32, 0.15); }
        }
        self.mirror(was);
    }
}

/// A round picture in `a`: one from the library, one of their own, or a face.
pub fn draw_avatar(g: &Gfx, img: &mut crate::img::Images, a: R, avatar: u8, avatar_url: &str, name: &str, online: Option<bool>, is_self: bool) {
    let rad = a.w.min(a.h) / 2.;
    let (cx, cy) = (a.x + a.w / 2., a.y + a.h / 2.);
    let px = (a.w * g.scale).ceil().max(64.) as u32;
    let own = (is_self && avatar == OWN).then(|| {
        let p = custom_avatar_path();
        let stamp = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(format!("file://{}#{}", p.display(), stamp.as_nanos()))
    }).flatten();
    let url = own.as_deref().or(Some(avatar_url).filter(|u| safe_picture(u)));
    // Not behind a page full of posters.
    let got = url.and_then(|u| img.soon(u, px));
    if url.is_some_and(|u| !img.failed(u, px)) {
        g.circle(cx, cy, rad + 1.5, C(0xffffff, 0.22));
        if got.as_ref().is_none_or(|b| b.1 < 1.) { g.circle(cx, cy, rad, raw(0x2a2b32)); }
        if let Some((b, f)) = got { g.image_circle(&b, a, f, true); }
    } else if avatar == LIBRARY {
        g.circle(cx, cy, rad, raw(0x2a2b32));
        let ch = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        g.text(&ch, a, t(rad * 0.88, W::Black, raw(0xb9bcc8)).center().mid().verbatim());
    } else {
        // 255 is a picture on their own computer, which nobody else has: a face by their name stands in for it.
        g.face(cx, cy, rad, if avatar == OWN { first_face(name) } else { avatar } as usize % FACES);
    }
    draw_status_dot(g, a, online);
}

// ------------------------------------------------------------ library

/// Well-known characters that come first.
const STARS: &[(&str, &str, &str, u8)] = &[
    ("Satoru Gojo", "Jujutsu Kaisen", "https://s4.anilist.co/file/anilistcdn/character/large/b127691-9zqh1xpIubn7.png", ANIME),
    ("Walter White", "Breaking Bad", "https://static.tvmaze.com/uploads/images/medium_portrait/0/2404.jpg", SERIES),
    ("Levi Ackerman", "Attack on Titan", "https://s4.anilist.co/file/anilistcdn/character/large/b45627-CR68RyZmddGG.png", ANIME),
    ("Tommy Shelby", "Peaky Blinders", "https://static.tvmaze.com/uploads/images/medium_portrait/135/337778.jpg", SERIES),
    ("Monkey D. Luffy", "One Piece", "https://s4.anilist.co/file/anilistcdn/character/large/b40-MNypXsxSRb1R.png", ANIME),
    ("Jon Snow", "Game of Thrones", "https://static.tvmaze.com/uploads/images/medium_portrait/63/158800.jpg", SERIES),
    ("Killua Zoldyck", "Hunter x Hunter", "https://s4.anilist.co/file/anilistcdn/character/large/b27-Z5O02kQUydpT.jpg", ANIME),
    ("Dexter Morgan", "Dexter", "https://static.tvmaze.com/uploads/images/medium_portrait/0/2226.jpg", SERIES),
    ("Eren Yeager", "Attack on Titan", "https://s4.anilist.co/file/anilistcdn/character/large/b40882-dsj7IP943WFF.jpg", ANIME),
    ("Wednesday", "Wednesday", "https://static.tvmaze.com/uploads/images/medium_portrait/432/1082139.jpg", SERIES),
    ("Roronoa Zoro", "One Piece", "https://s4.anilist.co/file/anilistcdn/character/large/b62-S7oAeA9WInjV.png", ANIME),
    ("Eleven", "Stranger Things", "https://static.tvmaze.com/uploads/images/medium_portrait/602/1506071.jpg", SERIES),
    ("L Lawliet", "Death Note", "https://s4.anilist.co/file/anilistcdn/character/large/b71-1W4panC53vfs.png", ANIME),
    ("Rick Grimes", "The Walking Dead", "https://static.tvmaze.com/uploads/images/medium_portrait/166/417473.jpg", SERIES),
    ("Ken Kaneki", "Tokyo Ghoul", "https://s4.anilist.co/file/anilistcdn/character/large/b87275-mb13EWZBdbh3.png", ANIME),
    ("Ragnar Lothbrok", "Vikings", "https://static.tvmaze.com/uploads/images/medium_portrait/0/252.jpg", SERIES),
    ("Lelouch", "Code Geass", "https://s4.anilist.co/file/anilistcdn/character/large/b417-gVLmIJu9phcK.png", ANIME),
    ("Mikasa Ackerman", "Attack on Titan", "https://s4.anilist.co/file/anilistcdn/character/large/b40881-F3gr1PkreDvj.png", ANIME),
    ("Frieren", "Frieren", "https://s4.anilist.co/file/anilistcdn/character/large/b176754-PCnpqIOkjhFk.png", ANIME),
    ("Guts", "Berserk", "https://s4.anilist.co/file/anilistcdn/character/large/b422-XTaiTuvRohsV.png", ANIME),
];
const ALL: u8 = 0;
const FACE: u8 = 1;
const ANIME: u8 = 2;
const SERIES: u8 = 3;
const MOVIES: u8 = 4;
const CARTOONS: u8 = 5;
const GAMES: u8 = 6;
const OTHER: u8 = 7;
const TABS: [&str; 8] = ["الكل", "وجوه", "أنمي", "مسلسلات", "أفلام", "كرتون", "ألعاب", "أخرى"];

/// Groups that belong to one title, by how they begin.
const ONE_TITLE: &[&str] = &["One Piece", "Stranger Things", "Solo Leveling", "Attack on Titan", "Demon Slayer", "Frieren", "Re - ZERO", "Mushoku Tensei", "Tower of God", "Dr. STONE", "Clevatess", "Crunchyroll", "Peaky Blinders",
    "Grand Theft Auto", "Red Dead Redemption", "Max Payne", "Midnight Club", "Wednesday", "The Boys", "Fallout", "The Rings of Power", "The Summer I Turned Pretty", "The Apothecary Diaries", "To Your Eternity", "That Time I Got Reincarnated as a Slime"];
const GAME: &[&str] = &["General", "Animated Avatars", "PS2 Classics", "PS One Classics", "Classics", "Grand Theft Auto", "Red Dead Redemption", "Rockstar Icons", "Max Payne", "Midnight Club", "L.A. Noire", "Bully", "Table Tennis", "Manhunt", "The Warriors", "Beaterator"];
const PLAIN: &[&str] = &["Emojis", "Animals", "Archetypes", "Moods", "Emotions", "Adults", "Wildlife", "BTS", "BLACKPINK", "Ariana Grande", "Taylor Swift", "International Womens Day", "Other", "Pop Culture Animated"];
/// The titles most people look for, in this order; the rest follows by size.
const FIRST: &[&str] = &["One Piece", "Stranger Things", "Marvel", "Attack on Titan", "Squid Game", "Disney Collection", "JUJUTSU KAISEN", "Money Heist", "Grand Theft Auto", "Demon Slayer", "Wednesday", "Star Wars", "Solo Leveling", "The Boys", "Pixar", "Chainsaw Man",
    "The Witcher", "Red Dead Redemption", "Dragon Ball DAIMA", "Arcane", "Cobra Kai", "BLUE LOCK", "SpongeBob SquarePants", "Fallout", "Lupin", "Frieren", "Invincible", "Dark", "SPY x FAMILY", "KPop Demon Hunters", "The Rings of Power", "Tokyo Revengers", "South Park",
    "Bridgerton", "OSHI NO KO", "Lucifer", "Black Clover", "Umbrella Academy", "Sonic the Hedgehog", "Sonic Prime", "The Sandman", "Black Mirror", "Hazbin Hotel", "Dr. STONE", "Pokémon Concierge", "BoJack Horseman", "Pop Culture Animated", "General", "Emojis"];
/// These have too many that say nothing to come before the rest of their kind.
const LAST: &[&str] = &["Rockstar Icons", "PS One Classics", "PS2 Classics", "Animated Avatars", "Classics", "Crunchyroll", "Table Tennis", "Beaterator"];

#[derive(Clone, Debug)]
pub struct AvatarItem { pub name: String, pub title: String, pub url: String, pub cat: u8 }
struct Entry { item: AvatarItem, name: Vec<char>, title: Vec<char>, words: Vec<Vec<char>> }
struct Section { title: String, cat: u8, items: Vec<usize> }
struct Library { all: Vec<Entry>, sections: Vec<Section> }

/// "Stranger Things S3 (Upside Down)" and "Stranger Things S4" are the same title.
fn title_of(group: &str) -> String {
    if let Some(t) = ONE_TITLE.iter().find(|t| group.starts_with(**t)) { return t.to_string() }
    let end = group.find(" Season ").or_else(|| group.find(" (")).unwrap_or(group.len());
    let g = &group[..end];
    match g.rsplit_once(" S") { Some((a, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => a.into(), _ => g.into() }
}
/// The character alone: without the number of the picture, the season, or the film it is from.
fn base<'a>(name: &'a str, title: &str) -> &'a str {
    let n = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    let mut n = if n.is_empty() { name } else { n };
    if let Some((s, rest)) = n.split_once(' ') && s.len() == 2 && s.starts_with('S') && s.as_bytes()[1].is_ascii_digit() { n = rest; }
    for end in [" Season", " Character Art", " Close up", " Game Art"] { n = n.strip_suffix(end).unwrap_or(n); }
    match n.split_once(" - ") {
        // Collections name the film first.
        Some((_, who)) if matches!(title, "Marvel" | "Disney Collection" | "Pixar" | "Star Wars" | "Hulu and TV Series" | "20th Century") => who,
        Some((who, _)) => who,
        None => n,
    }
}
/// Leading characters, who come first in their row.
const LEADS: &[&str] = &["luffy", "zoro", "nami", "sanji", "robin", "chopper", "usopp", "eleven", "mike", "dustin", "steve", "vecna", "max", "iron man", "spider-man", "captain america", "thor", "hulk", "deadpool", "loki", "levi", "eren", "mikasa", "armin",
    "gi-hun", "front man", "young-hee", "masked soldier", "stitch", "mickey mouse", "simba", "elsa", "donald duck", "jack skellington", "satoru gojo", "ryomen sukuna", "yuji itadori", "professor", "tokyo", "berlin", "nairobi", "denver", "tanjiro", "nezuko", "zenitsu", "inosuke", "giyu", "shinobu",
    "wednesday", "enid", "thing", "darth vader", "yoda", "grogu", "the mandalorian", "boba fett", "r2-d2", "sung jinwoo", "cha hae-in", "homelander", "billy butcher", "starlight", "soldier boy", "woody", "buzz lightyear", "lightning mcqueen", "sulley", "remy", "nemo", "denji", "makima", "power", "pochita",
    "geralt", "ciri", "yennefer", "arthur morgan", "john marston", "franklin", "michael", "trevor", "niko bellic", "tommy vercetti", "cj", "goku", "jinx", "vi", "johnny", "daniel", "miguel", "hawk", "isagi", "bachira", "rin", "nagi", "patrick", "spongebob", "frieren", "kratos", "ellie", "nathan drake", "walter white", "joker"];
fn words(s: &str) -> Vec<Vec<char>> { s.split(|c: char| !c.is_alphanumeric()).map(squash_word).filter(|w| !w.is_empty()).collect() }
/// As `squash`, which would take "the" from words like "theater".
fn squash_word(s: &str) -> Vec<char> { let v = squash(&format!("-{s}")); if v.len() + 3 == s.chars().count() && s.to_lowercase().starts_with("the") { s.to_lowercase().chars().collect() } else { v } }
fn entry(item: AvatarItem) -> Entry {
    let mut w = words(&item.name);
    w.extend(words(&item.title));
    Entry { name: squash(base(&item.name, &item.title)), title: squash(&item.title), words: w, item }
}

static LIB: LazyLock<Library> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct Raw { name: String, group: String, cat: u8, url: String }
    let all: Vec<Raw> = serde_json::from_str(include_str!("../assets/avatars.json")).expect("bundled avatar index");
    let mut out: Vec<Entry> = (0..PAINTS.len()).map(|c| c + PAINTS.len() * (c % MOODS)).chain((0..FACES).filter(|n| n / PAINTS.len() != n % PAINTS.len() % MOODS))
        .map(|n| entry(AvatarItem { name: String::new(), title: String::new(), url: format!("face:{n}"), cat: FACE })).collect();
    out.extend(STARS.iter().map(|s| entry(AvatarItem { name: s.0.into(), title: s.1.into(), url: s.2.into(), cat: s.3 })));
    let mut sections = vec![Section { title: "وجوه".into(), cat: FACE, items: (0..FACES).collect() }, Section { title: "الأشهر".into(), cat: ALL, items: (FACES..out.len()).collect() }];
    let mut of: HashMap<(String, u8), Vec<usize>> = HashMap::new();
    for x in all {
        let title = title_of(&x.group);
        let has = |l: &[&str]| l.iter().any(|g| title == *g || (title.starts_with(g) && !matches!(*g, "General" | "Classics")));
        let cat = match x.cat { 1 => ANIME, 2 => SERIES, 3 => MOVIES, _ if has(GAME) => GAMES, _ if has(PLAIN) => OTHER, _ => CARTOONS };
        of.entry((title.clone(), cat)).or_default().push(out.len());
        out.push(entry(AvatarItem { name: x.name, title, url: x.url, cat }));
    }
    let mut rest: Vec<Section> = of.into_iter().map(|((title, cat), mut items)| {
        // First one picture of everybody, then the second of each, and so on.
        let mut seen: HashMap<&[char], usize> = HashMap::new();
        let turn: HashMap<usize, usize> = items.iter().map(|i| { let n = seen.entry(&out[*i].name).or_insert(0); *n += 1; (*i, *n) }).collect();
        let lead = |i: &usize| { let n = base(&out[*i].item.name, &title).to_lowercase(); LEADS.iter().position(|l| *l == n).unwrap_or(999) };
        items.sort_by_cached_key(|i| (turn[i], lead(i), *i));
        Section { title, cat, items }
    }).collect();
    rest.sort_by_key(|s| {
        let place = FIRST.iter().position(|t| *t == s.title).unwrap_or(if LAST.contains(&s.title.as_str()) { 900 } else { 500 });
        (place, std::cmp::Reverse(s.items.len()), s.title.clone(), s.cat)
    });
    sections.extend(rest);
    Library { all: out, sections }
});

/// How a group is called on the page.
fn label(title: &str) -> &str {
    match title {
        "Disney Collection" => "ديزني", "Pixar" => "بيكسار", "Emojis" => "إيموجي", "Animals" | "Wildlife" => "حيوانات", "Moods" | "Emotions" => "مشاعر", "Pop Culture Animated" => "شخصيات مشهورة",
        "General" => "شخصيات الألعاب", "Animated Avatars" => "ألعاب منوعة", "Classics" => "كلاسيكية", "PS2 Classics" => "ألعاب PS2", "PS One Classics" => "ألعاب PS1", "Hulu and TV Series" => "مسلسلات منوعة",
        t => t,
    }
}

// ------------------------------------------------------------ search

/// Names as people write them in Arabic. Titles are mostly known to the search of the app already.
const ARABIC: &[(&str, &str)] = &[
    ("لوفي", "luffy"), ("زورو", "zoro"), ("سانجي", "sanji"), ("نامي", "nami"), ("تشوبر", "chopper"), ("ايس", "ace"), ("شانكس", "shanks"), ("غوجو", "gojo"), ("جوجو", "gojo"), ("قوجو", "gojo"), ("سوكونا", "sukuna"), ("ايتادوري", "itadori"), // ar
    ("ليفاي", "levi"), ("ايرين", "eren"), ("ميكاسا", "mikasa"), ("كيلوا", "killua"), ("غون", "gon"), ("كانيكي", "kaneki"), ("ناروتو", "naruto"), ("ساسكي", "sasuke"), ("ايتاشي", "itachi"), ("غوكو", "goku"), ("فيجيتا", "vegeta"), ("تانجيرو", "tanjiro"), ("نيزوكو", "nezuko"), // ar
    ("لولوش", "lelouch"), ("فريرن", "frieren"), ("غاتس", "guts"), ("انيا", "anya"), ("دينجي", "denji"), ("ماكيما", "makima"), ("باور", "power"), // ar
    ("والتر وايت", "walter white"), ("هايزنبرغ", "walter white"), ("جيسي", "jesse"), ("تومي شيلبي", "tommy shelby"), ("جون سنو", "jon snow"), ("ديكستر", "dexter"), ("ونزداي", "wednesday"), ("وينزداي", "wednesday"), ("ايليفن", "eleven"), ("الفن", "eleven"), ("راغنار", "ragnar"), ("لوسيفر", "lucifer"), ("البروفيسور", "professor"), ("هوملاندر", "homelander"), // ar
    ("سبايدرمان", "spider-man"), ("سبايدر مان", "spider-man"), ("باتمان", "batman"), ("الجوكر", "joker"), ("جوكر", "joker"), ("ايرون مان", "iron man"), ("ديدبول", "deadpool"), ("ثور", "thor"), ("هالك", "hulk"), ("لوكي", "loki"), ("كابتن امريكا", "captain america"), ("دارث فيدر", "darth vader"), ("يودا", "yoda"), ("مارفل", "marvel"), ("ديزني", "disney"), ("بيكسار", "pixar"), // ar
    ("سبونج بوب", "spongebob"), ("باتريك", "patrick"), ("ميكي", "mickey"), ("سيمبا", "simba"), ("السا", "elsa"), ("سونيك", "sonic"), ("ماريو", "mario"), ("بيكاتشو", "pikachu"), ("بوكيمون", "pokemon"), ("كراتوس", "kratos"), ("قراند", "grand theft auto"), ("جراند", "grand theft auto"), ("غراند", "grand theft auto"), ("جاتا", "grand theft auto"), ("ريد ديد", "red dead"), ("ارثر مورغان", "arthur morgan"), ("جيرالت", "geralt"), // ar
    ("ون بيس", "one piece"), ("هجوم العمالقه", "attack on titan"), ("لعبه الحبار", "squid game"), ("قاتل الشياطين", "demon slayer"), ("بلو لوك", "blue lock"), ("سولو ليفلينج", "solo leveling"), ("سترينجر ثينقز", "stranger things"), ("سترنجر", "stranger things"), ("كوبرا كاي", "cobra kai"), ("بريكنج باد", "breaking bad"), ("لا كاسا", "money heist"), ("البروفيسور", "money heist"), ("ذا بويز", "the boys"), ("حرب النجوم", "star wars"), // ar
    ("قطه", "cat"), ("قطو", "cat"), ("قط", "cat"), ("كلب", "dog"), ("ذيب", "wolf"), ("ذئب", "wolf"), ("اسد", "lion"), ("نمر", "tiger"), ("باندا", "panda"), ("نينجا", "ninja"), ("روبوت", "robot"), ("جمجمه", "skull"), ("قرصان", "pirate"), ("رائد فضاء", "astronaut"), ("ايموجي", "emojis"), // ar
];
/// What to look for: the words themselves, and for Arabic their English names.
fn asked(q: &str) -> Vec<String> {
    if !is_arabic(q) { return vec![q.to_string()] }
    let k = squash(q);
    let mut v: Vec<(f32, &str)> = ARABIC.iter().map(|(a, e)| (alike(&k, &squash(a)), *e)).filter(|x| x.0 > 0.7).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    let sure = v.first().is_some_and(|x| x.0 > 0.95);
    let mut out: Vec<String> = vec![];
    for e in v.into_iter().map(|x| x.1.to_string()) { if !out.contains(&e) { out.push(e); } }
    out.truncate(3);
    if !sure { for h in crate::search::known(q).into_iter().filter(|h| h.score > 0.8).take(3) { if !out.contains(&h.name) { out.push(h.name); } } }
    out
}
/// How well a picture answers: the name itself, its beginning, its words, then the title it is from. Words count from their
/// beginning only, so that "one" does not find "stone".
fn grade(e: &Entry, k: &[char], w: &[Vec<char>], loose: bool) -> f32 {
    if k.is_empty() || e.name.is_empty() { return 0. }
    if e.name == k { return 1. }
    if e.title == k { return 0.96 }
    if k.len() > 1 && e.name.starts_with(k) { return 0.92 }
    if k.len() > 1 && e.title.starts_with(k) { return 0.88 }
    let own = words(&e.item.name).len();
    let begins = |from: &[Vec<char>]| w.iter().all(|q| from.iter().any(|x| x.starts_with(q)));
    if begins(&e.words[..own]) { return 0.84 }
    if begins(&e.words) { return 0.78 }
    if !loose || k.len() < 4 { return 0. }
    // Spelling mistakes.
    let near = alike(k, &e.name).max(alike(k, &e.title)).max(if w.len() == 1 { e.words.iter().map(|x| alike(k, x)).fold(0., f32::max) } else { 0. });
    if near > 0.72 { near * 0.7 } else { 0. }
}
/// The pictures of the library that answer, best first, and how good the best is.
fn find(asked: &[String]) -> (Vec<AvatarItem>, f32) {
    let qs: Vec<(Vec<char>, Vec<Vec<char>>)> = asked.iter().map(|q| (squash(q), words(q))).collect();
    let run = |loose: bool| {
        let mut v: Vec<(f32, usize)> = LIB.all.iter().enumerate().filter_map(|(i, e)| {
            let s = qs.iter().enumerate().map(|(n, (k, w))| grade(e, k, w, loose) - 0.01 * n as f32).fold(0., f32::max);
            (s > 0.3).then_some((s, i))
        }).collect();
        // Of the same worth: one of everybody before the second picture of anybody.
        let mut seen: HashMap<&[char], usize> = HashMap::new();
        let turn: Vec<usize> = v.iter().map(|x| { let n = seen.entry(&LIB.all[x.1].name).or_insert(0); *n += 1; *n }).collect();
        let mut v: Vec<(f32, usize, usize)> = v.drain(..).zip(turn).map(|((s, i), n)| (s, if s > 0.97 { 0 } else { n }, i)).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        v
    };
    let mut v = run(false);
    if v.is_empty() { v = run(true); }
    let best = v.first().map_or(0., |x| x.0);
    (v.into_iter().take(600).map(|x| LIB.all[x.2].item.clone()).collect(), best)
}

#[derive(Default)]
pub struct AvatarPicker {
    pub search_at: Option<Instant>,
    pub opening: Option<(Instant, (f32, f32))>,
    pub uploading: bool,
    /// What was found; not used while nothing is asked for.
    results: Vec<AvatarItem>, best: f32, asked: Vec<String>,
    category: u8,
    /// The title that is open as a whole.
    group: Option<usize>,
    loading: bool,
    generation: u64,
}

impl App {
    pub fn open_avatars(&mut self, anchor: (f32, f32)) {
        self.modal = Modal::Avatar;
        self.focus = Some(Field::AvatarSearch);
        self.sel_all = false;
        self.texts.remove(&Field::AvatarSearch);
        self.avatars.opening = Some((Instant::now(), anchor));
        self.avatar_edited();
    }
    pub fn avatar_edited(&mut self) {
        let query = self.texts.entry(Field::AvatarSearch).or_default();
        if let Some((end, _)) = query.char_indices().nth(100) { query.truncate(end); }
        let query = query.trim().to_string();
        let p = &mut self.avatars;
        p.generation += 1;
        // A search goes through everything.
        (p.category, p.group) = (ALL, None);
        p.asked = if query.is_empty() { vec![] } else { asked(&query) };
        (p.results, p.best) = find(&p.asked);
        p.loading = query.chars().count() >= 2;
        p.search_at = p.loading.then(Instant::now);
        self.scrolls.remove("avatars");
        self.dirty = true;
    }
    pub fn avatar_search(&mut self) {
        if self.avatars.search_at.take().is_none() { return; }
        // The pictures that waited for this are fetched in the next frame.
        self.dirty = true;
        let query = self.texts.get(&Field::AvatarSearch).cloned().unwrap_or_default();
        search_online(query.trim().into(), self.avatars.asked.first().cloned(), self.avatars.generation, self.tx.clone());
    }
    fn choose_avatar(&mut self, url: &str) {
        match url.strip_prefix("face:").and_then(|n| n.parse().ok()) {
            Some(n) => { self.cfg.avatar = n; self.cfg.avatar_url.clear(); }
            // The face stays underneath, for when the picture cannot be had.
            None => { if self.cfg.avatar as usize >= FACES { self.cfg.avatar = first_face(&self.cfg.friend_code); } self.cfg.avatar_url = url.into(); }
        }
        self.save_cfg();
        self.back();
        self.say("تم تحديث صورة الحساب");
    }
    pub fn avatar_tabs(&mut self, a: R) {
        let width = a.w / TABS.len() as f32;
        for (n, label) in TABS.into_iter().enumerate() {
            self.button(r(a.right() - width * (n + 1) as f32 + 3., a.y, width - 6., a.h), "", label, self.avatars.category == n as u8, move |a| {
                (a.avatars.category, a.avatars.group) = (n as u8, None);
                a.scrolls.remove("avatars");
            });
        }
    }
    fn avatar_tile(&mut self, tile: R, item: &AvatarItem, sub: bool) {
        let face = item.url.strip_prefix("face:").and_then(|n| n.parse::<u8>().ok());
        let on = match face { Some(n) => self.cfg.avatar_url.is_empty() && self.cfg.avatar == n, None => item.url == self.cfg.avatar_url };
        let hov = self.hov(tile);
        let k = self.anim(key(&item.url, 5), hov as u8 as f32);
        if on || k > 0.01 { self.g.fill(tile, 15., ACC.a(if on { 0.18 } else { 0.1 * k })); }
        let d = (tile.w - 24.).min(if face.is_some() { 92. } else { 84. }).max(1.);
        let photo = r(tile.x + (tile.w - d) / 2., tile.y + if face.is_some() { (tile.h - d) / 2. } else { 9. } - 3. * k, d, d);
        if on { self.g.circle(photo.x + d / 2., photo.y + d / 2., d / 2. + 3.5, ACC); }
        // While somebody is still typing nothing is fetched: what they want would wait behind what "l" and "lu" found.
        if face.is_none() && self.avatars.search_at.is_some() && !self.img.has(&item.url, (photo.w * self.g.scale).ceil().max(64.) as u32) { self.g.circle(photo.x + d / 2., photo.y + d / 2., d / 2., raw(0x2a2b32)); }
        else { draw_avatar(&self.g, &mut self.img, photo, face.unwrap_or(LIBRARY), if face.is_some() { "" } else { &item.url }, &item.name, None, false); }
        if face.is_none() {
            self.g.text(base(&item.name, &item.title), r(tile.x + 4., photo.bottom() + 5. + 3. * k, tile.w - 8., 20.), t(13., W::Bold, HI).center().mid().verbatim());
            if sub { self.g.text(label(&item.title), r(tile.x + 4., photo.bottom() + 24. + 3. * k, tile.w - 8., 17.), t(11.5, W::Medium, MUTED).center().mid()); }
        }
        let url = item.url.clone();
        self.hit(tile, move |a| a.choose_avatar(&url));
    }
    pub fn avatar_grid(&mut self, grid: R) {
        let (gap, head) = (8., 42.);
        let cols = ((grid.w + gap) / 118.).floor().max(1.) as usize;
        let cell = (grid.w - gap * (cols - 1) as f32) / cols as f32;
        let place = |i: usize, y: f32, tall: f32| r(grid.right() - (i % cols + 1) as f32 * (cell + gap) + gap, y + (i / cols) as f32 * (tall + gap), cell, tall);
        let asking = self.texts.get(&Field::AvatarSearch).is_some_and(|q| !q.trim().is_empty());
        let cat = self.avatars.category;
        let seen = |q: R| q.bottom() > grid.y && q.y < grid.bottom();
        let len;
        if asking {
            let items: Vec<AvatarItem> = self.avatars.results.iter().filter(|i| cat == ALL || i.cat == cat).cloned().collect();
            len = items.len().div_ceil(cols) as f32 * (140. + gap);
            let y = grid.y - self.scroll("avatars", grid, len, false);
            self.clip(grid);
            for (i, item) in items.iter().enumerate() { let q = place(i, y, 140.); if seen(q) { self.avatar_tile(q, item, true); } }
            if items.is_empty() {
                let s = if self.avatars.loading { "جاري البحث…" } else { "ما لقينا صور بهذا البحث" };
                self.g.text(s, r(grid.x, grid.y + 28., grid.w, 45.), t(16., W::Bold, MUTED).center().mid());
            }
        } else {
            let lib = &*LIB;
            let open = self.avatars.group.or((cat == FACE).then_some(0));
            let list: Vec<usize> = match open { Some(g) => vec![g], None => (0..lib.sections.len()).filter(|&i| cat == ALL || lib.sections[i].cat == cat).collect() };
            let tall = |s: &Section| if s.cat == FACE { 112. } else { 122. };
            // A title shows its first row; everything once it is open.
            let rows = |s: &Section| if open.is_some() { s.items.len().div_ceil(cols) } else { 1 };
            len = list.iter().map(|&i| { let s = &lib.sections[i]; head + rows(s) as f32 * (tall(s) + gap) + 6. }).sum();
            let mut y = grid.y - self.scroll("avatars", grid, len, false);
            self.clip(grid);
            for i in list {
                let s = &lib.sections[i];
                let high = head + rows(s) as f32 * (tall(s) + gap) + 6.;
                if seen(r(grid.x, y, grid.w, high)) {
                    self.g.text(label(&s.title), r(grid.x + 130., y + 4., grid.w - 136., 32.), t(18., W::Black, HI).mid());
                    if self.avatars.group.is_some() { self.button(r(grid.x + 8., y + 5., 100., 30.), "", "رجوع", false, |a| { a.avatars.group = None; a.scrolls.remove("avatars"); }); }
                    else if open.is_none() && s.items.len() > cols {
                        let n = s.items.len();
                        self.button(r(grid.x + 8., y + 5., 116., 30.), "", &lang::pick(format!("الكل ({n})"), format!("All ({n})")), false, move |a| { a.avatars.group = Some(i); a.scrolls.remove("avatars"); });
                    }
                    for (n, &e) in s.items.iter().take(rows(s) * cols).enumerate() { let q = place(n, y + head, tall(s)); if seen(q) { self.avatar_tile(q, &lib.all[e].item, false); } }
                }
                y += high;
            }
        }
        self.unclip();
        if len > grid.h {
            let off = self.scrolls.get("avatars").map_or(0., |s| s.0);
            let bar = (grid.h * grid.h / len).max(18.).min(grid.h);
            self.g.fill(r(grid.x + 1., grid.y + (grid.h - bar) * off / (len - grid.h), 3., bar), 2., MUTED.a(0.58));
        }
    }
}

/// Characters that are not in the library: anime from AniList, series from TVMaze, films from TMDB with the user's key.
fn search_online(q: String, name: Option<String>, generation: u64, tx: mpsc::Sender<Job>) {
    use serde_json::Value;
    async fn json(r: reqwest::RequestBuilder) -> Option<Value> { serde_json::from_str(&r.send().await.ok()?.text().await.ok()?).ok() }
    RT.spawn(async move {
        // None of them knows Arabic.
        let q = match name { Some(n) => n, None => crate::search::english(&q).await.unwrap_or(q) };
        let k = squash(&q);
        let anime = async {
            let gql = serde_json::json!({
                "query": "query($s:String){ c:Page(perPage:12){ characters(search:$s,sort:FAVOURITES_DESC){ name{full} image{large} media(perPage:1,sort:POPULARITY_DESC){ nodes{ title{english romaji} } } } } m:Page(perPage:1){ media(search:$s,type:ANIME){ title{english romaji} characters(sort:ROLE,perPage:12){ nodes{ name{full} image{large} } } } } }",
                "variables": { "s": q }
            }).to_string();
            let v = json(HTTP.post("https://graphql.anilist.co").header("Content-Type", "application/json").body(gql)).await?;
            let called = |t: &Value| t["english"].as_str().or(t["romaji"].as_str()).unwrap_or("").to_string();
            let m = &v["data"]["m"]["media"][0];
            let show = called(&m["title"]);
            let fits = alike(&k, &squash(&show)).max(alike(&k, &squash(m["title"]["romaji"].as_str().unwrap_or("")))) > 0.6;
            let mut out = vec![];
            let mut add = |x: &Value, title: String| if let (Some(n), Some(u)) = (x["name"]["full"].as_str(), x["image"]["large"].as_str()) && !u.contains("default.jpg") { out.push(AvatarItem { name: n.into(), title, url: u.into(), cat: ANIME }); };
            if fits { for x in m["characters"]["nodes"].as_array().into_iter().flatten() { add(x, show.clone()); } }
            for x in v["data"]["c"]["characters"].as_array().into_iter().flatten() { add(x, called(&x["media"]["nodes"][0]["title"])); }
            Some(out)
        };
        let series = async {
            let v = json(HTTP.get("https://api.tvmaze.com/search/shows").query(&[("q", q.as_str())])).await?;
            let s = v.as_array()?.iter().map(|x| &x["show"]).find(|s| alike(&k, &squash(s["name"].as_str().unwrap_or(""))) > 0.7)?;
            let cast = json(HTTP.get(format!("https://api.tvmaze.com/shows/{}/cast", s["id"].as_u64()?))).await?;
            Some(cast.as_array()?.iter().take(18).filter_map(|c| Some(AvatarItem {
                name: c["character"]["name"].as_str()?.into(), title: s["name"].as_str()?.into(), cat: SERIES,
                url: c["character"]["image"]["medium"].as_str().or(c["person"]["image"]["medium"].as_str())?.into(),
            })).collect::<Vec<_>>())
        };
        let films = async {
            let key = crate::ar::TMDB_KEY.lock().unwrap().clone();
            if key.is_empty() { return None }
            let root = "https://api.themoviedb.org/3";
            let v = json(HTTP.get(format!("{root}/search/movie")).query(&[("api_key", key.as_str()), ("query", q.as_str())])).await?;
            let m = &v["results"][0];
            if alike(&k, &squash(m["title"].as_str()?)) < 0.7 { return None }
            let cast = json(HTTP.get(format!("{root}/movie/{}/credits", m["id"].as_u64()?)).query(&[("api_key", key.as_str())])).await?;
            Some(cast["cast"].as_array()?.iter().take(12).filter_map(|c| Some(AvatarItem {
                name: c["character"].as_str().filter(|n| !n.is_empty())?.into(), title: m["title"].as_str()?.into(), cat: MOVIES,
                url: format!("https://image.tmdb.org/t/p/w185{}", c["profile_path"].as_str().filter(|p| p.starts_with('/'))?),
            })).collect::<Vec<_>>())
        };
        let time = std::time::Duration::from_secs(6);
        let (a, s, f) = futures::join!(tokio::time::timeout(time, anime), tokio::time::timeout(time, series), tokio::time::timeout(time, films));
        let found: Vec<AvatarItem> = [a, s, f].into_iter().flatten().flatten().flatten().collect();
        let _ = tx.send(Box::new(move |a: &mut App| {
            if a.modal != Modal::Avatar || a.avatars.generation != generation { return }
            let p = &mut a.avatars;
            let mut seen: HashSet<String> = p.results.iter().map(|i| i.url.clone()).collect();
            let fresh: Vec<AvatarItem> = found.into_iter().filter(|i| safe_picture(&i.url) && seen.insert(i.url.clone())).collect();
            // What is on the page stays where it is, unless it was only a guess.
            if p.best < 0.75 { p.results.splice(0..0, fresh); } else { p.results.extend(fresh); }
            p.loading = false;
            a.dirty = true;
        }) as Job);
        crate::env::wake();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn first(q: &str, n: usize) -> Vec<String> { find(&asked(q)).0.into_iter().take(n).map(|i| format!("{} / {}", i.name, i.title)).collect() }
    #[test]
    fn library_is_in_order() {
        assert!(LIB.all.iter().all(|e| e.item.cat == FACE || safe_picture(&e.item.url)));
        assert_eq!(LIB.sections.iter().map(|s| s.items.len()).sum::<usize>(), LIB.all.len());
        assert_eq!((LIB.sections[0].items.len(), LIB.sections[2].title.as_str()), (FACES, "One Piece"));
        assert_eq!(LIB.sections[0].items.iter().map(|i| &LIB.all[*i].item.url).collect::<HashSet<_>>().len(), FACES);
        assert_eq!(title_of("Stranger Things S3 (Upside Down)"), "Stranger Things");
        assert_eq!((title_of("Wednesday S2"), title_of("OSHI NO KO Season 3"), base("Luffy 3", ""), base("Loki - Loki", "Marvel")), ("Wednesday".into(), "OSHI NO KO".into(), "Luffy", "Loki"));
        let top: Vec<&str> = LIB.sections[2].items.iter().take(4).map(|i| base(&LIB.all[*i].item.name, "One Piece")).collect();
        assert_eq!(top, ["Luffy", "Zoro", "Nami", "Sanji"]);
    }
    #[test]
    fn search_finds_what_is_meant() {
        for (q, want) in [("luffy", "Luffy"), ("لوفي", "Luffy"), ("squid game", "Squid Game"), ("لعبة الحبار", "Squid Game"), ("spiderman", "Spider"), ("walter", "Walter White"), ("strnger things", "Stranger Things"), ("one piece", "One Piece"), ("ون بيس", "One Piece"), ("هجوم العمالقة", "Attack on Titan"), ("gojo", "Gojo"), ("زورو", "Zoro")] {
            let v = first(q, 6);
            println!("{q}: {v:?}");
            assert!(v.len() > 1 || q.contains("gojo"), "{q}");
            assert!(v.iter().take(3).all(|x| x.to_lowercase().contains(&want.to_lowercase())), "{q}: {v:?}");
        }
        assert!(first("qqxxzz", 3).is_empty());
        let t = Instant::now();
        for q in ["attck on titn", "سترينجر", "zzzzzzzz"] { find(&asked(q)); }
        println!("three searches in {} ms", t.elapsed().as_millis());
    }
}
