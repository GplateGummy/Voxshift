//! The project folder and its `default.project.json`.

use crate::dsp::registry::{ParamKind, EFFECTS};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

pub const FILE: &str = "default.project.json";
pub const MAIN: &str = include_str!("../../templates/Main.luau");
pub const VOICES: &str = include_str!("../../templates/Voices.luau");
pub const SOUNDS: &str = include_str!("../../templates/Sounds.luau");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part { Main, Voices, Sounds }
impl Part {
    pub const ALL: [Part; 3] = [Part::Main, Part::Voices, Part::Sounds];
    /// The name used in `require("path", "Name")`.
    pub fn name(self) -> &'static str {
        match self { Part::Main => "Main", Part::Voices => "Voices", Part::Sounds => "Sounds" }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectFile {
    pub name: String,
    pub main: String,
    pub voices: String,
    pub sounds: String,
    #[serde(default = "audio_dir")]
    pub audio: String,
    /// Sound groups and their categories, in the order they are shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
}
/// A board of its own on the Soundboard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group { pub name: String, #[serde(default, skip_serializing_if = "Vec::is_empty")] pub categories: Vec<String> }
fn audio_dir() -> String { "audio".into() }

#[derive(Clone, Debug)]
pub struct Project {
    pub dir: PathBuf,
    pub file: ProjectFile,
}

/// Removes `.` and `..` without needing the file to exist.
pub fn tidy(p: &Path) -> PathBuf {
    let mut o = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => { if !o.pop() { o.push(".."); } }
            c => o.push(c),
        }
    }
    o
}

impl Project {
    /// `at` may be the folder or the project file itself.
    pub fn open(at: &Path) -> Result<Project, String> {
        let dir = if at.is_file() { at.parent().unwrap_or(Path::new(".")).to_path_buf() } else { at.to_path_buf() };
        let f = dir.join(FILE);
        if !f.is_file() {
            return Err(format!("There is no {FILE} in {}. Run `voxshift init` in that folder, or press \"New project\".", dir.display()));
        }
        let t = std::fs::read_to_string(&f).map_err(|e| format!("Can't read {FILE}: {e}"))?;
        let file: ProjectFile = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| format!("{FILE} has a mistake: {e}"))?;
        let p = Project { dir, file };
        for part in Part::ALL {
            let f = p.path(part);
            if !f.is_file() {
                return Err(format!("{FILE} says {} is at \"{}\", but there is no file there.", part.name(), p.relative(part)));
            }
        }
        Ok(p)
    }
    pub fn relative(&self, part: Part) -> &str {
        match part { Part::Main => &self.file.main, Part::Voices => &self.file.voices, Part::Sounds => &self.file.sounds }
    }
    pub fn path(&self, part: Part) -> PathBuf { tidy(&self.dir.join(self.relative(part))) }
    pub fn audio_dir(&self) -> PathBuf { tidy(&self.dir.join(&self.file.audio)) }
    pub fn read(&self, part: Part) -> Result<String, String> {
        let p = self.path(part);
        std::fs::read_to_string(&p).map(|s| s.trim_start_matches('\u{feff}').to_string()).map_err(|e| format!("Can't read {}: {e}", p.display()))
    }
    /// Saves the sound groups and leaves the rest of the project file as it is.
    pub fn save_groups(&self, groups: &[Group]) -> Result<(), String> {
        let f = self.dir.join(FILE);
        let t = std::fs::read_to_string(&f).map_err(|e| format!("Can't read {FILE}: {e}"))?;
        let mut v: serde_json::Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| format!("{FILE} has a mistake: {e}"))?;
        v["groups"] = serde_json::json!(groups);
        std::fs::write(&f, serde_json::to_string_pretty(&v).unwrap() + "\n").map_err(|e| format!("Can't save {FILE}: {e}"))
    }
    /// Writes through a temporary file, so a crash can't leave half a script.
    pub fn write(&self, part: Part, text: &str) -> Result<(), String> {
        let p = self.path(part);
        let tmp = p.with_extension("luau.tmp");
        let mut r = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &p));
        // On Windows an editor or a virus scanner may hold the file for a moment.
        for _ in 0..8 {
            if r.is_ok() { break; }
            std::thread::sleep(std::time::Duration::from_millis(15));
            r = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &p));
        }
        r.map_err(|e| format!("Can't save {}: {e}", p.display()))
    }
}

