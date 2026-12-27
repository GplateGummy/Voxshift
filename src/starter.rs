//! The sounds of a new project: CC0 recordings from freesound.org.
//! `assets/sounds/CREDITS.md` says who made them.

pub const CREDITS: &str = include_str!("../assets/sounds/CREDITS.md");
pub const SOUNDS: &[(&str, &[u8])] = &[
    ("laughing.mp3", include_bytes!("../assets/sounds/laughing.mp3")),
    ("evil-laugh.mp3", include_bytes!("../assets/sounds/evil-laugh.mp3")),
    ("applause.mp3", include_bytes!("../assets/sounds/applause.mp3")),
    ("sneeze.mp3", include_bytes!("../assets/sounds/sneeze.mp3")),
    ("crickets.mp3", include_bytes!("../assets/sounds/crickets.mp3")),
    ("cat.mp3", include_bytes!("../assets/sounds/cat.mp3")),
    ("dog.mp3", include_bytes!("../assets/sounds/dog.mp3")),
    ("rooster.mp3", include_bytes!("../assets/sounds/rooster.mp3")),
    ("cow.mp3", include_bytes!("../assets/sounds/cow.mp3")),
    ("car-horn.mp3", include_bytes!("../assets/sounds/car-horn.mp3")),
    ("police.mp3", include_bytes!("../assets/sounds/police.mp3")),
    ("glass.mp3", include_bytes!("../assets/sounds/glass.mp3")),
    ("knock.mp3", include_bytes!("../assets/sounds/knock.mp3")),
    ("flush.mp3", include_bytes!("../assets/sounds/flush.mp3")),
    ("thunder.mp3", include_bytes!("../assets/sounds/thunder.mp3")),
];
