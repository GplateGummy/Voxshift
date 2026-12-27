use voxshift::{art, media};
#[test]
fn pictures_fit_inside_every_format() {
    let d = std::env::temp_dir().join("vox-art");
    let _ = std::fs::create_dir_all(&d);
    let wav = d.join("a.wav");
    media::save_wav(&wav, &media::decode(voxshift::starter::SOUNDS[6].1.to_vec(), Some("mp3")).unwrap()).unwrap();
    let png = art::png(&art::button([200, 40, 40]));
    for ext in ["wav", "mp3", "flac", "ogg", "m4a"] {
        let f = d.join(format!("b.{ext}"));
        if ext == "wav" { std::fs::copy(&wav, &f).unwrap(); } else {
            let ok = std::process::Command::new("ffmpeg").args(["-v", "quiet", "-y", "-i"]).arg(&wav).arg(&f).status();
            if !ok.is_ok_and(|s| s.success()) { println!("no ffmpeg, skipping {ext}"); continue; }
        }
        let before = media::load(&f).unwrap();
        assert!(art::read(&f).is_none());
        art::write(&f, &png, Some("Ding")).unwrap_or_else(|e| panic!("{ext}: {e}"));
        assert_eq!(art::read(&f).unwrap(), png, "{ext}");
        assert_eq!(art::title(&f).as_deref(), Some("Ding"), "{ext}");
        let after = media::load(&f).unwrap();
        assert!((after.len() as i64 - before.len() as i64).abs() < 10 && (after.rms() / before.rms() - 1.0).abs() < 0.01, "{ext}: the sound is unchanged");
        println!("{ext} ok");
    }
    assert!(art::square(b"not a picture").is_err());
}
