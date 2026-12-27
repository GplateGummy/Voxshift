//! Needs a Piper voice: set PIPER_TEST to the path of a .onnx file. Skipped otherwise.
use voxshift::tts::piper::*;
#[test]
fn sentences_split_sensibly() {
    assert_eq!(sentences("Hi there! It costs 3.5 dollars, Dr. Smith. Ok?\nBye"), ["Hi there!", "It costs 3.5 dollars, Dr. Smith.", "Ok?", "Bye"]);
    assert!(sentences(" ... !!").is_empty());
}
#[test]
fn speaks_with_a_real_voice() {
    let Some(p) = std::env::var_os("PIPER_TEST") else { return println!("skipped") };
    let t = std::time::Instant::now();
    let v = Voice::load(p.as_ref()).unwrap();
    println!("loaded in {:?}", t.elapsed());
    for (i, s) in ["Hello everyone, this is Voxshift.", "The quick brown fox jumps over the lazy dog.", "Are you ready to play a game with me?", "I have 42 new sounds on my soundboard today."].iter().enumerate() {
        let t = std::time::Instant::now();
        let b = v.speak(s, &Style::default()).unwrap();
        println!("{}  {:.2}s of sound in {:?}", v.phonemes(s).unwrap(), b.seconds(), t.elapsed());
        voxshift::media::save_wav(std::path::Path::new(&format!("/tmp/tts_{i}_piper.wav")), &b).unwrap();
        assert!(b.seconds() > 1.0 && b.rms() > 0.02);
    }
    // A stored message comes out exactly the same later on.
    let same = |n| v.speak("Say this twice.", &Style { seed: Some(n), ..Default::default() }).unwrap().ch;
    assert!(same(5) == same(5) && same(5) != same(6));
    let slow = v.speak("This is slower.", &Style { speed: 0.5, ..Default::default() }).unwrap().seconds();
    assert!(slow > v.speak("This is slower.", &Style { speed: 1.5, ..Default::default() }).unwrap().seconds() * 1.5);
}

#[test]
fn voices_from_the_pc_are_copied() {
    let Some(f) = std::env::var_os("PIPER_TEST").map(std::path::PathBuf::from) else { return };
    use voxshift::piper_store::add_to;
    let t = std::env::temp_dir().join("voxshift-add-voices");
    let _ = std::fs::remove_dir_all(&t);
    let (a, b, to) = (t.join("a"), t.join("b"), t.join("shared"));
    let json = |p: &std::path::Path| std::path::PathBuf::from(format!("{}.json", p.display()));
    for d in [&a, &b] {
        std::fs::create_dir_all(d).unwrap();
        std::fs::copy(&f, d.join("model.onnx")).unwrap();
        std::fs::copy(json(&f), json(&d.join("model.onnx"))).unwrap();
    }
    // The second one has the same name but is another voice (one more note in the model).
    let mut m = std::fs::read(b.join("model.onnx")).unwrap();
    m.extend([0x32, 0x01, 0x41]);
    std::fs::write(b.join("model.onnx"), m).unwrap();
    assert_eq!(add_to(&a.join("model.onnx"), &to).unwrap(), "model");
    assert_eq!(add_to(&a.join("model.onnx"), &to).unwrap(), "model", "adding it twice makes no copy");
    assert_eq!(add_to(&b.join("model.onnx"), &to).unwrap(), "model_2");
    assert!(add_to(&a.join("nothing.onnx"), &to).is_err());
    // Semaine is known by its name, also with the names that browsers make up.
    let c = t.join("c");
    std::fs::create_dir_all(&c).unwrap();
    std::fs::copy(&f, c.join("en_GB-semaine-medium (1).onnx")).unwrap();
    assert!(add_to(&c.join("en_GB-semaine-medium (1).onnx"), &to).unwrap_err().contains("en_GB-semaine-medium.onnx.json"));
    std::fs::copy(json(&f), c.join("en_en_GB_semaine_medium_en_GB-semaine-medium.onnx.json")).unwrap();
    assert_eq!(add_to(&c.join("en_GB-semaine-medium (1).onnx"), &to).unwrap(), "en_GB-semaine-medium");
    // A broken file is refused and leaves nothing behind.
    std::fs::write(c.join("bad.onnx"), b"nope").unwrap();
    std::fs::copy(json(&f), c.join("bad.onnx.json")).unwrap();
    assert!(add_to(&c.join("bad.onnx"), &to).is_err());
    let mut l: Vec<_> = std::fs::read_dir(&to).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    l.sort();
    assert_eq!(l, ["en_GB-semaine-medium.onnx", "en_GB-semaine-medium.onnx.json", "model.onnx", "model.onnx.json", "model_2.onnx", "model_2.onnx.json"]);
    // The originals are not needed any more.
    std::fs::remove_dir_all(&a).unwrap();
    assert!(voxshift::tts::piper::Voice::load(&to.join("model.onnx")).unwrap().speak("Hello", &Default::default()).unwrap().rms() > 0.01);
    let _ = std::fs::remove_dir_all(&t);
}
