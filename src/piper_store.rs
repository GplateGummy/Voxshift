//! Piper voices on this PC. They live in one shared folder, so every project
//! can use them: %APPDATA%\Voxshift\piper on Windows.

use crate::net;
use crate::tts::piper::{self, VoiceCfg};
use parking_lot::Mutex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

pub const SITE: &str = "https://huggingface.co/rhasspy/piper-voices";
fn base() -> String { std::env::var("VOXSHIFT_PIPER").unwrap_or_else(|_| format!("{SITE}/resolve/main")) }

pub fn dir() -> PathBuf { crate::config::dir().join("piper") }

/// A voice that is on this PC.
#[derive(Clone, Debug)]
pub struct Local { pub id: String, pub path: PathBuf, pub cfg: VoiceCfg, pub bytes: u64 }

/// "en_US-lessac-medium" becomes ("Lessac", "medium").
pub fn nice(id: &str) -> (String, String) {
    let mut p = id.rsplitn(2, '-');
    let q = p.next().unwrap_or("").to_string();
    let known = ["x_low", "low", "medium", "high"].contains(&q.as_str());
    let rest = if known { p.next().unwrap_or(id) } else { id };
    let n = rest.split_once('-').map_or(rest, |x| if known || x.0.contains('_') { x.1 } else { rest }).replace(['_', '-'], " ");
    let mut c = n.chars();
    (c.next().map_or(n.clone(), |f| f.to_uppercase().chain(c).collect()), if known { q } else { String::new() })
}

pub fn installed() -> Vec<Local> {
    let mut v: Vec<Local> = std::fs::read_dir(dir()).into_iter().flatten().flatten().filter_map(|e| {
        let p = e.path();
        if p.extension()? != "onnx" { return None; }
        Some(Local { id: p.file_stem()?.to_string_lossy().into_owned(), cfg: VoiceCfg::load(&p).ok()?, bytes: e.metadata().ok()?.len(), path: p })
    }).collect();
    v.sort_by_key(|l| l.id.to_lowercase());
    v
}
pub fn path_of(id: &str) -> PathBuf { dir().join(format!("{id}.onnx")) }

/// Copies a voice from anywhere on the PC into Voxshift's own Piper folder.
pub fn add_local(onnx: &Path) -> Result<String, String> { add_to(onnx, &dir()) }
/// Copies several voices. Each one works or fails on its own; the name is for messages.
pub fn add_many(files: &[PathBuf]) -> Vec<(String, Result<String, String>)> {
    files.iter().map(|f| (f.file_name().unwrap_or_default().to_string_lossy().into_owned(), add_local(f))).collect()
}

fn same(a: &Path, b: &Path) -> bool {
    let len = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    len(a).is_some() && len(a) == len(b) && std::fs::read(a).ok() == std::fs::read(b).ok()
}
/// A file name without its endings and without what browsers add, such as " (1)".
fn bare(name: &str) -> &str {
    let mut s = name.trim();
    loop {
        let t = s.strip_suffix(".json").or_else(|| s.strip_suffix(".onnx")).or_else(|| {
            let (a, n) = s.strip_suffix(')')?.rsplit_once('(')?;
            (!n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).then_some(a)
        });
        match t { Some(t) if !t.trim().is_empty() => s = t.trim(), _ => return s }
    }
}
/// The official id inside a file name: "en_en_GB_semaine_medium_en_GB-semaine-medium"
/// and "en_GB-semaine-medium (1)" are both "en_GB-semaine-medium".
fn official(name: &str) -> Option<&str> {
    let s = bare(name);
    let (rest, quality) = s.rsplit_once('-')?;
    if !matches!(quality, "x_low" | "low" | "medium" | "high") { return None; }
    let (lang, voice) = rest.rsplit_once('-')?;
    if voice.is_empty() || !voice.chars().all(|c| c.is_alphanumeric() || c == '_') { return None; }
    let (before, region) = lang.rsplit_once('_')?;
    if region.len() != 2 || !region.chars().all(|c| c.is_ascii_uppercase()) { return None; }
    let code = before.rsplit('_').next()?;
    if !(2..=3).contains(&code.len()) || !code.chars().all(|c| c.is_ascii_lowercase()) { return None; }
    s.get(s.len() - (code.len() + 1 + region.len() + 1 + voice.len() + 1 + quality.len())..)
}
/// What a voice will be called in Voxshift.
fn id_of(onnx: &Path) -> String {
    let n = onnx.file_name().unwrap_or_default().to_string_lossy().into_owned();
    official(&n).unwrap_or_else(|| bare(&n)).to_string()
}
/// The settings file of a voice, also if the browser gave it another name.
fn settings_of(onnx: &Path) -> Option<PathBuf> {
    let exact = piper::json_of(onnx);
    if exact.is_file() { return Some(exact); }
    let all: Vec<PathBuf> = std::fs::read_dir(onnx.parent()?).ok()?.flatten().map(|e| e.path()).collect();
    let with = |x: &str| all.iter().filter(|p| p.extension().is_some_and(|e| e == x)).cloned().collect::<Vec<_>>();
    let id = id_of(onnx);
    let json = with("json");
    // A folder with just one voice and one settings file leaves no doubt either.
    json.iter().find(|p| id_of(p) == id).cloned().or_else(|| (json.len() == 1 && with("onnx").len() == 1).then(|| json[0].clone()))
}

