//! Opens microphones and outputs, notices when they disappear, and reopens them.

#[cfg(target_os = "linux")]
use super::linux_mic;
use super::pipe::{pipe, Puller};
use super::rt::RtCmd;
use super::Shared;
use crate::config::Pick;
use crate::dsp::SR;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Want { pub mic: Pick, pub headphones: Pick, pub virtual_mic: Pick, pub block: usize }
pub enum IoCmd { Use(Want), Refresh }

/// What the app shows about one device.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Port {
    /// Name of the open device.
    pub open: Option<String>,
    /// Why it isn't open, in plain words.
    pub problem: Option<String>,
}
#[derive(Clone, Debug, Default)]
pub struct IoState {
    pub ready: bool,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub mic: Port,
    pub headphones: Port,
    pub virtual_mic: Port,
}

/// Best first. A device made for Voxshift always wins.
const CABLES: &[&str] = &["voxshift", "cable input", "cable-a input", "cable-b input", "cable in 16", "vb-audio", "virtual audio cable", "virtual cable", "line 1 (virtual", "virtual audio driver", "virtual speaker", "voicemeeter input", "voicemeeter aux", "voicemeeter vaio", "voicemeeter", "vb-cable", "blackhole", "loopback audio"];
pub fn cable_rank(name: &str) -> Option<usize> {
    let n = name.to_lowercase();
    CABLES.iter().position(|c| n.contains(c))
}
/// Whether this PC has a virtual cable right now.
pub fn cable_found() -> bool {
    use cpal::traits::{DeviceTrait, HostTrait};
    cpal::default_host().output_devices().is_ok_and(|mut d| d.any(|d| d.name().is_ok_and(|n| cable_rank(&n).is_some())))
}
/// Microphones that are really the other end of a cable.
pub fn is_cable_mic(name: &str) -> bool {
    let n = name.to_lowercase();
    cable_rank(name).is_some() || ["cable output", "cable-a output", "cable-b output", "voicemeeter out", "stereo mix", "virtual mic"].iter().any(|c| n.contains(c))
}
/// The name other apps show for the other end of the cable.
pub fn other_end(output: &str) -> String {
    for (a, b) in [("CABLE Input", "CABLE Output"), ("CABLE-A Input", "CABLE-A Output"), ("CABLE-B Input", "CABLE-B Output"), ("VoiceMeeter Input", "VoiceMeeter Output"), ("Voicemeeter Input", "Voicemeeter Out B1"), ("Speaker", "Microphone"), ("Speakers", "Microphone")] {
        if output.contains(a) { return output.replacen(a, b, 1); }
    }
    output.to_string()
}

struct Open { name: String, _s: Box<dyn std::any::Any>, dead: Arc<AtomicBool>, follow: bool }

fn name(d: &Device) -> String { d.name().unwrap_or_else(|_| "Unknown device".into()) }

fn choose(pick: &Pick, all: Vec<Device>, default: Option<Device>, bad: impl Fn(&str) -> bool) -> Result<Option<Device>, String> {
    match pick {
        Pick::Off => Ok(None),
        Pick::Named(n) => all.into_iter().find(|d| name(d) == *n).map(Some).ok_or(format!("\"{n}\" is not connected")),
        Pick::Auto => {
            if let Some(d) = default { if !bad(&name(&d)) { return Ok(Some(d)); } }
            Ok(all.into_iter().find(|d| !bad(&name(d))))
        }
    }
}

fn plain(e: impl std::fmt::Display) -> String {
    let t = e.to_string();
    let l = t.to_lowercase();
    if l.contains("access") || l.contains("denied") || l.contains("0x80070005") {
        if cfg!(target_os = "macos") { "macOS is blocking the microphone. Allow it in System Settings, Privacy & Security, Microphone" } else if cfg!(windows) { "Windows is blocking the microphone. Allow it in Windows Settings, Privacy & security, Microphone" } else { "this device can't be used. Is your user in the audio group?" }.into()
    } else if l.contains("in use") || l.contains("0x8889000a") {
        "another program is using this device on its own".into()
    } else if l.contains("no longer available") || l.contains("unplugged") {
        "it was unplugged or switched off".into()
    } else {
        format!("the device could not be opened ({})", t.trim_end_matches('.'))
    }
}

