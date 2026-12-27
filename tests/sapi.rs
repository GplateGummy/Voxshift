//! Needs the SAPI4 voices: set SAPI_TEST to the path of opensapi4-voices-v0.1.0.zip.
//! Skipped otherwise.
use voxshift::sapi::{Engine, Options, Start};
use voxshift::sapi_store::install;

fn sum(s: &[i16]) -> String {
    let b: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
    ring::digest::digest(&ring::digest::SHA256, &b).as_ref()[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Checksums of the sound that the Go program OpenSAPI4 makes from the same text.
const SAME: &[(&str, Option<i32>, Option<i32>, &str, &str)] = &[
    ("Sam", None, None, r#"Hello, my name is Sam. How are you today?"#, "040b309d7d158bb1"),
    ("Mary", None, None, r#"I read the record yesterday, and I will record it again tomorrow!"#, "44911832a3e45fb8"),
    ("Mike", None, None, r#"Dr. Smith lives at 123 Main St. He paid $3500 in 1998, i.e. 25% of 14,000."#, "6f765c8f0ab9e506"),
    ("RoboSoft One", None, None, r#"I am a robot :-) and I speak on one note."#, "6e2304164bbae576"),
    ("Mary in Space", Some(100), Some(200), r#"Mail me@test.edu or visit www.example.com."#, "f51aa3f8ecd74b4b"),
    ("Mike (for Telephone)", None, None, r#"\Chr="Whisper"\This is a secret.\Chr="Normal"\ \Pit=80\This \Pau=400\isn't."#, "18759b86480c807b"),
    ("Sam", Some(300), None, r#"\Vol=30000\Quiet. \Rst\ \Spd=60\Slow words. \Btp=5<RD>68,80;2c8 25b,120 (50,P200);6c;2c8 6f,200;\hello"#, "aff6812dc03c4fcf"),
];

#[test]
fn sounds_exactly_like_opensapi4() {
    let Some(zip) = std::env::var_os("SAPI_TEST") else { return println!("skipped") };
    let to = std::env::temp_dir().join("voxshift-sapi-same");
    let zip = std::fs::read(zip).unwrap();
    install(&zip, &to).unwrap();
    let e = Engine::load(&to).unwrap();
    assert_eq!(e.voices().len(), 19);
    for (voice, speed, pitch, text, want) in SAME {
        let (s, rate) = e.speak(voice, text, &Options { speed: *speed, pitch: *pitch, ..Default::default() }).unwrap();
        assert!(rate >= 8000 && s.len() > rate as usize / 2);
        assert_eq!(sum(&s), *want, "{voice}: {text}");
    }
    // Things that must not stop the engine.
    for t in ["", " ", "\\\\", "\\Pau", "\u{1F600}", "\0", "...", "\\Btp=0<>;\\x"] { let _ = e.speak("Sam", t, &Options { speed: Some(0), pitch: Some(100_000), ..Default::default() }).unwrap(); }
    // Every setting changes the sound.
    let say = |o: Options| e.speak("Sam", "I live at 1523 and \\Pau=300\\ I am going to be there.", &o).unwrap().0;
    let plain = say(Options::default());
    for o in [Options { volume: 0.5, ..Default::default() }, Options { style: Start::Whisper, ..Default::default() }, Options { style: Start::Monotone, ..Default::default() }, Options { careful: false, ..Default::default() }, Options { address: true, ..Default::default() }, Options { tags: false, ..Default::default() }] {
        assert!(say(o.clone()) != plain, "{o:?}");
    }
    assert!(e.speak("Sam", "\\Pau=4294967295\\", &Options::default()).is_err());
    assert!(e.speak("Nobody", "a", &Options::default()).is_err());
    let _ = std::fs::remove_dir_all(&to);
}

#[test]
fn damaged_files_are_refused() {
    let to = std::env::temp_dir().join("voxshift-sapi-bad");
    let _ = std::fs::remove_dir_all(&to);
    assert!(install(b"no zip", &to).is_err());
    let Some(zip) = std::env::var_os("SAPI_TEST") else { return };
    let mut z = std::fs::read(zip).unwrap();
    assert!(install(&z[..z.len() / 2], &to).is_err());
    let n = z.len() / 2;
    z[n] ^= 0x55;
    assert!(install(&z, &to).is_err());
    assert!(!to.exists());
}
