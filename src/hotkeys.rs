//! Global hotkeys, written like "Ctrl+Shift+F5". They work while a game has
//! focus and don't block the key for other programs.

use crossbeam_channel::{unbounded, Receiver};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Combo { ctrl: bool, alt: bool, shift: bool, vk: u16 }

const NAMED: &[(&str, u16)] = &[
    ("Space", 0x20), ("PageUp", 0x21), ("PageDown", 0x22), ("End", 0x23), ("Home", 0x24), ("Left", 0x25), ("Up", 0x26), ("Right", 0x27), ("Down", 0x28),
    ("Insert", 0x2D), ("Delete", 0x2E), ("Pause", 0x13), ("ScrollLock", 0x91), ("Tab", 0x09), ("Num*", 0x6A), ("Num+", 0x6B), ("Num-", 0x6D), ("Num.", 0x6E), ("Num/", 0x6F),
    (";", 0xBA), ("=", 0xBB), (",", 0xBC), ("-", 0xBD), (".", 0xBE), ("/", 0xBF), ("`", 0xC0), ("[", 0xDB), ("\\", 0xDC), ("]", 0xDD), ("'", 0xDE), ("Mouse4", 0x05), ("Mouse5", 0x06),
];
fn code(name: &str) -> Option<u16> {
    let n = name.trim();
    if let Some((_, v)) = NAMED.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)) { return Some(*v); }
    let up = n.to_ascii_uppercase();
    if up.len() == 1 { return up.bytes().next().filter(|c| c.is_ascii_alphanumeric()).map(|c| c as u16); }
    if let Some(d) = up.strip_prefix("NUM") { return d.parse::<u16>().ok().filter(|d| *d < 10).map(|d| 0x60 + d); }
    up.strip_prefix('F').and_then(|d| d.parse::<u16>().ok()).filter(|d| (1..=24).contains(d)).map(|d| 0x6F + d)
}
fn label(vk: u16) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some((vk as u8 as char).to_string()),
        0x60..=0x69 => Some(format!("Num{}", vk - 0x60)),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        _ => NAMED.iter().find(|(_, v)| *v == vk).map(|(k, _)| k.to_string()),
    }
}

impl Combo {
    pub fn parse(s: &str) -> Option<Combo> {
        // The last part may itself be a plus, as in "Ctrl+Num+".
        let (mods, key) = match s.trim().strip_suffix("Num+") { Some(m) => (m, "Num+"), None => s.trim().rsplit_once('+').map_or(("", s.trim()), |(a, b)| (a, b)) };
        let mut c = Combo { ctrl: false, alt: false, shift: false, vk: code(key)? };
        for m in mods.split('+').map(str::trim).filter(|m| !m.is_empty()) {
            match m.to_ascii_lowercase().as_str() { "ctrl" | "control" => c.ctrl = true, "alt" => c.alt = true, "shift" => c.shift = true, _ => return None }
        }
        Some(c)
    }
    pub fn text(&self) -> String {
        format!("{}{}{}{}", if self.ctrl { "Ctrl+" } else { "" }, if self.alt { "Alt+" } else { "" }, if self.shift { "Shift+" } else { "" }, label(self.vk).unwrap_or_default())
    }
}

/// Asks the system whether a key is held down.
fn down(_vk: u16) -> bool {
    #[cfg(windows)]
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(_vk as i32) as u16 & 0x8000 != 0 }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    return crate::keys_os::down(_vk);
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    false
}

/// The combination held right now. Used while recording a new hotkey.
pub fn held() -> Option<String> {
    (5..=0xDEu16).find(|v| label(*v).is_some() && down(*v)).map(|vk| Combo { ctrl: down(0x11), alt: down(0x12), shift: down(0x10), vk }.text())
}

pub struct Hotkeys {
    list: Arc<Mutex<Vec<(Combo, usize)>>>,
    /// True while you type in Voxshift, so letters don't trigger sounds.
    pub paused: Arc<AtomicBool>,
    /// (number, true when pressed or false when let go)
    pub pressed: Receiver<(usize, bool)>,
}
impl Hotkeys {
    pub fn start(wake: impl Fn() + Send + 'static) -> Hotkeys {
        let list: Arc<Mutex<Vec<(Combo, usize)>>> = Default::default();
        let paused = Arc::new(AtomicBool::new(false));
        let (tx, pressed) = unbounded();
        {
            let (l, p) = (list.clone(), paused.clone());
            std::thread::spawn(move || {
                let mut was: Vec<u16> = vec![];
                let mut active: Vec<(u16, usize)> = vec![];
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(12));
                    let l = l.lock();
                    let mut now = vec![];
                    for (c, id) in l.iter() {
                        if !down(c.vk) { continue; }
                        now.push(c.vk);
                        if !was.contains(&c.vk) && !p.load(Relaxed) && down(0x11) == c.ctrl && down(0x12) == c.alt && down(0x10) == c.shift {
                            let _ = tx.send((*id, true));
                            active.push((c.vk, *id));
                            wake();
                        }
                    }
                    active.retain(|(vk, id)| {
                        let on = down(*vk);
                        if !on { let _ = tx.send((*id, false)); wake(); }
                        on
                    });
                    was = now;
                }
            });
        }
        Hotkeys { list, paused, pressed }
    }
    /// Each number comes back through `pressed` when its hotkey is used.
    pub fn set(&self, keys: impl IntoIterator<Item = (String, usize)>) {
        let l: Vec<(Combo, usize)> = keys.into_iter().filter_map(|(s, i)| Combo::parse(&s).map(|c| (c, i))).collect();
        #[cfg(target_os = "macos")]
        if !l.is_empty() { crate::keys_os::allow(); }
        *self.list.lock() = l;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_round_trip() {
        for s in ["A", "Ctrl+1", "Ctrl+Alt+Shift+F12", "Num5", "Ctrl+Num+", "Shift+=", "Alt+Space", "Mouse4"] { assert_eq!(Combo::parse(s).unwrap().text(), s); }
        assert!(Combo::parse("").is_none() && Combo::parse("Ctrl+").is_none() && Combo::parse("Win+A").is_none());
    }
}
