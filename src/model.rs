//! The slice of stremio-core models this app drives.
use crate::env::{self, AppEnv, RT};
use futures::StreamExt;
use std::sync::mpsc;
use stremio_core::{
    Model,
    constants::*,
    models::{
        addon_details::AddonDetails, calendar::Calendar, catalog_with_filters::CatalogWithFilters,
        catalogs_with_extra::CatalogsWithExtra, continue_watching_preview::ContinueWatchingPreview, ctx::Ctx,
        installed_addons_with_filters::InstalledAddonsWithFilters,
        library_with_filters::{LibraryWithFilters, NotRemovedFilter}, link::Link, meta_details::MetaDetails,
        player::Player, streaming_server::StreamingServer,
    },
    runtime::{Env, Runtime, RuntimeAction, RuntimeEvent, msg::{Action, Event}},
    types::{
        addon::Descriptor, api::LinkAuthKey, content_settings::ContentSettingsBucket, events::DismissedEventsBucket,
        library::LibraryBucket, notifications::NotificationsBucket, profile::{Profile, Settings}, resource::MetaItemPreview,
        search_history::SearchHistoryBucket, server_urls::ServerUrlsBucket, stream_presets::StreamPresetsBucket,
        streams::StreamsBucket,
    },
};

#[derive(Model, Clone)]
#[model(AppEnv)]
pub struct Core {
    pub ctx: Ctx,
    pub auth_link: Link<LinkAuthKey>,
    pub continue_watching: ContinueWatchingPreview,
    pub board: CatalogsWithExtra,
    pub discover: CatalogWithFilters<MetaItemPreview>,
    pub library: LibraryWithFilters<NotRemovedFilter>,
    pub calendar: Calendar,
    pub search: CatalogsWithExtra,
    pub meta_details: MetaDetails,
    /// Second details model: loads whatever the pointer rests on so a click finds it cached.
    pub peek: MetaDetails,
    pub remote_addons: CatalogWithFilters<Descriptor>,
    pub installed_addons: InstalledAddonsWithFilters,
    pub addon_details: AddonDetails,
    pub streaming_server: StreamingServer,
    pub player: Player,
}

pub enum CoreMsg {
    Changed(Vec<CoreField>),
    Event(Event),
}

#[derive(Clone)]
pub struct CoreHandle(pub Runtime<AppEnv, Core>);

impl CoreHandle {
    pub fn send(&self, action: Action) {
        self.0.dispatch(RuntimeAction { field: None, action });
    }
    pub fn send_to(&self, field: CoreField, action: Action) {
        self.0.dispatch(RuntimeAction { field: Some(field), action });
    }
    pub fn read(&self) -> std::sync::RwLockReadGuard<'_, Core> {
        self.0.model().expect("core lock")
    }
}

fn load<T: for<'de> serde::Deserialize<'de>>(key: &str) -> Option<T> {
    env::load(key).unwrap_or_else(|e| {
        eprintln!("storage {key}: {}", e.message());
        None
    })
}

const TORRENTIO_MANIFEST: &str = r#"{"id":"com.stremio.torrentio.addon","version":"0.0.15","name":"Torrentio","description":"Provides torrent streams from scraped torrent providers. Currently supports YTS(+), EZTV(+), RARBG(+), 1337x(+), EXT(+), ThePirateBay(+), KickassTorrents(+), TorrentGalaxy(+), UIndex(+), Knaben(+), MagnetDL(+), HorribleSubs(+), NyaaSi(+), AnimeTosho(+), TokyoTosho(+), AniDex(+), nekoBT(+), Rutor(+), Rutracker(+), Comando(+), BluDV(+), MicoLeaoDublado(+), Torrent9(+), ilCorSaRoNeRo(+), MejorTorrent(+), Wolfmax4k(+), Cinecalidad(+), BestTorrents(+). To configure providers, RealDebrid/Premiumize/AllDebrid/DebridLink/EasyDebrid/Offcloud/TorBox/Put.io/HighWay support and other settings visit https://torrentio.strem.fun","catalogs":[],"resources":[{"name":"stream","types":["movie","series","anime"],"idPrefixes":["tt","kitsu"]}],"types":["movie","series","anime","other"],"background":"https://torrentio.strem.fun/images/background_v1.jpg","logo":"https://torrentio.strem.fun/images/logo_v1.png","behaviorHints":{"configurable":true,"configurationRequired":false}}"#;

