//! Reading and writing audio files.

use crate::dsp::{offline, Buf, SR_U};
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const EXTENSIONS: &[&str] = &["mp3", "wav", "ogg", "flac", "m4a", "aac"];
/// Longer files are cut here, so one huge file cannot fill the memory.
pub const MAX_SECONDS: usize = 15 * 60;

pub fn is_audio(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn load(p: &Path) -> Result<Buf, String> {
    let bytes = std::fs::read(p).map_err(|e| format!("Can't open {}: {e}", p.display()))?;
    decode(bytes, p.extension().and_then(|e| e.to_str())).map_err(|e| format!("Can't play {}: {e}", p.file_name().unwrap_or_default().to_string_lossy()))
}

pub fn decode(bytes: Vec<u8>, ext: Option<&str>) -> Result<Buf, String> {
    let src = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = ext { hint.with_extension(&e.to_ascii_lowercase()); }
    let fo = FormatOptions { enable_gapless: true, ..Default::default() };
    let probed = symphonia::default::get_probe().format(&hint, src, &fo, &MetadataOptions::default()).map_err(|_| "this is not an audio file Voxshift can read".to_string())?;
    let mut format = probed.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL).ok_or("there is no audio inside")?;
    let id = track.id;
    let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|_| "this audio format is not supported".to_string())?;
    let mut ch: Vec<Vec<f32>> = vec![];
    let mut rate = 0u32;
    loop {
        let pkt = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(_)) | Err(Error::ResetRequired) => break,
            Err(e) => { if ch.is_empty() { return Err(e.to_string()); } break; }
        };
        if pkt.track_id() != id { continue; }
        match dec.decode(&pkt) {
            Ok(a) => {
                let spec = *a.spec();
                let n = spec.channels.count().max(1);
                if ch.is_empty() { ch = vec![vec![]; n.min(2)]; rate = spec.rate; }
                let mut sb = SampleBuffer::<f32>::new(a.capacity() as u64, spec);
                sb.copy_interleaved_ref(a);
                for f in sb.samples().chunks_exact(n) {
                    for (c, x) in ch.iter_mut().zip(f) { c.push(*x); }
                }
                if ch[0].len() > MAX_SECONDS * rate as usize { break; }
            }
            // A damaged piece in the middle should not ruin the rest.
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    if ch.is_empty() || ch[0].is_empty() { return Err("there is no audio inside".into()); }
    Ok(offline::to_48k(ch, rate))
}

/// Writes a 16-bit WAV file.
pub fn save_wav(p: &Path, b: &Buf) -> std::io::Result<()> {
    let (n, c) = (b.len(), b.channels().max(1));
    let size = (n * c * 2) as u32;
    let mut o = Vec::with_capacity(44 + size as usize);
    o.extend(b"RIFF"); o.extend((36 + size).to_le_bytes()); o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes()); o.extend(1u16.to_le_bytes()); o.extend((c as u16).to_le_bytes());
    o.extend(SR_U.to_le_bytes()); o.extend((SR_U * c as u32 * 2).to_le_bytes());
    o.extend((c as u16 * 2).to_le_bytes()); o.extend(16u16.to_le_bytes());
    o.extend(b"data"); o.extend(size.to_le_bytes());
    for i in 0..n { for ch in &b.ch { o.extend(((ch[i].clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); } }
    std::fs::write(p, o)
}