/// Creates a new project. Existing files are never replaced.
pub fn init(dir: &Path, name: Option<&str>) -> Result<Vec<String>, String> {
    if dir.join(FILE).exists() {
        return Err(format!("{} already has a {FILE}. Nothing was changed.", dir.display()));
    }
    let name = name.map(String::from).unwrap_or_else(|| {
        std::fs::canonicalize(dir).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or("My Voxshift project".into())
    });
    let file = ProjectFile { name, main: "src/Main.luau".into(), voices: "src/Voices.luau".into(), sounds: "src/Sounds.luau".into(), audio: audio_dir(), groups: vec![] };
    let mut made = vec![];
    let mut put = |rel: &str, data: &[u8]| -> Result<(), String> {
        let p = dir.join(rel);
        if p.exists() { return Ok(()); }
        if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| format!("Can't create {}: {e}", d.display()))?; }
        std::fs::write(&p, data).map_err(|e| format!("Can't write {}: {e}", p.display()))?;
        made.push(rel.to_string());
        Ok(())
    };
    put("src/Main.luau", MAIN.as_bytes())?;
    put("src/Voices.luau", VOICES.as_bytes())?;
    put("src/Sounds.luau", SOUNDS.as_bytes())?;
    for (n, b) in crate::starter::SOUNDS { put(&format!("audio/{n}"), b)?; }
    put("audio/CREDITS.md", crate::starter::CREDITS.as_bytes())?;
    put("types/voxshift.d.luau", types().as_bytes())?;
    put(".vscode/settings.json", b"{\n\t\"luau-lsp.platform.type\": \"standard\",\n\t\"luau-lsp.types.definitionFiles\": { \"@voxshift\": \"types/voxshift.d.luau\" }\n}\n")?;
    // The project file goes last: if anything above failed, the folder isn't a project yet.
    put(FILE, (serde_json::to_string_pretty(&file).unwrap() + "\n").as_bytes())?;
    Ok(made)
}

/// Functions that are not simple effects: (name, arguments, returns, group, help).
#[rustfmt::skip]
pub static EXTRA: &[(&str, &str, &str, &str, &str)] = &[
    ("Mix", "...: Audio?", "Audio", "Combine", "Adds sounds together. `nil` is skipped."),
    ("Blend", "A: Audio, B: Audio, Amount: number", "Audio", "Combine", "0 = only A, 1 = only B."),
    ("Subtract", "A: Audio, B: Audio", "Audio", "Combine", "A without B."),
    ("Multiply", "A: Audio, B: Audio", "Audio", "Combine", "One sound shapes the other."),
    ("Duck", "Audio: Audio, Key: Audio, Amount: number?", "Audio", "Combine", "Turns `Audio` down while `Key` is loud."),
    ("Tone", "Like: Audio, Options: { Frequency: number?, Wave: string?, Level: number? }", "Audio", "Make sound", "A steady tone, as long as `Like`."),
    ("Noise", "Like: Audio, Options: { Color: string?, Level: number? }", "Audio", "Make sound", "Noise, as long as `Like`."),
    ("Silence", "Like: Audio", "Audio", "Make sound", "Nothing, as long as `Like`."),
    ("Level", "Audio: Audio", "number", "Measure", "Loudness from 0 to 1."),
    ("Loudness", "Audio: Audio", "number", "Measure", "Loudness in dB."),
    ("IsSpeaking", "Audio: Audio, Threshold: number?", "boolean", "Measure", "True while there is sound above the threshold (dB)."),
    ("PitchOf", "Audio: Audio", "number?", "Measure", "Pitch in Hz, or nil for silence and noise."),
    ("Spectrum", "Audio: Audio, Bands: number?", "{ number }", "Measure", "Loudness of each frequency band, low to high."),
    ("Length", "Audio: Audio", "number", "Measure", "Length in seconds."),
    ("Extract", "Audio: Audio", "AudioInfo", "Your own effects", "Unpacks audio into tables of numbers you can change."),
    ("Rebuild", "Info: AudioInfo", "Audio", "Your own effects", "The opposite of Extract."),
    ("Memory", "Audio: Audio", "{ [any]: any }", "Your own effects", "A table that is remembered between blocks. Use it for filters you write yourself."),
    ("Time", "", "number", "Your own effects", "Seconds since Voxshift started."),
    ("NoteToHz", "Note: string", "number", "Your own effects", "\"A4\" gives 440."),
    ("Speed", "File: AudioFile, Factor: number", "AudioFile", "Sounds only", "2 = twice as fast and higher, like a record."),
    ("Stretch", "File: AudioFile, Factor: number", "AudioFile", "Sounds only", "2 = twice as long, same pitch."),
    ("Reverse", "File: AudioFile", "AudioFile", "Sounds only", "Plays backwards."),
    ("Trim", "File: AudioFile, Start: number, End: number?", "AudioFile", "Sounds only", "Keeps only this part, in seconds."),
    ("TrimSilence", "File: AudioFile, Threshold: number?", "AudioFile", "Sounds only", "Cuts silence off both ends."),
    ("FadeIn", "File: AudioFile, Seconds: number", "AudioFile", "Sounds only", "Starts quiet."),
    ("FadeOut", "File: AudioFile, Seconds: number", "AudioFile", "Sounds only", "Ends quiet."),
    ("Normalize", "File: AudioFile, PeakDb: number?", "AudioFile", "Sounds only", "Makes it as loud as possible without clipping."),
    ("Pad", "File: AudioFile, Before: number, After: number?", "AudioFile", "Sounds only", "Adds silence, in seconds."),
    ("Repeat", "File: AudioFile, Times: number", "AudioFile", "Sounds only", "Plays it several times in a row."),
    ("Join", "A: AudioFile, B: AudioFile", "AudioFile", "Sounds only", "Plays B after A."),
    ("Overlay", "A: AudioFile, B: AudioFile, At: number?", "AudioFile", "Sounds only", "Plays B on top of A, starting at a second."),
];

