//! What surrounds a title, for the phone's pages: `src/extra.rs` of Rustemio for Windows does the asking.
use crate::{extra::{self, Found}, lang};
use futures::{StreamExt, stream};
use serde_json::{Value, json};

fn item(f: &Found) -> Value { json!({ "id": f.id, "type": f.ty, "name": f.name, "poster": f.poster, "background": f.bg, "year": f.year, "imdbRating": f.rating, "description": f.desc }) }
fn items(v: &[Found]) -> Value { v.iter().map(item).collect() }

pub async fn ask(what: &str, j: &Value) -> Option<Value> {
    let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
    lang::set(j["en"] == true);
    Some(match what {
        "about" => {
            let (cast, set) = extra::about(&s("type"), &s("id")).await;
            let cast: Vec<Value> = cast.iter().map(|p| json!({ "name": p.name, "role": p.role, "photo": p.photo })).collect();
            json!({ "cast": cast, "set": set.map(|(name, v)| json!({ "name": name, "items": items(&v) })) })
        }
        "market" => {
            let (like, at) = extra::market(&s("type"), &s("id"), &s("name"), &s("country")).await;
            json!({ "like": items(&like), "at": at.iter().map(|o| json!({ "name": o.name, "icon": o.icon, "url": o.url })).collect::<Vec<_>>() })
        }
        "service" => {
            let i = j["i"].as_u64().unwrap_or(0) as usize;
            if i >= extra::SERVICES.len() { return None }
            let (v, next) = extra::service(i, j["series"] == true, s("after")).await.unwrap_or_default();
            json!({ "items": items(&v), "next": next })
        }
        "services" => json!({ "names": extra::SERVICES.iter().map(|s| s.0).collect::<Vec<_>>() }),
        "sets" => json!({ "items": items(&stream::iter(extra::SETS).map(extra::set_card).buffered(8).filter_map(|x| async { x }).collect::<Vec<_>>().await) }),
        "person" => {
            // The fuller list may be slow to come; the quick one then stands in for it.
            let name = s("name");
            let ([mut films, mut shows], [f, t]) = futures::join!(extra::works(&name), extra::works_fast_jw(&name));
            if films.is_empty() { films = f; }
            if shows.is_empty() { shows = t; }
            json!({ "films": items(&films), "shows": items(&shows) })
        }
        _ => return None,
    })
}
