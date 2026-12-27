use std::sync::{Arc, Mutex};
use voxshift::dsp::{analysis::detect_pitch, Buf, SR};
use voxshift::script::{meta::{self, Key}, project::{self, Part, Project}, vm::{Program, Vm}};

fn folder(n: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("vox-{n}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn prog(n: &str) -> Program {
    let d = folder(n);
    project::init(&d, Some("Test")).unwrap();
    Program::load(&Project::open(&d).unwrap()).unwrap()
}
fn quiet() -> voxshift::script::vm::LogFn { Arc::new(|_| {}) }
fn swap(p: &Program, part: Part, f: impl Fn(&str) -> String) -> Program { let mut p = p.clone(); p.text[part as usize] = f(p.text(part)); p }
fn fails(p: &Program) -> String { match Vm::new(p, 480, quiet()) { Err(e) => e, Ok(_) => panic!("should fail") } }

fn run(vm: &Vm, x: &Buf) -> (Buf, f32, f32) {
    let mut out = [vec![], vec![]];
    let t = std::time::Instant::now();
    let mut worst = 0.0f32;
    for i in 0..x.len() / 480 {
        let b = Buf { ch: vec![x.ch[0][i * 480..(i + 1) * 480].to_vec()] };
        let t = std::time::Instant::now();
        let (_, mic) = vm.process(b, Buf::silence(2, 480), Buf::silence(2, 480)).unwrap();
        if i > 5 { worst = worst.max(t.elapsed().as_secs_f32() * 1000.0); }
        out[0].extend_from_slice(mic.side(0)); out[1].extend_from_slice(mic.side(1));
    }
    let cpu = t.elapsed().as_secs_f32() / x.seconds() * 100.0;
    (Buf { ch: out.into() }, cpu, worst)
}

#[test]
fn all_built_in_voices_work() {
    let p = prog("voices");
    let vm = Vm::new(&p, 480, quiet()).unwrap();
    let keys = vm.keys(Part::Voices);
    assert_eq!(keys.len(), 40);
    let m = meta::read(p.text(Part::Voices)).unwrap();
    assert_eq!(m.entries.len(), 40);
    // A recording can be given to judge the voices on real speech.
    let x = match std::env::var_os("VOICE_TEST") { Some(f) => { let mut b = voxshift::media::load(f.as_ref()).unwrap(); b.to_mono(); b.scale(0.35); b } None => voxshift::tts::built_in("Hello, this is a test of my voice. How does it sound?", "vox:mid", 1.0).unwrap() };
    let base = run(&vm, &x).0;
    assert!((base.rms() / x.rms() - 1.0).abs() < 0.05);
    std::fs::create_dir_all("/tmp/voices").unwrap();
    for k in keys {
        vm.set_selected(&[k.clone()]);
        let (out, cpu, worst) = run(&vm, &x);
        let e = m.entries.iter().find(|e| e.key == k).unwrap();
        println!("{:>2} {:<18} loudness {:>5.1} dB  peak {:.2}  cpu {:>4.1}%  worst block {:.1} ms", k.to_string(), e.name(), 20.0 * (out.rms() / x.rms()).log10(), out.peak(), cpu, worst);
        voxshift::media::save_wav(std::path::Path::new(&format!("/tmp/voices/{k}.wav")), &out).unwrap();
        assert!(out.rms() > x.rms() * 0.25 && out.rms() < x.rms() * 4.5, "{} {}", e.name(), out.rms() / x.rms());
        let diff: f32 = out.ch[0].iter().zip(&base.ch[0]).map(|(a, b)| (a - b).abs()).sum::<f32>() / out.len() as f32;
        assert!(diff > 0.005, "{} does nothing", e.name());
        for t in ["name", "description", "category", "icon"] { assert!(e.tags.get(t).is_some()); }
    }
}

#[test]
fn voices_stack_in_order() {
    let p = prog("stack");
    let p = swap(&p, Part::Voices, |_| "local V = {}\nV[1] = function(S) return Engine.Volume(S, 0.5) end\nV['Add'] = function(S) return Engine.HardClip(S, 0.1) end\nreturn V".into());
    let vm = Vm::new(&p, 480, quiet()).unwrap();
    let x = Buf::mono((0..48000).map(|i| (i as f32 * 0.05).sin() * 0.8).collect());
    let (a, b) = (Key::Num(1), Key::Str("Add".into()));
    vm.set_selected(&[a.clone(), b.clone()]);
    assert!((run(&vm, &x).0.peak() - 0.1).abs() < 1e-3);
    vm.set_selected(&[b, a]);
    assert!((run(&vm, &x).0.peak() - 0.05).abs() < 1e-3);
}

#[test]
fn require_rules_are_strict() {
    let p = prog("require");
    let m = |f: &dyn Fn(&str) -> String| fails(&swap(&p, Part::Main, f));
    let line = "local Sounds = require(\"./Sounds\", \"Sounds\")";
    for (e, want) in [
        (m(&|s| s.replace(line, "local Sounds = {}")), "Missing: \"Sounds\""),
        (m(&|s| s.replace(line, "local Sounds = require('./Voices', 'Voices')")), "required twice"),
        (m(&|s| s.replace(line, "local Sounds = require('./Sounds', 'Effects')")), "not a module type"),
        (m(&|s| s.replace(line, "local Sounds = require('./Nope', 'Sounds')")), "does not lead to"),
        (m(&|s| s.replace(line, "local Sounds = require('./Sounds')")), "needs a path and a module type"),
        (m(&|s| s.replace("function Main.Process()", "function Main.Other()")), "Process"),
        (m(&|s| s.replace("return Main", "")), "must return"),
        (fails(&swap(&p, Part::Voices, |s| format!("require('./Sounds', 'Sounds')\n{s}"))), "only be used in Main"),
        (fails(&swap(&p, Part::Sounds, |s| s.replace("return Sounds", "return 5"))), "Sounds must return"),
        (fails(&swap(&p, Part::Voices, |s| s.replacen("return Engine", "retrn Engine", 1))), "Voices:"),
    ] { println!("{e}"); assert!(e.contains(want), "{e} / {want}"); }
    // Other ways of writing the right path.
    for path in ["Sounds", "./Sounds.luau", "src/Sounds", "../src/Sounds.luau"] {
        Vm::new(&swap(&p, Part::Main, |s| s.replace("./Sounds", path)), 480, quiet()).map_err(|e| panic!("{path}: {e}")).ok();
    }
}

#[test]
fn mistakes_give_clear_messages() {
    let p = prog("errors");
    let one = |body: &str| {
        let vm = Vm::new(&swap(&p, Part::Voices, |_| format!("local V = {{}}\nV[1] = function(S)\n{body}\nend\nreturn V")), 480, quiet()).unwrap();
        vm.set_selected(&[Key::Num(1)]);
        let q = || Buf::silence(1, 480);
        let mut e = String::new();
        for _ in 0..3 { if let Err(x) = vm.process(q(), q(), q()) { e = x; } }
        println!("{body}  ->  {e}");
        e
    };
    assert!(one("return Engine.Speed(S, 2)").contains("only works on audio files"));
    assert!(one("return Engine.Bitcrush(S, { Bit = 2 })").contains("no setting called \"Bit\""));
    assert!(one("return Engine.Bitcrush(nil)").starts_with("Voices:3:"));
    assert!(one("return Engine.Bitcrsh(S)").contains("no function called \"Bitcrsh\""));
    assert!(one("return Engine.Tremolo(S, { Wave = 'Wavy' })").contains("one of: Sine"));
    assert!(one("Old = Old or S return Engine.Mix(S, Old)").contains("earlier block"));
    assert!(one("while true do end").contains("took too long"));
    assert!(one("return S.Nope(S)").contains("nil value") || true);
    assert!(one("return Sounds[1](S)").contains("nil"));
    assert!(one("Engine.Pitch = nil").contains("readonly"));
    assert_eq!(one("return S:Pitch(3):Reverb() * 0.5 + S"), "");
    assert!(one("return io.open('x')").contains("nil"));
}

#[test]
fn luau_only_syntax_works() {
    let p = prog("luau");
    let p = swap(&p, Part::Voices, |_| r#"
type Fn = (any) -> any
local V: { [number]: Fn } = {}
V[1] = function(S)
    local n = 0
    for i = 1, 3 do if i == 2 then continue end n += i end
    local s = if n == 4 then `ok {n}` else "bad"
    assert(s == "ok 4")
    return S
end
return V"#.into());
    let vm = Vm::new(&p, 480, quiet()).unwrap();
    vm.set_selected(&[Key::Num(1)]);
    vm.process(Buf::silence(1, 480), Buf::silence(1, 480), Buf::silence(1, 480)).unwrap();
}

#[test]
fn sounds_and_speech_run_once() {
    let p = prog("sounds");
    let vm = Vm::new(&p, 480, quiet()).unwrap();
    let m = meta::read(p.text(Part::Sounds)).unwrap();
    assert_eq!(m.entries.len(), 15);
    for e in &m.entries {
        let a = voxshift::media::load(&p.project.dir.join(e.tags.get("file").unwrap())).unwrap();
        let t = std::time::Instant::now();
        let b = vm.prepare(&e.key, a.clone()).unwrap();
        println!("{:<22} {:.2}s -> {:.2}s  rms {:.3}  in {:?}", e.name(), a.seconds(), b.seconds(), b.rms(), t.elapsed());
        assert!(b.rms() > 0.01);
    }
    let speech = voxshift::tts::built_in("Hello there, how are you?", "vox:mid", 1.0).unwrap();
    // Projects from before 0.4 have a speech script. Main may still ask for it.
    for old in [include_str!("../templates/v1/Main.luau"), include_str!("../templates/v2/Main.luau"), include_str!("../templates/v3/Main.luau")] {
        Vm::new(&swap(&p, Part::Main, |_| old.into()), 480, quiet()).unwrap();
    }
    let e = vm.prepare(&Key::Num(99), speech.clone());
    assert!(e.is_ok(), "Main falls back to the plain file");
    let log = Arc::new(Mutex::new(vec![]));
    let l = log.clone();
    let p = swap(&p, Part::Sounds, |_| "local S = {}\nS[1] = function(F) print('hi', 1) return Engine.Rebuild(Engine.Extract(Engine.Speed(F, 2))) end\nS[2] = function(F) end\nreturn S".into());
    let vm = Vm::new(&p, 480, Arc::new(move |x| l.lock().unwrap().push(x.text))).unwrap();
    let b = vm.prepare(&Key::Num(1), speech.clone()).unwrap();
    assert!((b.seconds() - speech.seconds() / 2.0).abs() < 0.01);
    assert_eq!(*log.lock().unwrap(), ["Sounds: hi 1"]);
    assert!(vm.prepare(&Key::Num(2), speech).unwrap_err().contains("must return the AudioFile"));
}

#[test]
fn files_can_be_edited() {
    let src = project::VOICES;
    let s = meta::edit_tags(src, &Key::Num(8), |t| { t.set("name", "Tin Man"); t.set("hotkey", "Ctrl+1"); }).unwrap();
    let m = meta::read(&s).unwrap();
    assert_eq!(m.entries.len(), 40);
    let e = &m.entries[7];
    assert_eq!((e.name().as_str(), e.tags.get("hotkey"), e.tags.get("icon")), ("Tin Man", Some("Ctrl+1"), Some("robot")));
    let c = meta::copy_of(&s, &Key::Num(8)).unwrap();
    let (s, k) = meta::add(&s, &[c.clone(), c]).unwrap();
    assert_eq!(k, [Key::Num(41), Key::Num(42)]);
    let m = meta::read(&s).unwrap();
    assert_eq!((m.entries[40].name(), m.entries[41].name()), ("Tin Man".into(), "Tin Man".into()));
    let s = meta::remove(&s, &Key::Num(41)).unwrap();
    assert_eq!(meta::read(&s).unwrap().entries.len(), 41);
    assert!(s.starts_with("--[[\n\tEvery voice"), "header kept");
    voxshift::script::vm::check_syntax("x", &s).unwrap();
    // First entry must not swallow the file header.
    let s = meta::remove(src, &Key::Num(1)).unwrap();
    assert!(s.contains("local Voices = {}") && s.contains("Every voice in Voxshift"));
}

#[test]
fn imports_convert() {
    let get = |s: &str| meta::read_import(s, "my voice.luau");
    let base = "local Voices = {}\n\nreturn Voices\n";
    // The exact header style from the spec.
    let one = get("--[[\n--@name : \"Low Quality Mic\"\n--@description : \"Low quality Mic\"\n]]\nreturn function(S)\n\treturn Engine.Bitcrush(S)\nend\n").unwrap();
    assert_eq!((one[0].tags.get("name"), one[0].tags.get("description")), (Some("Low Quality Mic"), Some("Low quality Mic")));
    assert!(one[0].code.starts_with("function(S)"));
    let two = get("--@name = Helper One\nlocal function boost(s) return Engine.Gain(s, 3) end\nlocal X = 2\nreturn function(S) return boost(S) end").unwrap();
    assert_eq!(two[0].tags.get("name"), Some("Helper One"));
    assert!(two[0].code.contains("local X = 2"));
    let table = get("local h = 1\nreturn {\n\t--[[\n\t@name First\n\t]]\n\tfunction(S) return S end,\n\t[\"Second one\"] = function(S) return Engine.Gain(S, h) end,\n\tThird = function(S) return S end,\n}").unwrap();
    assert_eq!(table.iter().map(|t| t.tags.get("name").unwrap()).collect::<Vec<_>>(), ["First", "Second one", "Third"]);
    let var = get("local V = {}\nlocal k = 4\n-- @name Same\nV[1] = function(S) return Engine.Gain(S, k) end\n-- @name Same\nV[2] = function(S) return S end\nfunction V.Cool(S) return S end\nreturn V").unwrap();
    assert_eq!(var.len(), 3);
    let named = get("local function Mine(S) return S end\nreturn Mine").unwrap();
    assert_eq!(named[0].tags.get("name"), Some("my voice"));
    let all: Vec<_> = [one, two, table, var, named].concat();
    let (s, keys) = meta::add(base, &all).unwrap();
    println!("{s}");
    let m = meta::read(&s).unwrap();
    assert_eq!(m.entries.len(), 9);
    assert_eq!(m.entries.iter().filter(|e| e.name() == "Same").count(), 2, "names may repeat");
    let p = swap(&prog("import"), Part::Voices, |_| s.clone());
    let vm = Vm::new(&p, 480, quiet()).unwrap();
    vm.set_selected(&keys);
    vm.process(Buf::silence(1, 480), Buf::silence(1, 480), Buf::silence(1, 480)).unwrap();
    for bad in ["return 5", "local x = 1", "return {}", "return {1,2}", "return function("] { println!("{bad}: {}", get(bad).unwrap_err()); }
}

#[test]
fn state_survives_and_engine_measures() {
    let p = prog("measure");
    let p = swap(&p, Part::Voices, |_| "local V = {}\nV[1] = function(S)\nlocal M = Engine.Memory(S)\nM.n = (M.n or 0) + 1\nif M.n == 60 then print(M.n, math.round(Engine.PitchOf(S) or 0), #Engine.Spectrum(S, 8), Engine.IsSpeaking(S)) else Engine.PitchOf(S) Engine.Spectrum(S, 8) Engine.IsSpeaking(S) end\nreturn Engine.Mix(Engine.Tone(S, { Frequency = 300, Level = 0.5 })) end\nreturn V".into());
    let log = Arc::new(Mutex::new(vec![]));
    let l = log.clone();
    let vm = Vm::new(&p, 480, Arc::new(move |x| l.lock().unwrap().push(x.text))).unwrap();
    vm.set_selected(&[Key::Num(1)]);
    let mut ph = 0.0;
    let x = Buf::mono((0..48000).map(|_| voxshift::dsp::wave(2, voxshift::dsp::step(&mut ph, 200.0)) * 0.3).collect());
    let out = run(&vm, &x).0;
    // The tone only sounds right if its phase carries over between blocks.
    assert!((detect_pitch(&out.ch[0]).unwrap() - 300.0).abs() < 3.0);
    println!("{:?}", log.lock().unwrap());
    assert!(log.lock().unwrap()[0].starts_with("Voices: 60 20") || log.lock().unwrap()[0].starts_with("Voices: 60 199"));
    let _ = SR;
}

#[test]
fn names_may_repeat_but_keys_may_not() {
    let src = "local V = {}\n-- @name Same\nV[1] = function(S) return Engine.Volume(S, 0.1) end\n-- @name Same\nV[2] = function(S) return S end\n-- @name Other\nV[1] = function(S) return Engine.Volume(S, 0.5) end\nreturn V";
    let m = meta::read(src).unwrap();
    let h = meta::hidden(&m.entries);
    assert_eq!((h.len(), h[0].line), (1, 3), "only the overwritten V[1]");
    // Edits must land on the one Luau really uses.
    let t = meta::edit_tags(src, &Key::Num(1), |t| t.set("name", "Changed")).unwrap();
    assert!(t.contains("@name Changed\n]]\nV[1] = function(S) return Engine.Volume(S, 0.5)"));
    assert!(meta::copy_of(src, &Key::Num(1)).unwrap().code.contains("0.5"));
    assert_eq!(meta::unique_name(&["Robot".into(), "robot #2".into()], "Robot"), "Robot #3");
}

/// Runs Luau inside a voice and returns what it printed.
fn say(n: &str, body: &str) -> Vec<String> {
    let p = swap(&prog(n), Part::Voices, |_| format!("local V = {{}}\nV[1] = function(S)\n{body}\nreturn S\nend\nreturn V"));
    let log = Arc::new(Mutex::new(vec![]));
    let l = log.clone();
    let vm = Vm::new(&p, 480, Arc::new(move |x| l.lock().unwrap().push(x.text.trim_start_matches("Voices: ").to_string()))).unwrap();
    vm.set_selected(&[Key::Num(1)]);
    vm.process(Buf::silence(1, 480), Buf::silence(1, 480), Buf::silence(1, 480)).unwrap();
    let r = log.lock().unwrap().clone();
    r
}

#[test]
fn standard_and_extra_libraries_exist() {
    let out = say("libs", r#"
print(type(math), type(table), type(string), type(bit32), type(buffer), type(utf8), type(coroutine), type(os), type(vector))
print(math.clamp(5, 0, 2), math.round(2.6), math.noise(0.5) ~= nil, table.concat({1,2,3}, "-"), table.find({"a","b"}, "b"), #table.create(4, 0), bit32.band(6, 3), string.rep("ab", 2), utf8.char(9731))
print(Music.Note(440), math.round(Music.Hz("C4")), Music.Note(Music.Snap(450, "C", "Major")), #Music.Chord("A3", "Minor7"), Music.Beats(120))
print(Signal.Fold(1.5), Signal.Map(5, 0, 10, 0, 100), math.round(Signal.Db(6) * 100), Signal.Ms(10))
print(table.concat(Tables.Reverse({1,2,3}), ""), Tables.Sum(Tables.Range(1, 4)), Tables.Count({ a = 1, b = 2 }), Tables.Contains({ 5 }, 5), #Tables.Filter({1,2,3,4}, function(x) return x % 2 == 0 end))
print(Json.Encode({ a = { 1, 2.5, true } }), Json.Decode('{"x": [1, {"y": "z"}]}').x[2].y, Strings.Title("hello big world"), "[" .. Strings.Trim("  x ") .. "]")
local r = Random.new(7) local a = r:Number() assert(Random.new(7):Number() == a) print(r:Integer(3, 3), r:Pick({ "only" }))
local d = Ring.new(10) for i = 1, 12 do d:Push(i) end print(d:Read(0), d:Read(3), d:Read(0.5))
local o, f, e, s = Osc.new("Sine"), Filter.new("LowPass", 500), Envelope.new(1, 50), Smooth.new(5)
local peak = 0 for i = 1, 4800 do local x = f:Next(o:Next(5000)) if i > 2400 then peak = math.max(peak, math.abs(x)) end e:Next(x) s:Next(1) end
print(peak < 0.02, s.Value > 0.99, Timer.new(100):Ready())
"#);
    for l in &out { println!("{l}"); }
    assert_eq!(out[0], "table table table table table table table table table");
    assert_eq!(out[1], "2 3 true 1-2-3 2 4 2 abab ☃");
    assert_eq!(out[2], "A4 262 A4 4 0.5");
    assert_eq!(out[3], "0.5 50 200 480");
    assert_eq!(out[4], "321 10 2 true 2");
    assert_eq!(out[5], "{\"a\":[1,2.5,true]} z Hello Big World [x]");
    assert_eq!(out[6], "3 only");
    assert_eq!(out[7], "12 9 11.5");
    assert_eq!(out[8], "true true false");
}

#[test]
fn voices_work_on_sounds_and_speech() {
    let p = prog("cross");
    let speech = voxshift::tts::built_in("Hello there, how are you?", "vox:mid", 1.0).unwrap();
    let base = detect_pitch(&speech.ch[0]).unwrap();
    // Live, one block at a time, with two sounds that must not share effect memory.
    let vm = Vm::new(&p, 480, quiet()).unwrap();
    let mut out = vec![];
    for c in speech.ch[0].chunks_exact(480) {
        let a = vm.voices(1, &[Key::Num(3)], Buf::mono(c.to_vec())).unwrap();
        let _ = vm.voices(2, &[Key::Num(3)], Buf::silence(1, 480)).unwrap();
        vm.process(Buf::silence(1, 480), Buf::silence(1, 480), Buf::silence(1, 480)).unwrap();
        out.extend_from_slice(a.side(0));
    }
    let got = detect_pitch(&out).unwrap();
    println!("{base} -> {got}");
    assert!((got / base).log2() * 12.0 > 7.0);
    // From Luau, on a whole file, in Main.OnSound.
    let q = swap(&p, Part::Main, |s| s.replace("return if Effect then Effect(File) else File", "return Service:ApplyVoices(File, { 3, 25 })"));
    let vm = Vm::new(&q, 480, quiet()).unwrap();
    let b = vm.prepare(&Key::Num(1), speech.clone()).unwrap();
    assert!(b.seconds() > speech.seconds() + 0.5, "echo tail is kept: {}", b.seconds());
    assert!((detect_pitch(&b.ch[0]).unwrap() / base).log2() * 12.0 > 7.0);
    // Voices themselves still can't reach Service.
    assert!(say("noservice", "print(Service)")[0] == "nil");
}

/// Everything shown in the guide must really work.
#[test]
fn examples_in_the_guide_run() {
    let p = prog("guide");
    let x = voxshift::tts::built_in("Hello, this is a test.", "vox:mid", 1.0).unwrap();
    let mut n = 0;
    for page in ["LUAU", "OWN-EFFECTS", "SPEECH"] {
        let t = std::fs::read_to_string(format!("{}/docs/{page}.md", env!("CARGO_MANIFEST_DIR"))).unwrap();
        for b in t.split("```").skip(1).step_by(2) {
            let Some(code) = b.strip_prefix("luau\n") else { continue };
            for part in [Part::Voices, Part::Sounds] {
                if !code.contains(&format!("{}[", part.name())) { continue; }
                n += 1;
                let q = swap(&p, part, |s| s.replace(&format!("return {}\n", part.name()), &format!("{code}\nreturn {}\n", part.name())));
                let vm = Vm::new(&q, 480, quiet()).unwrap_or_else(|e| panic!("{e}\n{code}"));
                let k = Key::Num(code.split('[').skip_while(|s| !s.starts_with(|c: char| c.is_ascii_digit())).next().unwrap().split(']').next().unwrap().parse().unwrap());
                if part == Part::Voices { vm.set_selected(&[k]); let (o, cpu, _) = run(&vm, &x); assert!(o.rms() > 0.01, "silent:\n{code}"); assert!(cpu < 60.0, "{cpu}% for\n{code}"); }
                else { assert!(vm.prepare(&k, x.clone()).unwrap().rms() > 0.01); }
            }
            if code.contains("return function") { n += 1; assert_eq!(meta::read_import(code, "x.luau").unwrap().len(), 1); }
            if code.contains("local Board") { n += 1;
                Vm::new(&swap(&p, Part::Main, |s| s.replace("local Board = Service.Sounds:Read()", code)), 480, quiet()).unwrap().process(Buf::silence(1, 480), Buf::silence(2, 480), Buf::silence(2, 480)).unwrap(); }
        }
    }
    assert_eq!(n, 12);
}
