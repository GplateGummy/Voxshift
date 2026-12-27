//! Looks for a newer Voxshift on GitHub and installs it. Every finished build of
//! the repo is a release there, so a change in the repo becomes an update here.

use crate::net;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

pub const REPO: &str = "GplateGummy/Voxshift";
/// GitHub numbers each build. Built at home, it is the number in Cargo.toml.
pub fn current() -> &'static str { option_env!("VOXSHIFT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")) }

const FILE: &str = if cfg!(windows) { "Voxshift-Setup.exe" } else if cfg!(target_os = "macos") { "Voxshift-macOS.tar.gz" } else { "Voxshift-Linux.AppImage" };

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// What is new, as plain text.
    pub notes: String,
    pub page: String,
    pub size: u64,
    url: String,
    sha256: String,
}

fn number(v: &str) -> Option<[u32; 3]> {
    let mut i = v.trim().trim_start_matches('v').split('.').map(|x| x.parse::<u32>().ok());
    let n = [i.next()??, i.next().unwrap_or(Some(0))?, i.next().unwrap_or(Some(0))?];
    i.next().is_none().then_some(n)
}
fn newer(new: &str, old: &str) -> bool { matches!((number(new), number(old)), (Some(a), Some(b)) if a > b) }

fn read(v: &serde_json::Value) -> Option<Release> {
    let s = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let f = v["assets"].as_array()?.iter().find(|a| a["name"] == FILE)?;
    let ok = |u: &str| u.starts_with(&format!("https://github.com/{REPO}/")) || (cfg!(debug_assertions) && u.starts_with("http://127.0.0.1"));
    Some(Release {
        version: s(v, "tag_name").trim_start_matches('v').to_string(), notes: s(v, "body").replace('\r', "").trim().to_string(), page: s(v, "html_url"),
        size: f["size"].as_u64()?, url: Some(s(f, "browser_download_url")).filter(|u| ok(u))?,
        // GitHub works this out itself when the file is uploaded.
        sha256: s(f, "digest").strip_prefix("sha256:")?.to_ascii_lowercase(),
    })
}

/// The newest release, if it is newer than this program.
pub fn check() -> Result<Option<Release>, String> {
    let url = std::env::var("VOXSHIFT_UPDATES").ok().filter(|_| cfg!(debug_assertions)).unwrap_or(format!("https://api.github.com/repos/{REPO}/releases/latest"));
    let v = match net::json(&url) {
        // Nothing was released yet.
        Err(e) if e.contains("doesn't have this") => return Ok(None),
        v => v?,
    };
    let tag = v["tag_name"].as_str().unwrap_or("");
    if !newer(tag, current()) { return Ok(None); }
    // The release is there before all of its files are. That is not an update yet.
    Ok(read(&v))
}

/// Downloads the new version and makes sure it arrived unchanged.
pub fn download(r: &Release, stop: &AtomicBool, seen: impl FnMut(u64)) -> Result<PathBuf, String> {
    let dir = crate::config::dir().join("update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Can't save the update: {e}"))?;
    let to = dir.join(FILE);
    net::file(&r.url, &to, stop, seen)?;
    let b = std::fs::read(&to).map_err(|e| format!("Can't read the update: {e}"))?;
    let sum: String = ring::digest::digest(&ring::digest::SHA256, &b).as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if sum != r.sha256 { let _ = std::fs::remove_file(&to); return Err("The update arrived damaged, so it was not installed. Try again.".into()); }
    Ok(to)
}

/// Starts the installation. Voxshift has to close right after this; the new
/// version opens by itself.
pub fn install(f: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    install_from(f, &exe)
}

#[cfg(windows)]
fn install_from(f: &Path, exe: &Path) -> Result<(), String> {
    let mut c = Command::new(f);
    // Installed before: no questions, same folder. Otherwise the installer asks.
    if exe.with_file_name("uninstall.exe").is_file() { c.args(["/S", "/UPDATE"]); }
    c.spawn().map(|_| ()).map_err(|e| format!("The installer didn't start: {e}"))
}

/// Waits until this program is closed, then runs a command.
#[cfg(unix)]
fn after_me(run: &str, arg: &Path) -> Result<(), String> {
    let wait = format!("while kill -0 {} 2>/dev/null; do sleep 0.2; done; {run}", std::process::id());
    let n = std::process::Stdio::null;
    Command::new("/bin/sh").args(["-c", &wait]).arg(arg).stdin(n()).stdout(n()).stderr(n()).spawn().map(|_| ()).map_err(|e| format!("Can't restart Voxshift: {e}"))
}

