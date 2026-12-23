//! The look of the window: ready themes, the colour of buttons, the glow under the mouse and the moving background.
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};

const fn c(r: u8, g: u8, b: u8) -> Color32 { Color32::from_rgb(r, g, b) }

/// A colour for buttons and selections. White text must stay readable on it (covered by a test).
pub struct Accent { pub id: &'static str, pub pl: &'static str, pub en: &'static str, pub color: Color32 }
pub const ACCENTS: [Accent; 7] = [
    Accent { id: "blue", pl: "Niebieski", en: "Blue", color: c(10, 132, 255) },
    Accent { id: "teal", pl: "Morski", en: "Teal", color: c(12, 140, 156) },
    Accent { id: "green", pl: "Zielony", en: "Green", color: c(24, 146, 84) },
    Accent { id: "orange", pl: "Pomarańczowy", en: "Orange", color: c(214, 98, 20) },
    Accent { id: "pink", pl: "Różowy", en: "Pink", color: c(224, 50, 112) },
    Accent { id: "violet", pl: "Fioletowy", en: "Violet", color: c(136, 92, 246) },
    Accent { id: "gray", pl: "Szary", en: "Gray", color: c(104, 112, 130) },
];

pub struct Theme {
    pub id: &'static str,
    pub pl: &'static str,
    pub en: &'static str,
    /// Index in [`ACCENTS`], used until the user picks another one.
    pub accent: usize,
    /// The deepest colour of the background.
    pub base: [f32; 3],
    /// What the glass panes are tinted with.
    pub pane: [f32; 3],
    /// Six soft lights with their strengths: top left, middle, top right, bottom right, bottom left, bottom.
    pub lights: [(Color32, f32); 6],
}
pub const THEMES: [Theme; 8] = [
    Theme { id: "nexus", pl: "NEXUS", en: "NEXUS", accent: 0, base: [4.0, 5.0, 12.0], pane: [22.0, 22.0, 30.0],
        lights: [(c(10, 132, 255), 0.70), (c(94, 92, 230), 0.60), (c(191, 90, 242), 0.55), (c(255, 55, 95), 0.42), (c(100, 210, 255), 0.36), (c(255, 159, 10), 0.22)] },
    Theme { id: "graphite", pl: "Grafit", en: "Graphite", accent: 0, base: [16.0, 17.0, 20.0], pane: [30.0, 31.0, 35.0],
        lights: [(c(86, 92, 104), 0.50), (c(58, 62, 72), 0.55), (c(98, 102, 112), 0.42), (c(66, 68, 78), 0.45), (c(78, 86, 96), 0.40), (c(54, 56, 62), 0.30)] },
    Theme { id: "black", pl: "Czerń", en: "Black", accent: 6, base: [0.0, 0.0, 0.0], pane: [24.0, 24.0, 27.0],
        lights: [(c(0, 0, 0), 0.0), (c(0, 0, 0), 0.0), (c(0, 0, 0), 0.0), (c(0, 0, 0), 0.0), (c(0, 0, 0), 0.0), (c(0, 0, 0), 0.0)] },
    Theme { id: "ocean", pl: "Ocean", en: "Ocean", accent: 1, base: [2.0, 10.0, 18.0], pane: [18.0, 26.0, 32.0],
        lights: [(c(0, 122, 168), 0.65), (c(16, 84, 150), 0.60), (c(20, 168, 172), 0.48), (c(24, 96, 190), 0.50), (c(40, 190, 180), 0.32), (c(90, 200, 230), 0.18)] },
    Theme { id: "forest", pl: "Las", en: "Forest", accent: 2, base: [4.0, 12.0, 9.0], pane: [21.0, 27.0, 24.0],
        lights: [(c(24, 128, 86), 0.58), (c(18, 86, 72), 0.60), (c(96, 150, 70), 0.42), (c(20, 110, 100), 0.48), (c(130, 170, 80), 0.26), (c(200, 170, 80), 0.16)] },
    Theme { id: "sunset", pl: "Zachód słońca", en: "Sunset", accent: 3, base: [14.0, 6.0, 12.0], pane: [30.0, 23.0, 28.0],
        lights: [(c(214, 84, 62), 0.58), (c(150, 50, 100), 0.56), (c(238, 140, 60), 0.46), (c(110, 50, 140), 0.52), (c(224, 72, 100), 0.36), (c(250, 180, 90), 0.24)] },
    Theme { id: "lavender", pl: "Lawenda", en: "Lavender", accent: 5, base: [9.0, 7.0, 20.0], pane: [26.0, 24.0, 35.0],
        lights: [(c(124, 96, 230), 0.60), (c(88, 76, 180), 0.58), (c(176, 130, 240), 0.46), (c(90, 90, 210), 0.48), (c(150, 170, 250), 0.30), (c(220, 160, 240), 0.18)] },
    Theme { id: "raspberry", pl: "Malina", en: "Raspberry", accent: 4, base: [14.0, 4.0, 11.0], pane: [31.0, 22.0, 28.0],
        lights: [(c(206, 44, 104), 0.56), (c(130, 32, 96), 0.58), (c(236, 96, 140), 0.42), (c(150, 40, 130), 0.50), (c(240, 120, 130), 0.30), (c(250, 170, 160), 0.18)] },
];

/// What the user picked.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(from = "Written", into = "Written")]
pub struct Look { pub theme: usize, /** `None`: the one that comes with the theme. */ pub accent: Option<usize>, /** The light that follows the mouse. */ pub glow: bool, /** The background drifts slowly. */ pub motion: bool }
impl Default for Look { fn default() -> Self { Look { theme: 0, accent: None, glow: true, motion: true } } }

/// The same with names, so that a later version can reorder or add themes.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Written { theme: String, accent: String, glow: bool, motion: bool }
impl Default for Written { fn default() -> Self { Look::default().into() } }
impl From<Look> for Written { fn from(l: Look) -> Self { Written { theme: l.theme_id().into(), accent: l.accent_id().into(), glow: l.glow, motion: l.motion } } }
impl From<Written> for Look { fn from(w: Written) -> Self { Look { theme: theme_at(&w.theme), accent: accent_at(&w.accent), glow: w.glow, motion: w.motion } } }

/// An unknown name (from a newer version) gives the usual look.
pub fn theme_at(id: &str) -> usize { THEMES.iter().position(|t| t.id == id).unwrap_or(0) }
pub fn accent_at(id: &str) -> Option<usize> { ACCENTS.iter().position(|a| a.id == id) }
impl Look {
    pub fn theme_id(self) -> &'static str { THEMES[self.theme.min(THEMES.len() - 1)].id }
    pub fn accent_id(self) -> &'static str { self.accent.and_then(|a| ACCENTS.get(a)).map_or("auto", |a| a.id) }
    pub fn theme(self) -> &'static Theme { &THEMES[self.theme.min(THEMES.len() - 1)] }
    pub fn color(self) -> Color32 { ACCENTS[self.accent.unwrap_or(self.theme().accent).min(ACCENTS.len() - 1)].color }
}

/// The look in use, packed so that drawing code can read it anywhere without a lock. Zero is the usual look.
static NOW: AtomicU32 = AtomicU32::new(0);
pub fn set(l: Look) { NOW.store(l.theme as u32 | (l.accent.map_or(0, |a| a as u32 + 1)) << 8 | (!l.glow as u32) << 16 | (!l.motion as u32) << 17, Ordering::Relaxed); }
pub fn now() -> Look { unpack(NOW.load(Ordering::Relaxed)) }
fn unpack(v: u32) -> Look { Look { theme: (v & 0xff) as usize, accent: (v >> 8 & 0xff).checked_sub(1).map(|a| a as usize), glow: v & 1 << 16 == 0, motion: v & 1 << 17 == 0 } }
/// The colour of buttons and selections.
pub fn accent() -> Color32 { now().color() }

#[cfg(test)]
mod tests {
    use super::*;
    fn luminance(c: Color32) -> f32 {
        let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }
    #[test]
    fn white_text_is_readable_on_every_accent() {
        for a in &ACCENTS { let ratio = 1.05 / (luminance(a.color) + 0.05); assert!(ratio >= 3.4, "{}: {ratio:.2}", a.id); }
    }
    #[test]
    fn a_look_survives_saving() {
        assert_eq!(unpack(0), Look::default());
        for (i, t) in THEMES.iter().enumerate() {
            assert_eq!(theme_at(t.id), i);
            assert!(t.accent < ACCENTS.len());
            let l = Look { theme: i, accent: (i % 2 == 0).then_some(i % ACCENTS.len()), glow: i % 3 == 0, motion: i % 2 == 0 };
            assert_eq!(serde_json::from_str::<Look>(&serde_json::to_string(&l).unwrap()).unwrap(), l);
        }
        // names from a newer version, or missing ones, fall back to the usual look
        assert_eq!(serde_json::from_str::<Look>(r#"{"theme":"neon","accent":"gold"}"#).unwrap(), Look::default());
    }
}
