//! The `voxshift` command for PowerShell.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use voxshift::script::meta::{self, NewEntry};
use voxshift::script::project::{self, Part, Project, FILE};
use voxshift::script::vm::{Level, Program, Vm};
use voxshift::{media, shell_path, single};

const HELP: &str = "\
Voxshift: voice changer and soundboard, scripted in Luau

  voxshift init [folder]        Start a new project (default.project.json and src)
  voxshift open [folder]        Open the app with this project
  voxshift check [folder]       Look for mistakes in the scripts
  voxshift list [folder]        Show all voices and sounds
  voxshift import <files...>    Add voices (.luau) or sounds (.mp3, or .mp3 + .luau)
  voxshift render <voice> <in> <out.wav>
                                Run an audio file through a voice
  voxshift types [folder]       Refresh the autocomplete file for your editor
  voxshift docs                 Print the full list of Engine functions
  voxshift setup                Make `voxshift` work in every folder
  voxshift setup --undo         Remove it again
  voxshift version

The folder is the current one if you leave it out.";

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = match a.first().map(String::as_str) {
        None | Some("help" | "--help" | "-h" | "/?") => { println!("{HELP}"); Ok(()) }
        Some("version" | "--version" | "-V") => { println!("Voxshift {}", env!("CARGO_PKG_VERSION")); Ok(()) }
        Some("init") => init(&folder(a.get(1))),
        Some("open") => open(&folder(a.get(1))),
        Some("check") => check(&folder(a.get(1))),
        Some("list") => list(&folder(a.get(1))),
        Some("import") => import(&a[1..]),
        Some("render") => render(&a[1..]),
        Some("types") => types(&folder(a.get(1))),
        Some("docs") => { print!("{}", project::reference()); Ok(()) }
        // The Windows installer asks this. Ends with 0 when there is a virtual cable.
        Some("cable-found") => if voxshift::engine::io::cable_found() { Ok(()) } else { Err("no virtual cable".into()) },
        Some("uninstall-data") => uninstall_data(),
        Some("setup") => setup(a.get(1).is_some_and(|x| x == "--undo")),
        Some(x) => Err(format!("Unknown command \"{x}\". Run `voxshift help` to see all commands.")),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("Error: {e}"); ExitCode::FAILURE }
    }
}

fn folder(a: Option<&String>) -> PathBuf { a.map_or(PathBuf::from("."), PathBuf::from) }

fn init(d: &Path) -> Result<(), String> {
    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    for f in project::init(d, None)? { println!("  created {f}"); }
    println!("\nYour project is ready. Next:\n  voxshift open{}", if d == Path::new(".") { String::new() } else { format!(" \"{}\"", d.display()) });
    Ok(())
}

fn open(d: &Path) -> Result<(), String> {
    Project::open(d)?;
    if single::hand_over(Some(d)) { println!("Opened in the running Voxshift window."); return Ok(()); }
    let exe = shell_path::here().ok_or("can't find the Voxshift folder")?.join(if cfg!(windows) { "voxshift-app.exe" } else { "voxshift-app" });
    std::process::Command::new(&exe).arg(d).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map_err(|e| format!("Can't start {}: {e}", exe.display()))?;
    println!("Opening Voxshift...");
    Ok(())
}

fn load(d: &Path) -> Result<(Program, Vm), String> {
    let p = Program::load(&Project::open(d)?)?;
    let vm = Vm::new(&p, 480, Arc::new(|l| println!("{}{}", if l.level == Level::Info { "" } else { "Warning: " }, l.text)))?;
    Ok((p, vm))
}

/// Runs every script once with test audio, so mistakes show up here and not live.
fn check(d: &Path) -> Result<(), String> {
    use voxshift::dsp::Buf;
    let (p, vm) = load(d)?;
    let mut bad = 0;
    let speech = voxshift::tts::built_in("Testing.", "vox:mid", 1.0)?;
    for part in [Part::Voices, Part::Sounds] {
        let m = meta::read(p.text(part)).map_err(|e| format!("{}: {e}", part.name()))?;
        let lost: Vec<usize> = meta::hidden(&m.entries).iter().map(|e| e.line).collect();
        for e in &m.entries {
            let mut fail = |t: String| { bad += 1; println!("  {}:{} {}: {t}", part.name(), e.line, e.name()); };
            if lost.contains(&e.line) { fail(format!("{}[{}] is used again further down, so this one is never used", part.name(), e.key)); continue; }
            if part == Part::Voices {
                vm.set_selected(&[e.key.clone()]);
                for c in speech.ch[0].chunks_exact(480).take(60) {
                    if let Err(x) = vm.process(Buf::mono(c.to_vec()), Buf::silence(2, 480), Buf::silence(2, 480)) { fail(x); break; }
                }
                continue;
            }
            match e.tags.get("file") {
                None => fail("there is no @file line".into()),
                Some(f) => if let Err(x) = media::load(&p.project.dir.join(f)).and_then(|b| vm.prepare(&e.key, b)) { fail(x); },
            }
        }
        println!("{}: {} checked", part.name(), m.entries.len());
    }
    if bad > 0 { Err(format!("{bad} problem{} found.", if bad == 1 { "" } else { "s" })) } else { println!("No mistakes found."); Ok(()) }
}

