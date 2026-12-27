//! Colors, icons and the ring.

use std::borrow::Cow;
use std::cell::Cell;

use gpui_kit::prelude::*;
use gpui_kit::*;

#[derive(Clone, Copy)]
pub struct Palette {
    pub paper: u32,
    pub hover: u32,
    pub line: u32,
    pub ink: u32,
    pub muted: u32,
    /// Green is only for what can go.
    pub go: u32,
    pub on_go: u32,
    pub edge: u32,
    /// The rest of the drive, the biggest part first.
    pub rest: [u32; 4],
}

const LIGHT: Palette = Palette {
    paper: 0xFFFFFF, hover: 0xF6F7F7, line: 0xECEDED, ink: 0x17191A, muted: 0x646A6C, go: 0x17834C, on_go: 0xFFFFFF, edge: 0x8B9295,
    rest: [0xB9BEC0, 0xCDD1D2, 0xDDE0E1, 0xEAECEC],
};
const DARK: Palette = Palette {
    paper: 0x17191A, hover: 0x1F2224, line: 0x292C2E, ink: 0xF1F3F3, muted: 0x9BA1A3, go: 0x3CC380, on_go: 0x08210F, edge: 0x6F777A,
    rest: [0x596063, 0x474D50, 0x383D3F, 0x2B2F31],
};

thread_local!(static NOW: Cell<Palette> = const { Cell::new(LIGHT) });

pub fn ui() -> Palette {
    NOW.get()
}

pub fn set_dark(dark: bool) {
    NOW.set(if dark { DARK } else { LIGHT });
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        macro_rules! own {
            ($($name:literal),*) => {
                match path {
                    $(concat!("diskos/", $name, ".svg") => Some(&include_bytes!(concat!("../assets/icons/", $name, ".svg"))[..]),)*
                    _ => None,
                }
            };
        }
        match own!("check", "disk", "folder", "settings", "slice", "win-close", "win-max", "win-min") {
            Some(bytes) => Ok(Some(Cow::Borrowed(bytes))),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

pub fn init(cx: &mut App) {
    cx.text_system()
        .add_fonts(vec![
            Cow::Borrowed(&include_bytes!("../assets/fonts/Inter-Regular.ttf")[..]),
            Cow::Borrowed(&include_bytes!("../assets/fonts/Inter-SemiBold.ttf")[..]),
        ])
        .expect("the bundled fonts load");
}

pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg().path(SharedString::from(format!("diskos/{name}.svg"))).size(px(size)).flex_none().text_color(rgb(color))
}

/// The logo: a disk, and the slice that can go.
pub fn mark(size: f32) -> Div {
    div().relative().flex_none().size(px(size)).child(icon("disk", size, ui().ink).absolute()).child(icon("slice", size, ui().go).absolute())
}

/// A button with words. The green one is the one thing to do next.
pub fn word(id: impl Into<ElementId>, text: impl Into<SharedString>, main: bool) -> Stateful<Div> {
    div().id(id).flex().flex_none().items_center().justify_center().h(px(if main { 42. } else { 34. })).px(px(if main { 18. } else { 12. })).rounded(px(10.)).cursor_pointer()
        .map(|d| if main { d.bg(rgb(ui().go)).text_color(rgb(ui().on_go)).font_weight(FontWeight::SEMIBOLD).hover(|s| s.opacity(0.9)) } else { d.hover(|s| s.bg(rgb(ui().line))) })
        .child(text.into())
}

pub const RING: f32 = 320.;
const OUTER: f32 = 154.;
const INNER: f32 = 106.;

/// Slices as where they start and end, in turns from the top. Each stays big enough to see.
pub fn slices(sizes: &[u64]) -> Vec<(f32, f32)> {
    const LEAST: f32 = 0.008;
    let total = sizes.iter().sum::<u64>().max(1) as f64;
    let wide: Vec<f32> = sizes.iter().map(|s| if *s == 0 { 0. } else { ((*s as f64 / total) as f32).max(LEAST) }).collect();
    let all = wide.iter().sum::<f32>().max(f32::EPSILON);
    let mut at = 0.;
    wide.iter().map(|w| {
        let from = at;
        at += w / all;
        (from, at)
    }).collect()
}

/// Which slice is at a place, seen from the middle of the ring.
pub fn slice_at(slices: &[(f32, f32)], x: f32, y: f32) -> Option<usize> {
    if !(INNER..=OUTER).contains(&x.hypot(y)) {
        return None;
    }
    let turn = (x.atan2(-y) / std::f32::consts::TAU).rem_euclid(1.);
    slices.iter().position(|(from, to)| (*from..*to).contains(&turn))
}

fn arc(center: Point<Pixels>, from: f32, to: f32, color: u32, window: &mut Window) {
    const GAP: f32 = 0.0018;
    let (from, to, radius) = (from + GAP, to - GAP, (OUTER + INNER) / 2.);
    if to <= from {
        return;
    }
    let on = |turn: f32| {
        let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
        center + point(px(sin * radius), px(-cos * radius))
    };
    let mut path = PathBuilder::stroke(px(OUTER - INNER));
    path.move_to(on(from));
    path.arc_to(point(px(radius), px(radius)), px(0.), to - from > 0.5, true, on(to));
    if let Ok(path) = path.build() {
        window.paint_path(path, rgb(color));
    }
}

pub fn ring(slices: Vec<(f32, f32, u32)>) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, (), window, _| slices.iter().for_each(|(from, to, color)| arc(bounds.center(), *from, *to, *color, window))).absolute().size_full()
}

#[cfg(test)]
mod tests {
    // GPUI has a `test` of its own, so not everything comes in.
    use super::{DARK, LIGHT, slice_at, slices};

    #[test]
    fn the_ring_is_whole_and_the_mouse_finds_its_slices() {
        let ring = slices(&[1, 500, 0, 499]);
        assert!(ring[0].1 > 0.007 && ring[2].0 == ring[2].1 && (ring[3].1 - 1.).abs() < 1e-4);
        assert_eq!(slice_at(&ring, 1., -130.), Some(0));
        assert_eq!(slice_at(&ring, 130., 0.), Some(1));
        assert_eq!(slice_at(&ring, -130., 0.), Some(3));
        assert_eq!(slice_at(&ring, 0., 20.), None);
        assert_eq!(slices(&[0, 0]), [(0., 0.); 2]);
    }

    #[test]
    fn both_looks_are_readable() {
        let light = |color: u32| [(16, 0.2126), (8, 0.7152), (0, 0.0722)].iter().map(|(shift, part)| part * ((color >> shift & 255) as f32 / 255.).powf(2.2)).sum::<f32>();
        let contrast = |a, b| { let (a, b) = (light(a), light(b)); (a.max(b) + 0.05) / (a.min(b) + 0.05) };
        for c in [LIGHT, DARK] {
            for (color, on, least) in [(c.ink, c.paper, 7.), (c.muted, c.paper, 4.5), (c.muted, c.hover, 4.5), (c.go, c.paper, 4.5), (c.on_go, c.go, 4.5), (c.edge, c.paper, 3.)] {
                assert!(contrast(color, on) >= least, "#{color:06X} on #{on:06X} has {:.2}", contrast(color, on));
            }
        }
    }
}
