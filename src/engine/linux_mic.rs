//! Linux can make a microphone out of thin air: PipeWire and PulseAudio both
//! have a pretend speaker whose sound comes out as a microphone. No driver, no
//! installation. Voxshift makes it when it starts and takes it away at the end.

use super::pipe::{pipe, Puller};
use crate::dsp::SR;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What other apps call the microphone.
pub const NAME: &str = "Voxshift";
const SINK: &str = "voxshift";
const SOURCE: &str = "voxshift_mic";

fn pactl(a: &[&str]) -> Option<String> {
    let o = Command::new("pactl").args(a).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}
/// Takes the microphone away, also one that was left behind.
pub fn remove() {
    let Some(l) = pactl(&["list", "short", "modules"]) else { return };
    // The microphone goes before the speaker that it listens to.
    for what in [format!("source_name={SOURCE}"), format!("sink_name={SINK}")] {
        for id in l.lines().filter(|x| x.split_whitespace().any(|w| w == what)).filter_map(|x| x.split_whitespace().next()) { pactl(&["unload-module", id]); }
    }
}
/// Voxshift is closing, so nothing may be made any more.
static CLOSED: parking_lot::Mutex<bool> = parking_lot::Mutex::new(false);
pub fn close() { *CLOSED.lock() = true; remove(); }
/// True if the default microphone is our own, which would send Voxshift its own sound.
pub fn hears_itself() -> bool { pactl(&["get-default-source"]).is_some_and(|s| s.starts_with(SINK)) }

pub struct LinuxMic { child: Child, stop: Arc<AtomicBool> }
impl Drop for LinuxMic {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
        remove();
    }
}

pub fn open(block: usize) -> Result<(LinuxMic, rtrb::Producer<f32>, Arc<AtomicBool>), String> {
    const HELP: &str = "Linux couldn't make the virtual mic. Install the package pulseaudio-utils";
    let closed = CLOSED.lock();
    if *closed { return Err("Voxshift is closing".into()); }
    remove();
    let master = format!("master={SINK}.monitor");
    let made = pactl(&["load-module", "module-null-sink", &format!("sink_name={SINK}"), "rate=48000", "channels=2", "sink_properties=device.description=Voxshift-Output"]).is_some()
        && pactl(&["load-module", "module-remap-source", &master, &format!("source_name={SOURCE}"), &format!("source_properties=device.description={NAME}")]).is_some();
    if !made { remove(); return Err(HELP.into()); }
    drop(closed);
    let mut child = Command::new("pacat")
        .args(["--playback", "--format=float32le", "--rate=48000", "--channels=2", "--latency-msec=20", "--client-name=Voxshift", "--stream-name=Virtual mic"]).arg(format!("--device={SINK}"))
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|_| { remove(); HELP.to_string() })?;
    let mut to = child.stdin.take().ok_or(HELP)?;
    // A big buffer between the two programs would only add delay.
    unsafe { libc::fcntl(to.as_raw_fd(), libc::F_SETPIPE_SZ, 4096); }
    let (p, r): (_, Puller) = pipe(2, SR, SR, block + 240);
    let (dead, stop) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (d, s) = (dead.clone(), stop.clone());
    std::thread::spawn(move || {
        const N: usize = 240;
        let mut r = r;
        let mut next = Instant::now();
        let mut b = vec![0u8; N * 8];
        while !s.load(Relaxed) {
            r.read(N, |i, f| for c in 0..2 { b[i * 8 + c * 4..i * 8 + c * 4 + 4].copy_from_slice(&f[c].to_le_bytes()); });
            if to.write_all(&b).is_err() { d.store(true, Relaxed); return; }
            next += Duration::from_secs_f64(N as f64 / SR as f64);
            let now = Instant::now();
            if next > now { std::thread::sleep(next - now); } else if now - next > Duration::from_millis(100) { next = now; }
        }
    });
    Ok((LinuxMic { child, stop }, p, dead))
}
