//! Takes Voxshift off a computer again. Only its own files go: settings and
//! downloaded voices. Projects always stay, wherever they are.

use crate::script::project::FILE;
use std::path::Path;

/// Everything Voxshift ever puts into its own folder.
const OWN: [&str; 7] = ["config.json", "config.json.tmp", "piper", "sapi4", "sapi4.zip", "sapi4.part", "update"];

fn has_project(p: &Path, deep: usize) -> bool {
    if p.join(FILE).is_file() { return true; }
    deep > 0 && std::fs::read_dir(p).is_ok_and(|l| l.flatten().any(|e| e.file_type().is_ok_and(|t| t.is_dir()) && has_project(&e.path(), deep - 1)))
}
fn clean(dir: &Path) -> Result<(), String> {
    for n in OWN {
        let p = dir.join(n);
        let Ok(m) = p.symlink_metadata() else { continue };
        let r = if !m.is_dir() { std::fs::remove_file(&p) } else if has_project(&p, 8) { continue } else { std::fs::remove_dir_all(&p) };
        r.map_err(|e| format!("Can't delete {}: {e}", p.display()))?;
    }
    // Only works when nothing of yours is left in it.
    let _ = std::fs::remove_dir(dir);
    Ok(())
}
/// Deletes settings and downloaded voices.
pub fn data() -> Result<(), String> { clean(&crate::config::dir()) }

/// Can this copy remove itself? One that was built by hand can't.
pub fn possible() -> bool {
    #[cfg(windows)]
    return std::env::current_exe().is_ok_and(|e| e.with_file_name("uninstall.exe").is_file());
    #[cfg(target_os = "macos")]
    return app().is_some();
    #[cfg(not(any(windows, target_os = "macos")))]
    return menu::appimage().is_some();
}

/// Removes the program too. The window has to close right after this.
pub fn all() -> Result<(), String> {
    #[cfg(windows)]
    {
        // It waits until Voxshift is closed, and then deletes the data as well. The question was already asked.
        let f = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("uninstall.exe");
        return std::process::Command::new(f).arg("/S").spawn().map(|_| ()).map_err(|e| format!("The uninstaller didn't start: {e}"));
    }
    #[cfg(target_os = "macos")]
    {
        let a = app().ok_or("This copy was not installed, so there is nothing to uninstall.")?;
        std::fs::remove_dir_all(&a).map_err(|e| format!("Can't delete {}: {e}. Drag it to the Trash yourself.", a.display()))?;
        return data();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let a = menu::appimage().ok_or("This copy was not installed, so there is nothing to uninstall.")?;
        std::fs::remove_file(&a).map_err(|e| format!("Can't delete {}: {e}", a.display()))?;
        for d in [false, true] { let _ = menu::set(d, false); }
        data()
    }
}

#[cfg(target_os = "macos")]
fn app() -> Option<std::path::PathBuf> {
    let e = std::env::current_exe().ok()?;
    e.ancestors().find(|p| p.extension().is_some_and(|x| x == "app") && p.join("Contents/MacOS/voxshift-app").is_file()).map(|p| p.to_path_buf())
}

/// The app menu and the desktop on Linux, where an AppImage is only a file.
#[cfg(not(any(windows, target_os = "macos")))]
pub mod menu {
    use std::path::PathBuf;
    pub fn appimage() -> Option<PathBuf> { std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) }
    fn data() -> Option<PathBuf> { std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share"))) }
    fn desktop() -> Option<PathBuf> {
        let o = std::process::Command::new("xdg-user-dir").arg("DESKTOP").output().ok().filter(|o| o.status.success()).map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
        let home = PathBuf::from(std::env::var_os("HOME")?);
        o.filter(|p| p.is_dir() && *p != home).or_else(|| Some(home.join("Desktop")).filter(|p| p.is_dir()))
    }
    fn file(on_desktop: bool) -> Option<PathBuf> { Some(if on_desktop { desktop()?.join("voxshift.desktop") } else { data()?.join("applications/voxshift.desktop") }) }
    pub fn is_on(on_desktop: bool) -> bool { file(on_desktop).is_some_and(|f| f.is_file()) }
    pub fn set(on_desktop: bool, on: bool) -> Result<(), String> {
        let f = file(on_desktop).ok_or("This PC has no desktop folder.")?;
        let icon = data().ok_or("Can't find your home folder.")?.join("icons/hicolor/256x256/apps/voxshift.png");
        let no = |e: std::io::Error| format!("Can't change {}: {e}", f.display());
        if !on {
            if f.is_file() { std::fs::remove_file(&f).map_err(no)?; }
            if !is_on(!on_desktop) { let _ = std::fs::remove_file(&icon); }
            return Ok(());
        }
        let app = appimage().ok_or("This only works with the AppImage from GitHub.")?;
        for d in [f.parent(), icon.parent()].into_iter().flatten() { std::fs::create_dir_all(d).map_err(no)?; }
        std::fs::write(&icon, include_bytes!("../assets/icon.png")).map_err(no)?;
        // Inside quotes these four need a backslash, and a percent sign is written twice.
        let mut path = String::new();
        for c in app.to_string_lossy().chars() { if matches!(c, '"' | '`' | '$' | '\\') { path.push('\\'); } if c == '%' { path.push('%'); } path.push(c); }
        let path = path.replace('\\', "\\\\");
        std::fs::write(&f, format!("[Desktop Entry]\nType=Application\nName=Voxshift\nComment=Voice changer and soundboard\nExec=\"{path}\" %f\nIcon={}\nCategories=AudioVideo;Audio;\nStartupWMClass=Voxshift\n", icon.display())).map_err(no)?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).map_err(no)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projects_always_stay() {
        let d = std::env::temp_dir().join(format!("vox-un-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |f: &str| { let p = d.join(f); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, "x").unwrap(); };
        for f in ["config.json", "piper/en/voice.onnx", "sapi4/sam.bin", "update/new.exe"] { put(f); }
        clean(&d).unwrap();
        assert!(!d.exists(), "nothing of Voxshift is left");
        // Someone made a project in here, and another one inside the voices folder.
        for f in ["config.json", "sapi4/sam.bin", "My project/default.project.json", "My project/audio/a.mp3", "piper/deep/er/default.project.json", "piper/deep/er/src/Main.luau", "notes.txt"] { put(f); }
        clean(&d).unwrap();
        for f in ["My project/default.project.json", "My project/audio/a.mp3", "piper/deep/er/src/Main.luau", "notes.txt"] { assert!(d.join(f).is_file(), "{f}"); }
        assert!(!d.join("config.json").exists() && !d.join("sapi4").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