/// Types of the helper libraries in std.luau.
pub static LIBRARIES: &[(&str, &str)] = &[
    ("Signal", "SampleRate: number\nDb: (Db: number) -> number\nToDb: (Gain: number) -> number\nLerp: (A: number, B: number, T: number) -> number\nMap: (X: number, InLow: number, InHigh: number, OutLow: number, OutHigh: number) -> number\nSmoothstep: (T: number) -> number\nClip: (X: number, Level: number?) -> number\nSoftClip: (X: number) -> number\nFold: (X: number, Level: number?) -> number\nSeconds: (Seconds: number) -> number\nMs: (Ms: number) -> number"),
    ("Osc", "new: (Shape: (\"Sine\" | \"Triangle\" | \"Saw\" | \"Square\")?) -> { Next: (any, Hz: number) -> number }"),
    ("Filter", "new: (Type: string, Hz: number, Q: number?, GainDb: number?) -> { Next: (any, X: number) -> number, Set: (any, Type: string, Hz: number, Q: number?, GainDb: number?) -> () }"),
    ("Envelope", "new: (AttackMs: number?, ReleaseMs: number?) -> { Value: number, Next: (any, X: number) -> number }"),
    ("Smooth", "new: (Ms: number?, Start: number?) -> { Value: number, Next: (any, Target: number) -> number }"),
    ("Ring", "new: (Samples: number) -> { Push: (any, X: number) -> (), Read: (any, Delay: number) -> number }"),
    ("Random", "new: (Seed: number?) -> { Number: (any, Min: number?, Max: number?) -> number, Integer: (any, Min: number, Max: number) -> number, Noise: (any) -> number, Chance: (any, Of: number) -> boolean, Pick: (any, List: { any }) -> any }"),
    ("Music", "Scales: { [string]: { number } }\nChords: { [string]: { number } }\nHz: (Note: string | number) -> number\nNote: (Hz: number) -> string\nNumber: (Note: string) -> number\nRatio: (Semitones: number) -> number\nSemitones: (Ratio: number) -> number\nChord: (Root: string, Type: string?) -> { number }\nSnap: (Hz: number, Key: string?, Scale: string?) -> number\nBeats: (Bpm: number, Count: number?) -> number"),
    ("Tables", "Copy: (T: any) -> any\nDeepCopy: (T: any) -> any\nMap: (T: any, F: (any, any) -> any) -> any\nFilter: (T: { any }, F: (any) -> boolean) -> { any }\nReduce: (T: { any }, F: (any, any) -> any, Start: any) -> any\nKeys: (T: any) -> { any }\nValues: (T: any) -> { any }\nCount: (T: any) -> number\nMerge: (A: any, B: any) -> any\nReverse: (T: { any }) -> { any }\nSlice: (T: { any }, From: number, To: number?) -> { any }\nShuffle: (T: { any }) -> { any }\nPick: (T: { any }) -> any\nContains: (T: any, X: any) -> boolean\nRange: (From: number, To: number, Step: number?) -> { number }\nSum: (T: { number }) -> number\nAverage: (T: { number }) -> number"),
    ("Strings", "Trim: (S: string) -> string\nStartsWith: (S: string, With: string) -> boolean\nEndsWith: (S: string, With: string) -> boolean\nContains: (S: string, What: string) -> boolean\nTitle: (S: string) -> string"),
    ("Timer", "new: (Seconds: number) -> { Ready: (any) -> boolean }"),
    ("Json", "Encode: (Value: any, Pretty: boolean?) -> string\nDecode: (Text: string) -> any"),
];

