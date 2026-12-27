//! Only one Voxshift window runs at a time. A second start hands its folder
//! to the first one through a local connection.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PORT: u16 = 47_831;
const HELLO: &str = "voxshift-open 1\n";

/// Returns true if another window took over.
pub fn hand_over(dir: Option<&Path>) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, PORT).into(), Duration::from_millis(250)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
    let p = dir.map(|d| std::fs::canonicalize(d).unwrap_or(d.to_path_buf()).to_string_lossy().into_owned()).unwrap_or_default();
    let _ = s.write_all(format!("{HELLO}{}", p.trim_start_matches(r"\\?\")).as_bytes());
    let _ = s.shutdown(std::net::Shutdown::Write);
    let mut r = String::new();
    let _ = s.read_to_string(&mut r);
    r == "ok"
}

/// Calls `f` whenever a second start happens.
pub fn listen(f: impl Fn(Option<PathBuf>) + Send + 'static) {
    let Ok(l) = TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)) else { return };
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut s = s;
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            let mut t = String::new();
            let _ = (&mut s).take(8192).read_to_string(&mut t);
            // Anything that is not Voxshift (a web page, for example) is ignored.
            if let Some(p) = t.strip_prefix(HELLO) {
                let _ = s.write_all(b"ok");
                f((!p.is_empty()).then(|| p.into()));
            }
        }
    });
}
