//! Interface language. The source is written in Arabic; text is looked up here as it is drawn.
use std::{collections::HashMap, sync::{LazyLock, atomic::{AtomicBool, Ordering::Relaxed}}};

static EN: AtomicBool = AtomicBool::new(false);
pub fn set(en: bool) { EN.store(en, Relaxed) }
pub fn en() -> bool { EN.load(Relaxed) }
/// The interface wording in the chosen language; anything unknown (titles, names) stays as it is.
pub fn tl(s: &str) -> &str { if en() { MAP.get(s).copied().unwrap_or(s) } else { s } }
/// Picks between two ready texts.
pub fn pick<T>(ar: T, e: T) -> T { if en() { e } else { ar } }
/// "Season 2" and the like.
pub fn season(s: u32) -> String { if s == 0 { tl("حلقات خاصة").into() } else { pick(format!("الموسم {s}"), format!("Season {s}")) } }
pub fn airs(date: String) -> String { pick(format!("تنزل {date}"), format!("Airs {date}")) }
pub fn secs(d: f64) -> String { pick(format!("\u{200e}{d:+.1}\u{200e} ث"), format!("{d:+.1} s")) }
pub fn comma() -> &'static str { pick("، ", ", ") }

static MAP: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| WORDS.iter().copied().collect());
const WORDS: &[(&str, &str)] = &[
    ("إضافة صديق", "Add friend"),
    ("الأصدقاء والدعوات", "Friends and invites"),
    ("إعدادات الحساب", "Account settings"),
    ("صورة الحساب", "Profile picture"), ("رفع صورة", "Upload image"), ("جاري فتح الصورة…", "Opening image…"),
    ("اسم عمل أو شخصية", "Title or character"), ("ما لقينا صور بهذا البحث", "No images found"), ("جاري البحث…", "Searching…"),
    ("ما قدرنا نفتح الصورة أو نحفظها", "Could not open or save the image"),
    ("حسب الجودة المفضلة", "Use preferred quality"), ("جودة الأفلام", "Movie quality"),
    ("جودة المسلسلات", "Series quality"), ("جودة الأنمي", "Anime quality"),
    ("أعلى جودة للاختيار التلقائي للأنمي. تقدر تختار جودة أعلى يدويًا من المصادر", "Maximum quality for automatic anime playback. Higher qualities can still be picked manually."),
    ("المصادر المتاحة أعلى من جودة الأنمي المحددة. اختر مصدرًا يدويًا أو غيّر الجودة", "Available sources exceed your anime quality setting. Pick a source manually or change the setting."),
    // watching together
    ("نتابع سوا", "Watch party"), ("الفلم ينفتح عندكم كلكم، وعلى نفس الثانية", "It opens for everyone and stays on the same second"), ("اسمك اللي يطلع لأخوياك", "The name your friends see"), ("سوّ غرفة جديدة", "Start a party"), ("أو ادخل غرفة خويك", "Or join a friend's party"), ("كود الغرفة", "Party code"), ("ادخل", "Join"),
    ("الدردشة والأسماء واللي تتابعونه كله مشفّر بالكود", "Names, chat and what you watch are encrypted with the code"), ("ما قدرنا نفتح الغرفة", "The party could not be started"), ("التحكم عند صاحب الغرفة", "Only the host controls playback"), ("صاحب الغرفة هو اللي يختار، وأنت تتابع هذا لحالك", "The host picks what to watch. You are watching this on your own"),
    ("يحمّل", "Loading"), ("موقّف", "Paused"), ("يتابع", "Watching"), ("في الغرفة", "In the party"), ("صاحب الغرفة", "Host"), ("تم نسخ الدعوة", "Invite copied"), ("الكود ناقص أو فيه خطأ", "The code is incomplete or wrong"), ("ما قدرنا نتصل. تأكد من النت، ونحاول مرة ثانية", "No connection. Check your internet, we keep trying"), ("نتصل بالغرفة", "Connecting"),
    ("أرسل الكود لأخوياك، وشغّل أي فلم أو حلقة", "Send the code to your friends, then play anything"), ("ما فيه أحد في الغرفة للحين", "Nobody is here yet"), ("أي فلم أو حلقة تشغّلها تنفتح عندكم كلكم", "Anything you play opens for everyone"), ("انسخ الدعوة", "Copy invite"), ("ادخل معهم", "Join them"), ("افتح التحكم للكل", "Let everyone control"), ("التحكم لي أنا بس", "Only I control"), ("اطلع من الغرفة", "Leave party"),
    ("اكتب لأخوياك هنا", "Write to your friends here"), ("اكتب رسالة", "Message"), ("كمّل بدونهم", "Go on without"), ("زر فوق يفتح غرفة بكود، وتتابع مع أخوياك نفس الفلم أو الحلقة بنفس الثانية", "A button at the top starts a party with a code. You and your friends watch the same thing on the same second"), ("رسائل الغرفة فوق الفلم", "Party messages over the film"), ("نفس مصدر اللي شغّل", "Same source as whoever started it"), ("تكونون على نفس النسخة، وهذا أدق للتزامن. طفّها ويختار التطبيق أنسب مصدر لك", "Everyone gets the same version of the film, which keeps you better in time. Off, the app picks what suits you"), ("تطلع ثواني وتختفي", "Shown for a few seconds"), ("دردشة الغرفة", "Party chat"), ("إطار حول الزجاج", "Frame around glass"),
    // subtitles translated live, links, account, small extras
    ("خدمة الترجمة ما ترد، نعرض الإنجليزية لين ترجع", "The translation service is not answering. Showing English until it is back"), ("ترجمة متزامنة من الإنجليزية", "Synced, from English"),
    ("ترجمة المدمجة للعربي بالذكاء الاصطناعي", "AI Arabic from embedded English"), ("إذا الملف فيه ترجمة إنجليزية مدمجة تتحول عربي بنفس توقيتها. النص يترجم عن طريق ترجمة قوقل", "Embedded English subtitles become Arabic with the same timing. The text goes through Google Translate"),
    ("من القائمة", "From the menu"),
    ("زر Install في مواقع الإضافات", "Install buttons on add-on sites"), ("إذا ضغطت Install في موقع إضافات ستريميو، تنفتح الإضافة هنا بدل ستريميو", "Install on Stremio add-on sites opens the add-on here instead of in Stremio"),
    ("بحساب ستريميو حقك، وتجي معه إضافاتك ومكتبتك", "With your Stremio account. Your add-ons and library come along"), ("البريد الإلكتروني", "Email"), ("كلمة المرور", "Password"),
    ("ما ضبط الدخول. تأكد من البريد وكلمة المرور والنت", "Could not sign in. Check your email, password and connection"), ("دخول", "Sign in"), ("من المتصفح", "Use the browser"),
    ("سجلت في ستريميو بقوقل أو فيسبوك أو أبل؟ ادخل من المتصفح", "Joined Stremio with Google, Facebook or Apple? Use the browser"),
    ("تضيفها لحسابك؟", "Add these to your account?"), ("هذي الإضافات كانت في التطبيق وما هي في حسابك. إذا ضفتها تطلع لك في ستريميو بعد", "These add-ons were in the app but are not in your account. Once added they show up in Stremio too"), ("أضفها", "Add them"), ("لا", "No"),
    ("ما ضبط الدخول، جرّب بكود جديد", "Could not sign in. Try the new code"), ("ترجمة تفهم سياق الحوار", "Translation that follows the conversation"),
    ("تحتاج مفتاح Gemini مجاني من قوقل. بدونه تبقى الترجمة حرفية. نص الترجمة يُرسل لقوقل، وفي الخطة المجانية ممكن تستخدمه لتحسين خدماتها", "Needs a free Gemini key from Google; without it, translation stays literal. Subtitle text goes to Google, which may use it to improve its products on the free plan"),
    ("خذ مفتاح مجاني", "Get a free key"), ("المفتاح شغّال، والترجمة صارت تفهم السياق", "The key works. Translations now follow the conversation"), ("مفتاح Gemini مب صحيح", "This Gemini key is not valid"), ("ما قدرنا نتأكد من المفتاح الآن", "Could not check the key right now"),
    ("ترتيب معلومات المصادر", "Tidy source details"), ("الجودة والمشاركين والحجم والصوت واللغات بأيقونات، بدل نص الإضافة", "Quality, peers, size, sound and languages with icons, instead of the add-on's text"),
    ("محرك التشغيل جاهز دائمًا", "Keep the engine ready"), ("يشتغل مع فتح التطبيق ويبدأ بأعمال «أكمل المشاهدة» قبل ما تضغط. يستهلك ذاكرة وبيانات أكثر", "Starts with the app and begins loading Continue watching before you click. Uses more memory and data"),
    ("الذكاء الاصطناعي", "AI translation"), ("حسب الترتيب", "By the order"),
    ("يتجهز…", "Preparing…"),
    ("المصدر ما يستجيب، شغّلنا لك مصدر جاهز بجودة ثانية", "That source does not respond. Playing a ready one of another quality"),
    ("المصادر الأسرع أولًا", "Fastest sources first"), ("من الأسرع للأبطأ: الجاهز بسرعته المقاسة، وبعده الأكثر مشاركين. طفّها ويصير الترتيب حسب الجودة", "From the fastest to the slowest: what is ready by its measured speed, then by the number of peers. Off: by quality"),
    ("تبديل المصدر البطيء", "Replace a slow source"), ("إذا تأخر أو قطّع، ننتقل لأسرع منه بنفس الجودة ومن نفس اللحظة", "When it is late or keeps stopping, a faster one of the same quality takes over at the same moment"),
    ("المصدر كان بطيء، بدّلناه بأسرع منه بنفس الجودة", "That source was slow. A faster one of the same quality took over"),
    ("خطك الخاص", "Your own font"), ("اختر ملف خط", "Choose a font"), ("الملف هذا ما هو خط صالح", "This file is not a usable font"), ("ما قدرنا نحفظ الخط", "Could not save the font"),
    ("فاجئني", "Surprise me"), ("زر في صفحة استكشف يفتح لك عمل عشوائي", "A button on Discover that opens a random title"),
    // updates
    ("التحديثات", "Updates"), ("تحديث جديد", "Update available"), ("نسخة بيتا جديدة", "New beta available"), ("حدّث الآن", "Update now"), ("وش الجديد", "What's new"), ("بعدين", "Later"),
    ("ما كمل التحميل، حاول مرة ثانية", "The download did not finish, try again"), ("نحمّل التحديث، ويفتح لك التطبيق من جديد أول ما يخلص", "Downloading. The app reopens by itself when it is done"),
    ("التحديثات غير متاحة في هذي النسخة", "Updates are not available in this build"), ("نشوف إذا فيه جديد", "Checking for updates"), ("عندك آخر نسخة", "You are up to date"),
    ("ما قدرنا نوصل للتحديثات، تأكد من النت", "Could not check for updates. Check your connection"), ("ابحث عن تحديث", "Check for updates"),
    ("إشعار التحديثات", "Update notifications"), ("بطاقة صغيرة إذا نزل تحديث. بدونها تشوف التحديثات من هنا بس", "A small card when an update is out. Without it you check from here"),
    ("نسخ البيتا", "Beta versions"), ("توصلك المميزات الجديدة قبل غيرك، وممكن يكون فيها مشاكل", "Get new features early. They may have problems"),
    // services, film series, people
    ("المنصات", "Services"), ("سلاسل الأفلام", "Film series"), ("سلسلة أفلام", "Film series"), ("أعماله ومسيرته", "Known for"), ("أعمال مشابهة", "More like this"), ("المشاهدة على", "Watch on"),
    ("المميزات", "Features"), ("صف نتفليكس وديزني وغيرها في الرئيسية", "A row with Netflix, Disney and others on the home page"), ("صف في الرئيسية يجمع أفلام كل سلسلة في صفحة", "A row on the home page; each opens the whole series"),
    ("باقي السلسلة", "Rest of the series"), ("أجزاء السلسلة الثانية في صفحة الفيلم", "The other parts, on a film's page"), ("صور طاقم العمل", "Cast pictures"), ("اضغط على الممثل تنفتح أعماله", "Click a person to see their work"),
    ("من موقع JustWatch", "From JustWatch"), ("المنصات اللي فيها العمل، من موقع JustWatch", "The services that have it, from JustWatch"), ("دولتك", "Your country"), ("لقائمة المشاهدة على", "For the watch-on list"),
    ("السعودية", "Saudi Arabia"), ("الإمارات", "UAE"), ("الكويت", "Kuwait"), ("قطر", "Qatar"), ("مصر", "Egypt"), ("أمريكا", "USA"),
    ("زر التشغيل على البوستر", "Play button on posters"), ("بدونه، الضغط على البوستر يفتح التفاصيل دايمًا", "Without it a click always opens the details"), ("ظاهر", "Shown"), ("مخفي", "Hidden"),
    ("الرجوع لنفس المصدر", "Go on from the same source"), ("إذا شاهدت العمل من قبل، يكمل من نفس المصدر بدون ما يسألك", "A title you have watched before goes on from the source it had, without asking"),
    ("متى تطلع مصادر الفيلم", "Show a film's sources"), ("بعد زر شاهد", "After pressing watch"), ("المصدر السابق ما عاد متوفر، اختر غيره", "The last source is gone, pick another"),
    // sources and subtitles
    ("هذي الترجمة صور مب كتابة، فيتغير حجمها وارتفاعها بس. الخط واللون يحتاجون ترجمة نصية", "These subtitles are pictures, so only size and height can change. Font and colour need text subtitles"), ("حوّلها لترجمة نصية", "Switch to text subtitles"),
    ("جاهز", "Ready"), ("المصدر بطيء، نحاول معه مرة ثانية", "This source is slow, trying it again"), ("كل الجودات", "All qualities"), ("جودة غير معروفة", "Unknown quality"), ("يعمل الآن", "Playing"), ("الأنسب", "Best fit"),
    ("ترتيب مصادر الترجمة", "Order of subtitle sources"), ("اسحب اللي تفضله فوق. إذا ما عنده ترجمة بلغتك ننتقل للي تحته", "Drag your favourite to the top. When one has nothing in your language, the next is used"), ("مدمجة في الملف", "Inside the file"),
   
    // pages
    ("الرئيسية", "Home"), ("استكشف", "Discover"), ("مكتبتي", "Library"), ("التقويم", "Calendar"), ("الإضافات", "Add-ons"), ("الإعدادات", "Settings"),
    ("ابحث بالاسم أو بوصف القصة، أو الصق رابطًا", "Search a title or describe the story"), ("أفضل النتائج", "Best matches"), ("حسب القصة", "By story"), ("البحث بالقصة مشغول الآن", "Story search is busy"), ("جرّب بعد دقيقة، أو ابحث بالاسم", "Try again in a minute, or search by title"),
    ("أفلام", "Movies"), ("مسلسلات", "Series"), ("قنوات", "Channels"), ("تلفزيون", "TV"), ("أنمي", "Anime"), ("أخرى", "Other"), ("الكل", "All"),
    ("مسلسلات عربية", "Arabic series"), ("أفلام عربية", "Arabic movies"),
    ("أكمل المشاهدة", "Continue watching"), ("شاهد", "Watch"), ("التفاصيل", "Details"), ("عرض الكل", "See all"),
    ("ما فيه نتائج", "No results"), ("جرّب تصنيفًا آخر", "Try another genre"),
    ("مكتبتك فاضية", "Your library is empty"), ("أضف أفلامك ومسلسلاتك من زر الإضافة في صفحة العمل، وتلقاها هنا", "Add movies and series with the plus button on their page, and they show up here"),
    ("آخر مشاهدة", "Last watched"), ("أ - ي", "A - Z"), ("ي - أ", "Z - A"), ("الأكثر مشاهدة", "Most watched"), ("شاهدته", "Watched"), ("ما شاهدته", "Not watched"),
    ("وش ودك تشاهد؟", "What do you want to watch?"), ("اكتب الاسم بأي لغة حتى لو فيه غلط، أو اوصف القصة", "Type a title in any spelling, or describe the story"),
    ("عمليات البحث الأخيرة", "Recent searches"), ("مسح السجل", "Clear"), 
    ("ما لقينا شي", "Nothing found"), ("جرّب كتابة الاسم بشكل ثاني، أو اوصف القصة بكلمات أكثر", "Try another spelling, or describe the story in more words"),
    ("الإثنين", "Monday"), ("الثلاثاء", "Tuesday"), ("الأربعاء", "Wednesday"), ("الخميس", "Thursday"), ("الجمعة", "Friday"), ("السبت", "Saturday"), ("الأحد", "Sunday"),
    ("يناير", "January"), ("فبراير", "February"), ("مارس", "March"), ("أبريل", "April"), ("مايو", "May"), ("يونيو", "June"), ("يوليو", "July"), ("أغسطس", "August"), ("سبتمبر", "September"), ("أكتوبر", "October"), ("نوفمبر", "November"), ("ديسمبر", "December"),
    ("تظهر هنا مواعيد حلقات المسلسلات اللي في مكتبتك", "Episodes of the series in your library show up here"),
    // title page
    ("شاهد الآن", "Watch now"), ("الإعلان", "Trailer"), ("أزلنا علامة المشاهدة", "Marked as not watched"), ("تم تعليمه كمشاهَد", "Marked as watched"),
    ("طاقم العمل", "Cast"), ("تعذّر تحميل البيانات", "Could not load the details"), ("حذفناه من مكتبتك", "Removed from your library"), ("أضفناه لمكتبتك", "Added to your library"),
    ("المصادر", "Sources"), ("ما فيه مصادر لهذا العنوان", "No sources for this title"),
    ("الروابط تجي من الإضافات. ثبّت إضافة مصادر من صفحة الإضافات.", "Links come from add-ons. Install a source add-on from the Add-ons page."),
    ("الأسرع", "Fastest"), ("حلقات خاصة", "Specials"), ("هذا العنوان غير متوفر حاليًا", "This title is not available right now"),
    // add-ons
    ("المثبتة", "Installed"), ("إضافات المجتمع", "Community"), ("الصق رابط إضافة", "Paste an add-on link"), ("أضف", "Add"), ("أساسية", "Built in"), ("حذف", "Remove"), ("تثبيت", "Install"),
    ("تصفح", "Browse"), ("مثبتة", "Installed"), ("ابحث عن الإضافات", "Search add-ons"), ("الصق رابط manifest أو stremio://", "Paste a manifest or stremio:// link"),
    ("الأعلى تقييماً", "Top rated"), ("الأكثر صعوداً", "Rising"), ("أضيف حديثاً", "Recently added"),
    ("إعداد", "Configure"), ("صفحة الإضافة", "Add-on page"), ("تعذّر تحميل دليل الإضافات", "Could not load the add-on catalog"),
    ("نشاط ديسكورد", "Discord Rich Presence"), ("يعرض في حسابك بديسكورد الفلم أو الحلقة اللي تتابعها الآن", "Shows what you are watching on your Discord profile"),
    ("المفضلة", "Favorites"), ("أضفناه للمفضلة", "Added to favorites"), ("حذفناه من المفضلة", "Removed from favorites"),
    ("المفضلة فاضية", "No favorites yet"), ("اضغط على القلب داخل أي فيلم أو مسلسل لإضافته هنا", "Click the heart on any movie or series to add it here"),
    ("الحلقات", "Episodes"), ("تمت المشاهدة", "Watched"), ("شبكة", "Grid"), ("قائمة", "List"),
    ("الافتراضي", "Default"), ("الخط العربي للواجهة", "Arabic UI font"), ("الخط الإنجليزي للواجهة", "English UI font"),
    ("اختر خطًا", "Choose font"), ("افتراضي", "Reset"), ("تم تغيير خط الواجهة", "UI font updated"), ("رجع الخط الافتراضي", "Default font restored"),
    ("تخصيص الواجهة بـ CSS", "Custom CSS styling"), ("عدّل الألوان والحواف من ملف custom.css وتُطبّق التغييرات تلقائيًا", "Edit colors and corners in custom.css; changes apply automatically"),
    ("ملف CSS المخصص", "Custom CSS file"), ("تعديل CSS", "Edit CSS"), ("تحديث", "Reload"), ("تم تطبيق تنسيق CSS", "Custom CSS applied"), ("تم مسح CSS المخصص", "Custom CSS cleared"),
    ("مفتاح TMDB", "TMDB API key"), ("اختياري: يسرّع بيانات الأفلام العربية ومسيرة الممثلين مباشرة من TMDB", "Optional: speeds up Arabic movie data and actor filmographies directly via TMDB"), ("الصق مفتاح TMDB هنا", "Paste TMDB key here"),
    ("مفتاح MDBList", "MDBList API key"), ("يعرض تقييمات IMDb وRotten Tomatoes وMetacritic وLetterboxd داخل صفحة العمل", "Shows IMDb, Rotten Tomatoes, Metacritic and Letterboxd ratings on title pages"), ("الصق مفتاح MDBList هنا", "Paste MDBList key here"),
    ("غير متصل (مخفي)", "Offline (hidden)"), ("متصل الآن", "Online"), ("اسمك الظاهر للأصدقاء", "Display name for friends"), ("صورة من الجهاز", "Upload image"),
    ("تم تحديث صورة الحساب", "Profile picture updated"), ("ما قدرنا نحفظ الصورة", "Could not save image"),
    ("الظهور دون اتصال", "Appear offline"), ("تظهر للأصدقاء غير متصل ولا يظهر لهم ما تشاهده", "Show as offline to friends and hide what you are watching"),
    ("الأصدقاء", "Friends"), ("نسخ الكود", "Copy code"), ("تم نسخ كودك", "Your code was copied"),
    ("كود الصديق (RST-...)", "Friend code (RST-...)"), ("إرسال طلب", "Send request"), ("تم إرسال طلب الصداقة", "Friend request sent"), ("هذا كودك أنت", "That is your own code"),
    ("طلبات الصداقة", "Friend requests"), ("قبول", "Accept"), ("رفض", "Decline"), ("بانتظار القبول", "Pending approval"),
    ("وجوه", "Faces"), ("كرتون", "Cartoons"), ("ألعاب", "Games"), ("الأشهر", "Most popular"), ("ديزني", "Disney"), ("بيكسار", "Pixar"), ("إيموجي", "Emoji"), ("حيوانات", "Animals"), ("مشاعر", "Moods"), ("شخصيات مشهورة", "Famous characters"), ("شخصيات الألعاب", "Game characters"), ("ألعاب منوعة", "More games"), ("كلاسيكية", "Classics"), ("ألعاب PS2", "PS2 games"), ("ألعاب PS1", "PS1 games"), ("مسلسلات منوعة", "More series"),
    ("دعوة", "Invite"), ("دعوة الأصدقاء", "Invite friends"), ("تم إرسال الدعوة", "Invite sent"), ("ما عندك أصدقاء مضافين للحين", "No friends added yet"), ("يدعوك لغرفة نتابع سوا", "Invites you to a watch party"),
    ("ما زال جاري تجهيز رابط الإنترنت…", "Still preparing internet link…"), ("تعذّر تجهيز رابط الإنترنت", "Could not prepare internet link"), ("تعذّر تشغيل النفق", "Could not start tunnel"), ("رابط الويب جاهز", "Web link ready"),
    ("تمت إضافة الصديق", "Friend added"), ("تم حذف الصديق", "Friend removed"), ("كود الصديق غير صالح", "Invalid friend code"), ("هذا الصديق مضاف من قبل", "Friend already added"),
    ("انضم للغرفة", "Join party"), ("حساب ستريميو", "Stremio account"),
    ("انضم لغرفة نتابع سوا", "Join a watch party"), ("أدخل كود الغرفة اللي أرسله لك خويك", "Enter the code your friend shared"),
    ("رابط للمتصفح (Web)", "Browser link (Web)"), ("نسخ رابط الويب", "Copy web link"), ("جاري تجهيز الرابط…", "Preparing link…"),
    ("جاري تجهيز رابط الويب…", "Preparing web link…"), ("تم نسخ رابط الويب لأخوياك", "Web link copied for your friends"), ("تعذّر تشغيل خادم الويب", "Could not start web server"),
    ("مثبتة من قبل", "Already installed"), ("تحتاج إعدادًا", "Needs setup"), ("ما قدرنا نقرأ هذه الإضافة. تأكد من الرابط", "Could not read this add-on. Check the link"),
    ("رابط مغناطيسي", "Magnet link"), ("الرابط المغناطيسي غير صالح", "This magnet link is not valid"), ("رابط مباشر", "Direct link"), ("رابط الإضافة غير صالح", "This add-on link is not valid"),
    ("تم تثبيت الإضافة", "Add-on installed"), ("تم حذف الإضافة", "Add-on removed"), ("تم تسجيل الدخول", "Logged in"), ("تم تسجيل الخروج", "Logged out"),
    ("الإضافة مثبتة من قبل", "This add-on is already installed"), ("هذه الإضافة تحتاج إعدادًا من موقعها أولًا", "Set this add-on up on its website first"), ("إضافة أساسية لا يمكن حذفها", "This add-on is built in and cannot be removed"),
    // account
    ("تسجيل الدخول", "Log in"), ("تسجيل الخروج", "Log out"), ("زائر", "Guest"), ("مكتبتك وإضافاتك متزامنة مع حساب ستريميو", "Your library and add-ons sync with your Stremio account"),
    ("سجّل دخولك بحساب ستريميو لتجي مكتبتك وإضافاتك", "Log in with Stremio to bring your library and add-ons"), ("افتح صفحة ستريميو في متصفحك ووافق على هذا الرمز", "Open the Stremio page in your browser and approve this code"),
    ("ننتظر موافقتك", "Waiting for your approval"), ("افتح الصفحة", "Open the page"), ("تعذّر الاتصال بستريميو", "Could not reach Stremio"), ("حاول مرة ثانية", "Try again"),
    // player
    ("تعذّر فتح هذا المصدر", "Could not open this source"), ("تعذّر تحميل بيانات هذا العنوان", "Could not load this title"),
    ("المصادر المتوفرة ما فيها أحد يشارك الملف الآن. جرّب مصدرًا ثانيًا", "Nobody is sharing the available sources right now. Try another one"),
    ("ما لقينا مصدر تشغيل. ثبّت إضافة مصادر من صفحة الإضافات", "Nothing to play. Install a source add-on from the Add-ons page"),
    ("خادم التورنت ما اشتغل", "The torrent server did not start"), ("هذا المصدر ما يدعم التشغيل المباشر", "This source cannot be streamed"), ("انتهت مهلة تجهيز المصدر", "The source took too long"),
    ("المصدر بطيء", "The source is slow"), ("انقطع المصدر", "The source was lost"), ("انقطع البث", "The stream was cut off"), ("رجوع", "Back"), ("اختر مصدرًا", "Pick a source"),
    ("نختار أسرع مصدر", "Finding the fastest source"), ("نشغّل خادم التورنت", "Starting the torrent server"), ("يبدأ التشغيل", "Starting"), ("مصدر آخر", "Another source"), ("تخطي", "Skipped"),
    ("هذا شكل الترجمة عندك", "This is how your subtitles look"), ("هذا شكل الترجمة عندك\nThank you", "This is how your subtitles look\nشكرًا لك"), ("ملاءمة", "Fit"), ("ملء الشاشة", "Fill"), ("تمديد", "Stretch"),
    ("تخطي المقدمة", "Skip intro"), ("تخطي الملخص", "Skip recap"), ("85 ثانية", "85 seconds"), ("انتهت الحلقة؟ التالية", "Finished? Up next"), ("الحلقة التالية", "Next episode"), ("إخفاء", "Hide"),
    ("إضافة", "Add-on"), ("مدمجة", "Embedded"), ("الترجمات", "Subtitles"), ("التنسيق", "Style"), ("المزامنة", "Sync"), ("اللغة", "Language"), ("مصدر الترجمة", "Subtitle source"), ("بدون ترجمة", "No subtitles"),
    ("ما وصلت ترجمات لهذا الفيديو", "No subtitles for this video yet"), ("عادية", "Normal"), ("الصوت", "Audio"), ("سرعة التشغيل", "Playback speed"),
    ("ملفات محرك التشغيل ناقصة. أعد تثبيت التطبيق", "Playback engine files are missing. Install the app again"), ("ملف libmpv-2.dll غير موجود", "libmpv-2.dll is missing"),
    // subtitle style and sync
    ("نوع الخط", "Font"), ("عادي", "Normal"), ("ممطط", "Stretched"), ("ممطط عريض", "Stretched bold"), ("الحجم", "Size"), ("الارتفاع", "Position"), ("لون الخط", "Text color"), ("سُمك الإطار", "Outline"), ("بدون", "None"),
    ("لون الإطار", "Outline color"), ("الظل", "Shadow"), ("الصندوق", "Box"), ("لون الصندوق", "Box color"), ("رجّع الافتراضي", "Reset style"),
    ("ابحث عن الجملة اللي سمعتها واضغطها، ويتعدل التأخير لحاله", "Find the line you just heard and click it to fix the delay"), ("سمعتها الآن", "I just heard it"), ("اكتب كلمة، مثل: شكرا", "Type a word, like: thank you"),
    ("ما قدرنا نقرأ ملف هذه الترجمة. جرّب ترجمة ثانية", "Could not read this subtitle file. Try another one"),
    ("اختر ترجمة أول، أو خل الفيديو يمشي: أسطر الترجمة المدمجة تطلع هنا بعد ما تنعرض", "Pick a subtitle first, or let the video play: embedded lines show up here once they have been shown"),
    ("ما فيه سطر بهذه الكلمة", "No line has this word"), ("تصفير", "Reset"),
    // settings
    ("عام", "General"), ("التشغيل", "Playback"), ("الترجمة", "Subtitles"), ("التصميم", "Layout"), ("الواجهة", "Appearance"), ("التخزين", "Storage"), ("الحساب", "Account"), ("الاختصارات", "Shortcuts"),
    ("تشغيل", "On"), ("إيقاف", "Off"), ("لغة الواجهة", "Interface language"), ("المحتوى بالعربي", "Arabic titles and posters"), ("أسماء وأوصاف وبوسترات عربية من TMDB", "Names, descriptions and posters in Arabic, from TMDB"),
    ("صفحة البداية", "Start page"), ("النافذة عند الفتح", "Window when opened"), ("مكبّرة", "Maximized"), ("فوق النوافذ دائمًا", "Always on top"), ("إيقاف مؤقت عند التصغير", "Pause when minimized"), ("زر Esc يخرج من ملء الشاشة", "Esc leaves full screen"),
    ("رجّع كل الإعدادات", "Reset all settings"), ("ترجع الخيارات مثل أول مرة. مكتبتك وإضافاتك ما تتأثر", "Puts every option back. Your library and add-ons are not touched"), ("رجّعها", "Reset"), ("اضغط للتأكيد", "Click to confirm"), ("رجعت الإعدادات مثل أول", "Settings were reset"),
    ("تجهيز الحلقة مسبقًا", "Prepare episodes ahead"), ("تنفتح في الخلفية قبل ما تضغط، فتبدأ فورًا. يستهلك بيانات أكثر", "Opens in the background so it starts at once. Uses more data"), ("مع فتح الصفحة", "When page opens"), ("مع المرور عليها", "On hover"),
    ("اختيار المصدر", "Source choice"), ("الأسرع يبدأ بأول مصدر مناسب، والأفضل ينتظر باقي الإضافات", "Fastest takes the first good source, Best waits for every add-on"), ("متوازن", "Balanced"), ("الأفضل", "Best"),
    ("التخزين أثناء التشغيل", "Buffer"), ("الأكبر يتحمل النت المتقطع ويستهلك ذاكرة أكثر", "A bigger one rides out a shaky connection and uses more memory"), ("40 م.ب", "40 MB"), ("80 م.ب", "80 MB"), ("250 م.ب", "250 MB"),
    ("الجودة المفضلة", "Preferred quality"), ("زر شاهد يبدأ بهذي الجودة، وينزل لغيرها إذا ما توفرت أو ما اشتغلت", "Watch starts with this quality, and falls back when there is none or it does not work"), ("سرعة التورنت", "Torrent speed"), ("الأعلى يفتح اتصالات أكثر", "Higher opens more connections"), ("سريع", "Fast"),
    ("الانتقال التلقائي", "Switch sources by itself"), ("يجرّب المصدر التالي إذا تعطل الأول", "Tries the next source when one fails"), ("الحلقة التالية تلقائيًا", "Play next episode by itself"),
    ("الأوقات من فصول الملف، ثم من موقعي IntroDB وTheIntroDB", "Times come from the file's chapters, then IntroDB and TheIntroDB"), ("زر", "Button"), ("تلقائي", "Automatic"),
    ("زر تقديم 85 ثانية", "85-second jump button"), ("يطلع أول الحلقة إذا ما عرفنا وقت المقدمة، ويختفي بعد ما تضغطه", "Shown early in an episode when the intro time is unknown, gone once clicked"),
    ("زر الحلقة التالية", "Next episode button"), ("يطلع مع شارة النهاية، وإذا ما عرفنا وقتها يطلع قبل النهاية بـ", "Shown with the credits, or this long before the end"), ("5 ث", "5 s"), ("10 ث", "10 s"), ("15 ث", "15 s"), ("30 ث", "30 s"), ("35 ث", "35 s"), ("60 ث", "60 s"), ("1 ث", "1 s"), ("2 ث", "2 s"), ("3 ث", "3 s"),
    ("السرعة الافتراضية", "Default speed"), ("ملء الشاشة عند التشغيل", "Full screen when playing"), ("مقاس الصورة", "Picture size"), ("جودة العرض", "Picture processing"), ("العالية تكبّر الصورة بدقة أكثر وتشغّل كرت الشاشة أكثر", "High upscales more carefully and works the graphics card harder"), ("عالية", "High"),
    ("إخفاء الأزرار بعد", "Hide controls after"), ("عجلة الماوس تغيّر الصوت", "Mouse wheel changes volume"), ("عرض الساعة في المشغل", "Clock in the player"), ("تسريع العتاد", "Hardware decoding"), ("يستخدم كرت الشاشة لفك الفيديو", "Decodes video on the graphics card"),
    ("مدة التقديم بالأسهم", "Arrow keys jump"), ("مدة التقديم مع Shift", "Arrow keys with Shift jump"),
    ("تشغيل الترجمة تلقائيًا", "Turn subtitles on by itself"), ("لغة الترجمة", "Subtitle language"), ("اللغة الاحتياطية", "Second language"), ("إذا ما توفرت لغتك", "When yours is not available"),
    ("إخفاء وصف الأصوات", "Hide sound descriptions"), ("يشيل مثل [موسيقى] و(يضحك) من الترجمة", "Removes notes like [music] and (laughs)"), ("تنسيق الترجمة الأصلي", "Original subtitle styling"), ("يحافظ على ألوان وخطوط ترجمات ASS", "Keeps the colors and fonts of ASS subtitles"),
    ("اللغة المفضلة", "Preferred language"), ("يدخلك على مصدر فيه هذي اللغة ويشغل الصوت عليها. الأصلية: لغة العمل نفسه", "Picks a source with this language and plays its sound. Original: the one the title was made in"), ("المصدر حسب اللغة", "Pick sources by language"), ("المصادر اللي فيها لغتك المفضلة قبل غيرها، وبنفس الجودة اللي اخترتها", "Sources with your language go first, in the quality you chose"), ("تجنّب الملفات المضغوطة زيادة", "Avoid squeezed files"), ("بعضها مكتوب عليه 1080p وحجمه صغير، فتطلع فيه مربعات. نختار غيرها إذا توفر", "Some say 1080p but are so small that blocks show. Others are picked when there are any"), ("تنعيم تدرج الألوان", "Smooth colour steps"), ("يخفي الخطوط والمربعات الخفيفة في السماء والمشاهد الغامقة", "Hides faint bands and blocks in skies and dark scenes"), ("موجة الانتقال", "Page wave"), ("موجة لون تمر على الشاشة لما تضغط شاهد أو تغيّر الثيم أو اللغة", "A wave of colour crosses the screen when you press Watch or change the theme or language"), ("لمسات الضوء", "Touches of light"), ("حواف تضيء صوب الماوس، ولمعة على الأزرار والصور اللي تتحمل", "Edges glow towards the pointer, and light runs over buttons and pictures that are loading"), ("التعارف المسبق", "Connect ahead"), ("يتصل بمصادر البوسترات القريبة من الماوس قبل ما تضغط، وما ينزّل شي منها. دخول أسرع واتصالات أكثر", "Connects to the sources of the posters near the pointer before you click, without downloading any of them. Opens sooner, uses more connections"), ("صفوف الأنمي", "Anime rows"), ("صف أنمي وصف أفلام أنمي في الرئيسية", "Anime series and anime films on the home page"), ("أفلام أنمي", "Anime films"), ("الأصلية", "Original"), ("أقصى مستوى للصوت", "Loudest volume"), ("توحيد مستوى الصوت", "Even out loudness"), ("يرفع الكلام الهادي ويخفض الأصوات العالية، مناسب لليل", "Raises quiet speech and lowers loud scenes, good at night"),
    ("صوت محيطي", "Surround sound"), ("للسماعات 5.1 و7.1", "For 5.1 and 7.1 speakers"), ("تمرير الصوت الخام", "Audio passthrough"), ("لأجهزة الاستقبال اللي تدعم Dolby وDTS", "For receivers that support Dolby and DTS"),
    ("تصاميم جاهزة", "Ready layouts"), ("كلاسيكي", "Classic"), ("سينما", "Cinema"), ("عائم", "Floating"), ("بسيط", "Minimal"), ("مجلة", "Magazine"), ("لوحة", "Board"), ("مسرح", "Theater"), ("العشرة الأوائل", "Top ten"), ("معرض", "Gallery"),
    ("كلام العرض الكبير", "Featured text"), ("على الجنب", "On the side"), ("في النص", "Centered"), ("المسافة بين البطاقات", "Card spacing"), ("متقاربة", "Tight"), ("متوسطة", "Normal"), ("واسعة", "Airy"),
    ("أزرار المشغل", "Player controls"), ("على عرض الشاشة", "Full width"), ("لوحة عائمة", "Floating panel"), ("أرقام العشرة الأوائل", "Top ten numbers"), ("أول صف في الرئيسية يطلع بأرقام كبيرة", "Big numbers on the first row of the home page"), ("إضاءة خلف الصفحات", "Page glow"), ("ضوء خفيف من فوق بلون التمييز", "Soft light from the top in the accent color"),
    ("مكان القائمة", "Menu position"), ("جانبية", "Side"), ("جانبية نحيفة", "Slim side"), ("فوق", "Top"), ("عائمة تحت", "Floating bottom"), ("العرض الكبير في الرئيسية", "Home banner"), ("كامل الشاشة", "Full screen"), ("داخل إطار", "Framed"),
    ("شكل البطاقات", "Cards"), ("بوستر طولي", "Poster"), ("صورة عريضة", "Wide picture"), ("الحواف", "Corners"), ("حادة", "Sharp"), ("ناعمة", "Soft"), ("دائرية", "Round"), ("دائرية أكثر", "Rounder"), ("قائمة الحلقات", "Episode list"), ("شريط تحت", "Bottom strip"),
    ("الثيم", "Theme"), ("منتصف الليل", "Midnight"), ("رمادي", "Gray"), ("أزرق ليلي", "Night blue"), ("بنفسجي", "Violet"), ("أخضر", "Green"), ("عنّابي", "Maroon"), ("رملي", "Sand"), ("أبيض", "White"),
    ("لون التمييز", "Accent color"), ("للأزرار وشريط التقدم. الأول لون الثيم نفسه", "For buttons and progress bars. The first one is the theme's own"), ("أسماء تحت البطاقات", "Titles under cards"), ("حجم البوسترات", "Poster size"), ("صغير", "Small"), ("وسط", "Medium"), ("كبير", "Large"),
    ("حركة الواجهة", "Animations"), ("حجم الواجهة", "Interface size"), ("إخفاء الحرق", "Hide spoilers"), ("يخفي صور ووصف الحلقات اللي ما شفتها", "Hides pictures and descriptions of episodes you have not watched"),
    ("مفتاح TMDB (اختياري، يسرّع بيانات الأفلام العربية)", "TMDB key (optional, speeds up Arabic movie data)"), ("الصق المفتاح هنا", "Paste the key here"), ("حفظ", "Save"), ("تم الحفظ", "Saved"),
    ("مساحة التورنت على القرص", "Disk space for torrents"), ("تُمسح الأقدم تلقائيًا. الأكبر يخلي إعادة المشاهدة أسرع", "The oldest go first. A bigger one makes watching again faster"), ("1 ق.ب", "1 GB"), ("2 ق.ب", "2 GB"), ("5 ق.ب", "5 GB"), ("10 ق.ب", "10 GB"), ("20 ق.ب", "20 GB"),
    ("الملفات المؤقتة", "Temporary files"), ("نحسب الحجم", "Measuring"), ("مسح", "Clear all"), ("تم مسح الملفات المؤقتة", "Temporary files cleared"), ("مجلد البيانات", "Data folder"), ("إعداداتك ومكتبتك والملفات المؤقتة", "Your settings, library and temporary files"), ("افتح", "Open"),
    ("قبل بداية الحلقة", "Before an episode starts"), ("أنا أختار: توقف الحلقة على أول لقطة وتطلع لك الترجمات، وما تبدأ لين تضغط ابدأ", "Let me pick: it waits on the first picture with the subtitles open until you press start"), ("تبدأ على طول", "Start right away"), ("أنا أختار الترجمة", "Let me pick the subtitle"),
    ("مصدر التشغيل", "Playback source"), ("أنا أختار: الضغط على الحلقة يفتح قائمة المصادر بدل ما يشغّل الأسرع", "Let me pick: clicking an episode opens the list of sources instead of playing the fastest"), ("الأسرع تلقائيًا", "Fastest, automatic"), ("أنا أختار المصدر", "Let me pick the source"),
    ("ابدأ المشاهدة", "Start watching"), ("اختر الترجمة، وبعدها ابدأ", "Pick a subtitle, then start"), ("تشاهدها الآن", "Watching now"), ("هذه الحلقة ما نزلت بعد", "This episode is not out yet"),
    // glass and timing
    ("الزجاج السائل", "Liquid glass"), ("القوائم واللوحات تصير زجاج يكسر الصورة اللي وراه عند الحواف", "Menus and panels become glass that bends the picture behind it at the edges"), ("شفاف", "Clear"), ("ضبابي", "Frosted"), ("ضبط التوقيت تلقائيًا", "Fix the timing automatically"), ("إذا الملف فيه ترجمة مدمجة بأي لغة، نمشّي ترجمتك على توقيتها", "When the file has a subtitle inside, in any language, yours is moved onto its times"), ("متى تطلع الترجمة", "When subtitles appear"), ("لكل الأعمال. وأثناء المشاهدة: Z أبكر وX أأخر", "For every title. While watching: Z earlier, X later"), ("أبكر", "Earlier"), ("أبكر شوي", "A bit early"), ("على وقتها", "On time"), ("أأخر شوي", "A bit late"), ("أأخر", "Later"), ("الترجمة أبكر أو أأخر شوي", "Subtitle a bit earlier or later"), ("ضبطنا توقيت الترجمة على الملف", "Subtitle timing matched to the file"), ("الترجمة مضبوطة على توقيت الملف. إذا بقى فرق، حرّكها من تحت", "Matched to the file's own timing. Still off? Move it below"),
    // the editor
    ("الثيمات", "Themes"), ("ثيمات جاهزة", "Ready themes"), ("غيوم", "Clouds"), ("نيون", "Neon"), ("خمري", "Wine"), ("ذهبي", "Gold"), ("من الصورة", "From picture"), ("لون التطبيق", "App color"), ("غامق أو فاتح", "Darker or lighter"), ("خلفية الصفحات", "Page background"), ("سادة", "Plain"), ("ضوء", "Glow"), ("تدرج", "Gradient"), ("ضوئين", "Two lights"), ("إخفاء التفاصيل", "Hide details"), ("تحكم أدق بالألوان", "Fine-tune colors"), ("قوة لون التمييز", "Accent strength"), ("عناوين الصفوف", "Row titles"), ("تبديل العرض الكبير", "Banner changes every"), ("9 ث", "9 s"), ("20 ث", "20 s"), ("ثابت", "Never"), ("التقييم على البطاقة", "Rating on cards"), ("خط خفيف حول البطاقات", "Thin line around cards"),
    ("محرر الواجهة", "Interface editor"), ("يفتح فوق الرئيسية، وكل تعديل تشوفه بنفس اللحظة", "Opens over the home page, and every change shows at once"), ("افتحه", "Open"), ("رجعنا خطوة", "One step back"), ("الشكل", "Shape"), ("الصفوف", "Rows"), ("القائمة", "Menu"), ("تصاميمك", "Your designs"), ("احفظ التصميم الحالي", "Save this design"), ("هذا التصميم محفوظ من قبل", "This design is already saved"), ("انحفظ في تصاميمك", "Saved to your designs"), ("انسخ كود التصميم", "Copy code"), ("انتسخ الكود، أرسله لخويك", "Code copied, send it to a friend"), ("ما قدرنا ننسخ", "Could not copy"), ("الصق كود", "Paste code"), ("تم تركيب التصميم", "Design applied"), ("ما فيه كود تصميم منسوخ", "No design code on the clipboard"), ("رجّع التصميم الأصلي", "Back to the original"), ("شفق", "Aurora"), ("محيط", "Ocean"), ("زمرد", "Emerald"), ("ورد", "Rose"), ("كحلي", "Indigo"), ("نعناع", "Mint"), ("فضي", "Silver"), ("فحم", "Coal"), ("الألوان تتبع الصورة", "Colors follow the picture"), ("خلفية التطبيق تاخذ لون العمل اللي قدامك", "The app takes on the color of the title in front of you"), ("قوي", "Strong"), ("خفيف", "Soft"), ("لون الخلفية", "Background color"), ("قوة لون الخلفية", "Color strength"), ("استدارة الحواف", "Roundness"), ("كامل", "Full"), ("إطار", "Framed"), ("ارتفاع العرض الكبير", "Banner height"), ("البطاقة تحت المؤشر", "Card under the pointer"), ("ترتفع وتلمع", "Rise and shine"), ("تكبر", "Grow"), ("ثابتة", "Still"), ("صور مصغرة للعرض الكبير", "Banner thumbnails"), ("العرض الكبير يدخل بحركة", "Banner moves in"), ("كلام العرض الكبير في النص", "Centered banner text"), ("اسحب الصف لمكانه. الدائرة تخفيه، والمستطيل يقلب شكل بطاقاته", "Drag a row to its place. The circle hides it, the rectangle switches its card shape"), ("نحيفة", "Slim"), ("عائمة", "Dock"), ("اسحب للترتيب، واضغط الدائرة للإخفاء", "Drag to reorder, click the circle to hide"), ("زر المحرر في الرئيسية", "Editor button on the home page"), ("غامر", "Immersive"), ("هادي", "Calm"), ("مضغوط", "Compact"),
    // shortcuts
    ("في المشغل", "In the player"), ("في الصفحات", "On pages"), ("مسافة", "Space"), ("إيقاف مؤقت وتشغيل", "Pause and play"), ("تقديم وترجيع", "Forward and back"), ("تقديم وترجيع قصير", "Short forward and back"), ("رفع وخفض الصوت", "Volume up and down"), ("كتم الصوت", "Mute"),
    ("قائمة الترجمة", "Subtitle menu"), ("مزامنة الترجمة", "Sync subtitles"), ("قائمة الصوت", "Audio menu"), ("تبطيء وتسريع", "Slower and faster"), ("تخطي المقدمة أو الحلقة التالية", "Skip intro or go to next episode"), ("ملء الشاشة أو الخروج منه", "Enter or leave full screen"), ("خروج من المشغل", "Leave the player"),
    ("بحث", "Search"), ("التنقل بين الصفحات", "Switch pages"), ("تمرير الصفوف بالعرض", "Scroll rows sideways"), ("عجلة الماوس", "Mouse wheel"),
    // languages
    ("العربية", "Arabic"), ("الإنجليزية", "English"), ("الفرنسية", "French"), ("الإسبانية", "Spanish"), ("الألمانية", "German"), ("التركية", "Turkish"), ("الإيطالية", "Italian"), ("اليابانية", "Japanese"), ("الكورية", "Korean"), ("الروسية", "Russian"), ("الهندية", "Hindi"),
    ("البرتغالية", "Portuguese"), ("البرتغالية (البرازيل)", "Portuguese (Brazil)"), ("الهولندية", "Dutch"), ("البولندية", "Polish"), ("السويدية", "Swedish"), ("النرويجية", "Norwegian"), ("الدنماركية", "Danish"), ("الفنلندية", "Finnish"), ("اليونانية", "Greek"), ("العبرية", "Hebrew"),
    ("الإندونيسية", "Indonesian"), ("الماليزية", "Malay"), ("التايلندية", "Thai"), ("الفيتنامية", "Vietnamese"), ("الرومانية", "Romanian"), ("التشيكية", "Czech"), ("المجرية", "Hungarian"), ("البلغارية", "Bulgarian"), ("الأوكرانية", "Ukrainian"), ("الكرواتية", "Croatian"), ("الصربية", "Serbian"),
    ("السلوفينية", "Slovenian"), ("السلوفاكية", "Slovak"), ("الأردية", "Urdu"), ("البنغالية", "Bengali"), ("الألبانية", "Albanian"), ("البوسنية", "Bosnian"), ("المقدونية", "Macedonian"), ("الإستونية", "Estonian"), ("اللاتفية", "Latvian"), ("الليتوانية", "Lithuanian"), ("الآيسلندية", "Icelandic"), ("الجورجية", "Georgian"),
    ("التاميلية", "Tamil"), ("التيلوغوية", "Telugu"), ("المالايالامية", "Malayalam"), ("السنهالية", "Sinhala"), ("الكردية", "Kurdish"), ("الأذربيجانية", "Azerbaijani"), ("الكتالونية", "Catalan"), ("الجاليكية", "Galician"), ("الجبل الأسود", "Montenegrin"), ("الإسبانية (لاتينية)", "Spanish (Latin America)"),
    ("الصينية التقليدية", "Chinese (Traditional)"), ("الصينية والإنجليزية", "Chinese and English"), ("الباسكية", "Basque"), ("الأرمينية", "Armenian"), ("الكازاخية", "Kazakh"), ("البيلاروسية", "Belarusian"), ("الكنادية", "Kannada"), ("الماراثية", "Marathi"), ("النيبالية", "Nepali"), ("البورمية", "Burmese"),
    ("الخميرية", "Khmer"), ("المنغولية", "Mongolian"), ("الأوزبكية", "Uzbek"), ("السواحلية", "Swahili"), ("الأفريقانية", "Afrikaans"), ("الصومالية", "Somali"), ("الأمهرية", "Amharic"), ("البشتوية", "Pashto"), ("الفلبينية", "Filipino"), ("الصينية", "Chinese"), ("الفارسية", "Persian"), ("غير محددة", "Unknown"),
];

