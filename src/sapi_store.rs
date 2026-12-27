//! The recorded voices of Microsoft SAPI4 on this PC. They belong to Microsoft,
//! so Voxshift doesn't contain them. They are downloaded when you ask for them,
//! or read from a zip file you already have: %APPDATA%\Voxshift\sapi4 on Windows.

use crate::net;
use crate::piper_store::{Job, Store};
use crate::sapi::{self, Engine, Info};
use parking_lot::Mutex;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

pub const SITE: &str = "https://github.com/phyce/OpenSAPI4";
const SHA256: &str = "8d9295c79fc3fcf9b1e1957f298af664b57a1b7de2ed0756188c711061e1cf31";
pub const BYTES: u64 = 7_548_844;
/// The name of the download in `Store::jobs`.
pub const JOB: &str = "sapi4";
fn url() -> String { std::env::var("VOXSHIFT_SAPI").unwrap_or_else(|_| format!("{SITE}/releases/download/v0.1.0/opensapi4-voices-v0.1.0.zip")) }

pub fn dir() -> PathBuf { crate::config::dir().join("sapi4") }

/// The voices on this PC. Empty when they weren't downloaded.
pub fn installed() -> Vec<Info> { sapi::voices(&dir()).unwrap_or_default() }

static LOADED: Mutex<Option<Arc<Engine>>> = Mutex::new(None);
/// The engine is loaded once and then kept.
pub fn engine() -> Result<Arc<Engine>, String> {
    let mut l = LOADED.lock();
    if let Some(e) = &*l { return Ok(e.clone()); }
    if !dir().join("manifest.json").is_file() { return Err("The SAPI4 voices aren't on this PC any more. Get them again, or pick another voice.".into()); }
    let e = Arc::new(Engine::load(&dir())?);
    *l = Some(e.clone());
    Ok(e)
}

pub fn remove() -> Result<(), String> {
    *LOADED.lock() = None;
    std::fs::remove_dir_all(dir()).map_err(|e| format!("Can't delete the voices: {e}"))
}

/// Downloads the voices. Progress and news go through the same store as Piper.
pub fn download(s: &Arc<Store>, wake: Arc<dyn Fn() + Send + Sync>) {
    let job = Arc::new(Job { total: BYTES, done: AtomicU64::new(0), stop: AtomicBool::new(false) });
    {
        let mut j = s.jobs.lock();
        if j.contains_key(JOB) { return; }
        j.insert(JOB.into(), job.clone());
    }
    let s = s.clone();
    std::thread::spawn(move || {
        let run = || -> Result<(), String> {
            let zip = crate::config::dir().join("sapi4.zip");
            std::fs::create_dir_all(crate::config::dir()).map_err(|e| e.to_string())?;
            let mut step = 0;
            net::file(&url(), &zip, &job.stop, |n| { job.done.fetch_add(n, Relaxed); step += n; if step > 200_000 { step = 0; wake(); } })?;
            let b = std::fs::read(&zip).map_err(|e| e.to_string());
            let _ = std::fs::remove_file(&zip);
            let b = b?;
            if sha256(&b) != SHA256 { return Err("The download was damaged. Try again.".into()); }
            install(&b, &dir())
        };
        let r = run();
        s.jobs.lock().remove(JOB);
        match r {
            Ok(()) => s.news.lock().push(("The SAPI4 voices are ready to use".into(), false)),
            Err(e) if e == "stopped" => {}
            Err(e) => s.news.lock().push((format!("SAPI4 voices: {e}"), true)),
        }
        s.changed.fetch_add(1, Relaxed);
        wake();
    });
}

/// Takes the voices from a zip file on this PC.
pub fn add_zip(zip: &Path) -> Result<(), String> { install(&std::fs::read(zip).map_err(|e| format!("Can't read the file: {e}"))?, &dir()) }