/// `Engine.Bitcrush(Audio, { Bits = 8, Rate = 11025, Mix = 1 })`
pub fn example(name: &str) -> String {
    if let Some(e) = EFFECTS.iter().find(|e| e.name == name) {
        if e.params.is_empty() { return format!("Engine.{name}(Audio)"); }
        let p: Vec<String> = e.params.iter().map(|p| match p.kind {
            ParamKind::Num { default, .. } => format!("{} = {}", p.name, default),
            ParamKind::Bool(b) => format!("{} = {b}", p.name),
            ParamKind::Choice(l, i) => format!("{} = \"{}\"", p.name, l[i]),
        }).collect();
        return format!("Engine.{name}(Audio, {{ {} }})", p.join(", "));
    }
    let args = EXTRA.iter().find(|e| e.0 == name).map_or("", |e| e.1);
    let names: Vec<&str> = args.split(", ").filter(|a| !a.is_empty()).map(|a| a.split(':').next().unwrap().trim()).filter(|a| !a.contains(['{', '}'])).collect();
    format!("Engine.{name}({})", names.join(", "))
}

/// Type file for editors such as VS Code with luau-lsp.
pub fn types() -> String {
    let mut s = String::from("-- Made by Voxshift. Gives your editor autocomplete for Engine and Service.\n\nexport type AudioInfo = {\n\tSamples: { number },\n\tRight: { number }?,\n\tSampleRate: number,\n\tLength: number,\n\tIsFile: boolean,\n}\n\ndeclare class StreamData\nend\n\ndeclare class AudioFile\nend\n\nexport type Audio = StreamData | AudioFile\n\ndeclare Engine: {\n\t-- Numbers of the voices switched on in the app, first to last.\n\tSelectedVoices: { number | string },\n\tSettings: { HearMyself: boolean, MicOn: boolean },\n\tSampleRate: number,\n\tBlockSize: number,\n");
    for e in EFFECTS {
        let p: Vec<String> = e.params.iter().map(|p| format!("{}: {}?", p.name, match p.kind {
            ParamKind::Num { .. } => "number".into(),
            ParamKind::Bool(_) => "boolean".to_string(),
            ParamKind::Choice(l, _) => format!("({})", l.iter().map(|x| format!("\"{x}\"")).collect::<Vec<_>>().join(" | ")),
        })).collect();
        s += &format!("\t-- {}\n", e.doc);
        s += &if p.is_empty() { format!("\t{}: <T>(Audio: T) -> T,\n", e.name) } else { format!("\t{}: <T>(Audio: T, Options: ({{ {} }} | number)?, ...any) -> T,\n", e.name, p.join(", ")) };
    }
    for (n, a, r, _, d) in EXTRA {
        s += &format!("\t-- {d}\n\t{n}: ({}) -> {r},\n", a.replace("...: Audio?", "...Audio?"));
    }
    s += "}\n\n";
    for (n, body) in LIBRARIES { s += &format!("declare {n}: {{\n{}\n}}\n\n", body.lines().map(|l| format!("\t{},", l.trim())).collect::<Vec<_>>().join("\n")); }
    s += "declare Service: {\n\tInput: { Read: (any) -> StreamData },\n\tSounds: { Read: (any) -> StreamData },\n\tTTS: { Read: (any) -> StreamData },\n\tApplyVoices: <T>(any, Audio: T, Voices: { number | string }) -> T,\n\tOutput: {\n\t\tWrite: (any, Audio: StreamData) -> (),\n\t\tHeadphones: { Write: (any, Audio: StreamData) -> () },\n\t\tVirtualMic: { Write: (any, Audio: StreamData) -> () },\n\t},\n}\n";
    s
}

/// Every Engine function as a Markdown page.
pub fn reference() -> String {
    let mut s = String::from("# Every Engine function\n\nMade by `voxshift docs`. Settings can be given by name, `{ Bits = 6 }`, or in order, `6, 9000`. Leave any of them out to use the default.\n");
    let mut groups: Vec<&str> = vec![];
    EFFECTS.iter().map(|e| e.group).chain(EXTRA.iter().map(|e| e.3)).for_each(|g| if !groups.contains(&g) { groups.push(g) });
    for g in groups {
        s += &format!("\n## {g}\n");
        for e in EFFECTS.iter().filter(|e| e.group == g) {
            s += &format!("\n### {}\n\n{}\n\n```luau\n{}\n```\n", e.name, e.doc, example(e.name));
            if e.params.is_empty() { continue; }
            s += "\n| Setting | Default | Range | |\n|---|---|---|---|\n";
            for p in e.params {
                let (d, r) = match p.kind {
                    ParamKind::Num { default, min, max } => (default.to_string(), format!("{min} to {max}")),
                    ParamKind::Bool(b) => (b.to_string(), "true or false".into()),
                    ParamKind::Choice(l, i) => (format!("\"{}\"", l[i]), l.join(", ")),
                };
                s += &format!("| {} | {d} | {r} | {} |\n", p.name, p.doc);
            }
        }
        for (n, a, r, _, d) in EXTRA.iter().filter(|e| e.3 == g) {
            s += &format!("\n### {n}\n\n{d}\n\n```luau\nEngine.{n}({a}) -> {r}\n```\n");
        }
    }
    s
}