#[cfg(test)]
mod tests {
    use super::*;
    /// Every Arabic text in the interface needs an entry; sentences built with format! go through `pick`.
    #[test]
    fn all_texts_have_english() {
        let ar = |s: &str| s.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c));
        let mut missing = vec![];
        for (file, src) in [("addons", include_str!("addons.rs")), ("avatars", include_str!("avatars.rs")), ("friends", include_str!("friends.rs")), ("ai", include_str!("ai.rs")), ("app", include_str!("app.rs")), ("design", include_str!("design.rs")), ("fit", include_str!("fit.rs")), ("studio", include_str!("studio.rs")), ("glass", include_str!("glass.rs")), ("gfx", include_str!("gfx.rs")), ("mpv", include_str!("mpv.rs")), ("pages", include_str!("pages.rs")), ("party", include_str!("party.rs")), ("player", include_str!("player.rs")), ("server", include_str!("server.rs")), ("subs", include_str!("subs.rs")), ("views", include_str!("views.rs"))] {
            for line in src.split("#[cfg(test)]").next().unwrap().lines() {
                // Both languages side by side already, or Arabic on purpose.
                if line.contains("pick(") || line.contains("// ar") { continue }
                let line = line.split("// ").next().unwrap();
                for s in line.split('"').skip(1).step_by(2).filter(|s| ar(s)) { let s = s.replace("\\n", "\n"); if !MAP.contains_key(s.as_str()) { missing.push(format!("{file}: {s}")); } }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
        let mut seen = std::collections::HashSet::new();
        for (a, e) in WORDS { assert!(seen.insert(a), "twice: {a}"); assert!(!e.is_empty() && !ar(e) || e.contains('\n'), "{e}"); }
    }
}
