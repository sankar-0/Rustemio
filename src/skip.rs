//! Where the intro, the recap and the credits are: from the file's own chapters, else from two open community databases.
use crate::{app::*, env::HTTP};
use serde_json::Value;
use std::time::Duration;

#[derive(Clone, Default, Debug)]
pub struct Segs { pub intro: Option<(f64, f64)>, pub recap: Option<(f64, f64)>, pub outro: Option<f64> }
impl Segs {
    pub fn or(self, o: Segs) -> Segs { Segs { intro: self.intro.or(o.intro), recap: self.recap.or(o.recap), outro: self.outro.or(o.outro) } }
}
async fn json(u: String) -> Value {
    let Ok(r) = HTTP.get(u).timeout(Duration::from_secs(8)).send().await else { return Value::Null };
    if !r.status().is_success() { return Value::Null }
    r.text().await.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
fn span(v: &Value) -> Option<(f64, f64)> {
    let v = if v.is_array() { &v[0] } else { v };
    let (a, b) = (v["start_ms"].as_f64().unwrap_or(0.) / 1000., v["end_ms"].as_f64()? / 1000.);
    (b - a > 4. && b - a < 400.).then_some((a, b))
}
fn start(v: &Value) -> Option<f64> { let v = if v.is_array() { &v[0] } else { v }; Some(v["start_ms"].as_f64()? / 1000.).filter(|s| *s > 60.) }
pub async fn fetch(id: String, season: u32, ep: u32) -> Segs {
    let q = format!("imdb_id={id}&season={season}&episode={ep}");
    let (a, b) = futures::join!(json(format!("https://api.introdb.app/segments?{q}")), json(format!("https://api.theintrodb.org/v2/media?{q}")));
    Segs { intro: span(&a["intro"]), recap: span(&a["recap"]), outro: start(&a["outro"]) }
        .or(Segs { intro: span(&b["intro"]), recap: span(&b["recap"]), outro: start(&b["credits"]) })
}
/// Chapter names as release groups write them.
pub fn chapters(list: &str) -> Segs {
    let v: Vec<Value> = serde_json::from_str(list).unwrap_or_default();
    let c: Vec<(f64, String)> = v.iter().map(|c| (c["time"].as_f64().unwrap_or(0.), c["title"].as_str().unwrap_or("").trim().to_lowercase())).collect();
    let is = |t: &str, k: &[&str]| k.contains(&t) || k.iter().any(|k| k.len() > 3 && t.contains(k));
    let find = |k: &[&str]| c.iter().position(|c| is(&c.1, k)).and_then(|i| Some((c[i].0, c.get(i + 1)?.0))).filter(|s| s.1 - s.0 > 4. && s.1 - s.0 < 400.);
    Segs {
        intro: find(&["op", "intro", "opening", "main title", "title sequence", "مقدمة"]),
        recap: find(&["recap", "previously"]),
        outro: c.iter().rev().find(|c| c.0 > 60. && is(&c.1, &["ed", "end", "credits", "ending", "outro"])).map(|c| c.0),
    }
}
impl App {
    pub fn load_segs(&mut self, video: &str) {
        let Some(e) = self.det.eps.iter().find(|e| e.id == video) else { return };
        if !self.det.id.starts_with("tt") { return }
        let (id, s, n, v) = (self.det.id.clone(), e.season, e.ep, video.to_string());
        self.spawn(async move { let x = fetch(id, s, n).await; Box::new(move |a: &mut App| a.got_segs(&v, x)) as Job });
    }
}