/// `Engine.Pitch(Stream, { Semitones = 0 })` with any expression as the audio.
pub fn call(name: &str, arg: &str) -> String {
    let e = example(name);
    let open = e.find('(').map_or(e.len(), |i| i + 1);
    let inner = &e[open..e.len().saturating_sub(1)];
    if inner.is_empty() { return e; }
    if inner == "..." { return format!("Engine.{name}({arg}, Other)"); }
    match inner.split_once(", ") { Some((_, rest)) => format!("{}{arg}, {rest})", &e[..open]), None => format!("{}{arg})", &e[..open]) }
}

/// Puts an effect into code. A selected variable or expression becomes the
/// effect's audio; without a selection a new line is added. Positions count
/// characters. Returns the new text and what should be selected afterwards.
pub fn insert_effect(text: &str, sel: (usize, usize), name: &str, var: &str) -> (String, (usize, usize)) {
    let c: Vec<char> = text.chars().collect();
    let (a, b) = (sel.0.min(sel.1).min(c.len()), sel.0.max(sel.1).min(c.len()));
    let s: String = c[a..b].iter().collect();
    let put = |a: usize, b: usize, new: String, pick: (usize, usize)| {
        let mut o: String = c[..a].iter().collect();
        o += &new;
        o.extend(&c[b..]);
        (o, pick)
    };
    let n = |s: &str| s.chars().count();
    let t = s.trim();
    if !t.is_empty() && !t.contains('\n') {
        let lead = n(&s[..s.len() - s.trim_start().len()]);
        // In `return X`, `A = X` and `local A = X` only X goes inside.
        let head = if let Some(r) = t.strip_prefix("return ") { n(t) - n(r.trim_start()) } else {
            let at = t.char_indices().find(|(i, ch)| *ch == '=' && !t[i + 1..].starts_with('=') && !t[..*i].ends_with(['=', '~', '<', '>']) && !t[..*i].contains(['(', '{']));
            at.map_or(0, |(i, _)| { let r = t[i + 1..].trim_start(); n(t) - n(r) })
        };
        let x: String = t.chars().skip(head).collect();
        if !x.trim().is_empty() {
            let from = a + lead + head;
            let new = call(name, x.trim_end());
            let end = from + n(&new);
            return put(from, from + n(x.trim_end()), new, (from, end));
        }
    }
    // No single expression: add a line of its own after the current one.
    let line_a = (0..b).rev().find(|i| c[*i] == '\n').map_or(0, |i| i + 1);
    let line_b = (b..c.len()).find(|i| c[*i] == '\n').unwrap_or(c.len());
    let line: String = c[line_a..line_b].iter().collect();
    let pad: String = line.chars().take_while(|c| c.is_whitespace()).collect();
    // The variable being worked on, if the line assigns one.
    let word = line.trim().trim_start_matches("local ").split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("").to_string();
    let v = if line.contains('=') && !word.is_empty() && !line.trim_start().starts_with("--") { word } else { var.to_string() };
    let new = format!("{v} = {}", call(name, &v));
    let skip = n(&v) + 3;
    if line.trim().is_empty() { return put(line_a, line_b, format!("{pad}{new}"), (line_a + n(&pad) + skip, line_a + n(&pad) + n(&new))); }
    if line.trim_start().starts_with("return") || line.trim_start().starts_with("end") {
        let pad = if line.trim_start().starts_with("end") { format!("{pad}\t") } else { pad };
        return put(line_a, line_a, format!("{pad}{new}\n"), (line_a + n(&pad) + skip, line_a + n(&pad) + n(&new)));
    }
    let pad = if line.trim_end().ends_with(')') && line.contains("function") { format!("{pad}\t") } else { pad };
    put(line_b, line_b, format!("\n{pad}{new}"), (line_b + 1 + n(&pad) + skip, line_b + 1 + n(&pad) + n(&new)))
}

/// What `voxshift init` used to write.
const OLD_VOICES: &[&str] = &[include_str!("../../templates/v1/Voices.luau")];
const OLD_SOUNDS: &[&str] = &[include_str!("../../templates/v1/Sounds.luau"), include_str!("../../templates/v2/Sounds.luau")];
const OLD_MAIN: &[&str] = &[include_str!("../../templates/v1/Main.luau"), include_str!("../../templates/v2/Main.luau"), include_str!("../../templates/v3/Main.luau")];
fn plain(s: &str) -> String { s.replace('\r', "") }

