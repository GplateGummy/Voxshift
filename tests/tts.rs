use voxshift::*;
#[test]
fn speaks() {
    for (i, t) in ["Hello everyone, this is Voxshift.", "The quick brown fox jumps over the lazy dog.", "Are you ready to play a game with me?", "I have 42 new sounds on my soundboard today."].iter().enumerate() {
        println!("{:?}", tts::g2p::text_to_sounds(t).iter().filter_map(|x| if let tts::g2p::Token::Word(w) = x { Some(w.join("-")) } else { None }).collect::<Vec<_>>());
        for v in ["vox:mid", "vox:high"] {
            let b = tts::built_in(t, v, 1.0).unwrap();
            assert!(b.seconds() > 1.0 && b.seconds() < 6.0 && b.rms() > 0.02, "{} {}", b.seconds(), b.rms());
            media::save_wav(std::path::Path::new(&format!("/tmp/tts_{i}_{}.wav", &v[4..])), &b).unwrap();
        }
    }
    let b = media::load(std::path::Path::new("/tmp/tts_0_mid.wav")).unwrap();
    assert_eq!(b.channels(), 1);
}
