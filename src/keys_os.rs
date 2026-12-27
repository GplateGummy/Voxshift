//! Asks macOS and Linux which keys are held down. Windows has its own call in
//! `hotkeys.rs`. Everything uses the Windows key numbers, so hotkeys that are
//! saved on one system also work on another.

#[cfg(target_os = "macos")]
mod mac {
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
        fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
        fn CGPreflightListenEventAccess() -> bool;
        fn CGRequestListenEventAccess() -> bool;
    }
    /// Key numbers of a Mac keyboard, by position.
    fn key(vk: u16) -> Option<u16> {
        const LETTERS: [u16; 26] = [0x00, 0x0B, 0x08, 0x02, 0x0E, 0x03, 0x05, 0x04, 0x22, 0x26, 0x28, 0x25, 0x2E, 0x2D, 0x1F, 0x23, 0x0C, 0x0F, 0x01, 0x11, 0x20, 0x09, 0x0D, 0x07, 0x10, 0x06];
        const DIGITS: [u16; 10] = [0x1D, 0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1A, 0x1C, 0x19];
        const PAD: [u16; 10] = [0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5B, 0x5C];
        const F: [u16; 20] = [0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F, 0x69, 0x6B, 0x71, 0x6A, 0x40, 0x4F, 0x50, 0x5A];
        Some(match vk {
            0x41..=0x5A => LETTERS[vk as usize - 0x41],
            0x30..=0x39 => DIGITS[vk as usize - 0x30],
            0x60..=0x69 => PAD[vk as usize - 0x60],
            0x70..=0x83 => F[vk as usize - 0x70],
            0x20 => 0x31, 0x21 => 0x74, 0x22 => 0x79, 0x23 => 0x77, 0x24 => 0x73, 0x25 => 0x7B, 0x26 => 0x7E, 0x27 => 0x7C, 0x28 => 0x7D,
            0x2D => 0x72, 0x2E => 0x75, 0x09 => 0x30, 0x6A => 0x43, 0x6B => 0x45, 0x6D => 0x4E, 0x6E => 0x41, 0x6F => 0x4B,
            0xBA => 0x29, 0xBB => 0x18, 0xBC => 0x2B, 0xBD => 0x1B, 0xBE => 0x2F, 0xBF => 0x2C, 0xC0 => 0x32, 0xDB => 0x21, 0xDC => 0x2A, 0xDD => 0x1E, 0xDE => 0x27,
            _ => return None,
        })
    }
    pub fn down(vk: u16) -> bool {
        // 0 = what is pressed in this login session, by any app.
        let k = |k: u16| unsafe { CGEventSourceKeyState(0, k) };
        match vk {
            0x10 => k(0x38) || k(0x3C),
            0x11 => k(0x3B) || k(0x3E),
            0x12 => k(0x3A) || k(0x3D),
            0x05 => unsafe { CGEventSourceButtonState(0, 3) },
            0x06 => unsafe { CGEventSourceButtonState(0, 4) },
            _ => key(vk).is_some_and(k),
        }
    }
    /// macOS asks the user once if Voxshift may see keys while another app is open.
    pub fn allow() { unsafe { if !CGPreflightListenEventAccess() { CGRequestListenEventAccess(); } } }
}

#[cfg(target_os = "linux")]
mod x11 {
    use parking_lot::Mutex;
    use std::collections::HashMap;
    use std::sync::OnceLock;
    use std::time::Instant;
    use x11_dl::xlib::{Display, Xlib};

    struct Board { x: Xlib, d: *mut Display, codes: HashMap<u16, Vec<u8>>, keys: [i8; 32], at: Option<Instant> }
    unsafe impl Send for Board {}

    /// X11 names of a key.
    fn syms(vk: u16) -> Vec<u64> {
        match vk {
            0x41..=0x5A => vec![vk as u64 + 32],
            0x30..=0x39 => vec![vk as u64],
            // The number pad has other names while Num Lock is off.
            0x60..=0x69 => vec![0xFFB0 + (vk as u64 - 0x60), [0xFF9E, 0xFF9C, 0xFF99, 0xFF9B, 0xFF96, 0xFF9D, 0xFF98, 0xFF95, 0xFF97, 0xFF9A][vk as usize - 0x60]],
            0x70..=0x87 => vec![0xFFBE + (vk as u64 - 0x70)],
            0x10 => vec![0xFFE1, 0xFFE2], 0x11 => vec![0xFFE3, 0xFFE4], 0x12 => vec![0xFFE9, 0xFFEA],
            0x20 => vec![0x20], 0x21 => vec![0xFF55], 0x22 => vec![0xFF56], 0x23 => vec![0xFF57], 0x24 => vec![0xFF50],
            0x25 => vec![0xFF51], 0x26 => vec![0xFF52], 0x27 => vec![0xFF53], 0x28 => vec![0xFF54], 0x2D => vec![0xFF63], 0x2E => vec![0xFFFF],
            0x13 => vec![0xFF13], 0x91 => vec![0xFF14], 0x09 => vec![0xFF09], 0x6A => vec![0xFFAA], 0x6B => vec![0xFFAB], 0x6D => vec![0xFFAD], 0x6E => vec![0xFFAE, 0xFF9F], 0x6F => vec![0xFFAF],
            0xBA => vec![0x3B], 0xBB => vec![0x3D], 0xBC => vec![0x2C], 0xBD => vec![0x2D], 0xBE => vec![0x2E], 0xBF => vec![0x2F], 0xC0 => vec![0x60], 0xDB => vec![0x5B], 0xDC => vec![0x5C], 0xDD => vec![0x5D], 0xDE => vec![0x27],
            _ => vec![],
        }
    }
    fn board() -> Option<&'static Mutex<Board>> {
        static B: OnceLock<Option<Mutex<Board>>> = OnceLock::new();
        B.get_or_init(|| {
            let x = Xlib::open().ok()?;
            let d = unsafe { (x.XOpenDisplay)(std::ptr::null()) };
            if d.is_null() { return None; }
            Some(Mutex::new(Board { x, d, codes: HashMap::new(), keys: [0; 32], at: None }))
        }).as_ref()
    }
    pub fn down(vk: u16) -> bool {
        let Some(b) = board() else { return false };
        let mut b = b.lock();
        let d = b.d;
        // One question to the X server is enough for all keys of a round.
        if b.at.is_none_or(|t| t.elapsed().as_millis() >= 6) {
            let mut k = [0i8; 32];
            unsafe { (b.x.XQueryKeymap)(d, k.as_mut_ptr()); }
            b.keys = k;
            b.at = Some(Instant::now());
        }
        if !b.codes.contains_key(&vk) {
            let c = syms(vk).into_iter().map(|s| unsafe { (b.x.XKeysymToKeycode)(d, s as _) }).filter(|c| *c != 0).collect();
            b.codes.insert(vk, c);
        }
        b.codes[&vk].iter().any(|c| b.keys[*c as usize / 8] as u8 >> (c % 8) & 1 == 1)
    }
}

#[cfg(target_os = "macos")]
pub use mac::{allow, down};
#[cfg(target_os = "linux")]
pub use x11::down;
