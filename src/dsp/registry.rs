//! The one list of every live effect: name, help text, settings and code.

use super::filters::{Kind, VOWELS};
use super::noise::COLORS;
use super::spectral::{CHORDS, KEYS, SCALES};
use super::*;

#[derive(Clone, Copy)]
pub enum ParamKind {
    Num { default: f32, min: f32, max: f32 },
    Bool(bool),
    /// Written by name in Luau, for example `Wave = "Saw"`.
    Choice(&'static [&'static str], usize),
}
pub struct Param {
    pub name: &'static str,
    pub kind: ParamKind,
    pub doc: &'static str,
}
impl Param {
    pub fn default(&self) -> f32 {
        match self.kind {
            ParamKind::Num { default, .. } => default,
            ParamKind::Bool(b) => b as u8 as f32,
            ParamKind::Choice(_, i) => i as f32,
        }
    }
}
pub struct FxSpec {
    pub name: &'static str,
    pub group: &'static str,
    pub doc: &'static str,
    pub params: &'static [Param],
    /// Effects that need left and right get mono audio turned into stereo first.
    pub stereo: bool,
    pub make: fn() -> Box<dyn Fx>,
}

const fn n(name: &'static str, default: f32, min: f32, max: f32, doc: &'static str) -> Param {
    Param { name, kind: ParamKind::Num { default, min, max }, doc }
}
const fn c(name: &'static str, list: &'static [&'static str], i: usize, doc: &'static str) -> Param {
    Param { name, kind: ParamKind::Choice(list, i), doc }
}
const fn b(name: &'static str, on: bool, doc: &'static str) -> Param {
    Param { name, kind: ParamKind::Bool(on), doc }
}
const MIX: Param = n("Mix", 1.0, 0.0, 1.0, "0 = original only, 1 = effect only");

macro_rules! fx {
    ($name:literal, $group:literal, $doc:literal, [$($p:expr),* $(,)?], $make:expr) => { fx!(@ $name, $group, $doc, [$($p),*], false, $make) };
    ($name:literal, $group:literal, $doc:literal, [$($p:expr),* $(,)?], stereo, $make:expr) => { fx!(@ $name, $group, $doc, [$($p),*], true, $make) };
    (@ $name:literal, $group:literal, $doc:literal, [$($p:expr),*], $st:literal, $make:expr) => {
        FxSpec { name: $name, group: $group, doc: $doc, params: &[$($p),*], stereo: $st, make: || Box::new($make) }
    };
}

pub static EFFECTS: &[FxSpec] = &[
    // Pitch and voice
    fx!("Pitch", "Pitch and voice", "Makes the sound higher or lower without changing its length.", [n("Semitones", 0.0, -36.0, 36.0, "12 = one octave up"), b("KeepVoice", false, "true keeps the voice's own character")], spectral::Pitch::new()),
    fx!("Formant", "Pitch and voice", "Makes the speaker sound bigger or smaller without changing pitch.", [n("Semitones", 0.0, -24.0, 24.0, "negative = bigger body, positive = smaller")], spectral::Formant::new()),
    fx!("VoiceShift", "Pitch and voice", "Moves pitch and body size separately. The best choice for natural voices.", [n("Pitch", 0.0, -36.0, 36.0, "semitones"), n("Formant", 0.0, -24.0, 24.0, "semitones")], spectral::VoiceShift::new()),
    fx!("AutoTune", "Pitch and voice", "Pulls singing or talking onto the notes of a scale.", [c("Key", KEYS, 0, "root note"), c("Scale", SCALES, 0, "which notes are allowed"), n("Speed", 0.8, 0.0, 1.0, "1 = instant, robotic"), n("Shift", 0.0, -24.0, 24.0, "extra semitones")], spectral::AutoTune::new()),
    fx!("Monotone", "Pitch and voice", "Holds the voice on one single pitch.", [n("Pitch", 120.0, 50.0, 800.0, "Hz"), n("Formant", 0.0, -24.0, 24.0, "semitones"), n("Strength", 1.0, 0.0, 1.0, "0 = natural melody")], spectral::Monotone::new()),
    fx!("Harmony", "Pitch and voice", "Adds one or two extra voices that follow you.", [n("Second", 4.0, -24.0, 24.0, "semitones"), n("Third", 7.0, -24.0, 24.0, "semitones, 0 = off"), n("Mix", 0.7, 0.0, 1.0, "how loud the extra voices are")], spectral::Harmony::new()),
    fx!("Robot", "Pitch and voice", "Classic flat robot voice.", [n("Pitch", 110.0, 40.0, 500.0, "Hz"), MIX], spectral::Robot::new()),
    fx!("Vocoder", "Pitch and voice", "Your mouth shapes a synth, like a talking keyboard.", [n("Pitch", 110.0, 30.0, 800.0, "Hz"), c("Chord", CHORDS, 0, "notes played together"), c("Wave", WAVES, 2, "synth sound"), n("Noise", 0.15, 0.0, 1.0, "breath in the synth"), b("Follow", false, "true follows the pitch of your voice"), MIX], spectral::Vocoder::new()),
    fx!("Whisper", "Pitch and voice", "Turns speech into a whisper.", [n("Amount", 1.0, 0.0, 1.0, "")], spectral::Whisper::new()),
    fx!("Vowel", "Pitch and voice", "Shapes the sound like a mouth holding one vowel.", [c("Vowel", VOWELS, 0, ""), n("Sharpness", 6.0, 1.0, 20.0, ""), MIX], filters::Vowel::default()),
    fx!("Smear", "Pitch and voice", "Blurs sound into a long ghostly wash.", [n("Amount", 0.5, 0.0, 1.0, "")], spectral::Smear::new()),
    fx!("MatchPitch", "Pitch and voice", "Learns how high you talk and moves you to a target pitch. Works for any speaker.", [n("Pitch", 200.0, 60.0, 500.0, "Hz. 110 = low man, 200 = woman, 280 = child"), n("Formant", 0.0, -24.0, 24.0, "semitones, body size"), n("Strength", 1.0, 0.0, 1.0, "0 = leave pitch alone")], spectral::MatchPitch::new()),
    fx!("ScaleHarmony", "Pitch and voice", "Extra singers that always stay in key.", [c("Key", KEYS, 0, "root note"), c("Scale", SCALES, 1, ""), n("Second", 2.0, -14.0, 14.0, "scale steps, 2 = a third up"), n("Third", 4.0, -14.0, 14.0, "scale steps, 0 = off"), n("Mix", 0.7, 0.0, 1.0, "")], spectral::ScaleHarmony::new()),
    fx!("Ensemble", "Pitch and voice", "Several different people say the same thing. Stereo.", [n("People", 4.0, 2.0, 8.0, ""), n("Spread", 1.5, 0.0, 12.0, "how different they are, in semitones"), n("Width", 0.8, 0.0, 1.0, "")], stereo, spectral::Ensemble::new()),
    fx!("SubOctave", "Pitch and voice", "Adds a deep layer one octave below.", [n("Amount", 0.6, 0.0, 2.0, ""), n("Tone", 180.0, 60.0, 800.0, "Hz, higher = brighter")], creative::SubOctave::default()),
    fx!("OctaveUp", "Pitch and voice", "Adds a fuzzy layer one octave above.", [n("Amount", 0.5, 0.0, 1.0, "")], creative::OctaveUp::default()),
    fx!("Growl", "Pitch and voice", "The throat growls at half your pitch, like a real monster voice.", [n("Amount", 0.6, 0.0, 1.0, ""), n("Roughness", 0.5, 0.0, 1.0, "")], creative::Growl::new()),
    fx!("Fry", "Pitch and voice", "Creaky, tired voice.", [n("Amount", 0.6, 0.0, 1.0, ""), n("Rate", 42.0, 15.0, 90.0, "pulses per second")], creative::Fry::new()),
    fx!("Breath", "Pitch and voice", "Adds air that follows your words.", [n("Amount", 0.4, 0.0, 1.0, ""), n("Tone", 2500.0, 500.0, 8000.0, "Hz")], creative::Breath::new()),
    fx!("TalkBox", "Pitch and voice", "Slides through A, E, I, O and U.", [n("Rate", 2.0, 0.05, 20.0, "vowels per second"), n("Sharpness", 7.0, 1.0, 20.0, ""), MIX], creative::TalkBox::default()),
    // Filters
    fx!("LowPass", "Filters", "Removes everything above the cutoff.", [n("Cutoff", 2000.0, 20.0, 20000.0, "Hz"), n("Q", 0.7, 0.1, 20.0, "peak at the cutoff"), n("Steepness", 1.0, 1.0, 4.0, "1 to 4")], filters::Simple::new(Kind::LowPass)),
    fx!("HighPass", "Filters", "Removes everything below the cutoff.", [n("Cutoff", 200.0, 10.0, 20000.0, "Hz"), n("Q", 0.7, 0.1, 20.0, "peak at the cutoff"), n("Steepness", 1.0, 1.0, 4.0, "1 to 4")], filters::Simple::new(Kind::HighPass)),
    fx!("BandPass", "Filters", "Keeps only what is near one frequency.", [n("Frequency", 1000.0, 20.0, 20000.0, "Hz"), n("Q", 1.0, 0.1, 40.0, "higher = narrower"), n("Steepness", 1.0, 1.0, 4.0, "1 to 4")], filters::Simple::new(Kind::BandPass)),
    fx!("Notch", "Filters", "Cuts out one frequency.", [n("Frequency", 1000.0, 20.0, 20000.0, "Hz"), n("Q", 2.0, 0.1, 40.0, "higher = narrower")], filters::Simple::new(Kind::Notch)),
    fx!("AllPass", "Filters", "Changes timing between frequencies, not loudness. Useful when mixed.", [n("Frequency", 1000.0, 20.0, 20000.0, "Hz"), n("Q", 0.7, 0.1, 20.0, "")], filters::Simple::new(Kind::AllPass)),
    fx!("Peak", "Filters", "Boosts or cuts around one frequency.", [n("Frequency", 1000.0, 20.0, 20000.0, "Hz"), n("Gain", 6.0, -36.0, 36.0, "dB"), n("Q", 1.0, 0.1, 20.0, "higher = narrower")], filters::Simple::new(Kind::Peak)),
    fx!("LowShelf", "Filters", "Boosts or cuts the bass.", [n("Frequency", 200.0, 20.0, 20000.0, "Hz"), n("Gain", 6.0, -36.0, 36.0, "dB")], filters::Simple::new(Kind::LowShelf)),
    fx!("HighShelf", "Filters", "Boosts or cuts the treble.", [n("Frequency", 5000.0, 20.0, 20000.0, "Hz"), n("Gain", 6.0, -36.0, 36.0, "dB")], filters::Simple::new(Kind::HighShelf)),
    fx!("BassBoost", "Filters", "Deep, heavy bass. The overtones make it work on small speakers too.", [n("Amount", 0.6, 0.0, 1.0, ""), n("Frequency", 90.0, 40.0, 250.0, "Hz, everything below gets louder"), n("Harmonics", 0.4, 0.0, 1.0, "overtones for small speakers")], extra::BassBoost::default()),
    fx!("Rattle", "Filters", "Bass so heavy that the car boot rattles.", [n("Amount", 0.6, 0.0, 1.0, "")], extra::Rattle::new()),
    fx!("Equalizer", "Filters", "Five tone controls, in dB.", [n("Low", 0.0, -36.0, 36.0, "110 Hz"), n("LowMid", 0.0, -36.0, 36.0, "350 Hz"), n("Mid", 0.0, -36.0, 36.0, "1100 Hz"), n("HighMid", 0.0, -36.0, 36.0, "3300 Hz"), n("High", 0.0, -36.0, 36.0, "8000 Hz")], filters::Equalizer::default()),
    fx!("Tilt", "Filters", "Brighter or darker with one number.", [n("Amount", 3.0, -18.0, 18.0, "dB, negative = darker")], filters::Tilt::default()),
    fx!("Muffle", "Filters", "Sounds like it comes from behind a wall.", [n("Amount", 0.5, 0.0, 1.0, "")], filters::Muffle::default()),
    fx!("Comb", "Filters", "Short metallic ringing, like talking into a pipe.", [n("Frequency", 200.0, 20.0, 4000.0, "Hz"), n("Feedback", 0.7, -0.97, 0.97, ""), n("Mix", 0.6, 0.0, 1.0, "")], filters::Comb::new()),
    fx!("AutoWah", "Filters", "A filter that opens when you get louder.", [n("Sensitivity", 1.0, 0.0, 8.0, ""), n("Low", 250.0, 40.0, 2000.0, "Hz"), n("High", 2600.0, 200.0, 7000.0, "Hz"), n("Q", 4.0, 0.5, 20.0, "")], filters::AutoWah::default()),
    fx!("FilterSweep", "Filters", "A filter that moves up and down by itself.", [n("Rate", 0.4, 0.01, 20.0, "per second"), n("Low", 300.0, 30.0, 5000.0, "Hz"), n("High", 4000.0, 200.0, 7500.0, "Hz"), n("Q", 2.5, 0.5, 20.0, ""), c("Type", creative::SWEEPS, 0, "")], creative::FilterSweep::default()),
    fx!("Speaker", "Filters", "Plays the sound through a small speaker.", [c("Type", creative::BOXES, 0, ""), n("Drive", 0.5, 0.0, 1.0, "how hard it is pushed"), MIX], creative::Speaker::new()),
    fx!("DcBlock", "Filters", "Removes a constant offset from the signal.", [], filters::DcBlock::default()),
    // Loudness
    fx!("Gain", "Loudness", "Louder or quieter, in dB.", [n("Db", 0.0, -80.0, 48.0, "+6 is about twice the level")], dynamics::Gain::new()),
    fx!("Volume", "Loudness", "Multiplies the level.", [n("Amount", 1.0, 0.0, 16.0, "1 = unchanged")], dynamics::Volume::new()),
    fx!("Limiter", "Loudness", "Never lets the sound go above the ceiling.", [n("Ceiling", -1.0, -40.0, 0.0, "dB"), n("Release", 80.0, 1.0, 2000.0, "ms")], dynamics::Limiter::new()),
    fx!("Compressor", "Loudness", "Evens out loud and quiet parts.", [n("Threshold", -20.0, -80.0, 0.0, "dB"), n("Ratio", 4.0, 1.0, 40.0, ""), n("Attack", 5.0, 0.05, 500.0, "ms"), n("Release", 90.0, 1.0, 3000.0, "ms"), n("Makeup", 0.0, -20.0, 40.0, "dB added after")], dynamics::Compressor::default()),
    fx!("Gate", "Loudness", "Silences the sound while it is quiet.", [n("Threshold", -45.0, -90.0, 0.0, "dB"), n("Attack", 2.0, 0.05, 200.0, "ms"), n("Hold", 90.0, 0.0, 2000.0, "ms"), n("Release", 80.0, 1.0, 3000.0, "ms")], dynamics::Gate::default()),
    fx!("Expander", "Loudness", "Makes quiet parts even quieter.", [n("Threshold", -35.0, -90.0, 0.0, "dB"), n("Ratio", 2.0, 1.0, 10.0, "")], dynamics::Expander::default()),
    fx!("AutoGain", "Loudness", "Keeps the level near a target by itself.", [n("Target", -18.0, -50.0, -3.0, "dB"), n("Speed", 0.3, 0.0, 1.0, "")], dynamics::AutoGain::new()),
    fx!("DeEsser", "Loudness", "Softens sharp S sounds.", [n("Threshold", -32.0, -80.0, 0.0, "dB"), n("Frequency", 5500.0, 2000.0, 12000.0, "Hz")], dynamics::DeEsser::default()),
    fx!("Denoise", "Loudness", "Turns down constant background noise such as fans.", [n("Amount", 0.5, 0.0, 1.0, "")], spectral::Denoise::new()),
    fx!("Multiband", "Loudness", "Evens out bass, middle and treble on their own.", [n("Amount", 0.6, 0.0, 1.0, ""), n("Low", 0.0, -24.0, 24.0, "dB"), n("Mid", 0.0, -24.0, 24.0, "dB"), n("High", 0.0, -24.0, 24.0, "dB")], creative::Multiband::new()),
    fx!("Maximizer", "Loudness", "As loud as it goes without crackling.", [n("Amount", 0.5, 0.0, 1.0, "")], extra::Maximizer::default()),
    fx!("Transient", "Loudness", "Sharper or softer starts, longer or shorter ends.", [n("Attack", 0.6, -1.0, 2.0, "positive = punchier"), n("Sustain", 0.0, -1.0, 2.0, "positive = longer")], creative::Transient::default()),
    fx!("Clarity", "Loudness", "Studio polish for speech. Good as the last step.", [n("Amount", 0.6, 0.0, 1.0, "")], creative::Clarity::new()),
    // Dirt
    fx!("Bitcrush", "Dirt", "Old game console sound.", [n("Bits", 8.0, 1.0, 16.0, "fewer = rougher"), n("Rate", 11025.0, 200.0, 48000.0, "Hz, lower = rougher"), MIX], distortion::Bitcrush::default()),
    fx!("Distortion", "Dirt", "Heavy guitar-amp distortion.", [n("Drive", 0.5, 0.0, 1.0, ""), n("Tone", 0.6, 0.0, 1.0, "0 = dark, 1 = bright"), MIX], distortion::Distortion::default()),
    fx!("Overdrive", "Dirt", "Softer, warmer breakup.", [n("Drive", 0.4, 0.0, 1.0, "")], distortion::Overdrive::default()),
    fx!("Fuzz", "Dirt", "Square and buzzy.", [n("Drive", 0.5, 0.0, 1.0, ""), n("Bias", 0.2, 0.0, 1.0, "how uneven it is")], distortion::Fuzz::default()),
    fx!("Foldback", "Dirt", "Folds loud peaks back down. Harsh and digital.", [n("Threshold", 0.4, 0.02, 1.0, ""), n("Drive", 2.0, 0.1, 20.0, "")], distortion::Foldback),
    fx!("Warmth", "Dirt", "Gentle tube and tape colour.", [n("Amount", 0.5, 0.0, 1.0, "")], distortion::Warmth::default()),
    fx!("HardClip", "Dirt", "Chops off everything over the level.", [n("Level", 0.5, 0.01, 1.0, "")], distortion::HardClip),
    fx!("SoftClip", "Dirt", "Rounds off everything near the level.", [n("Level", 0.7, 0.01, 1.0, "")], distortion::SoftClip),
    fx!("Rectify", "Dirt", "Flips the lower half up. Adds an octave.", [n("Amount", 1.0, 0.0, 1.0, "")], distortion::Rectify::default()),
    fx!("Exciter", "Dirt", "Adds sparkle to the treble.", [n("Amount", 0.5, 0.0, 1.0, ""), n("Frequency", 3500.0, 1000.0, 12000.0, "Hz")], distortion::Exciter::default()),
    fx!("Wavefold", "Dirt", "Folds the wave like a synth. Glassy and aggressive.", [n("Drive", 0.4, 0.0, 1.0, ""), n("Offset", 0.0, -1.0, 1.0, "makes it uneven")], creative::Wavefold),
    fx!("Corrupt", "Dirt", "Flips random bits, like a damaged file.", [n("Chance", 0.4, 0.0, 1.0, ""), n("Strength", 0.6, 0.0, 1.0, "")], creative::Corrupt::new()),
    // Movement
    fx!("RingMod", "Movement", "Multiplies with a tone. Alien and metallic.", [n("Frequency", 60.0, 0.1, 8000.0, "Hz"), MIX, c("Wave", WAVES, 0, "")], modulation::RingMod::default()),
    fx!("FreqShift", "Movement", "Moves all frequencies by the same Hz. Sounds broken on purpose.", [n("Hz", 100.0, -5000.0, 5000.0, ""), MIX], modulation::FreqShift::default()),
    fx!("Tremolo", "Movement", "Volume wobble.", [n("Rate", 6.0, 0.05, 80.0, "per second"), n("Depth", 0.7, 0.0, 1.0, ""), c("Wave", WAVES, 0, "")], modulation::Tremolo::default()),
    fx!("Vibrato", "Movement", "Pitch wobble.", [n("Rate", 5.5, 0.1, 40.0, "per second"), n("Depth", 0.5, 0.0, 12.0, "semitones")], modulation::Vibrato::new()),
    fx!("Chorus", "Movement", "Sounds like several people at once. Stereo.", [n("Rate", 0.6, 0.01, 10.0, "per second"), n("Depth", 0.5, 0.0, 1.0, ""), n("Mix", 0.5, 0.0, 1.0, ""), n("Voices", 3.0, 1.0, 6.0, "")], stereo, modulation::Chorus::new()),
    fx!("Flanger", "Movement", "Jet plane sweep.", [n("Rate", 0.3, 0.01, 10.0, "per second"), n("Depth", 0.7, 0.0, 1.0, ""), n("Feedback", 0.5, -0.95, 0.95, ""), n("Mix", 0.7, 0.0, 1.0, "")], modulation::Flanger::new()),
    fx!("Phaser", "Movement", "Swirling, watery sweep.", [n("Rate", 0.5, 0.01, 10.0, "per second"), n("Depth", 0.8, 0.0, 1.0, ""), n("Feedback", 0.5, 0.0, 0.92, ""), n("Stages", 6.0, 2.0, 12.0, ""), n("Mix", 0.8, 0.0, 1.0, "")], modulation::Phaser::default()),
    fx!("Rotary", "Movement", "A spinning organ speaker. Stereo.", [n("Speed", 1.0, 0.0, 1.5, "0 = slow, 1 = fast"), n("Drive", 0.3, 0.0, 1.0, ""), MIX], stereo, creative::Rotary::new()),
    fx!("Slicer", "Movement", "Chops the sound to a rhythm.", [n("Rate", 8.0, 0.5, 60.0, "steps per second"), c("Pattern", creative::PATTERNS, 0, "x = sound, - = silence"), n("Depth", 1.0, 0.0, 1.0, ""), n("Smooth", 0.1, 0.0, 1.0, "")], creative::Slicer::default()),
    fx!("Barber", "Movement", "A sweep that seems to rise forever.", [n("Rate", 0.6, -20.0, 20.0, "Hz"), n("Mix", 0.8, 0.0, 1.0, "")], creative::Barber::default()),
    fx!("Pump", "Movement", "The volume dips on every beat, like in dance music.", [n("Bpm", 120.0, 40.0, 240.0, "beats a minute"), n("Depth", 0.8, 0.0, 1.0, "")], extra::Pump::default()),
    fx!("Scratch", "Movement", "A hand pushes the record back and forth.", [n("Rate", 2.5, 0.5, 10.0, "pushes per second"), n("Depth", 0.7, 0.0, 1.0, "")], extra::Scratch::new()),
    fx!("PowerCut", "Movement", "The sound slows down to nothing, again and again, as if someone pulled the plug.", [n("Length", 0.8, 0.1, 1.8, "seconds to slow down"), n("Every", 3.0, 0.2, 20.0, "seconds")], extra::PowerCut::new()),
    // Echo and space
    fx!("Echo", "Echo and space", "Repeats that fade away.", [n("Time", 0.3, 0.005, 2.0, "seconds"), n("Feedback", 0.4, 0.0, 0.97, "how many repeats"), n("Mix", 0.4, 0.0, 1.0, "how loud"), n("Tone", 0.6, 0.0, 1.0, "0 = dark, 1 = bright")], time::Echo::new()),
    fx!("PingPong", "Echo and space", "Echoes that jump left and right. Stereo.", [n("Time", 0.25, 0.005, 2.0, "seconds"), n("Feedback", 0.45, 0.0, 0.95, ""), n("Mix", 0.4, 0.0, 1.0, "")], stereo, time::PingPong::new()),
    fx!("Reverb", "Echo and space", "Puts the sound in a room. Stereo.", [n("Size", 0.5, 0.0, 1.0, "0 = closet, 1 = cathedral"), n("Damping", 0.4, 0.0, 1.0, "how soft the walls are"), n("Mix", 0.3, 0.0, 1.0, ""), n("PreDelay", 10.0, 0.0, 200.0, "ms before it starts"), n("Width", 1.0, 0.0, 1.0, "")], stereo, time::Reverb::new()),
    fx!("Shimmer", "Echo and space", "A huge reverb whose echoes climb in pitch. Stereo.", [n("Size", 0.8, 0.0, 1.0, ""), n("Shift", 12.0, -24.0, 24.0, "semitones per echo"), n("Amount", 0.5, 0.0, 0.9, "how much climbs"), n("Mix", 0.4, 0.0, 1.0, "")], stereo, creative::Shimmer::new()),
    fx!("Room", "Echo and space", "Real reflections from walls of a room you describe. Stereo.", [n("Size", 6.0, 1.5, 60.0, "metres across"), n("Distance", 2.0, 0.3, 50.0, "metres to the speaker"), n("Hardness", 0.5, 0.0, 1.0, "0 = curtains, 1 = tiles")], stereo, creative::Room::new()),
    fx!("Spring", "Echo and space", "Boingy spring reverb from old amps. Stereo.", [n("Tension", 0.4, 0.0, 1.0, ""), n("Decay", 0.6, 0.0, 0.92, ""), n("Mix", 0.4, 0.0, 1.0, "")], stereo, creative::Spring::new()),
    fx!("Distance", "Echo and space", "Moves the speaker further away. Stereo.", [n("Meters", 10.0, 0.0, 200.0, ""), n("Room", 0.5, 0.0, 1.0, "how much echo there is")], stereo, creative::Distance::new()),
    fx!("Doubler", "Echo and space", "Two extra takes of your voice, left and right. Stereo.", [n("Detune", 12.0, 0.0, 100.0, "cents"), n("Delay", 18.0, 1.0, 60.0, "ms"), n("Width", 1.0, 0.0, 1.0, "")], stereo, creative::Doubler::new()),
    fx!("Cloud", "Echo and space", "Many tiny copies floating around. Stereo.", [n("Size", 0.15, 0.02, 0.6, "seconds"), n("Density", 0.4, 0.0, 1.0, ""), n("Pitch", 0.0, 0.0, 24.0, "how much copies differ, in semitones"), n("Mix", 0.6, 0.0, 1.0, "")], stereo, creative::Cloud::new()),
    fx!("Delay", "Echo and space", "Moves the sound later. No repeats.", [n("Time", 0.2, 0.0, 2.0, "seconds")], time::Delay::new()),
    fx!("Stutter", "Echo and space", "Repeats short slices.", [n("Length", 0.09, 0.005, 1.0, "seconds"), n("Repeats", 2.0, 1.0, 16.0, "")], time::Stutter::new()),
    fx!("Backwards", "Echo and space", "Plays small pieces in reverse, live.", [n("Length", 0.3, 0.02, 1.0, "seconds"), MIX], time::Backwards::new()),
    fx!("Glitch", "Echo and space", "Random digital skips.", [n("Chance", 0.3, 0.0, 1.0, ""), n("Length", 0.12, 0.01, 0.5, "seconds")], time::Glitch::new()),
    fx!("Bounce", "Echo and space", "Echoes that come faster and faster, like a ball that is let go.", [n("Time", 0.32, 0.05, 1.0, "seconds until the first one"), n("Bounce", 0.75, 0.3, 0.9, "how long it keeps going"), n("Mix", 0.6, 0.0, 1.0, "")], extra::Bounce::new()),
    fx!("Canyon", "Echo and space", "Late, dark echoes from walls far away. Stereo.", [n("Size", 0.5, 0.0, 1.0, ""), n("Mix", 0.6, 0.0, 1.0, "")], stereo, extra::Canyon::new()),
    fx!("Strings", "Echo and space", "Strings that ring along with the sound.", [n("Pitch", 110.0, 50.0, 800.0, "Hz of the lowest string"), c("Chord", extra::TUNES, 0, "how they are tuned"), n("Ring", 0.95, 0.0, 0.995, "how long they ring"), n("Mix", 0.5, 0.0, 1.0, "")], extra::Strings::new()),
    // Noise and faults
    fx!("AddNoise", "Noise and faults", "Adds hiss.", [n("Amount", 0.05, 0.0, 1.0, ""), c("Color", COLORS, 1, ""), b("Follow", false, "true = only while there is sound")], noise::AddNoise::new()),
    fx!("Crackle", "Noise and faults", "Old vinyl pops.", [n("Amount", 0.5, 0.0, 2.0, ""), n("Density", 0.4, 0.0, 1.0, "")], noise::Crackle::new()),
    fx!("Hum", "Noise and faults", "Mains buzz from a bad cable.", [n("Frequency", 50.0, 20.0, 400.0, "Hz"), n("Amount", 0.05, 0.0, 1.0, "")], noise::Hum::default()),
    fx!("Dropouts", "Noise and faults", "The connection keeps cutting out.", [n("Chance", 0.2, 0.0, 1.0, ""), n("Length", 0.06, 0.002, 1.0, "seconds")], noise::Dropouts::new()),
    fx!("Tape", "Noise and faults", "Wobbly cassette speed.", [n("Wow", 0.5, 0.0, 1.0, "slow wobble"), n("Flutter", 0.3, 0.0, 1.0, "fast wobble")], noise::Tape::new()),
    fx!("PhoneLine", "Noise and faults", "The exact band and format real phone networks use.", [c("Line", creative::LINES, 0, ""), n("Noise", 0.4, 0.0, 1.0, "")], creative::PhoneLine::new()),
    fx!("LowBitrate", "Noise and faults", "The watery sound of a tiny MP3 or a bad call.", [n("Quality", 0.25, 0.0, 1.0, "lower = worse"), MIX], spectral::LowBitrate::new()),
    fx!("Shortwave", "Noise and faults", "A far-away radio station that keeps fading.", [n("Drift", 0.4, 0.0, 1.0, ""), n("Static", 0.5, 0.0, 1.0, "")], creative::Shortwave::new()),
    fx!("Bubbles", "Noise and faults", "Bubbles that rise while you talk.", [n("Amount", 0.7, 0.0, 1.0, ""), n("Size", 0.4, 0.0, 1.0, "")], creative::Bubbles::new()),
    fx!("Wind", "Noise and faults", "Wind blowing into the microphone. Stereo.", [n("Amount", 0.4, 0.0, 1.0, ""), n("Gusts", 0.5, 0.0, 1.0, "")], stereo, creative::Wind::new()),
    // Stereo
    fx!("Pan", "Stereo", "Moves the sound left or right.", [n("Position", 0.0, -1.0, 1.0, "-1 = left, 1 = right")], stereo, modulation::Pan),
    fx!("AutoPan", "Stereo", "Moves from side to side by itself.", [n("Rate", 0.5, 0.01, 20.0, "per second"), n("Depth", 0.9, 0.0, 1.0, "")], stereo, modulation::AutoPan::default()),
    fx!("Widen", "Stereo", "Makes stereo wider or narrower.", [n("Amount", 1.5, 0.0, 2.0, "0 = mono, 1 = unchanged")], stereo, modulation::Widen::new()),
    fx!("Place", "Stereo", "Puts the sound somewhere around your head.", [n("Angle", 90.0, -180.0, 180.0, "0 = front, 90 = right, 180 = behind"), n("Distance", 1.0, 0.3, 20.0, "metres")], stereo, creative::Place::new()),
    fx!("Orbit", "Stereo", "Circles around your head.", [n("Rate", 0.2, 0.01, 5.0, "rounds per second"), n("Distance", 1.0, 0.3, 20.0, "metres")], stereo, creative::Orbit::new()),
    fx!("Mono", "Stereo", "Joins left and right.", [], modulation::Mono),
    fx!("SwapSides", "Stereo", "Swaps left and right.", [], stereo, modulation::SwapSides),
    fx!("VocalCut", "Stereo", "Takes out what is the same on both sides, usually the singer. Needs a stereo recording.", [n("Amount", 1.0, 0.0, 1.0, "")], stereo, extra::VocalCut::default()),
    fx!("Invert", "Stereo", "Flips the wave upside down.", [], modulation::Invert),
];

pub fn find(name: &str) -> Option<&'static FxSpec> {
    EFFECTS.iter().find(|e| e.name == name)
}