pub fn add_to(onnx: &Path, dir: &Path) -> Result<String, String> {
    if !onnx.is_file() { return Err("The file is missing.".into()); }
    let base = id_of(onnx);
    let Some(json) = settings_of(onnx) else { return Err(format!("Its settings file is missing. Put {base}.onnx.json in the same folder. You find it on the page where you got the voice.")) };
    let io = |e: std::io::Error| format!("Can't copy the voice: {e}");
    std::fs::create_dir_all(dir).map_err(io)?;
    // Two different voices may have the same file name. Neither may replace the other.
    let mut id = base.clone();
    for n in 2.. {
        let to = dir.join(format!("{id}.onnx"));
        if to == onnx || (same(onnx, &to) && piper::json_of(&to).is_file()) { return Ok(id); }
        if !to.exists() { break; }
        id = format!("{base}_{n}");
    }
    // Copied to a side folder and tried there first, so a broken voice never shows up.
    let side = dir.join("adding");
    let _ = std::fs::remove_dir_all(&side);
    let put = || -> Result<(), String> {
        std::fs::create_dir_all(&side).map_err(io)?;
        let new = side.join(format!("{id}.onnx"));
        std::fs::copy(&json, piper::json_of(&new)).map_err(io)?;
        std::fs::copy(onnx, &new).map_err(io)?;
        piper::Voice::load(&new)?.speak("a", &Default::default())?;
        let to = dir.join(format!("{id}.onnx"));
        std::fs::rename(piper::json_of(&new), piper::json_of(&to)).map_err(io)?;
        std::fs::rename(&new, &to).map_err(io)
    };
    let r = put();
    let _ = std::fs::remove_dir_all(&side);
    r.map(|_| id)
}
pub fn remove(id: &str) -> Result<(), String> {
    piper::forget();
    let p = path_of(id);
    std::fs::remove_file(&p).map_err(|e| format!("Can't delete the voice: {e}"))?;
    let _ = std::fs::remove_file(piper::json_of(&p));
    Ok(())
}

/// A voice that can be downloaded.
#[derive(Clone, Debug)]
pub struct Remote {
    pub id: String,
    pub name: String,
    pub quality: String,
    pub code: String,
    pub language: String,
    pub country: String,
    pub speakers: u32,
    pub bytes: u64,
    /// (path on the site, size, md5)
    files: Vec<(String, u64, String)>,
}
impl Remote {
    /// A short recording that the voice's makers put next to it.
    fn sample(&self) -> Option<String> {
        let f = self.files.iter().find(|f| f.0.ends_with(".onnx"))?;
        Some(format!("{}/{}/samples/speaker_0.mp3", base(), f.0.rsplit_once('/')?.0))
    }
}