/// Swaps built-in things from an older Voxshift for the current ones. Anything
/// the user changed is left alone. Returns the new text and how much changed.
fn renew(part: Part, text: &str) -> Result<Option<(String, usize)>, String> {
    match part {
        Part::Main => Ok(None),
        Part::Voices => renew_voices(text),
        Part::Sounds => swap_all(text, OLD_SOUNDS, SOUNDS),
    }
}

/// Built-in voices keep their number, name and hotkey but get new code.
fn renew_voices(text: &str) -> Result<Option<(String, usize)>, String> {
    use super::meta;
    let (old, new) = (OLD_VOICES[0], VOICES);
    let (old_m, new_m, mine) = (meta::read(old)?, meta::read(new)?, meta::read(text)?);
    let mut out = text.to_string();
    let mut n = 0;
    for e in &mine.entries {
        let Some(o) = old_m.entries.iter().find(|o| o.key == e.key) else { continue };
        let Some(x) = new_m.entries.iter().find(|n| n.key == e.key) else { continue };
        let (was, now, is) = (meta::copy_of(old, &o.key)?, meta::copy_of(new, &x.key)?, meta::copy_of(text, &e.key)?);
        if plain(&was.code) != plain(&is.code) || was.code == now.code { continue; }
        out = meta::replace(&out, &e.key, &now.code, |t| for k in ["name", "description", "category", "icon"] {
            // Names the user picked stay.
            if e.tags.get(k) == o.tags.get(k) { t.set(k, x.tags.get(k).unwrap_or("")); }
        })?;
        n += 1;
    }
    let has = |n: &str| mine.entries.iter().any(|e| e.name() == n);
    // Only offer new ones to projects that still have the old set.
    if n > 0 {
        let fresh: Vec<_> = new_m.entries.iter().filter(|n| !old_m.entries.iter().any(|o| o.key == n.key) && !has(&n.name())).map(|n| { let mut c = meta::copy_of(new, &n.key)?; c.tags.set("hotkey", ""); Ok(c) }).collect::<Result<_, String>>()?;
        n += fresh.len();
        if !fresh.is_empty() { out = meta::add(&out, &fresh)?.0; }
    }
    Ok((n > 0).then_some((out, n)))
}

/// Takes out untouched old entries and puts the current ones in.
fn swap_all(text: &str, olds: &[&str], new: &str) -> Result<Option<(String, usize)>, String> {
    use super::meta;
    let mine = meta::read(text)?;
    let mut gone = vec![];
    for e in &mine.entries {
        for old in olds {
            let m = meta::read(old)?;
            let Some(o) = m.entries.iter().find(|o| o.key == e.key) else { continue };
            // A key, a loop or any other setting means the user made it their own.
            if o.tags == e.tags && plain(&meta::copy_of(old, &o.key)?.code) == plain(&meta::copy_of(text, &e.key)?.code) { gone.push(e.key.clone()); break; }
        }
    }
    if gone.is_empty() { return Ok(None); }
    let n = meta::read(new)?;
    if gone.len() == mine.entries.len() { return Ok(Some((new.to_string(), n.entries.len()))); }
    let mut out = text.to_string();
    for k in &gone { out = meta::remove(&out, k)?; }
    let add: Vec<_> = n.entries.iter().map(|e| meta::copy_of(new, &e.key)).collect::<Result<_, _>>()?;
    Ok(Some((meta::add(&out, &add)?.0, add.len())))
}

