//! Finds sounds online. MyInstants has the meme buttons. Freesound has real
//! recordings with a Creative Commons licence; they are searched through
//! Openverse, which needs no account.

use crate::net;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source { MyInstants, Openverse }
impl Source {
    pub const ALL: [Source; 2] = [Source::MyInstants, Source::Openverse];
    pub fn name(self) -> &'static str { match self { Source::MyInstants => "MyInstants", Source::Openverse => "Freesound" } }
    pub fn about(self) -> &'static str {
        match self {
            Source::MyInstants => "Meme buttons uploaded by people. Many contain clips from songs, films or games, so be careful in public videos.",
            Source::Openverse => "Real recordings from freesound.org, all with a Creative Commons licence. CC0 means free for anything. BY means you must name the author. NC means not for making money.",
        }
    }
    pub fn site(self, q: &str) -> String {
        match self { Source::MyInstants => format!("https://www.myinstants.com/en/search/?name={}", net::escape(q)), Source::Openverse => format!("https://freesound.org/search/?q={}", net::escape(q)) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub source: Source,
    pub id: String,
    pub title: String,
    pub audio: String,
    pub picture: Option<String>,
    pub color: [u8; 3],
    pub page: String,
    pub by: String,
    pub licence: String,
    pub seconds: Option<f32>,
}
/// An item used as a key for its picture.
#[derive(Clone, Debug)]
pub struct ItemKey(pub Item);
impl PartialEq for ItemKey { fn eq(&self, o: &Self) -> bool { self.0.id == o.0.id && self.0.source == o.0.source } }
impl Eq for ItemKey {}
impl std::hash::Hash for ItemKey { fn hash<H: std::hash::Hasher>(&self, h: &mut H) { self.0.id.hash(h); self.0.source.hash(h); } }
impl ItemKey { pub fn picture(&self) -> image::RgbaImage { picture(&self.0) } }

#[derive(Clone, Debug, Default)]
pub struct Page { pub items: Vec<Item>, pub more: bool, pub total: u64 }

fn base(var: &str, real: &str) -> String { std::env::var(var).unwrap_or_else(|_| real.into()) }

pub fn search(s: Source, q: &str, page: u32) -> Result<Page, String> {
    let q = q.trim();
    match s {
        Source::MyInstants => {
            let b = base("VOXSHIFT_MYINSTANTS", "https://www.myinstants.com");
            let name = if q.is_empty() { String::new() } else { format!("&name={}", net::escape(q)) };
            Ok(myinstants(&net::json(&format!("{b}/api/v1/instants/?format=json{name}&page={page}"))?, &b))
        }
        Source::Openverse => {
            let b = base("VOXSHIFT_OPENVERSE", "https://api.openverse.org");
            let q = if q.is_empty() { "funny" } else { q };
            Ok(openverse(&net::json(&format!("{b}/v1/audio/?q={}&source=freesound&length=shortest,short&extension=mp3,wav,flac,ogg&mature=false&page_size=20&page={page}", net::escape(q)))?, &b))
        }
    }
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str { v.get(k).and_then(Value::as_str).unwrap_or("") }
/// Only real web addresses. `base` allows the test server.
fn web(u: &str, base: &str) -> Option<String> {
    let u = if u.starts_with('/') && !u.starts_with("//") { format!("{base}{u}") } else { u.to_string() };
    (u.starts_with("https://") || u.starts_with(base)).then_some(u)
}
fn clean(t: &str) -> String {
    let t: String = t.replace("&amp;", "&").replace("&#39;", "'").replace("&quot;", "\"").chars().filter(|c| !c.is_control()).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(90).collect()
}
fn hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.is_ascii() { return None; }
    let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some([p(0)?, p(2)?, p(4)?])
}
/// The same title always gets the same colour.
fn color(t: &str) -> [u8; 3] {
    const C: [[u8; 3]; 8] = [[230, 57, 70], [247, 127, 0], [252, 191, 73], [42, 157, 90], [38, 140, 200], [110, 84, 214], [214, 72, 160], [60, 170, 170]];
    C[t.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % 8]
}

fn myinstants(v: &Value, base: &str) -> Page {
    let items = v.get("results").and_then(Value::as_array).into_iter().flatten().filter_map(|r| {
        let (title, slug) = (clean(text(r, "name")), text(r, "slug"));
        let audio = web(text(r, "sound"), base)?;
        if title.is_empty() || slug.is_empty() { return None; }
        Some(Item {
            source: Source::MyInstants, id: slug.into(), audio,
            picture: r.get("image").and_then(Value::as_str).filter(|s| !s.is_empty()).and_then(|u| web(u, base)),
            color: hex(text(r, "color")).unwrap_or_else(|| color(&title)),
            page: format!("https://www.myinstants.com/en/instant/{}/", net::escape(slug)),
            by: String::new(), licence: "Licence unknown".into(), seconds: None, title,
        })
    }).collect();
    Page { items, more: !text(v, "next").is_empty(), total: v.get("count").and_then(Value::as_u64).unwrap_or(0) }
}

fn openverse(v: &Value, base: &str) -> Page {
    let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
    let items = v.get("results").and_then(Value::as_array).into_iter().flatten().filter_map(|r| {
        let title = clean(text(r, "title"));
        if title.is_empty() { return None; }
        let l = text(r, "license");
        let licence = match l { "cc0" | "pdm" => "CC0".to_string(), "" => "Licence unknown".into(), l => format!("CC {} {}", l.to_uppercase(), text(r, "license_version")).trim().to_string() };
        Some(Item {
            source: Source::Openverse, id: text(r, "id").into(), audio: web(text(r, "url"), base)?,
            picture: web(text(r, "thumbnail"), base).filter(|u| !u.is_empty()), color: color(&title),
            page: web(text(r, "foreign_landing_url"), base).unwrap_or_default(),
            by: clean(text(r, "creator")), licence, seconds: r.get("duration").and_then(Value::as_f64).map(|d| d as f32 / 1000.0), title,
        })
    }).collect();
    Page { items, more: n("page") < n("page_count"), total: n("result_count") }
}

/// Downloads a sound. The bytes are checked before they are trusted.
pub fn fetch(i: &Item) -> Result<(Vec<u8>, &'static str), String> {
    let b = net::bytes(&i.audio, 40 << 20)?;
    let kind = match &b[..b.len().min(12)] {
        [b'R', b'I', b'F', b'F', ..] => "wav",
        [b'O', b'g', b'g', b'S', ..] => "ogg",
        [b'f', b'L', b'a', b'C', ..] => "flac",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "m4a",
        [b'I', b'D', b'3', ..] | [0xFF, 0xE0..=0xFF, ..] => "mp3",
        _ => return Err(format!("{} did not send a sound file.", net::host(&i.audio))),
    };
    Ok((b, kind))
}
/// The picture for a sound: its own, or a coloured button.
pub fn picture(i: &Item) -> image::RgbaImage {
    i.picture.as_deref().and_then(|u| net::bytes(u, 12 << 20).ok()).and_then(|b| crate::art::square(&b).ok()).unwrap_or_else(|| crate::art::button(i.color))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers_are_read_safely() {
        let j: Value = serde_json::from_str(r##"{"count": 25, "next": "https://x/?page=2", "results": [
            {"name": "Vine &amp; Boom", "slug": "vine-boom-1", "sound": "https://www.myinstants.com/media/sounds/vine-boom.mp3", "color": "FF0000", "image": null},
            {"name": "Path", "slug": "p", "sound": "/media/sounds/p.mp3", "color": "", "image": "/media/i.png"},
            {"name": "Bad", "slug": "b", "sound": "file:///c:/secret"}, {"name": "", "slug": "x", "sound": "https://a/b.mp3"}, "junk"]}"##).unwrap();
        let p = myinstants(&j, "https://www.myinstants.com");
        assert_eq!((p.items.len(), p.more, p.total), (2, true, 25));
        assert_eq!((p.items[0].title.as_str(), p.items[0].color), ("Vine & Boom", [255, 0, 0]));
        assert_eq!(p.items[1].picture.as_deref(), Some("https://www.myinstants.com/media/i.png"));
        let j: Value = serde_json::from_str(r#"{"result_count": 188, "page_count": 10, "page": 10, "results": [{"id": "a", "title": "Horn", "url": "https://cdn.freesound.org/a.mp3", "license": "by", "license_version": "4.0", "creator": "Bo", "duration": 2571, "thumbnail": null, "foreign_landing_url": "https://freesound.org/x"}]}"#).unwrap();
        let p = openverse(&j, "https://api.openverse.org");
        assert_eq!((p.items[0].licence.as_str(), p.items[0].seconds, p.more), ("CC BY 4.0", Some(2.571), false));
        assert_eq!(myinstants(&Value::Null, "x").items.len(), 0);
    }
}