fn input<T: SizedSample>(d: &Device, cfg: &StreamConfig, mut p: rtrb::Producer<f32>, dead: Arc<AtomicBool>) -> Result<Stream, String> where f32: FromSample<T> {
    let ch = cfg.channels as usize;
    d.build_input_stream(cfg, move |x: &[T], _: &_| {
        for f in x.chunks_exact(ch) {
            // Many mics only use one side of a stereo pair, so take the louder one.
            let s = f.iter().take(2).map(|v| f32::from_sample(*v)).fold(0.0f32, |a, b| if b.abs() > a.abs() { b } else { a });
            let _ = p.push(s);
        }
    }, move |_| dead.store(true, Ordering::Relaxed), None).map_err(plain)
}
fn output<T: SizedSample + FromSample<f32>>(d: &Device, cfg: &StreamConfig, mut r: Puller, dead: Arc<AtomicBool>) -> Result<Stream, String> {
    let ch = cfg.channels as usize;
    d.build_output_stream(cfg, move |x: &mut [T], _: &_| {
        let n = x.len() / ch;
        r.read(n, |i, f| {
            let o = &mut x[i * ch..(i + 1) * ch];
            if ch == 1 { o[0] = T::from_sample((f[0] + f[1]) * 0.5); return; }
            for (k, v) in o.iter_mut().enumerate() { *v = T::from_sample(if k < 2 { f[k] } else { 0.0 }); }
        });
    }, move |_| dead.store(true, Ordering::Relaxed), None).map_err(plain)
}

macro_rules! by_format {
    ($f:expr, $call:ident, $($a:expr),*) => { match $f {
        SampleFormat::F32 => $call::<f32>($($a),*),
        SampleFormat::I16 => $call::<i16>($($a),*),
        SampleFormat::U16 => $call::<u16>($($a),*),
        SampleFormat::I32 => $call::<i32>($($a),*),
        SampleFormat::U8 => $call::<u8>($($a),*),
        f => Err(format!("the device uses a sound format Voxshift can't use ({f})")),
    } };
}

fn open_mic(d: &Device) -> Result<(Stream, Puller, Arc<AtomicBool>), String> {
    let c = d.default_input_config().map_err(plain)?;
    let rate = c.sample_rate().0 as f32;
    let (p, r) = pipe(1, rate, SR, (rate * 0.010) as usize);
    let dead = Arc::new(AtomicBool::new(false));
    let s = by_format!(c.sample_format(), input, d, &c.config(), p, dead.clone())?;
    s.play().map_err(plain)?;
    Ok((s, r, dead))
}
fn open_out(d: &Device, block: usize) -> Result<(Stream, rtrb::Producer<f32>, Arc<AtomicBool>), String> {
    let c = d.default_output_config().map_err(plain)?;
    let (p, r) = pipe(2, SR, c.sample_rate().0 as f32, block + 240);
    let dead = Arc::new(AtomicBool::new(false));
    let s = by_format!(c.sample_format(), output, d, &c.config(), r, dead.clone())?;
    s.play().map_err(plain)?;
    Ok((s, p, dead))
}