/// Speech effects are built into the app since 0.4. This takes their script out
/// of an older project and keeps it as a backup.
pub fn drop_speech(dir: &Path) -> Result<bool, String> {
    let f = dir.join(FILE);
    let t = std::fs::read_to_string(&f).map_err(|e| e.to_string())?;
    let mut v: serde_json::Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let Some(old) = v.as_object_mut().and_then(|o| o.remove("tts")) else { return Ok(false) };
    let p = Project::open(dir)?;
    let main = p.read(Part::Main)?;
    let new = main_without_speech(&main);
    if new != main { std::fs::write(p.path(Part::Main).with_extension("backup.luau"), &main).map_err(|e| e.to_string())?; p.write(Part::Main, &new)?; }
    std::fs::write(&f, serde_json::to_string_pretty(&v).unwrap() + "\n").map_err(|e| format!("Can't save {FILE}: {e}"))?;
    if let Some(s) = old.as_str().map(|s| tidy(&dir.join(s))).filter(|s| s.is_file() && s.starts_with(tidy(dir))) { let _ = std::fs::rename(&s, s.with_extension("backup.luau")); }
    Ok(true)
}
fn main_without_speech(text: &str) -> String {
    let t = plain(text);
    if OLD_MAIN.iter().any(|o| plain(o) == t) { return MAIN.into(); }
    let mut out = t.clone();
    for old in OLD_MAIN {
        let old = plain(old);
        // From the comment above OnSpeak to its end.
        if let Some(i) = old.find("function Main.OnSpeak") {
            let a = old[..i].rfind("\n\n").map_or(i, |x| x + 1);
            let b = i + old[i..].find("\nend\n").map_or(0, |x| x + 5);
            out = out.replace(&old[a..b], "");
        }
    }
    let line = out.lines().find(|l| l.starts_with("local TTS = require(")).map(|l| format!("{l}\n"));
    match line { Some(l) if !out.replace(&l, "").contains("TTS[") && !out.replace(&l, "").contains("TTS,") => out.replace(&l, ""), _ => out }
}

