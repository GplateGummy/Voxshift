//! Downloads. Used only when you search the catalog or fetch a Piper voice.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;
use std::time::Duration;

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        ureq::Agent::config_builder()
            .user_agent(concat!("Voxshift/", env!("CARGO_PKG_VERSION"), " (desktop soundboard)"))
            .timeout_connect(Some(Duration::from_secs(12)))
            .timeout_recv_response(Some(Duration::from_secs(25)))
            .max_redirects(6)
            .build()
            .into()
    })
}

fn plain(e: ureq::Error, host: &str) -> String {
    match e {
        ureq::Error::StatusCode(403 | 503) => format!("{host} refused the request. It may be blocking apps right now. Open the site in your browser instead."),
        ureq::Error::StatusCode(404) => format!("{host} doesn't have this any more."),
        ureq::Error::StatusCode(429) => format!("Too many requests to {host}. Wait a minute and try again."),
        ureq::Error::StatusCode(c) => format!("{host} answered with error {c}."),
        ureq::Error::Timeout(_) => format!("{host} took too long to answer."),
        _ => format!("Can't reach {host}. Check your internet connection."),
    }
}
pub fn host(url: &str) -> &str { url.split("://").nth(1).unwrap_or(url).split(['/', '?']).next().unwrap_or(url) }

/// Fetches something small into memory.
pub fn bytes(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut r = agent().get(url).call().map_err(|e| plain(e, host(url)))?;
    r.body_mut().with_config().limit(max).read_to_vec().map_err(|_| format!("The download from {} was cut off or is too big.", host(url)))
}
pub fn json(url: &str) -> Result<serde_json::Value, String> {
    let b = bytes(url, 40 << 20)?;
    serde_json::from_slice(&b).map_err(|_| format!("{} sent something Voxshift can't read. The site may have changed.", host(url)))
}

/// Downloads a big file next to its final place, then moves it there when complete.
pub fn file(url: &str, to: &Path, stop: &AtomicBool, mut seen: impl FnMut(u64)) -> Result<(), String> {
    let r = agent().get(url).call().map_err(|e| plain(e, host(url)))?;
    let part = to.with_extension("part");
    let disk = |e: std::io::Error| format!("Can't save the download: {e}");
    let run = || -> Result<(), String> {
        let mut f = std::fs::File::create(&part).map_err(disk)?;
        let mut body = r.into_body().into_reader();
        let mut b = vec![0u8; 64 << 10];
        loop {
            if stop.load(Relaxed) { return Err("stopped".into()); }
            let n = body.read(&mut b).map_err(|_| "The download was cut off. Try again.".to_string())?;
            if n == 0 { break; }
            f.write_all(&b[..n]).map_err(disk)?;
            seen(n as u64);
        }
        f.sync_all().map_err(disk)
    };
    let r = run().and_then(|_| std::fs::rename(&part, to).map_err(disk));
    if r.is_err() { let _ = std::fs::remove_file(&part); }
    r
}

pub fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
