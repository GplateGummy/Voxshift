//! Writes MP3 files.

use crate::dsp::{Buf, SR_U};
use shine_rs::{Mp3Encoder, Mp3EncoderConfig, StereoMode};

pub fn encode(b: &Buf) -> Result<Vec<u8>, String> {
    let two = b.channels() > 1;
    let cfg = Mp3EncoderConfig::new().sample_rate(SR_U).bitrate(if two { 192 } else { 128 }).channels(if two { 2 } else { 1 }).stereo_mode(if two { StereoMode::JointStereo } else { StereoMode::Mono });
    let bad = |e: String| format!("Can't make the MP3: {e}");
    let mut e = Mp3Encoder::new(cfg).map_err(|e| bad(e.to_string()))?;
    let peak = b.peak();
    let g = if peak > 0.97 { 0.97 / peak } else { 1.0 } * 32767.0;
    let mut pcm = Vec::with_capacity(b.len() * b.channels());
    for i in 0..b.len() { for c in &b.ch { pcm.push((c[i] * g) as i16); } }
    let mut out = vec![];
    for f in e.encode_interleaved(&pcm).map_err(|e| bad(e.to_string()))? { out.extend(f); }
    out.extend(e.finish().map_err(|e| bad(e.to_string()))?);
    Ok(out)
}
