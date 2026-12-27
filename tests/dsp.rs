use voxshift::dsp::{analysis::*, registry::*, *};

/// A buzzy tone with a moving pitch and mouth-like bumps, roughly like a voice.
fn voice(sec: f32, hz: f32) -> Buf {
    let mut ph = 0.0;
    let mut f = [filters::Biquad::default(); 3];
    for (b, h) in f.iter_mut().zip([600.0, 1400.0, 2600.0]) { b.set(filters::Kind::BandPass, h, 4.0, 0.0); }
    Buf::mono((0..(sec * SR) as usize).map(|i| {
        let v = wave(2, step(&mut ph, hz * (1.0 + 0.01 * (i as f32 / 4000.0).sin())));
        f.iter_mut().map(|b| b.run(v)).sum::<f32>() * 0.4
    }).collect())
}

#[test]
fn every_effect_is_safe_and_fast() {
    let src = voice(3.0, 130.0);
    for e in EFFECTS {
        // Defaults, all minimums, all maximums.
        for mode in 0..3 {
            let p: Vec<f32> = e.params.iter().map(|q| match (mode, q.kind) {
                (1, ParamKind::Num { min, .. }) => min,
                (2, ParamKind::Num { max, .. }) => max,
                (2, ParamKind::Choice(l, _)) => (l.len() - 1) as f32,
                _ => q.default(),
            }).collect();
            let mut fx = (e.make)();
            let t = std::time::Instant::now();
            let mut out = Buf::default();
            for k in 0..300 {
                let mut b = Buf::mono(src.ch[0][k * 480..(k + 1) * 480].to_vec());
                if e.stereo { b.to_stereo(); }
                fx.run(&mut b, &p);
                assert_eq!(b.len(), 480, "{}", e.name);
                if out.ch.is_empty() { out = b } else { for (o, c) in out.ch.iter_mut().zip(b.ch) { o.extend(c); } }
            }
            let cpu = t.elapsed().as_secs_f32() / 3.0 * 100.0;
            let (pk, rms) = (out.peak(), out.rms());
            assert!(out.ch.iter().flatten().all(|x| x.is_finite()), "{} mode {mode} not finite", e.name);
            assert!(pk < 400.0, "{} mode {mode} peak {pk}", e.name);
            if mode == 0 { println!("{:<12} rms {:.3} (in {:.3})  peak {:.2}  cpu {:.2}%", e.name, rms, src.rms(), pk, cpu); }
            assert!(cpu < 15.0, "{} too slow: {cpu}%", e.name);
            if mode == 0 { assert!(rms > 0.004, "{} silent", e.name); }
        }
    }
}

#[test]
fn pitch_lands_on_target() {
    for hz in [100.0, 180.0, 260.0] {
        for semi in [-12.0f32, -5.0, 0.0, 4.0, 7.0, 12.0] {
            for name in ["Pitch", "VoiceShift"] {
                let mut b = voice(1.0, hz);
                let e = find(name).unwrap();
                run_on_file((e.make)().as_mut(), &mut b, &[semi, 0.0]);
                let want = hz * semis(semi);
                if want > 75.0 && want < 900.0 {
                    let got = detect_pitch(&b.ch[0]).unwrap();
                    assert!((got / want).log2().abs() * 12.0 < 0.5, "{name} {hz} {semi}: want {want} got {got}");
                }
            }
        }
        let mut b = voice(1.0, hz);
        run_on_file((find("Monotone").unwrap().make)().as_mut(), &mut b, &[150.0, 0.0, 1.0]);
        let got = detect_pitch(&b.ch[0]).unwrap();
        assert!((got / 150.0).log2().abs() * 12.0 < 0.6, "monotone {got}");
    }
}

#[test]
fn formant_moves_shape_not_pitch() {
    let centroid = |b: &Buf| { let s = spectrum(&b.ch[0][20000..], 60); let t: f32 = s.iter().sum(); s.iter().enumerate().map(|(i, v)| i as f32 * v).sum::<f32>() / t };
    let base = voice(1.0, 140.0);
    let run = |s: f32| { let mut b = base.clone(); run_on_file((find("Formant").unwrap().make)().as_mut(), &mut b, &[s]); b };
    let (lo, mid, hi) = (run(-6.0), run(0.0), run(6.0));
    println!("{} {} {}", centroid(&lo), centroid(&mid), centroid(&hi));
    assert!(centroid(&lo) < centroid(&mid) - 1.0 && centroid(&hi) > centroid(&mid) + 1.0);
    for b in [lo, hi] { let p = detect_pitch(&b.ch[0]).unwrap(); assert!((p - 140.0).abs() < 4.0, "{p}"); }
}

#[test]
fn files_keep_length_and_timing() {
    // A click must stay where it was after latency is removed.
    let mut b = Buf::silence(1, 48000);
    for i in 0..200 { b.ch[0][24000 + i] = (i as f32 * 0.3).sin() * 0.8; }
    for name in ["Pitch", "Whisper", "Denoise", "Formant"] {
        let mut c = b.clone();
        let e = find(name).unwrap();
        run_on_file((e.make)().as_mut(), &mut c, &[0.0, 0.0]);
        assert_eq!(c.len(), 48000);
        let at = c.ch[0].iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap().0;
        assert!((at as i32 - 24100).abs() < 300, "{name} {at}");
    }
    let v = voice(2.0, 200.0);
    let mut s = v.clone(); offline::speed(&mut s, 2.0);
    assert!((s.seconds() - 1.0).abs() < 0.01);
    assert!((detect_pitch(&s.ch[0]).unwrap() - 400.0).abs() < 8.0);
    for f in [0.5, 1.5, 2.0] {
        let mut s = v.clone(); offline::stretch(&mut s, f);
        assert!((s.seconds() - 2.0 * f).abs() < 0.02);
        assert!((detect_pitch(&s.ch[0]).unwrap() - 200.0).abs() < 5.0);
        assert!((s.rms() / v.rms() - 1.0).abs() < 0.25, "{f} {} {}", s.rms(), v.rms());
    }
}
