//! Pictures for sounds, voices and catalog items, loaded in the background.

use crate::art;
use crossbeam_channel::{unbounded, Receiver, Sender};
use egui::{ColorImage, TextureHandle, TextureOptions};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Pic {
    /// A picture file.
    File(PathBuf),
    /// The picture inside an audio file.
    Inside(PathBuf),
    /// Something from the catalog.
    Web(Box<crate::catalog::ItemKey>),
}
enum State { Wait, Nothing, Ready(TextureHandle) }
type Loaded = (Pic, Option<ColorImage>);

pub struct Pics {
    map: RefCell<HashMap<Pic, (State, Option<SystemTime>)>>,
    ask: Sender<Pic>,
    got: Receiver<Loaded>,
}

fn stamp(p: &Pic) -> Option<SystemTime> { match p { Pic::File(f) | Pic::Inside(f) => std::fs::metadata(f).and_then(|m| m.modified()).ok(), Pic::Web(_) => None } }

impl Pics {
    pub fn new(ctx: egui::Context) -> Pics {
        let (ask, jobs) = unbounded::<Pic>();
        let (tx, got) = unbounded();
        for _ in 0..3 {
            let (jobs, tx, ctx) = (jobs.clone(), tx.clone(), ctx.clone());
            std::thread::spawn(move || for p in jobs {
                let img = match &p {
                    Pic::File(f) => std::fs::read(f).ok().and_then(|b| art::square(&b).ok()),
                    Pic::Inside(f) => art::read(f).and_then(|b| art::square(&b).ok()),
                    Pic::Web(i) => Some(i.picture()),
                };
                let img = img.map(|i| {
                    let i = if i.width() > 256 { image::imageops::resize(&i, 256, 256, image::imageops::FilterType::Triangle) } else { i };
                    ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i)
                });
                if tx.send((p, img)).is_err() { return; }
                ctx.request_repaint();
            });
        }
        Pics { map: Default::default(), ask, got }
    }
    pub fn poll(&self, ctx: &egui::Context) {
        for (p, i) in self.got.try_iter() {
            let s = match i { Some(i) => State::Ready(ctx.load_texture("pic", i, TextureOptions::LINEAR)), None => State::Nothing };
            let t = stamp(&p);
            self.map.borrow_mut().insert(p, (s, t));
        }
    }
    /// `None` while loading or when there is no picture.
    pub fn get(&self, p: &Pic) -> Option<TextureHandle> {
        let mut m = self.map.borrow_mut();
        match m.get(p) {
            Some((State::Ready(t), _)) => Some(t.clone()),
            Some(_) => None,
            None => { m.insert(p.clone(), (State::Wait, None)); let _ = self.ask.send(p.clone()); None }
        }
    }
    /// Looks again at files that changed on disk. The old picture stays until the new one is there.
    pub fn refresh(&self) {
        for (p, (s, t)) in self.map.borrow_mut().iter_mut() {
            if matches!(p, Pic::Web(_)) || matches!(s, State::Wait) { continue; }
            let now = stamp(p);
            if now != *t { *t = now; let _ = self.ask.send(p.clone()); }
        }
    }
}

/// Draws a picture with rounded corners.
pub fn paint(ui: &egui::Ui, t: &TextureHandle, r: egui::Rect, round: u8, tint: egui::Color32) {
    egui::Image::new(egui::load::SizedTexture::new(t.id(), r.size())).corner_radius(round).tint(tint).paint_at(ui, r);
}

/// Loudness of a file for drawing: one peak per column.
pub fn peaks(b: &crate::dsp::Buf, n: usize) -> Arc<Vec<f32>> {
    let len = b.len().max(1);
    Arc::new((0..n).map(|i| {
        let (a, z) = (i * len / n, ((i + 1) * len / n).max(i * len / n + 1).min(len));
        b.ch.iter().flat_map(|c| c[a.min(c.len())..z.min(c.len())].iter()).fold(0.0f32, |m, x| m.max(x.abs()))
    }).collect())
}
