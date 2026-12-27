//! "How it sounds": the sliders that Voxshift itself puts on speech, after the
//! speech engine is done. They work from top to bottom.

use crate::dsp::registry::{self, FxSpec, ParamKind};
use crate::dsp::{offline, run_on_file, Buf};
use std::collections::BTreeMap;

pub struct Slider {
    /// Saved in settings, so it never changes.
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub group: &'static str,
    pub help: &'static str,
    pub min: f32,
    pub max: f32,
    /// Where nothing is changed.
    pub home: f32,
    pub step: f32,
    pub unit: &'static str,
    pub run: Run,
}

/// One effect of a slider. `wet` 1 is only the effect, 0 only the original.
pub struct Step { pub fx: &'static FxSpec, pub p: Vec<f32>, pub wet: f32 }
fn st(name: &str, set: &[(&str, f32)]) -> Step {
    let fx = registry::find(name).unwrap_or_else(|| panic!("no effect {name}"));
    debug_assert!(set.iter().all(|s| fx.params.iter().any(|p| p.name == s.0)), "{name}: {set:?}");
    let p = fx.params.iter().map(|p| {
        let v = set.iter().find(|s| s.0 == p.name).map_or(p.default(), |s| s.1);
        match p.kind { ParamKind::Num { min, max, .. } => v.clamp(min, max), _ => v }
    }).collect();
    Step { fx, p, wet: 1.0 }
}
impl Step { fn wet(mut self, v: f32) -> Step { self.wet = v.clamp(0.0, 1.0); self } }
#[derive(Clone, Copy)]
pub enum Run {
    /// One or more Engine effects.
    Fx(fn(f32) -> Vec<Step>),
    /// Needs the whole recording at once.
    Whole(fn(&mut Buf, f32)),
}
use Run::{Fx, Whole};

macro_rules! sliders { ($( $group:literal { $( $id:literal $name:literal $icon:literal, $min:literal..$max:literal @ $home:literal / $step:literal $unit:literal, $help:literal, $run:expr; )* } )*) => {
    &[ $( $( Slider { id: $id, name: $name, icon: $icon, group: $group, help: $help, min: $min, max: $max, home: $home, step: $step, unit: $unit, run: $run }, )* )* ]
}; }

#[rustfmt::skip]
pub static SLIDERS: &[Slider] = sliders! {
    "Voice" {
        "speed" "Speed" "gauge", 0.25..3.0 @ 1.0 / 0.05 "x", "Slower or faster, at the same pitch", Whole(|b, v| offline::stretch(b, 1.0 / v));
        "rate" "Slowed or sped up" "vinyl-record", 0.5..2.0 @ 1.0 / 0.05 "x", "Like a record: slower is also deeper, faster is also higher", Whole(offline::speed);
        "pitch" "Pitch" "arrows-vertical", -24.0..24.0 @ 0.0 / 0.5 "st", "Lower or higher. 12 is one octave", Fx(|v| vec![st("VoiceShift", &[("Pitch", v), ("Formant", v * 0.35)])]);
        "body" "Body size" "person", -12.0..12.0 @ 0.0 / 0.5 "st", "Left is a bigger person, right a smaller one. The pitch stays", Fx(|v| vec![st("Formant", &[("Semitones", v)])]);
        "deep" "Deep layer" "arrow-fat-down", 0.0..100.0 @ 0.0 / 1.0 "%", "A second layer one octave lower", Fx(|v| vec![st("SubOctave", &[("Amount", v * 0.015)])]);
        "high" "High layer" "arrow-fat-up", 0.0..100.0 @ 0.0 / 1.0 "%", "A buzzing layer one octave higher", Fx(|v| vec![st("OctaveUp", &[("Amount", v * 0.01)])]);
        "chord" "Chord" "music-notes", 0.0..100.0 @ 0.0 / 1.0 "%", "Two more layers that make a chord", Fx(|v| vec![st("Harmony", &[("Mix", v * 0.01)])]);
        "growl" "Growl" "paw-print", 0.0..100.0 @ 0.0 / 1.0 "%", "A rough throat, like a monster", Fx(|v| vec![st("Growl", &[("Amount", v * 0.01)])]);
        "fry" "Creaky" "door-open", 0.0..100.0 @ 0.0 / 1.0 "%", "Tired and creaky, like just out of bed", Fx(|v| vec![st("Fry", &[("Amount", v * 0.01)])]);
        "whisper" "Whisper" "ear", 0.0..100.0 @ 0.0 / 1.0 "%", "From a normal voice to a whisper", Fx(|v| vec![st("Whisper", &[("Amount", v * 0.01)])]);
        "breath" "Breath" "wind", 0.0..100.0 @ 0.0 / 1.0 "%", "Air between the words", Fx(|v| vec![st("Breath", &[("Amount", v * 0.01)])]);
        "crowd" "Crowd" "users-three", 1.0..8.0 @ 1.0 / 1.0 "", "How many people say it at once", Fx(|v| vec![st("Ensemble", &[("People", v)])]);
    }
    "Robots and machines" {
        "robot" "Robot" "robot", 0.0..100.0 @ 0.0 / 1.0 "%", "The classic flat robot", Fx(|v| vec![st("Robot", &[("Mix", v * 0.01)])]);
        "synth" "Talking synth" "piano-keys", 0.0..100.0 @ 0.0 / 1.0 "%", "A keyboard that says your words", Fx(|v| vec![st("Vocoder", &[]).wet(v * 0.01)]);
        "tune" "Auto-Tune" "microphone-stage", 0.0..100.0 @ 0.0 / 1.0 "%", "Pulls the voice onto musical notes", Fx(|v| vec![st("AutoTune", &[("Speed", v * 0.01)])]);
        "alien" "Alien" "alien", 0.0..100.0 @ 0.0 / 1.0 "%", "Metallic and from another world", Fx(|v| vec![st("RingMod", &[("Mix", v * 0.01)])]);
        "vowels" "Talking guitar" "guitar", 0.0..100.0 @ 0.0 / 1.0 "%", "Slides through A, E, I, O and U", Fx(|v| vec![st("TalkBox", &[("Mix", v * 0.01)])]);
        "bits" "8-bit" "game-controller", 0.0..100.0 @ 0.0 / 1.0 "%", "Like an old game console", Fx(|v| vec![st("Bitcrush", &[("Bits", 14.0 - v * 0.1), ("Rate", 24000.0 * (0.12f32).powf(v * 0.01)), ("Mix", (v * 0.05).min(1.0))])]);
        "glitch" "Glitches" "warning-diamond", 0.0..100.0 @ 0.0 / 1.0 "%", "Random digital skips", Fx(|v| vec![st("Glitch", &[("Chance", v * 0.01)])]);
    }
    "Bass and loudness" {
        "boost" "Bass boost" "speaker-hifi", 0.0..100.0 @ 0.0 / 1.0 "%", "Deep and heavy, also on small speakers", Fx(|v| vec![st("BassBoost", &[("Amount", v * 0.01), ("Harmonics", 0.2 + v * 0.004)])]);
        "trunk" "Car rattle" "car-profile", 0.0..100.0 @ 0.0 / 1.0 "%", "Bass so heavy that the metal shakes", Fx(|v| vec![st("Rattle", &[("Amount", v * 0.01)])]);
        "loud" "Louder" "speaker-high", 0.0..100.0 @ 0.0 / 1.0 "%", "As loud as it goes without crackling", Fx(|v| vec![st("Maximizer", &[("Amount", v * 0.01)])]);
        "blown" "Blown speaker" "fire", 0.0..100.0 @ 0.0 / 1.0 "%", "Far too loud, on purpose", Fx(|v| vec![st("BassBoost", &[("Amount", v * 0.009), ("Harmonics", 1.0)]), st("Distortion", &[("Drive", 0.2 + v * 0.008)]).wet(v * 0.02), st("Maximizer", &[("Amount", v * 0.006)])]);
        "punch" "Punch" "hand-fist", 0.0..100.0 @ 0.0 / 1.0 "%", "Every hit gets harder", Fx(|v| vec![st("Transient", &[("Attack", v * 0.018)])]);
        "short" "Short and dry" "scissors", 0.0..100.0 @ 0.0 / 1.0 "%", "Cuts the ringing after every hit", Fx(|v| vec![st("Transient", &[("Attack", 0.0), ("Sustain", v * -0.01)])]);
        "pump" "Pumping" "metronome", 0.0..100.0 @ 0.0 / 1.0 "%", "Dips on every beat, like in dance music", Fx(|v| vec![st("Pump", &[("Depth", v * 0.01)])]);
    }
    "Tone" {
        "bass" "Bass" "speaker-low", -18.0..18.0 @ 0.0 / 1.0 "dB", "The low part", Fx(|v| vec![st("LowShelf", &[("Frequency", 180.0), ("Gain", v)])]);
        "middle" "Middle" "speaker-high", -18.0..18.0 @ 0.0 / 1.0 "dB", "The part where words are", Fx(|v| vec![st("Peak", &[("Frequency", 1200.0), ("Gain", v), ("Q", 0.7)])]);
        "treble" "Treble" "bell", -18.0..18.0 @ 0.0 / 1.0 "dB", "The bright part", Fx(|v| vec![st("HighShelf", &[("Frequency", 5000.0), ("Gain", v)])]);
        "sparkle" "Sparkle" "sparkle", 0.0..100.0 @ 0.0 / 1.0 "%", "Adds fresh treble that wasn't there", Fx(|v| vec![st("Exciter", &[("Amount", v * 0.01)])]);
        "warmth" "Warmth" "coffee", 0.0..100.0 @ 0.0 / 1.0 "%", "Soft and round, like old gear", Fx(|v| vec![st("Warmth", &[("Amount", v * 0.01)])]);
        "nolow" "Remove bass" "arrow-line-up", 0.0..100.0 @ 0.0 / 1.0 "%", "Thinner and thinner", Fx(|v| vec![st("HighPass", &[("Cutoff", 20.0 * 150f32.powf(v * 0.01)), ("Steepness", 2.0)])]);
        "nohigh" "Remove treble" "arrow-line-down", 0.0..100.0 @ 0.0 / 1.0 "%", "Duller and duller", Fx(|v| vec![st("LowPass", &[("Cutoff", 18000.0 * 0.012f32.powf(v * 0.01)), ("Steepness", 2.0)])]);
        "muffle" "Behind a wall" "wall", 0.0..100.0 @ 0.0 / 1.0 "%", "Dull, like from the next room", Fx(|v| vec![st("Muffle", &[("Amount", v * 0.01)])]);
        "water" "Underwater" "drop", 0.0..100.0 @ 0.0 / 1.0 "%", "Dull and full of bubbles", Fx(|v| vec![st("Muffle", &[("Amount", v * 0.008)]), st("Bubbles", &[("Amount", v * 0.01)])]);
        "pipe" "In a pipe" "pipe", 0.0..100.0 @ 0.0 / 1.0 "%", "Short metal ringing", Fx(|v| vec![st("Comb", &[("Mix", v * 0.008)])]);
        "wah" "Auto-wah" "waves", 0.0..100.0 @ 0.0 / 1.0 "%", "A filter that opens when it gets louder", Fx(|v| vec![st("AutoWah", &[("Sensitivity", 2.0)]).wet(v * 0.01)]);
        "sweep" "Filter sweep" "wave-triangle", 0.0..100.0 @ 0.0 / 1.0 "%", "A filter that moves up and down, like a DJ's", Fx(|v| vec![st("FilterSweep", &[]).wet(v * 0.01)]);
        "singer" "Remove the singer" "microphone-slash", 0.0..100.0 @ 0.0 / 1.0 "%", "For karaoke. Only works on stereo music", Fx(|v| vec![st("VocalCut", &[("Amount", v * 0.01)])]);
    }
    "Dirt" {
        "drive" "Distortion" "lightning", 0.0..100.0 @ 0.0 / 1.0 "%", "Too loud for the speaker", Fx(|v| vec![st("Distortion", &[("Drive", v * 0.01)]).wet(v * 0.02)]);
        "over" "Tube amp" "lightbulb-filament", 0.0..100.0 @ 0.0 / 1.0 "%", "A softer, warmer distortion", Fx(|v| vec![st("Overdrive", &[("Drive", v * 0.01)]).wet(v * 0.03)]);
        "fuzz" "Fuzz" "bug", 0.0..100.0 @ 0.0 / 1.0 "%", "Buzzing like a wasp", Fx(|v| vec![st("Fuzz", &[("Drive", v * 0.01)]).wet(v * 0.02)]);
        "glass" "Broken glass" "diamond", 0.0..100.0 @ 0.0 / 1.0 "%", "Sharp and glassy", Fx(|v| vec![st("Wavefold", &[("Drive", v * 0.01)]).wet(v * 0.02)]);
        "corrupt" "Broken file" "file-x", 0.0..100.0 @ 0.0 / 1.0 "%", "Damaged digital data", Fx(|v| vec![st("Corrupt", &[("Chance", v * 0.01)])]);
        "badmp3" "Bad MP3" "wifi-low", 0.0..100.0 @ 0.0 / 1.0 "%", "Watery, like a tiny file", Fx(|v| vec![st("LowBitrate", &[("Quality", 0.9 - v * 0.009)]).wet(v * 0.04)]);
        "cutout" "Bad connection" "wifi-slash", 0.0..100.0 @ 0.0 / 1.0 "%", "The sound keeps cutting out", Fx(|v| vec![st("Dropouts", &[("Chance", v * 0.006)])]);
    }
    "Old machines" {
        "phone" "Phone call" "phone", 0.0..100.0 @ 0.0 / 1.0 "%", "Through a phone line", Fx(|v| vec![st("PhoneLine", &[("Noise", v * 0.006)]).wet(v * 0.01)]);
        "radio" "Far-away radio" "radio", 0.0..100.0 @ 0.0 / 1.0 "%", "A station that keeps fading", Fx(|v| vec![st("Shortwave", &[("Static", v * 0.006)]).wet(v * 0.01)]);
        "megaphone" "Megaphone" "megaphone", 0.0..100.0 @ 0.0 / 1.0 "%", "Shouting at a crowd", Fx(|v| vec![st("Speaker", &[("Type", 1.0), ("Drive", 0.4 + v * 0.005), ("Mix", v * 0.01)])]);
        "toy" "Cheap toy" "lego-smiley", 0.0..100.0 @ 0.0 / 1.0 "%", "A tiny plastic speaker", Fx(|v| vec![st("Speaker", &[("Type", 3.0), ("Drive", 0.6), ("Mix", v * 0.01)])]);
        "intercom" "Intercom" "door", 0.0..100.0 @ 0.0 / 1.0 "%", "Someone at the front door", Fx(|v| vec![st("Speaker", &[("Type", 6.0), ("Drive", 0.5), ("Mix", v * 0.01)])]);
        "lofi" "Lo-fi" "cassette-tape", 0.0..100.0 @ 0.0 / 1.0 "%", "Soft, wobbly and a bit dusty", Fx(|v| vec![st("Tape", &[("Wow", v * 0.005), ("Flutter", v * 0.002)]), st("LowPass", &[("Cutoff", 16000.0 * 0.2f32.powf(v * 0.01))]), st("Warmth", &[("Amount", v * 0.006)]), st("Crackle", &[("Amount", v * 0.004), ("Density", 0.25)])]);
        "vinyl" "Old record" "disc", 0.0..100.0 @ 0.0 / 1.0 "%", "Pops and crackles", Fx(|v| vec![st("Crackle", &[("Amount", v * 0.015), ("Density", 0.2 + v * 0.004)])]);
        "tape" "Worn tape" "vinyl-record", 0.0..100.0 @ 0.0 / 1.0 "%", "A cassette that runs unevenly", Fx(|v| vec![st("Tape", &[("Wow", v * 0.01), ("Flutter", v * 0.007)])]);
        "hiss" "Hiss" "dots-nine", 0.0..100.0 @ 0.0 / 1.0 "%", "Steady noise in the background", Fx(|v| vec![st("AddNoise", &[("Amount", v * 0.0012)])]);
        "hum" "Electric hum" "plug", 0.0..100.0 @ 0.0 / 1.0 "%", "A bad cable", Fx(|v| vec![st("Hum", &[("Amount", v * 0.0025)])]);
    }
    "Movement" {
        "vibrato" "Pitch wobble" "wave-sine", 0.0..100.0 @ 0.0 / 1.0 "%", "The pitch goes up and down", Fx(|v| vec![st("Vibrato", &[("Depth", v * 0.03)])]);
        "tremolo" "Volume wobble" "waveform", 0.0..100.0 @ 0.0 / 1.0 "%", "The volume goes up and down", Fx(|v| vec![st("Tremolo", &[("Depth", v * 0.01)])]);
        "chop" "Chopped" "knife", 0.0..100.0 @ 0.0 / 1.0 "%", "Cut into a quick rhythm", Fx(|v| vec![st("Slicer", &[("Depth", v * 0.01)])]);
        "chorus" "Chorus" "intersect-three", 0.0..100.0 @ 0.0 / 1.0 "%", "Wide and dreamy", Fx(|v| vec![st("Chorus", &[("Mix", v * 0.007)])]);
        "flanger" "Jet plane" "airplane-tilt", 0.0..100.0 @ 0.0 / 1.0 "%", "A sweep through the sound", Fx(|v| vec![st("Flanger", &[("Mix", v * 0.01)])]);
        "phaser" "Phaser" "spiral", 0.0..100.0 @ 0.0 / 1.0 "%", "A swirl, like in old space films", Fx(|v| vec![st("Phaser", &[("Mix", v * 0.01)])]);
        "rise" "Endless rise" "trend-up", 0.0..100.0 @ 0.0 / 1.0 "%", "Seems to climb forever", Fx(|v| vec![st("Barber", &[("Mix", v * 0.01)])]);
        "rotary" "Spinning speaker" "fan", 0.0..100.0 @ 0.0 / 1.0 "%", "Like in an old organ", Fx(|v| vec![st("Rotary", &[("Mix", v * 0.01)])]);
        "scratch" "DJ scratch" "hand", 0.0..100.0 @ 0.0 / 1.0 "%", "A hand moves the record back and forth", Fx(|v| vec![st("Scratch", &[("Depth", v * 0.01)])]);
        "power" "Power cut" "plugs", 0.0..100.0 @ 0.0 / 1.0 "%", "Slows down to nothing. Higher is more often", Fx(|v| vec![st("PowerCut", &[("Every", 8.0 - v * 0.068)])]);
        "shift" "Broken pitch" "arrows-out-line-vertical", -100.0..100.0 @ 0.0 / 1.0 "", "Moves all tones by the same amount, so it sounds wrong", Fx(|v| vec![st("FreqShift", &[("Hz", v * 5.0)])]);
    }
    "Space" {
        "echo" "Echo" "repeat", 0.0..100.0 @ 0.0 / 1.0 "%", "Everything comes back", Fx(|v| vec![st("Echo", &[("Time", 0.28), ("Feedback", 0.15 + v * 0.005), ("Mix", v * 0.007)])]);
        "bounce" "Left and right echo" "arrows-left-right", 0.0..100.0 @ 0.0 / 1.0 "%", "Echoes that jump from side to side", Fx(|v| vec![st("PingPong", &[("Feedback", 0.15 + v * 0.005), ("Mix", v * 0.007)])]);
        "ball" "Bouncing ball" "basketball", 0.0..100.0 @ 0.0 / 1.0 "%", "Echoes that come faster and faster", Fx(|v| vec![st("Bounce", &[("Mix", v * 0.009)])]);
        "canyon" "Canyon" "mountains", 0.0..100.0 @ 0.0 / 1.0 "%", "Late echoes from far-away walls", Fx(|v| vec![st("Canyon", &[("Size", 0.3 + v * 0.005), ("Mix", v * 0.01)])]);
        "room" "Room" "buildings", 0.0..100.0 @ 0.0 / 1.0 "%", "From a small room to a cathedral", Fx(|v| vec![st("Reverb", &[("Size", 0.25 + v * 0.007), ("Mix", v * 0.006)])]);
        "spring" "Spring" "wave-square", 0.0..100.0 @ 0.0 / 1.0 "%", "Boing, like an old guitar amp", Fx(|v| vec![st("Spring", &[("Mix", v * 0.008)])]);
        "shimmer" "Heaven" "cloud-sun", 0.0..100.0 @ 0.0 / 1.0 "%", "A huge room that rises", Fx(|v| vec![st("Shimmer", &[("Mix", v * 0.007)])]);
        "cloud" "Cloud" "cloud", 0.0..100.0 @ 0.0 / 1.0 "%", "Tiny pieces floating around", Fx(|v| vec![st("Cloud", &[("Mix", v * 0.01)])]);
        "ghost" "Ghost" "ghost", 0.0..100.0 @ 0.0 / 1.0 "%", "Blurred into a long wash", Fx(|v| vec![st("Smear", &[("Amount", v * 0.01)])]);
        "strings" "Ringing strings" "music-note", 0.0..100.0 @ 0.0 / 1.0 "%", "Strings that ring along", Fx(|v| vec![st("Strings", &[("Mix", v * 0.008)])]);
        "wide" "Wider" "arrows-horizontal", 0.0..200.0 @ 100.0 / 1.0 "%", "0 is the same on both ears. Works on stereo sounds", Fx(|v| vec![st("Widen", &[("Amount", v * 0.01)])]);
        "double" "Doubled" "copy", 0.0..100.0 @ 0.0 / 1.0 "%", "One more take on each side", Fx(|v| vec![st("Doubler", &[]).wet(v * 0.01)]);
        "orbit" "Around your head" "planet", 0.0..100.0 @ 0.0 / 1.0 "%", "Also called 8D. Higher is faster", Fx(|v| vec![st("Orbit", &[("Rate", 0.05 + v * 0.0145)])]);
        "wander" "Side to side" "swap", 0.0..100.0 @ 0.0 / 1.0 "%", "Moves from ear to ear", Fx(|v| vec![st("AutoPan", &[("Depth", v * 0.01)])]);
        "far" "Far away" "tree", 0.0..100.0 @ 0.0 / 1.0 "m", "How many metres away it is", Fx(|v| vec![st("Distance", &[("Meters", v)])]);
        "wind" "Wind" "tornado", 0.0..100.0 @ 0.0 / 1.0 "%", "Outside on a stormy day", Fx(|v| vec![st("Wind", &[("Amount", v * 0.01)])]);
        "side" "Left or right" "headphones", -100.0..100.0 @ 0.0 / 1.0 "", "Which side it comes from", Fx(|v| vec![st("Pan", &[("Position", v * 0.01)])]);
    }
    "Level and cut" {
        "clarity" "Clear speech" "broadcast", 0.0..100.0 @ 0.0 / 1.0 "%", "Cleaner words, like on the radio", Fx(|v| vec![st("Clarity", &[("Amount", v * 0.01)])]);
        "even" "Even loudness" "equals", 0.0..100.0 @ 0.0 / 1.0 "%", "Quiet parts get louder, loud ones quieter", Fx(|v| vec![st("Compressor", &[("Threshold", -8.0 - v * 0.24), ("Ratio", 1.5 + v * 0.05), ("Makeup", v * 0.08)])]);
        "stutter" "Stutter" "repeat-once", 0.0..8.0 @ 0.0 / 1.0 "", "How often short pieces repeat", Fx(|v| vec![st("Stutter", &[("Repeats", v + 1.0)])]);
        "pieces" "Reversed pieces" "arrow-u-up-left", 0.0..100.0 @ 0.0 / 1.0 "%", "Small pieces play backwards", Fx(|v| vec![st("Backwards", &[("Mix", v * 0.01)])]);
        "backwards" "Backwards" "rewind", 0.0..1.0 @ 0.0 / 1.0 "switch", "Plays it from the end to the start", Whole(|b, _| offline::reverse(b));
        "volume" "Volume" "speaker-simple-high", 0.0..200.0 @ 100.0 / 1.0 "%", "Louder or quieter", Whole(|b, v| { b.scale(v * 0.01); limit(b); });
    }
};

fn limit(b: &mut Buf) { offline_step(b, &st("Limiter", &[])); }
/// Runs one step over a whole recording.
fn offline_step(b: &mut Buf, s: &Step) {
    let dry = (s.wet < 1.0).then(|| b.clone());
    if s.fx.stereo { b.to_stereo(); }
    run_on_file((s.fx.make)().as_mut(), b, &s.p);
    if let Some(d) = dry { blend(b, &d, s.wet); }
}

/// `amount` 0 is only the dry sound.
fn blend(b: &mut Buf, dry: &Buf, amount: f32) {
    let n = b.len();
    for (c, o) in b.ch.iter_mut().enumerate() {
        let d = &dry.ch[c.min(dry.ch.len() - 1)];
        for i in 0..n { o[i] = o[i] * amount + d.get(i).copied().unwrap_or(0.0) * (1.0 - amount); }
    }
}

pub fn find(id: &str) -> Option<&'static Slider> { SLIDERS.iter().find(|s| s.id == id) }

impl Slider {
    pub fn switch(&self) -> bool { self.unit == "switch" }
    pub fn changed(&self, v: f32) -> bool { (v - self.home).abs() > 1e-3 }
    pub fn decimals(&self) -> usize { if self.step >= 1.0 { 0 } else if self.step >= 0.1 { 1 } else { 2 } }
    /// "Echo 40%"
    pub fn text(&self, v: f32) -> String {
        if self.switch() { return self.name.into(); }
        let s = format!("{v:.*}", self.decimals());
        let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
        match self.unit.len() { 0 => format!("{} {s}", self.name), 1 => format!("{} {s}{}", self.name, self.unit), _ => format!("{} {s} {}", self.name, self.unit) }
    }
}

/// Only the sliders that are moved, top to bottom.
pub fn values(set: &BTreeMap<String, f32>) -> Vec<(&'static str, f32)> {
    SLIDERS.iter().filter_map(|s| set.get(s.id).map(|v| (s.id, v.clamp(s.min, s.max))).filter(|x| s.changed(x.1))).collect()
}
pub fn apply(b: &mut Buf, values: &[(&'static str, f32)]) {
    for (id, v) in values { if let Some(s) = find(id) { match s.run { Whole(f) => f(b, *v), Fx(f) => for s in f(*v) { offline_step(b, &s) } } b.sanitize(); } }
    // Boosted sliders must not make it crackle.
    if b.peak() > 0.98 { limit(b); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_slider_changes_speech_and_stays_safe() {
        let a = crate::tts::built_in("Hello there, how are you today?", "vox:mid", 1.0).unwrap();
        for s in SLIDERS {
            assert!(crate::icons_table::ICONS.iter().any(|i| i.0 == s.icon), "icon {}", s.icon);
            assert!(SLIDERS.iter().filter(|x| x.id == s.id).count() == 1);
            for v in [s.min, s.max, s.home + (s.max - s.home) * 0.5] {
                if !s.changed(v) { continue; }
                let mut b = a.clone();
                let t = std::time::Instant::now();
                apply(&mut b, &[(s.id, v)]);
                assert!(b.ch != a.ch, "{} at {v} does nothing", s.id);
                assert!(b.peak() < 1.2 && (b.rms() > 0.003 || s.id == "volume"), "{} at {v}: peak {} rms {}", s.id, b.peak(), b.rms());
                assert!(t.elapsed().as_secs() < 4);
            }
        }
        let mut set = BTreeMap::new();
        for (k, v) in [("echo", 40.0), ("speed", 1.0), ("nope", 3.0), ("backwards", 1.0)] { set.insert(k.to_string(), v); }
        assert_eq!(values(&set), [("echo", 40.0), ("backwards", 1.0)]);
        assert_eq!((find("echo").unwrap().text(40.0), find("speed").unwrap().text(1.5), find("bass").unwrap().text(-3.0)), ("Echo 40%".into(), "Speed 1.5x".into(), "Bass -3 dB".into()));
    }
}
