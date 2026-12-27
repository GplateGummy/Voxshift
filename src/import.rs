//! Adding voices and sounds to a project.

use crate::media;
use crate::script::meta::{self, Key, Module, NewEntry, Tags};
use crate::script::project::{Part, Project};
use std::path::Path;

/// Copies an audio file into the project and makes its entry. A script is
/// optional and must hold exactly one function.
pub fn sound(p: &Project, audio: &Path, script: Option<&Path>) -> Result<NewEntry, String> {
    let shown = audio.file_name().unwrap_or_default().to_string_lossy().into_owned();
    // Refuse broken files now, not when the pad is pressed.
    media::load(audio)?;
    let mut e = match script {
        Some(s) => {
            let n = s.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let t = std::fs::read_to_string(s).map_err(|e| format!("Can't read {n}: {e}"))?;
            crate::script::vm::check_syntax(&n, &t)?;
            let mut v = meta::read_import(&t, &shown).map_err(|e| format!("{n}: {e}"))?;
            if v.len() != 1 { return Err(format!("{n} has {} functions. A sound script must have exactly one.", v.len())); }
            v.remove(0)
        }
        None => {
            let mut t = Tags::default();
            t.set("name", &crate::art::title(audio).unwrap_or_else(|| title(audio)));
            NewEntry { tags: t, code: "function(File)\n\treturn File\nend".into() }
        }
    };
    let dir = p.audio_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Can't create the audio folder: {e}"))?;
    let (stem, ext) = (audio.file_stem().unwrap_or_default().to_string_lossy().into_owned(), audio.extension().unwrap_or_default().to_string_lossy().to_lowercase());
    let bytes = std::fs::read(audio).map_err(|e| format!("Can't read {shown}: {e}"))?;
    let mut n = 1;
    let file = loop {
        let f = if n == 1 { format!("{stem}.{ext}") } else { format!("{stem}-{n}.{ext}") };
        match std::fs::read(dir.join(&f)) {
            // Same file added again: use the copy that is already there.
            Ok(b) if b == bytes => break f,
            Ok(_) => n += 1,
            Err(_) => {
                std::fs::write(dir.join(&f), &bytes).map_err(|e| format!("Can't copy {shown}: {e}"))?;
                break f;
            }
        }
    };
    e.tags.set("file", &format!("{}/{file}", p.file.audio.trim_end_matches(['/', '\\'])));
    Ok(e)
}

/// "sad_violin-final.mp3" becomes "Sad violin final".
pub fn title(p: &Path) -> String {
    let s = p.file_stem().unwrap_or_default().to_string_lossy().replace(['_', '-'], " ");
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut c = s.chars();
    c.next().map_or("Untitled".into(), |f| f.to_uppercase().chain(c).collect())
}

/// Writes new entries into a module and returns it as it is now.
pub fn add(p: &Project, part: Part, new: &[NewEntry]) -> Result<(Module, Vec<Key>), String> {
    let (t, keys) = meta::add(&p.read(part)?, new).map_err(|e| format!("{}: {e}", part.name()))?;
    crate::script::vm::check_syntax(part.name(), &t)?;
    p.write(part, &t)?;
    Ok((meta::read(&t)?, keys))
}

/// A file name that every system accepts.
pub fn safe(n: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { ' ' }).collect();
    let s: String = s.split_whitespace().collect::<Vec<_>>().join("-").to_lowercase().chars().take(48).collect();
    if s.is_empty() { "sound".into() } else { s }
}

/// Saves a picture inside the project and returns its path for `@icon`.
pub fn save_icon(dir: &Path, audio: &str, name: &str, png: &[u8]) -> Result<String, String> {
    let rel = format!("{}/icons", audio.trim_end_matches(['/', '\\']));
    let to = dir.join(&rel);
    std::fs::create_dir_all(&to).map_err(|e| format!("Can't create the icons folder: {e}"))?;
    let base = safe(name);
    let file = (1..).map(|i| if i == 1 { format!("{base}.png") } else { format!("{base}-{i}.png") }).find(|f| std::fs::read(to.join(f)).map_or(true, |b| b == png)).unwrap();
    std::fs::write(to.join(&file), png).map_err(|e| format!("Can't save the picture: {e}"))?;
    Ok(format!("{rel}/{file}"))
}

/// Puts something that was said on the soundboard.
pub fn from_speech(p: &Project, text: &str, mp3: &[u8]) -> Result<NewEntry, String> { from_mp3(p, text, mp3, "chat-teardrop-text", "Speech") }
/// Puts something made in Voxshift on the soundboard, in a category.
pub fn from_mp3(p: &Project, text: &str, mp3: &[u8], icon: &str, category: &str) -> Result<NewEntry, String> {
    let mut name: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
    if text.trim().chars().count() > 40 { name = format!("{}...", name.trim_end()); }
    let tmp = std::env::temp_dir().join(format!("voxshift-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let f = tmp.join(format!("{}.mp3", safe(text)));
    std::fs::write(&f, mp3).map_err(|e| format!("Can't save the sound: {e}"))?;
    let r = sound(p, &f, None);
    let _ = std::fs::remove_file(&f);
    let mut e = r?;
    e.tags.set("name", &name);
    e.tags.set("icon", icon);
    e.tags.set("category", category);
    Ok(e)
}

/// Downloads a catalog sound, puts its picture inside the file and makes its entry.
pub fn from_catalog(p: &Project, i: &crate::catalog::Item) -> Result<NewEntry, String> {
    let (bytes, ext) = crate::catalog::fetch(i)?;
    let png = crate::art::png(&crate::catalog::picture(i));
    let tmp = std::env::temp_dir().join(format!("voxshift-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let f = tmp.join(format!("{}.{ext}", safe(&i.title)));
    std::fs::write(&f, &bytes).map_err(|e| format!("Can't save the sound: {e}"))?;
    let inside = crate::art::write(&f, &png, Some(&i.title)).is_ok();
    let r = sound(p, &f, None);
    let _ = std::fs::remove_file(&f);
    let mut e = r?;
    e.tags.set("name", &i.title);
    if !inside { e.tags.set("icon", &save_icon(&p.dir, &p.file.audio, &i.title, &png)?); }
    e.tags.set("source", &i.page);
    e.tags.set("author", &i.by);
    e.tags.set("license", &i.licence);
    Ok(e)
}
