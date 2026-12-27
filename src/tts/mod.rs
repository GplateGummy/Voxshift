//! Text to speech. The built-in voices are pure maths and work everywhere.
//! On Windows, the voices installed in Windows are offered too.

pub mod formant;
pub mod g2p;
pub mod piper;
pub mod settings;

use crate::dsp::Buf;

#[derive(Clone, Debug, PartialEq)]
pub struct Speaker {
    /// Saved in settings.
    pub id: String,
    pub name: String,
    pub language: String,
}

const BUILT_IN: &[(&str, &str, f32, f32, f32)] = &[
    ("vox:low", "Vox Low", 88.0, 0.95, 1.0),
    ("vox:mid", "Vox Mid", 118.0, 1.02, 1.0),
    ("vox:high", "Vox High", 196.0, 1.17, 1.1),
    ("vox:small", "Vox Small", 275.0, 1.36, 1.2),
    ("vox:flat", "Vox Flat", 105.0, 1.0, 0.0),
];

/// Voices that need no download. Piper voices are listed by `piper_store`,
/// Microsoft SAPI4 voices by `sapi_store`.
pub fn speakers() -> Vec<Speaker> {
    #[allow(unused_mut)]
    let mut v: Vec<Speaker> = BUILT_IN
        .iter()
        .map(|b| Speaker { id: b.0.into(), name: b.1.into(), language: "Built in, English".into() })
        .collect();
    #[cfg(windows)]
    v.extend(windows_voices::list());
    v
}

/// How one of the built-in formula voices sounds when nothing is changed.
pub fn vox(speaker: &str) -> formant::Speaker {
    let b = BUILT_IN.iter().find(|b| b.0 == speaker).unwrap_or(&BUILT_IN[1]);
    formant::Speaker { pitch: b.2, size: b.3, melody: b.4, ..Default::default() }
}
/// Speaks with one of the built-in formula voices. `speed` 1.0 is normal.
pub fn built_in(text: &str, speaker: &str, speed: f32) -> Result<Buf, String> {
    Ok(formant::speak(text, &formant::Speaker { speed: speed.clamp(0.4, 3.0), ..vox(speaker) }))
}

/// Speaks with whatever voice the recipe asks for, with that engine's own settings.
pub fn speak(c: &crate::engine::speech::Recipe) -> Result<Buf, String> {
    use settings::{get, on};
    let (text, v) = (c.text.as_str(), &c.engine);
    if let Some(id) = c.speaker.strip_prefix("piper:") {
        let take = get(v, "take", 0.0) as u64;
        let st = piper::Style { speaker: get(v, "person", 0.0) as i32, speed: get(v, "speed", 1.0), liveliness: get(v, "lively", 1.0), rhythm: get(v, "rhythm", 1.0), pause: get(v, "pause", 0.2), seed: Some(if take > 0 { take } else { c.seed }) };
        let p = crate::piper_store::path_of(id);
        if !p.is_file() { return Err("That Piper voice is no longer on this PC. Pick another one.".into()); }
        return piper::get(&p)?.speak(text, &st);
    }
    if let Some(name) = c.speaker.strip_prefix("sapi:") {
        let number = |id: &str| v.get(id).map(|x| x.round() as i32);
        let o = crate::sapi::Options {
            speed: number("speed"), pitch: number("pitch"), volume: get(v, "volume", 100.0) / 100.0,
            style: match get(v, "style", 0.0) as i32 { 1 => crate::sapi::Start::Whisper, 2 => crate::sapi::Start::Monotone, _ => crate::sapi::Start::Own },
            careful: on(v, "careful", true), address: on(v, "address", false), tags: on(v, "tags", true),
        };
        let (s, rate) = crate::sapi_store::engine()?.speak(name, text, &o)?;
        return Ok(crate::dsp::offline::to_48k(vec![s.iter().map(|v| *v as f32 / 32768.0).collect()], rate));
    }
    #[cfg(windows)]
    if let Some(id) = c.speaker.strip_prefix("win:") {
        return windows_voices::speak(text, id, v);
    }
    let d = vox(&c.speaker);
    Ok(formant::speak(text, &formant::Speaker {
        speed: get(v, "speed", 1.0).clamp(0.3, 4.0), pitch: get(v, "pitch", d.pitch).clamp(40.0, 600.0), size: 2.3 - get(v, "size", 2.3 - d.size).clamp(0.5, 1.8), melody: get(v, "melody", d.melody),
        pause: get(v, "pause", 1.0).clamp(0.0, 10.0), air: get(v, "air", 0.0), rough: get(v, "rough", 1.0), sharp: get(v, "sharp", 1.0),
    }))
}

#[cfg(windows)]
mod windows_voices {
    use super::Speaker;
    use crate::dsp::Buf;
    use windows::core::HSTRING;
    use super::settings::{get, on, Values};
    use windows::Media::SpeechSynthesis::{SpeechAppendedSilence, SpeechPunctuationSilence, SpeechSynthesizer};
    use windows::Storage::Streams::DataReader;

    pub fn list() -> Vec<Speaker> {
        let get = || -> windows::core::Result<Vec<Speaker>> {
            let mut v = vec![];
            for x in SpeechSynthesizer::AllVoices()? {
                v.push(Speaker {
                    id: format!("win:{}", x.Id()?),
                    name: x.DisplayName()?.to_string(),
                    language: format!("Windows, {}", x.Language()?),
                });
            }
            Ok(v)
        };
        get().unwrap_or_default()
    }

    pub fn speak(text: &str, id: &str, v: &Values) -> Result<Buf, String> {
        let get = || -> windows::core::Result<Vec<u8>> {
            let s = SpeechSynthesizer::new()?;
            for x in SpeechSynthesizer::AllVoices()? {
                if x.Id()?.to_string() == id {
                    s.SetVoice(&x)?;
                }
            }
            let o = s.Options()?;
            o.SetSpeakingRate(get(v, "speed", 1.0).clamp(0.5, 6.0) as f64)?;
            // Older versions of Windows don't know all of these. They still speak.
            let _ = o.SetAudioPitch(get(v, "pitch", 1.0).clamp(0.0, 2.0) as f64);
            let _ = o.SetAudioVolume((get(v, "volume", 100.0) / 100.0).clamp(0.0, 1.0) as f64);
            if on(v, "short_end", false) { let _ = o.SetAppendedSilence(SpeechAppendedSilence::Min); }
            if on(v, "short_pauses", false) { let _ = o.SetPunctuationSilence(SpeechPunctuationSilence::Min); }
            let stream = s.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.get()?;
            let n = stream.Size()? as u32;
            let r = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
            r.LoadAsync(n)?.get()?;
            let mut bytes = vec![0u8; n as usize];
            r.ReadBytes(&mut bytes)?;
            Ok(bytes)
        };
        let bytes = get().map_err(|e| format!("The Windows voice could not speak: {}", e.message()))?;
        crate::media::decode(bytes, Some("wav"))
    }
}