pub fn run(rx: Receiver<IoCmd>, rt: Sender<RtCmd>, shared: Arc<Shared>) {
    let host = cpal::default_host();
    let mut want: Option<Want> = None;
    let (mut mic, mut head, mut vmic): (Option<Open>, Option<Open>, Option<Open>) = (None, None, None);
    let mut ticks = 0u32;
    loop {
        let mut force = false;
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(IoCmd::Use(w)) => {
                if let Some(o) = &want {
                    if o.mic != w.mic { mic = None; let _ = rt.send(RtCmd::Mic(None)); }
                    if o.headphones != w.headphones || o.block != w.block { head = None; let _ = rt.send(RtCmd::Headphones(None)); }
                    if o.virtual_mic != w.virtual_mic || o.block != w.block { vmic = None; let _ = rt.send(RtCmd::VirtualMic(None)); }
                }
                want = Some(w);
                force = true;
            }
            Ok(IoCmd::Refresh) => force = true,
            Err(RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        ticks += 1;
        let Some(w) = &want else { continue };
        let lost = |o: &Option<Open>| o.as_ref().is_some_and(|o| o.dead.load(Ordering::Relaxed));
        if lost(&mic) { mic = None; let _ = rt.send(RtCmd::Mic(None)); force = true; }
        if lost(&head) { head = None; let _ = rt.send(RtCmd::Headphones(None)); force = true; }
        if lost(&vmic) { vmic = None; let _ = rt.send(RtCmd::VirtualMic(None)); force = true; }
        if !force && ticks % 5 != 0 { continue; }

        let mut st = IoState { ready: true, ..Default::default() };
        st.inputs = host.input_devices().map(|d| d.map(|d| name(&d)).collect()).unwrap_or_default();
        st.outputs = host.output_devices().map(|d| d.map(|d| name(&d)).collect()).unwrap_or_default();

        // Follow the system when its default device changes.
        let moved = |o: &Option<Open>, now: Option<String>, bad: &dyn Fn(&str) -> bool| o.as_ref().is_some_and(|o| o.follow && now.is_some_and(|n| n != o.name && !bad(&n)));
        let bad_out = |n: &str| cable_rank(n).is_some();
        if moved(&mic, host.default_input_device().map(|d| name(&d)), &is_cable_mic) { mic = None; }
        if moved(&head, host.default_output_device().map(|d| name(&d)), &bad_out) { head = None; }

        let outs = || host.output_devices().map(|d| d.collect::<Vec<_>>()).unwrap_or_default();
        #[cfg(target_os = "linux")]
        let real_mic = vmic.as_ref().is_none_or(|v| v.name != linux_mic::NAME) || !linux_mic::hears_itself();
        #[cfg(not(target_os = "linux"))]
        let real_mic = true;
        if mic.is_none() && !real_mic { st.mic.problem = Some("no microphone found".into()); }
        if mic.is_none() && real_mic {
            match choose(&w.mic, host.input_devices().map(|d| d.collect()).unwrap_or_default(), host.default_input_device(), is_cable_mic) {
                Ok(Some(d)) => match open_mic(&d) {
                    Ok((s, r, dead)) => { let _ = rt.send(RtCmd::Mic(Some(r))); mic = Some(Open { name: name(&d), _s: Box::new(s), dead, follow: w.mic == Pick::Auto }); }
                    Err(e) => st.mic.problem = Some(e),
                },
                Ok(None) => { if w.mic != Pick::Off { st.mic.problem = Some("no microphone found".into()); } }
                Err(e) => st.mic.problem = Some(e),
            }
        }
        if vmic.is_none() {
            #[cfg(target_os = "linux")]
            let own = match &w.virtual_mic { Pick::Auto => true, Pick::Named(n) => n == linux_mic::NAME, Pick::Off => false };
            #[cfg(target_os = "linux")]
            if own {
                match linux_mic::open(w.block) {
                    Ok((s, p, dead)) => { let _ = rt.send(RtCmd::VirtualMic(Some(p))); vmic = Some(Open { name: linux_mic::NAME.into(), _s: Box::new(s), dead, follow: false }); }
                    Err(e) => st.virtual_mic.problem = Some(e),
                }
            }
            #[cfg(not(target_os = "linux"))]
            let own = false;
            let pick = match &w.virtual_mic {
                _ if own => Ok(None),
                Pick::Auto => {
                    let mut v: Vec<(usize, Device)> = outs().into_iter().filter_map(|d| cable_rank(&name(&d)).map(|r| (r, d))).collect();
                    v.sort_by_key(|x| x.0);
                    Ok(v.into_iter().next().map(|x| x.1))
                }
                p => choose(p, outs(), None, |_| false),
            };
            match pick {
                Ok(Some(d)) => match open_out(&d, w.block) {
                    Ok((s, p, dead)) => { let _ = rt.send(RtCmd::VirtualMic(Some(p))); vmic = Some(Open { name: name(&d), _s: Box::new(s), dead, follow: false }); }
                    Err(e) => st.virtual_mic.problem = Some(e),
                },
                Ok(None) => { if w.virtual_mic != Pick::Off && !own { st.virtual_mic.problem = Some("no virtual cable found".into()); } }
                Err(e) => st.virtual_mic.problem = Some(e),
            }
        }
        if head.is_none() {
            match choose(&w.headphones, outs(), host.default_output_device(), bad_out) {
                // The same device twice would send your own voice back to your friends.
                Ok(Some(d)) if vmic.as_ref().is_some_and(|v| v.name == name(&d)) => st.headphones.problem = Some("this device is already the virtual mic".into()),
                Ok(Some(d)) => match open_out(&d, w.block) {
                    Ok((s, p, dead)) => { let _ = rt.send(RtCmd::Headphones(Some(p))); head = Some(Open { name: name(&d), _s: Box::new(s), dead, follow: w.headphones == Pick::Auto }); }
                    Err(e) => st.headphones.problem = Some(e),
                },
                Ok(None) => { if w.headphones != Pick::Off { st.headphones.problem = Some("no headphones or speakers found".into()); } }
                Err(e) => st.headphones.problem = Some(e),
            }
        }
        #[cfg(target_os = "linux")]
        {
            st.outputs.insert(0, linux_mic::NAME.into());
            // Without a real microphone, Linux offers the one that Voxshift made itself.
            if mic.is_some() && vmic.as_ref().is_some_and(|v| v.name == linux_mic::NAME) && linux_mic::hears_itself() {
                mic = None;
                let _ = rt.send(RtCmd::Mic(None));
                st.mic.problem = Some("no microphone found".into());
            }
        }
        st.mic.open = mic.as_ref().map(|o| o.name.clone());
        st.headphones.open = head.as_ref().map(|o| o.name.clone());
        st.virtual_mic.open = vmic.as_ref().map(|o| o.name.clone());
        *shared.io.lock() = st;
        shared.wake();
    }
}