pub fn read_list(v: &Value) -> Vec<Remote> {
    let mut out: Vec<Remote> = v.as_object().into_iter().flatten().filter_map(|(id, r)| {
        let safe = |s: &str| !s.contains("..") && !s.starts_with('/') && !s.contains(['\\', ':', '?', '#']);
        if !safe(id) || id.contains('/') { return None; }
        let l = r.get("language")?;
        let t = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let files: Vec<(String, u64, String)> = r.get("files")?.as_object()?.iter().filter(|(p, _)| safe(p) && (p.ends_with(".onnx") || p.ends_with(".onnx.json"))).map(|(p, f)| (p.clone(), f.get("size_bytes").and_then(Value::as_u64).unwrap_or(0), t(f, "md5_digest"))).collect();
        if files.len() != 2 { return None; }
        let (english, native) = (t(l, "name_english"), t(l, "name_native"));
        Some(Remote {
            name: nice(id).0, quality: t(r, "quality"), code: t(l, "code"), country: t(l, "country_english"),
            language: if native.is_empty() || native == english { english } else { format!("{english} ({native})") },
            speakers: r.get("num_speakers").and_then(Value::as_u64).unwrap_or(1) as u32, bytes: files.iter().map(|f| f.1).sum(), id: id.clone(), files,
        })
    }).collect();
    let rank = |q: &str| ["high", "medium", "low", "x_low"].iter().position(|x| *x == q).unwrap_or(4);
    // English first, as most people look for it, then by name.
    out.sort_by(|a, b| (!a.code.starts_with("en_"), &a.language, &a.country, &a.name, rank(&a.quality)).cmp(&(!b.code.starts_with("en_"), &b.language, &b.country, &b.name, rank(&b.quality))));
    out
}

/// Progress of one download.
pub struct Job { pub total: u64, pub done: AtomicU64, pub stop: AtomicBool }
#[derive(Default)]
pub struct Store {
    pub list: Mutex<Option<Result<Arc<Vec<Remote>>, String>>>,
    pub loading: AtomicBool,
    pub jobs: Mutex<BTreeMap<String, Arc<Job>>>,
    /// Finished work: (text, went wrong).
    pub news: Mutex<Vec<(String, bool)>>,
    pub changed: AtomicU64,
    /// The sample being fetched.
    pub sampling: Mutex<Option<String>>,
}
type Wake = Arc<dyn Fn() + Send + Sync>;

impl Store {
    /// Loads the list of voices, from disk first if it is less than a week old.
    pub fn browse(self: &Arc<Self>, again: bool, wake: Wake) {
        if self.loading.swap(true, Relaxed) { return; }
        let s = self.clone();
        std::thread::spawn(move || {
            let kept = dir().join("voices.json");
            let fresh = std::fs::metadata(&kept).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < 7 * 86_400);
            let disk = || std::fs::read(&kept).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).map(|v| read_list(&v)).filter(|l| !l.is_empty());
            let get = || -> Result<Vec<Remote>, String> {
                let v = net::json(&format!("{}/voices.json", base()))?;
                let l = read_list(&v);
                if l.is_empty() { return Err("The voice list is empty. The site may have changed.".into()); }
                let _ = std::fs::create_dir_all(dir());
                let _ = std::fs::write(&kept, v.to_string());
                Ok(l)
            };
            let r = match if fresh && !again { disk() } else { None } { Some(l) => Ok(l), None => get().or_else(|e| disk().ok_or(e)) };
            *s.list.lock() = Some(r.map(Arc::new));
            s.loading.store(false, Relaxed);
            wake();
        });
    }

    pub fn download(self: &Arc<Self>, r: &Remote, wake: Wake) {
        let job = Arc::new(Job { total: r.bytes.max(1), done: AtomicU64::new(0), stop: AtomicBool::new(false) });
        {
            let mut j = self.jobs.lock();
            if j.contains_key(&r.id) { return; }
            j.insert(r.id.clone(), job.clone());
        }
        let (s, r) = (self.clone(), r.clone());
        std::thread::spawn(move || {
            let run = || -> Result<(), String> {
                std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
                let mut made = vec![];
                // The small settings file goes last, so a half voice never shows up as installed.
                let mut f = r.files.clone();
                f.sort_by_key(|f| std::cmp::Reverse(f.1));
                for (p, _, md5) in &f {
                    let to = dir().join(p.rsplit('/').next().unwrap_or(p));
                    let w = wake.clone();
                    let mut step = 0;
                    let ok = net::file(&format!("{}/{p}", base()), &to, &job.stop, |n| { job.done.fetch_add(n, Relaxed); step += n; if step > 400_000 { step = 0; w(); } }).and_then(|_| check(&to, md5));
                    made.push(to);
                    if let Err(e) = ok { made.iter().for_each(|m| { let _ = std::fs::remove_file(m); }); return Err(e); }
                }
                Ok(())
            };
            let res = run();
            s.jobs.lock().remove(&r.id);
            match res {
                Ok(()) => s.news.lock().push((format!("{} is ready to use", r.name), false)),
                Err(e) if e == "stopped" => {}
                Err(e) => s.news.lock().push((format!("{}: {e}", r.name), true)),
            }
            s.changed.fetch_add(1, Relaxed);
            wake();
        });
    }

    /// Plays the recording that comes with a voice, before downloading it.
    pub fn sample(self: &Arc<Self>, r: &Remote, play: impl FnOnce(crate::dsp::Buf) + Send + 'static, wake: Wake) {
        let Some(u) = r.sample() else { return };
        *self.sampling.lock() = Some(r.id.clone());
        let s = self.clone();
        std::thread::spawn(move || {
            match net::bytes(&u, 8 << 20).and_then(|b| crate::media::decode(b, Some("mp3"))) { Ok(b) => play(b), Err(e) => s.news.lock().push((format!("No sample for this voice: {e}"), true)) }
            *s.sampling.lock() = None;
            wake();
        });
    }
}