/// Unpacks the voices to the side, checks every file, tries them, and then puts them in place.
pub fn install(zip: &[u8], to: &Path) -> Result<(), String> {
    let files = unzip(zip)?;
    let manifest = files.iter().find(|f| f.0.ends_with("microsoft/manifest.json")).ok_or("There are no SAPI4 voices in this file. It should be opensapi4-voices.zip.")?;
    let base = manifest.0.strip_suffix("manifest.json").unwrap_or("").to_string();
    let sums: serde_json::Value = serde_json::from_slice(&manifest.1).map_err(|_| "The list of files in it is damaged.")?;
    let side = to.with_extension("adding");
    let _ = std::fs::remove_dir_all(&side);
    let put = || -> Result<(), String> {
        let io = |e: std::io::Error| format!("Can't save the voices: {e}");
        let mut wanted = sums["files"].as_object().cloned().unwrap_or_default();
        for (name, data) in &files {
            let Some(n) = name.strip_prefix(&base) else { continue };
            if n != "manifest.json" { match wanted.remove(n) { Some(s) if s.as_str() == Some(&sha256(data)) => {} Some(_) => return Err(format!("{n} is damaged. Get the file again.")), None => continue } }
            if !Path::new(n).components().all(|c| matches!(c, Component::Normal(_))) { return Err("This file isn't safe to unpack.".into()); }
            let p = side.join(n);
            std::fs::create_dir_all(p.parent().unwrap_or(&side)).map_err(io)?;
            std::fs::write(p, data).map_err(io)?;
        }
        if !wanted.is_empty() { return Err("Some files are missing. Get the file again.".into()); }
        let e = Engine::load(&side)?;
        for v in e.voices() { e.speak(&v.name, "a", &Default::default())?; }
        drop(e);
        *LOADED.lock() = None;
        if to.exists() { std::fs::remove_dir_all(to).map_err(io)?; }
        std::fs::rename(&side, to).map_err(io)
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(put)).unwrap_or_else(|_| Err("These voices don't work.".into()));
    let _ = std::fs::remove_dir_all(&side);
    r
}

fn sha256(b: &[u8]) -> String { ring::digest::digest(&ring::digest::SHA256, b).as_ref().iter().map(|b| format!("{b:02x}")).collect() }

/// The files inside a zip.
fn unzip(z: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    const LIMIT: u64 = 64 << 20;
    let read = || -> Option<Vec<(String, Vec<u8>)>> {
        let u16 = |p: usize| Some(u16::from_le_bytes(z.get(p..p + 2)?.try_into().ok()?) as usize);
        let u32 = |p: usize| Some(u32::from_le_bytes(z.get(p..p + 4)?.try_into().ok()?) as usize);
        // The list of files is at the end.
        let end = (0..=z.len().checked_sub(22)?).rev().take(66_000).find(|p| z[*p..].starts_with(b"PK\x05\x06"))?;
        let mut p = u32(end + 16)?;
        let mut out = vec![];
        for _ in 0..u16(end + 10)? {
            if !z.get(p..)?.starts_with(b"PK\x01\x02") { return None; }
            let (method, packed, size, name, extra, note, at) = (u16(p + 10)?, u32(p + 20)?, u32(p + 24)?, u16(p + 28)?, u16(p + 30)?, u16(p + 32)?, u32(p + 42)?);
            let n = String::from_utf8_lossy(z.get(p + 46..p + 46 + name)?).replace('\\', "/");
            p += 46 + name + extra + note;
            if n.ends_with('/') || !n.contains("microsoft/") { continue; }
            let start = at + 30 + u16(at + 26)? + u16(at + 28)?;
            let raw = z.get(start..start + packed)?;
            let mut data = vec![];
            match method { 0 => data.extend(raw), 8 => { flate2::read::DeflateDecoder::new(raw).take(LIMIT).read_to_end(&mut data).ok()?; } _ => return None }
            if data.len() != size { return None; }
            out.push((n, data));
        }
        Some(out)
    };
    read().ok_or_else(|| "This isn't a zip file Voxshift can read, or it is damaged.".into())
}