#[cfg(target_os = "macos")]
fn install_from(f: &Path, exe: &Path) -> Result<(), String> {
    let app = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).ok_or("This copy was built by hand, so it can't update itself. Get the new version from GitHub.")?;
    if app.to_string_lossy().contains("/AppTranslocation/") { return Err("Move Voxshift into your Applications folder first, open it from there, and update again.".into()); }
    let dir = app.parent().ok_or("Can't find the folder of Voxshift.")?;
    swap_folder(f, app, dir)?;
    after_me("open \"$0\"", app)
}

/// Unpacks next to the old one and trades places, so there is always a whole app.
#[cfg(unix)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn swap_folder(f: &Path, app: &Path, dir: &Path) -> Result<(), String> {
    let no = |e: std::io::Error| format!("Can't replace Voxshift in {}: {e}", dir.display());
    let tmp = dir.join(format!(".voxshift-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir(&tmp).map_err(no)?;
    let run = || -> Result<(), String> {
        let ok = Command::new("tar").arg("-xzf").arg(f).arg("-C").arg(&tmp).status().is_ok_and(|s| s.success());
        let new = tmp.join("Voxshift.app");
        if !ok || !new.join("Contents/MacOS/voxshift-app").is_file() { return Err("The update could not be unpacked.".into()); }
        let old = tmp.join("old.app");
        std::fs::rename(app, &old).map_err(no)?;
        std::fs::rename(&new, app).map_err(|e| { let _ = std::fs::rename(&old, app); no(e) })
    };
    let r = run();
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

#[cfg(all(unix, not(target_os = "macos")))]
fn install_from(f: &Path, _exe: &Path) -> Result<(), String> {
    let app = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()).ok_or("This copy was built by hand, so it can't update itself. Get the new version from GitHub.")?;
    swap_file(f, &app)?;
    after_me("exec \"$0\"", &app)
}
#[cfg(unix)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn swap_file(f: &Path, app: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let no = |e: std::io::Error| format!("Can't replace {}: {e}", app.display());
    let new = app.with_extension("new");
    std::fs::copy(f, &new).map_err(no)?;
    std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).map_err(no)?;
    std::fs::rename(&new, app).map_err(no)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_and_releases() {
        assert!(newer("v0.6.12", "0.6.3") && newer("0.7.0", "0.6.99") && newer("1", "0.9.9"));
        assert!(!newer("v0.6.3", "0.6.3") && !newer("0.6.2", "0.6.3") && !newer("nightly", "0.6.3") && !newer("", "0.6.3") && !newer("0.6.3.1", "0.6.3"));
        let mut v = serde_json::json!({ "tag_name": "v9.0.1", "body": "New things\r\n", "html_url": "https://github.com/x", "assets": [{ "name": FILE, "size": 5, "digest": "sha256:AB", "browser_download_url": format!("https://github.com/{REPO}/releases/download/v9.0.1/{FILE}") }] });
        let r = read(&v).unwrap();
        assert_eq!((r.version.as_str(), r.notes.as_str(), r.size, r.sha256.as_str()), ("9.0.1", "New things", 5, "ab"));
        // Files from anywhere else, or without a checksum, are never installed.
        v["assets"][0]["browser_download_url"] = "https://github.com/someone/else/x.exe".into();
        assert_eq!(read(&v), None);
        v["assets"][0]["name"] = "other.zip".into();
        assert_eq!(read(&v), None);
    }
    #[cfg(unix)]
    #[test]
    fn apps_are_swapped_whole() {
        let d = std::env::temp_dir().join(format!("vox-up-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let make = |root: &Path, t: &str| { let m = root.join("Voxshift.app/Contents/MacOS"); std::fs::create_dir_all(&m).unwrap(); std::fs::write(m.join("voxshift-app"), t).unwrap(); };
        make(&d.join("Applications"), "old");
        make(&d.join("new"), "new");
        assert!(Command::new("tar").arg("-czf").arg(d.join("u.tar.gz")).arg("-C").arg(d.join("new")).arg("Voxshift.app").status().unwrap().success());
        let (apps, app) = (d.join("Applications"), d.join("Applications/Voxshift.app"));
        let now = || std::fs::read_to_string(app.join("Contents/MacOS/voxshift-app")).unwrap();
        std::fs::write(d.join("bad.tar.gz"), "junk").unwrap();
        assert!(swap_folder(&d.join("bad.tar.gz"), &app, &apps).is_err());
        assert_eq!(now(), "old");
        swap_folder(&d.join("u.tar.gz"), &app, &apps).unwrap();
        assert_eq!((now().as_str(), std::fs::read_dir(&apps).unwrap().count()), ("new", 1));
        let one = d.join("Voxshift.AppImage");
        std::fs::write(&one, "old").unwrap();
        swap_file(&d.join("bad.tar.gz"), &one).unwrap();
        assert_eq!(std::fs::read_to_string(&one).unwrap(), "junk");
        let _ = std::fs::remove_dir_all(&d);
    }
}