fn check(p: &Path, want: &str) -> Result<(), String> {
    use md5::{Digest, Md5};
    if want.len() != 32 { return Ok(()); }
    let mut h = Md5::new();
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    std::io::copy(&mut f, &mut h).map_err(|e| e.to_string())?;
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got.eq_ignore_ascii_case(want) { Ok(()) } else { Err("The download was damaged. Try again.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_list() {
        assert_eq!(nice("en_US-lessac-medium"), ("Lessac".into(), "medium".into()));
        assert_eq!(nice("en_GB-southern_english_female-low"), ("Southern english female".into(), "low".into()));
        for n in ["en_GB-semaine-medium.onnx", "en_GB-semaine-medium.onnx.json", "en_GB-semaine-medium (1).onnx", "en_GB-semaine-medium.onnx (2).json", "en_en_GB_semaine_medium_en_GB-semaine-medium.onnx.json"] { assert_eq!(id_of(Path::new(n)), "en_GB-semaine-medium"); }
        assert_eq!(nice("en_GB-semaine-medium"), ("Semaine".into(), "medium".into()));
        assert_eq!(id_of(Path::new("en_US-hfc_female-x_low.onnx")), "en_US-hfc_female-x_low");
        assert_eq!(id_of(Path::new("My voice (new).onnx")), "My voice (new)");
        assert_eq!(nice("my-own-voice"), ("My own voice".into(), "".into()));
        let v: Value = serde_json::from_str(r#"{"de_DE-thorsten-high": {"quality": "high", "num_speakers": 1, "language": {"code": "de_DE", "name_native": "Deutsch", "name_english": "German", "country_english": "Germany"},
            "files": {"de/de_DE/thorsten/high/de_DE-thorsten-high.onnx": {"size_bytes": 100, "md5_digest": "x"}, "de/de_DE/thorsten/high/de_DE-thorsten-high.onnx.json": {"size_bytes": 5, "md5_digest": "y"}, "de/de_DE/thorsten/high/MODEL_CARD": {"size_bytes": 1}}},
            "en_US-amy-low": {"quality": "low", "language": {"code": "en_US", "name_native": "English", "name_english": "English", "country_english": "United States"}, "files": {"a/en_US-amy-low.onnx": {}, "a/en_US-amy-low.onnx.json": {}}},
            "evil": {"language": {}, "files": {"../../x.onnx": {}, "../../x.onnx.json": {}}}}"#).unwrap();
        let l = read_list(&v);
        assert_eq!(l.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["en_US-amy-low", "de_DE-thorsten-high"]);
        assert_eq!((l[1].language.as_str(), l[1].bytes), ("German (Deutsch)", 105));
        assert!(l[1].sample().unwrap().ends_with("/de/de_DE/thorsten/high/samples/speaker_0.mp3"));
    }
}