pub fn first_addons() -> Vec<Descriptor> {
    let mut base = Profile::default().addons;
    let cinemeta = base.iter().find(|a| a.manifest.id == "com.linvo.cinemeta").cloned();
    let subs = base.iter().find(|a| a.manifest.id == "org.stremio.opensubtitlesv3").cloned();
    let torrentio = serde_json::from_str::<stremio_core::types::addon::Manifest>(TORRENTIO_MANIFEST)
        .ok()
        .and_then(|manifest| {
            Some(Descriptor {
                manifest,
                transport_url: url::Url::parse("https://torrentio.strem.fun/manifest.json").ok()?,
                flags: Default::default(),
            })
        });
    base.clear();
    if let Some(a) = cinemeta { base.push(a); }
    if let Some(a) = torrentio { base.push(a); }
    if let Some(a) = subs { base.push(a); }
    base
}

pub fn first_settings() -> Settings {
    Settings {
        interface_language: "ar-AE".into(), subtitles_language: Some("ara".into()), subtitles_bold: true, secondary_subtitles_language: Some("eng".into()), audio_language: None, send_crash_reports: false,
        ..Default::default()
    }
}
pub fn start() -> (CoreHandle, mpsc::Receiver<CoreMsg>) {
    if let Err(e) = RT.block_on(AppEnv::migrate_storage_schema()) {
        eprintln!("migration: {}", e.message());
    }
    let profile = load::<Profile>(PROFILE_STORAGE_KEY).unwrap_or_else(|| {
        let mut p = Profile::default();
        p.settings = first_settings();
        p.addons = first_addons();
        env::store(PROFILE_STORAGE_KEY, serde_json::to_vec(&p).ok());
        p
    });
    let uid = profile.uid();
    let mut library = LibraryBucket::new(uid.clone(), vec![]);
    for key in [LIBRARY_RECENT_STORAGE_KEY, LIBRARY_STORAGE_KEY] {
        if let Some(b) = load(key) { library.merge_bucket(b); }
    }
    let notifications = load(NOTIFICATIONS_STORAGE_KEY).unwrap_or_else(|| NotificationsBucket::new::<AppEnv>(uid.clone(), vec![]));
    let _guard = RT.enter();
    let (continue_watching, e1) = ContinueWatchingPreview::new(&library, &notifications);
    let (discover, e2) = CatalogWithFilters::<MetaItemPreview>::new(&profile);
    let (library_model, e3) = LibraryWithFilters::<NotRemovedFilter>::new(&library, &notifications);
    let (remote_addons, e4) = CatalogWithFilters::<Descriptor>::new(&profile);
    let (installed_addons, e5) = InstalledAddonsWithFilters::new(&profile);
    // The server starts on demand, so its probing effects are dropped here.
    let (streaming_server, _) = StreamingServer::new::<AppEnv>(&profile);
    let ctx = Ctx::new(
        profile,
        library,
        load(STREAMS_STORAGE_KEY).unwrap_or_else(|| StreamsBucket::new(uid.clone())),
        load::<ContentSettingsBucket>(CONTENT_SETTINGS_STORAGE_KEY).filter(|b| b.uid == uid).unwrap_or_else(|| ContentSettingsBucket::new(uid.clone())),
        load(STREAM_PRESETS_STORAGE_KEY).unwrap_or_else(|| StreamPresetsBucket::new(uid.clone())),
        load(STREAMING_SERVER_URLS_STORAGE_KEY).unwrap_or_else(|| ServerUrlsBucket::new::<AppEnv>(uid.clone())),
        notifications,
        load(SEARCH_HISTORY_STORAGE_KEY).unwrap_or_else(|| SearchHistoryBucket::new(uid.clone())),
        load(DISMISSED_EVENTS_STORAGE_KEY).unwrap_or_else(|| DismissedEventsBucket::new(uid.clone())),
    );
    let core = Core {
        ctx, auth_link: Default::default(), continue_watching, board: Default::default(), discover, library: library_model,
        calendar: Default::default(), search: Default::default(), meta_details: Default::default(), peek: Default::default(),
        remote_addons, installed_addons, addon_details: Default::default(), streaming_server, player: Default::default(),
    };
    let effects = e1.join(e2).join(e3).join(e4).join(e5);
    let (runtime, mut rx) = Runtime::<AppEnv, _>::new(core, effects.into_iter().collect(), 4096);
    let (tx, out) = mpsc::channel();
    RT.spawn(async move {
        while let Some(ev) = rx.next().await {
            let _ = tx.send(match ev {
                RuntimeEvent::NewState(f) => CoreMsg::Changed(f),
                RuntimeEvent::CoreEvent(e) => CoreMsg::Event(e),
            });
            env::wake();
        }
    });
    (CoreHandle(runtime), out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_three_addons() {
        let list = first_addons();
        let ids: Vec<&str> = list.iter().map(|d| d.manifest.id.as_str()).collect();
        assert_eq!(ids, vec!["com.linvo.cinemeta", "com.stremio.torrentio.addon", "org.stremio.opensubtitlesv3"]);
    }
}