fn list(d: &Path) -> Result<(), String> {
    let p = Project::open(d)?;
    for part in [Part::Voices, Part::Sounds] {
        println!("{}", part.name());
        for e in meta::read(&p.read(part)?)?.entries { println!("  {:>3}  {:<22} {}", e.key.to_string(), e.name(), e.tags.get("description").unwrap_or("")); }
        println!();
    }
    Ok(())
}

fn types(d: &Path) -> Result<(), String> {
    let p = Project::open(d)?;
    let f = p.dir.join("types").join("voxshift.d.luau");
    std::fs::create_dir_all(f.parent().unwrap()).and_then(|_| std::fs::write(&f, project::types())).map_err(|e| e.to_string())?;
    println!("Updated {}", f.display());
    Ok(())
}

fn import(files: &[String]) -> Result<(), String> {
    if files.is_empty() { return Err("Which files? For example: voxshift import robot.luau shrek.mp3".into()); }
    let p = Project::open(Path::new(".")).map_err(|_| format!("Run this inside a project folder (one with a {FILE})."))?;
    let paths: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
    let audio: Vec<&PathBuf> = paths.iter().filter(|p| media::is_audio(p)).collect();
    let stem = |p: &Path| p.file_stem().unwrap_or_default().to_ascii_lowercase();
    let (mut voices, mut sounds) = (vec![], vec![]);
    for f in &paths {
        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if media::is_audio(f) {
            let script = paths.iter().find(|l| !media::is_audio(l) && stem(l) == stem(f));
            sounds.push(voxshift::import::sound(&p, f, script.map(|p| p.as_path()))?);
        } else if f.extension().is_some_and(|e| e == "luau" || e == "lua") {
            // A script with the same name as an audio file belongs to that sound.
            if audio.iter().any(|a| stem(a) == stem(f)) { continue; }
            let t = std::fs::read_to_string(f).map_err(|e| format!("Can't read {name}: {e}"))?;
            voices.extend(meta::read_import(&t, &name).map_err(|e| format!("{name}: {e}"))?);
        } else {
            return Err(format!("{name} is not a .luau or audio file."));
        }
    }
    for (part, new) in [(Part::Voices, voices), (Part::Sounds, sounds)] {
        let new: Vec<NewEntry> = new;
        if new.is_empty() { continue; }
        let (t, keys) = voxshift::import::add(&p, part, &new)?;
        for e in t.entries.iter().filter(|e| keys.contains(&e.key)) { println!("Added {}[{}] {}", part.name(), e.key, e.name()); }
    }
    Ok(())
}

fn render(a: &[String]) -> Result<(), String> {
    use voxshift::dsp::Buf;
    let [voice, input, out] = a else { return Err("Use it like: voxshift render \"Robot\" in.mp3 out.wav".into()) };
    let (p, vm) = load(Path::new("."))?;
    let m = meta::read(p.text(Part::Voices))?;
    let e = m.entries.iter().find(|e| e.name().eq_ignore_ascii_case(voice) || e.key.to_string() == *voice).ok_or(format!("There is no voice called \"{voice}\"."))?;
    vm.set_selected(&[e.key.clone()]);
    let mut b = media::load(Path::new(input))?;
    b.to_mono();
    b.ch[0].extend(vec![0.0; 48_000]);
    let mut o = Buf::silence(2, 0);
    for c in b.ch[0].chunks_exact(480) {
        let (_, mut v) = vm.process(Buf::mono(c.to_vec()), Buf::silence(2, 480), Buf::silence(2, 480))?;
        v.to_stereo();
        for k in 0..2 { o.ch[k].extend_from_slice(&v.ch[k]); }
    }
    media::save_wav(Path::new(out), &o).map_err(|e| e.to_string())?;
    println!("Saved {out}");
    Ok(())
}

/// Used by the Windows uninstaller. Projects stay.
fn uninstall_data() -> Result<(), String> {
    let _ = shell_path::set(false);
    voxshift::uninstall::data()
}

fn setup(undo: bool) -> Result<(), String> {
    let d = shell_path::set(!undo)?;
    if undo { println!("Removed {} from your PATH.", d.display()); } else { println!("Added {} to your PATH.\nOpen a new PowerShell window, then `voxshift` works in every folder.\nIf you move the Voxshift folder later, run setup again.", d.display()); }
    Ok(())
}