/// True if this project still has built-in things from an older Voxshift.
pub fn can_renew(texts: &[String; 3]) -> bool { [Part::Voices, Part::Sounds].iter().any(|p| renew(*p, &texts[*p as usize]).ok().flatten().is_some()) }
/// Updates the built-ins and keeps a copy of each old file next to it.
pub fn renew_all(p: &Project) -> Result<usize, String> {
    let mut sum = 0;
    for part in Part::ALL {
        let t = p.read(part)?;
        let Some((new, n)) = renew(part, &t)? else { continue };
        super::vm::check_syntax(part.name(), &new)?;
        if part == Part::Sounds {
            let d = p.audio_dir();
            std::fs::create_dir_all(&d).map_err(|e| format!("Can't create the audio folder: {e}"))?;
            for (f, b) in crate::starter::SOUNDS.iter().map(|x| (x.0, x.1)).chain([("CREDITS.md", crate::starter::CREDITS.as_bytes())]) {
                if !d.join(f).exists() { std::fs::write(d.join(f), b).map_err(|e| format!("Can't write {f}: {e}"))?; }
            }
        }
        std::fs::write(p.path(part).with_extension("backup.luau"), &t).map_err(|e| format!("Can't write a backup: {e}"))?;
        // The built-in paths start with "audio/". This project may use another folder.
        let new = if part == Part::Sounds && p.file.audio.trim_end_matches('/') != "audio" { crate::starter::SOUNDS.iter().fold(new, |s, (f, _)| s.replace(&format!("@file audio/{f}"), &format!("@file {}/{f}", p.file.audio.trim_end_matches('/')))) } else { new };
        p.write(part, &new)?;
        if part != Part::Main { sum += n; }
    }
    let _ = std::fs::create_dir_all(p.dir.join("types"));
    let _ = std::fs::write(p.dir.join("types/voxshift.d.luau"), types());
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn effects_wrap_what_is_selected() {
        let go = |t: &str, name: &str| {
            let a = t.chars().position(|c| c == '«').unwrap();
            let t = t.replace('«', "");
            let b = t.chars().position(|c| c == '»').unwrap();
            let t = t.replace('»', "");
            let (o, s) = insert_effect(&t, (a, b), name, "Stream");
            (o.clone(), o.chars().skip(s.0).take(s.1 - s.0).collect::<String>())
        };
        assert_eq!(go("\treturn «Stream»\n", "Robot"), ("\treturn Engine.Robot(Stream, { Pitch = 110, Mix = 1 })\n".into(), "Engine.Robot(Stream, { Pitch = 110, Mix = 1 })".into()));
        // The result stays selected, so the next effect wraps the first one.
        assert_eq!(go("return «Engine.Mono(Stream)»", "Whisper").0, "return Engine.Whisper(Engine.Mono(Stream), { Amount = 1 })");
        assert_eq!(go("«Stream = Engine.Mono(Stream)»", "Invert").0, "Stream = Engine.Invert(Engine.Mono(Stream))");
        assert_eq!(go("«return Stream»", "Invert").0, "return Engine.Invert(Stream)");
        assert_eq!(go("local X = «Voice»", "Length").0, "local X = Engine.Length(Voice)");
        assert_eq!(go("« Stream »", "Mix").0, " Engine.Mix(Stream, Other) ");
        assert_eq!(go("Äö «Stream» ü", "Invert").0, "Äö Engine.Invert(Stream) ü");
        // Nothing selected: a new line.
        assert_eq!(go("V[1] = function(Stream)\n\tVoice = Engine.Mono(Voice)«»\n\treturn Voice\nend", "Invert").0, "V[1] = function(Stream)\n\tVoice = Engine.Mono(Voice)\n\tVoice = Engine.Invert(Voice)\n\treturn Voice\nend");
        assert_eq!(go("\treturn «»Stream", "Invert").0, "\tStream = Engine.Invert(Stream)\n\treturn Stream");
        assert_eq!(go("\t«»\n", "Invert").0, "\tStream = Engine.Invert(Stream)\n");
        assert_eq!(call("Speed", "File"), "Engine.Speed(File, Factor)");
        assert_eq!(call("Time", "X"), "Engine.Time()");
    }
    #[test]
    fn old_projects_get_new_voices_but_keep_changes() {
        use super::super::meta;
        let old = OLD_VOICES[0];
        let mine = meta::edit_tags(old, &meta::Key::Num(8), |t| { t.set("name", "Tin Man"); t.set("hotkey", "F5"); }).unwrap().replace("Pitch = 10, Formant = 7", "Pitch = 11, Formant = 7");
        let (t, n) = renew(Part::Voices, &mine).unwrap().unwrap();
        let m = meta::read(&t).unwrap();
        assert_eq!((n, m.entries.len()), (39, 40));
        assert!(t.contains("Pitch = 11, Formant = 7"), "a changed voice stays");
        let e = m.entries.iter().find(|e| e.key == meta::Key::Num(8)).unwrap();
        assert_eq!((e.name().as_str(), e.tags.get("hotkey")), ("Tin Man", Some("F5")));
        assert!(meta::copy_of(&t, &meta::Key::Num(8)).unwrap().code.contains("local Body"));
        assert!(renew(Part::Voices, &t).unwrap().is_none(), "nothing left to do");
        assert!(renew(Part::Voices, VOICES).unwrap().is_none());
    }
    #[test]
    fn the_speech_script_goes_away_but_is_kept() {
        for (n, old) in OLD_MAIN.iter().enumerate() {
            assert_eq!(main_without_speech(old), MAIN);
            // A changed Main keeps the change and only loses the speech parts.
            let mine = old.replace("local Main = {}", "local Main = {}\nlocal Loud = 2");
            let t = main_without_speech(&mine);
            assert!(t.contains("local Loud = 2") && !t.contains("OnSpeak") && !t.contains("local TTS") && t.contains("function Main.OnSound"), "{n}: {t}");
            super::super::vm::check_syntax("Main", &t).unwrap();
        }
        let d = std::env::temp_dir().join("vox-drop-speech");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        init(&d, Some("Old one")).unwrap();
        std::fs::write(d.join("src/TTS.luau"), "return {}").unwrap();
        std::fs::write(d.join("src/Main.luau"), OLD_MAIN[2]).unwrap();
        let f = std::fs::read_to_string(d.join(FILE)).unwrap().replacen('{', "{ \"tts\": \"src/TTS.luau\", \"mine\": 5,", 1);
        std::fs::write(d.join(FILE), f).unwrap();
        assert!(drop_speech(&d).unwrap() && !drop_speech(&d).unwrap());
        assert!(!d.join("src/TTS.luau").exists() && d.join("src/TTS.backup.luau").exists() && d.join("src/Main.backup.luau").exists());
        let p = Project::open(&d).unwrap();
        assert_eq!(p.read(Part::Main).unwrap(), MAIN);
        let l = [Group { name: "Memes".into(), categories: vec!["Loud".into()] }, Group { name: "Music".into(), categories: vec![] }];
        p.save_groups(&l).unwrap();
        let f = std::fs::read_to_string(d.join(FILE)).unwrap();
        assert!(f.contains("\"mine\": 5") && Project::open(&d).unwrap().file.groups == l);
    }
    #[test]
    fn old_speech_effects_and_sounds_make_room() {
        use super::super::meta;
        // Untouched files are replaced whole.
        assert_eq!(renew(Part::Sounds, &OLD_SOUNDS[0].replace('\n', "\r\n")).unwrap().unwrap().0, SOUNDS);
        assert!(renew(Part::Sounds, SOUNDS).unwrap().is_none() && renew(Part::Main, MAIN).unwrap().is_none());
        // What the user changed or added stays.
        let mine = meta::edit_tags(OLD_SOUNDS[1], &meta::Key::Num(1), |t| t.set("hotkey", "F5")).unwrap();
        let (t, n) = renew(Part::Sounds, &mine).unwrap().unwrap();
        let m = meta::read(&t).unwrap();
        assert_eq!((n, m.entries.len()), (15, 16));
        assert_eq!(m.entries[0].name(), "Air horn");
        assert!(m.entries.iter().any(|e| e.name() == "Rooster" && e.tags.get("file") == Some("audio/rooster.mp3")));
    }
}
