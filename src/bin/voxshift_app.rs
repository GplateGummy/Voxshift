#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() -> eframe::Result {
    let dir = std::env::args_os().nth(1).map(PathBuf::from);
    let dir = dir.map(|d| if d.is_file() { d.parent().map(PathBuf::from).unwrap_or(d) } else { d });
    if std::env::var_os("VOXSHIFT_SHOT").is_none() && voxshift::single::hand_over(dir.as_deref()) { return Ok(()); }
    voxshift::ui::run(dir)
}
