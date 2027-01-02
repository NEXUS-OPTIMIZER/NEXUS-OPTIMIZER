//! NEXUS user interface — "liquid glass" theme in the style of Apple's Settings app.
//! Translucent glass panels float over a slowly drifting colour field; every animation is
//! driven by springs / exponential smoothing so nothing snaps. All system-changing logic stays
//! in `main.rs`; this module only decides what to show and asks for confirmation first.
use super::*;
use eframe::egui::{
    self,
    epaint::{PathStroke, Shadow},
    text::LayoutJob,
    Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Id, Layout, Margin, Painter, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use std::sync::atomic::AtomicI32;
use crate::scripts::{Kind as ScriptKind, Target};
use crate::lang::{self, tx, Lang};
use crate::theme::{self, accent, Look, Theme};

/// Every text on the screen is made here, so it always goes through the translation.
struct RichText;
#[allow(clippy::new_ret_no_self)]
impl RichText { fn new(t: impl Into<String>) -> egui::RichText { egui::RichText::new(tx(t)) } }

#[path = "ui_tweaks.rs"]
mod tweaks_ui;
pub use tweaks_ui::TweaksUi;
#[path = "ui_nettest.rs"]
mod nettest_ui;
pub use nettest_ui::NetUi;
#[path = "ui_scripts.rs"]
mod scripts_ui;
pub use scripts_ui::ScriptsUi;
#[path = "ui_stress.rs"]
mod stress_ui;
pub use stress_ui::StressUi;
#[path = "ui_gaming.rs"]
mod gaming_ui;
pub use gaming_ui::GamesUi;
#[path = "ui_crashes.rs"]
mod crashes_ui;
#[path = "ui_restart.rs"]
mod restart_ui;
pub use crashes_ui::CrashUi;
#[path = "ui_feedback.rs"]
mod feedback_ui;
pub use feedback_ui::FeedbackUi;
#[path = "ui_memory.rs"]
mod memory_ui;
pub use memory_ui::MemoryUi;
#[path = "ui_load.rs"]
mod load_ui;
pub use load_ui::LoadUi;
#[path = "ui_look.rs"]
mod look_ui;
#[path = "ui_config.rs"]
mod config_ui;
pub use config_ui::ConfigUi;

// ───────────────────────────── palette (Apple dark system colours) ─────────────────────────────
pub const TEXT: Color32 = Color32::from_rgb(245, 245, 247);
pub const MUTED: Color32 = Color32::from_rgb(190, 192, 204);
pub const DIM: Color32 = Color32::from_rgb(150, 152, 166);
pub const BLUE: Color32 = Color32::from_rgb(10, 132, 255);
pub const GREEN: Color32 = Color32::from_rgb(48, 209, 88);
pub const ORANGE: Color32 = Color32::from_rgb(255, 159, 10);
pub const RED: Color32 = Color32::from_rgb(255, 69, 58);
pub const PURPLE: Color32 = Color32::from_rgb(191, 90, 242);
pub const PINK: Color32 = Color32::from_rgb(255, 55, 95);
pub const TEAL: Color32 = Color32::from_rgb(100, 210, 255);
pub const INDIGO: Color32 = Color32::from_rgb(94, 92, 230);
pub const YELLOW: Color32 = Color32::from_rgb(255, 204, 0);
pub const GRAY: Color32 = Color32::from_rgb(142, 142, 147);
pub const MINT: Color32 = Color32::from_rgb(99, 230, 190);
/// Semi-transparent black used for inset wells (premultiplied).
const INSET: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 90);
const SEP: Color32 = Color32::from_rgba_premultiplied(22, 22, 22, 22);

/// Names of recommendations that NEXUS can apply automatically (with backup + verification).
pub const SUPPORTED_TWEAKS: [&str; 5] = [
    "Włącz Gaming Mode",
    "Włącz plan wysokiej wydajności",
    "Wyłącz akcelerację myszy",
    "Skróć opóźnienie menu Windows",
    "Zwolnij miejsce na dysku",
];

const CATEGORIES: [&str; 15] = [
    "Windows i system", "Gaming i opóźnienia", "Grafika i GPU", "CPU i procesor", "RAM i pamięć", "Dyski i pliki",
    "Sieć i ping", "Sterowniki", "Bezpieczeństwo", "Prywatność", "Zasilanie i temperatury", "Monitor i obraz", "Audio",
    "Aplikacje i autostart", "Diagnostyka i stabilność",
];

// ───────────────────────────── state types ─────────────────────────────
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    Dashboard, Recommendations, Activity, System, Hardware, Drivers, Library, Gaming, Apps, Network, Storage, Monitor,
    Benchmark, Privacy, Recovery, Updates, Tweaks,
    // each of these used to be a sub-tab; now every one has its own place in the menu
    Fps, GpuTune, Fans, Cs2, GamePing, Stability, Crashes, Bios,
    Look, Config, Miners,
}

impl Page {
    fn icon(self) -> (&'static str, Color32) {
        match self {
            Page::Dashboard => ("🏠", BLUE), Page::Recommendations => ("✨", PURPLE), Page::Activity => ("📜", GRAY),
            Page::System => ("🖥", INDIGO), Page::Hardware => ("🔩", TEAL), Page::Drivers => ("🔧", ORANGE),
            Page::Library => ("📚", BLUE), Page::Gaming => ("🎮", PINK), Page::Apps => ("📦", YELLOW),
            Page::Network => ("🌐", BLUE), Page::Storage => ("🗑", GREEN), Page::Monitor => ("📈", RED),
            Page::Benchmark => ("⏱", ORANGE), Page::Privacy => ("🔒", INDIGO), Page::Recovery => ("♻", MINT),
            Page::Updates => ("⬇", GRAY), Page::Tweaks => ("🎚", GREEN),
            Page::Fps => ("📊", GREEN), Page::GpuTune => ("⚡", PINK), Page::Fans => ("🌀", TEAL), Page::Cs2 => ("🎯", ORANGE),
            Page::GamePing => ("📡", BLUE), Page::Stability => ("🔥", RED), Page::Crashes => ("⚠", ORANGE), Page::Bios => ("💾", INDIGO),
            Page::Look => ("🎨", PURPLE), Page::Config => ("📁", TEAL), Page::Miners => ("🔎", ORANGE),
        }
    }
    pub(super) const ALL: [Page; 28] = [
        Page::Dashboard, Page::Recommendations, Page::Activity, Page::System, Page::Hardware, Page::Drivers, Page::Library, Page::Gaming, Page::Apps,
        Page::Network, Page::Storage, Page::Monitor, Page::Benchmark, Page::Privacy, Page::Recovery, Page::Updates, Page::Tweaks,
        Page::Fps, Page::GpuTune, Page::Fans, Page::Cs2, Page::GamePing, Page::Stability, Page::Crashes, Page::Bios, Page::Look, Page::Config, Page::Miners,
    ];
    /// The sub-tab of the Gaming screens that draws this page.
    pub(super) fn gaming_tab(self) -> Option<usize> {
        match self { Page::Gaming => Some(0), Page::Fps => Some(1), Page::GpuTune => Some(2), Page::Fans => Some(3), Page::Cs2 => Some(4), _ => None }
    }
    pub(super) fn from_gaming_tab(i: usize) -> Page { [Page::Gaming, Page::Fps, Page::GpuTune, Page::Fans, Page::Cs2][i.min(4)] }
    /// The sub-tab of the hardware test screens that draws this page.
    pub(super) fn stress_tab(self) -> Option<usize> {
        match self { Page::Stability => Some(0), Page::Benchmark => Some(1), Page::Crashes => Some(2), Page::Bios => Some(3), _ => None }
    }
    pub(super) fn from_stress_tab(i: usize) -> Page { [Page::Stability, Page::Benchmark, Page::Crashes, Page::Bios][i.min(3)] }
    /// Extra words the menu search understands, so "oc" or "bsod" finds the right place.
    fn keywords(self) -> &'static str {
        match self {
            Page::GpuTune => "oc overclock overclocking undervolt undervolting podkręcanie podkrecanie karta gpu nvidia zegar clock msi afterburner skrót skrot skróty shortcut shortcuts stream deck cicho quiet",
            Page::Fans => "wentylatory fan fans krzywa curve rpm obroty chłodzenie cooling temperatura",
            Page::Fps => "fps klatki frames 1% low frametime czas klatki licznik counter overlay obs nagrywanie nagrania recording stream transmisja capframex csv",
            Page::Cs2 => "cs2 counter-strike cs go config configi pro gracze players hltv crosshair celownik",
            Page::GamePing => "ping lag opóźnienie latency serwery servers faceit valorant fortnite",
            Page::Benchmark => "benchmark wynik score szybkość speed wydajność performance test",
            Page::Stability => "stress test stabilność stability occt prime95 obciążenie load błędy errors vram",
            Page::Crashes => "bsod niebieski ekran blue screen awaria crash restart zawieszenie",
            Page::Bios => "bios xmp expo ram pamięć memory procesor cpu rebar resizable bar uefi",
            Page::Monitor => "monitor temperatura temperature zegary clocks obciążenie usage na żywo live",
            Page::Miners => "koparka koparki kopanie kryptowaluty krypto bitcoin monero miner miners mining crypto wirus virus malware menedżer menedzer zadań zadan task manager głośny glosny loud czujka watch obciążenie load",
            Page::Network => "sieć network internet dns prędkość speed test łącza wifi",
            Page::Storage => "czyszczenie cleanup temp śmieci junk miejsce space dysk disk cache ram pamięć memory kompaktowanie kompaktuj compact zwolnij free",
            Page::Apps => "autostart startup aplikacje apps programy",
            Page::Recovery => "cofnij undo kopia backup przywróć restore",
            Page::Tweaks => "tweaki tweaks ustawienia settings rejestr registry",
            Page::Library => "biblioteka library skrypty scripts naprawy fixes",
            Page::Gaming => "gry games profil profile game mode tryb gry dvr anticheat antycheat vanguard faceit valorant battlefield cod warzone fortnite secure boot tpm iommu vbs",
            Page::Hardware => "sprzęt hardware podzespoły components",
            Page::Drivers => "sterowniki drivers aktualizacja",
            Page::Updates => "aktualizacje updates wersja version",
            Page::Look => "wygląd wyglad motyw motywy theme themes kolor kolory color colors bloom poświata poswiata glow tło background appearance",
            Page::Config => "konfiguracja configuration config konfig plik file eksport export import przenieś przenies pendrive udostępnij share",
            _ => "",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level { Info, Step, Ok, Warn, Err }

pub struct LogEntry { pub ts: i64, pub level: Level, pub text: String }
impl LogEntry { pub fn at(&self) -> String { clock_at(self.ts) } }
pub struct Toast { pub level: Level, pub title: String, pub text: String, pub born: Option<f64> }

#[derive(Clone, Copy, PartialEq)]
pub enum BgKind { Config, Tweaks, Script, Checkup, Maintenance, Setup, Engine, Restart }
/// A long-running change executed off the UI thread so the window never freezes.
pub struct BgTask { pub label: String, pub kind: BgKind, pub names: Vec<String>, pub rx: Receiver<Result<String, String>> }

impl Level {
    fn color(self) -> Color32 { match self { Level::Info => BLUE, Level::Step => GRAY, Level::Ok => GREEN, Level::Warn => ORANGE, Level::Err => RED } }
    fn icon(self) -> &'static str { match self { Level::Info => "ℹ", Level::Step => "›", Level::Ok => "✔", Level::Warn => "⚠", Level::Err => "✖" } }
}

/// Classifies a free-form result message from the backend.
pub fn level_of(s: &str) -> Level {
    let l = s.to_lowercase();
    if l.contains("nie udało") || l.contains("niepowodzenie") || l.contains("błąd") || l.contains("nie powiod") || l.contains("nie można") || l.contains("nie potwierdził") || l.contains("failed") {
        Level::Err
    } else if l.contains("uwaga") || l.contains("brak") || l.contains("częściowo") {
        Level::Warn
    } else {
        Level::Ok
    }
}

static TZ_OFFSET_MIN: AtomicI32 = AtomicI32::new(0);
fn now_secs() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }
/// Formats a UNIX timestamp as local HH:MM:SS (the UTC offset is resolved in the background at startup).
fn clock_at(ts: i64) -> String {
    let secs = ts + TZ_OFFSET_MIN.load(Ordering::Relaxed) as i64 * 60;
    let s = secs.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

// ───────────────────────────── setup: fonts, style, icon ─────────────────────────────
/// Puts a look on the whole window: drawing code reads it from [`theme`], egui's own widgets from their style.
pub fn put_on(ctx: &egui::Context, look: Look) {
    theme::set(look);
    let a = look.color();
    ctx.style_mut(|s| {
        let v = &mut s.visuals;
        v.hyperlink_color = lerp_color(a, Color32::WHITE, if a == BLUE { 0.0 } else { 0.35 });
        v.selection.bg_fill = alpha(a, 0.45);
        v.selection.stroke = Stroke::new(1.0_f32, a);
        v.text_cursor.stroke = Stroke::new(2.0_f32, a);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, alpha(a, 0.8));
    });
}
pub fn setup(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let load = |file: &str| std::fs::read(format!("{windir}\\Fonts\\{file}")).ok();
    let mut proportional = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold_family = proportional.clone();
    let mut heavy_family = proportional.clone();
    if let Some(bytes) = load("segoeui.ttf") {
        fonts.font_data.insert("segoe".into(), Arc::new(egui::FontData::from_owned(bytes)));
        proportional.insert(0, "segoe".into());
        bold_family.insert(0, "segoe".into());
        heavy_family.insert(0, "segoe".into());
    }
    if let Some(bytes) = load("seguisb.ttf").or_else(|| load("segoeuib.ttf")) {
        fonts.font_data.insert("segoe_bold".into(), Arc::new(egui::FontData::from_owned(bytes)));
        bold_family.insert(0, "segoe_bold".into());
    }
    if let Some(bytes) = load("segoeuib.ttf").or_else(|| load("seguisb.ttf")) {
        fonts.font_data.insert("segoe_heavy".into(), Arc::new(egui::FontData::from_owned(bytes)));
        heavy_family.insert(0, "segoe_heavy".into());
    }
    if let Some(bytes) = load("seguisym.ttf") {
        fonts.font_data.insert("segoe_symbol".into(), Arc::new(egui::FontData::from_owned(bytes)));
        proportional.push("segoe_symbol".into());
        bold_family.push("segoe_symbol".into());
        heavy_family.push("segoe_symbol".into());
    }
    if let Some(bytes) = load("consola.ttf") {
        fonts.font_data.insert("consolas".into(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "consolas".into());
    }
    fonts.families.insert(FontFamily::Proportional, proportional);
    fonts.families.insert(FontFamily::Name("bold".into()), bold_family);
    fonts.families.insert(FontFamily::Name("heavy".into()), heavy_family);
    ctx.set_fonts(fonts);

    ctx.style_mut(|s| {
        use egui::TextStyle;
        s.visuals = egui::Visuals::dark();
        let v = &mut s.visuals;
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = Color32::from_rgb(30, 30, 38);
        v.extreme_bg_color = Color32::from_rgba_premultiplied(0, 0, 0, 70);
        v.faint_bg_color = Color32::from_white_alpha(10);
        v.code_bg_color = INSET;
        v.window_stroke = Stroke::new(1.0_f32, Color32::from_white_alpha(26));
        v.window_corner_radius = CornerRadius::same(22);
        v.menu_corner_radius = CornerRadius::same(14);
        v.window_shadow = Shadow { offset: [0, 18], blur: 50, spread: 0, color: Color32::from_black_alpha(170) };
        v.popup_shadow = Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(150) };
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, SEP);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.noninteractive.corner_radius = CornerRadius::same(10);
        for (w, fill, stroke) in [
            (&mut v.widgets.inactive, Color32::from_white_alpha(16), Color32::from_white_alpha(18)),
            (&mut v.widgets.hovered, Color32::from_white_alpha(26), Color32::from_white_alpha(40)),
            (&mut v.widgets.active, Color32::from_white_alpha(34), alpha(accent(), 0.8)),
            (&mut v.widgets.open, Color32::from_white_alpha(26), Color32::from_white_alpha(40)),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0_f32, stroke);
            w.fg_stroke = Stroke::new(1.4_f32, TEXT);
            w.corner_radius = CornerRadius::same(10);
            w.expansion = 0.0;
        }
        s.spacing.item_spacing = vec2(10.0, 10.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.scroll.floating = true;
        s.spacing.scroll.bar_width = 8.0;
        // longer, eased wheel scrolling (glides instead of stepping)
        s.scroll_animation = egui::style::ScrollAnimation { points_per_second: 1600.0, duration: egui::Rangef::new(0.28, 0.5) };
        s.animation_time = 0.22;
        s.text_styles.insert(TextStyle::Heading, FontId::new(26.0, bf()));
        s.text_styles.insert(TextStyle::Body, FontId::proportional(15.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(15.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.5));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));
    });

    // Local time offset for the activity log (std has no timezone support).
    thread::spawn(|| {
        if let Ok(o) = powershell_command()
            .args(["-NoProfile", "-NonInteractive", "-Command", "[int][TimeZoneInfo]::Local.GetUtcOffset([DateTime]::Now).TotalMinutes"])
            .output()
        {
            if let Ok(v) = String::from_utf8_lossy(&o.stdout).trim().parse::<i32>() {
                TZ_OFFSET_MIN.store(v, Ordering::Relaxed);
            }
        }
    });
}

/// Procedurally rasterised window icon (same hexagon "N" mark as the in-app logo).
pub fn app_icon() -> egui::IconData {
    egui::IconData { rgba: icon_rgba(64), width: 64, height: 64 }
}

/// Builds a Windows `.ico` (16–256 px, 32-bit) from the same procedural logo. Embedded into the EXE by `build.rs`
/// (via `assets/nexus.ico`) so the taskbar, desktop shortcut and Explorer show the NEXUS mark.
/// Regenerate with `cargo test write_app_icon -- --ignored`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn icon_ico() -> Vec<u8> {
    let sizes = [16usize, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let images: Vec<Vec<u8>> = sizes.iter().map(|&n| {
        let rgba = icon_rgba(n);
        let mask_row = n.div_ceil(32) * 4;
        let mut d = Vec::with_capacity(40 + n * n * 4 + mask_row * n);
        for v in [40u32, n as u32, (2 * n) as u32] { d.extend_from_slice(&v.to_le_bytes()); }
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&32u16.to_le_bytes());
        for v in [0u32, (n * n * 4 + mask_row * n) as u32, 0, 0, 0, 0] { d.extend_from_slice(&v.to_le_bytes()); }
        for y in (0..n).rev() {
            for x in 0..n {
                let i = (y * n + x) * 4;
                d.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
            }
        }
        d.extend(std::iter::repeat_n(0u8, mask_row * n));
        d
    }).collect();
    let mut out = Vec::new();
    for v in [0u16, 1, sizes.len() as u16] { out.extend_from_slice(&v.to_le_bytes()); }
    let mut offset = 6 + 16 * sizes.len();
    for (&n, img) in sizes.iter().zip(&images) {
        let dim = if n >= 256 { 0 } else { n as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += img.len();
    }
    for img in images { out.extend(img); }
    out
}

/// The logo rasterised at `n`×`n` pixels (RGBA, 4×4 supersampled).
pub fn icon_rgba(n: usize) -> Vec<u8> {
    const SS: usize = 4;
    let mut rgba = vec![0u8; n * n * 4];
    let c = n as f32 / 2.0;
    let r = c - (n as f32 / 40.0).max(0.6);
    let n_pts = n_points(pos2(c, c), r);
    let stroke = (r * 0.085).max(0.8);
    for y in 0..n {
        for x in 0..n {
            let mut acc = [0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let p = pos2(x as f32 + (sx as f32 + 0.5) / SS as f32, y as f32 + (sy as f32 + 0.5) / SS as f32);
                    let grad = lerp_color(TEAL, PURPLE, ((p.x - (c - r)) / (2.0 * r)).clamp(0.0, 1.0));
                    let col = if !in_hex(p, pos2(c, c), r) {
                        None
                    } else if near_polyline(p, &n_pts, stroke) {
                        Some(grad)
                    } else if in_hex(p, pos2(c, c), r * 0.80) {
                        Some(Color32::from_rgb(14, 14, 22))
                    } else {
                        Some(grad)
                    };
                    if let Some(col) = col {
                        acc[0] += col.r() as f32;
                        acc[1] += col.g() as f32;
                        acc[2] += col.b() as f32;
                        acc[3] += 255.0;
                    }
                }
            }
            let i = (y * n + x) * 4;
            if acc[3] > 0.0 {
                let k = 255.0 / acc[3];
                rgba[i] = (acc[0] * k) as u8;
                rgba[i + 1] = (acc[1] * k) as u8;
                rgba[i + 2] = (acc[2] * k) as u8;
                rgba[i + 3] = (acc[3] / (SS * SS) as f32) as u8;
            }
        }
    }
    rgba
}

fn in_hex(p: Pos2, c: Pos2, r: f32) -> bool {
    let dx = (p.x - c.x).abs();
    let dy = (p.y - c.y).abs();
    dx <= r * 0.866 && dy <= r - dx / 3f32.sqrt()
}
fn near_polyline(p: Pos2, pts: &[Pos2], half_width: f32) -> bool {
    pts.windows(2).any(|w| {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0);
        (a + ab * t - p).length() <= half_width
    })
}
fn hex_points(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..6).map(|i| { let a = (-90.0f32 + 60.0 * i as f32).to_radians(); pos2(c.x + r * a.cos(), c.y + r * a.sin()) }).collect()
}
fn n_points(c: Pos2, r: f32) -> Vec<Pos2> {
    let (w, h) = (r * 0.30, r * 0.34);
    vec![pos2(c.x - w, c.y + h), pos2(c.x - w, c.y - h), pos2(c.x + w, c.y + h), pos2(c.x + w, c.y - h)]
}

// ───────────────────────────── motion: springs & smoothing ─────────────────────────────
fn frame_dt(ctx: &egui::Context) -> f32 { ctx.input(|i| i.stable_dt).clamp(0.001, 0.05) }

/// Exponential smoothing towards `target` (frame-rate independent). `speed` ≈ 1/time-constant.
fn smooth(ctx: &egui::Context, id: Id, target: f32, speed: f32) -> f32 {
    let dt = frame_dt(ctx);
    let (v, moving) = ctx.data_mut(|d| {
        let v = d.get_temp_mut_or(id, target);
        *v += (target - *v) * (1.0 - (-speed * dt).exp());
        let moving = (*v - target).abs() > 0.0008 * (1.0 + target.abs());
        if !moving { *v = target; }
        (*v, moving)
    });
    if moving { ctx.request_repaint(); }
    v
}

/// Slightly under-damped spring (a tiny, Apple-like overshoot). `tol` is the settle tolerance in target units.
fn spring(ctx: &egui::Context, id: Id, target: f32, tol: f32) -> f32 {
    let dt = frame_dt(ctx);
    let (x, moving) = ctx.data_mut(|d| {
        let s = d.get_temp_mut_or(id, [target, 0.0f32]);
        let (k, c) = (210.0f32, 23.0f32);
        let steps = 4;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let a = k * (target - s[0]) - c * s[1];
            s[1] += a * h;
            s[0] += s[1] * h;
        }
        let moving = (s[0] - target).abs() > tol || s[1].abs() > tol * 4.0;
        if !moving { s[0] = target; s[1] = 0.0; }
        (s[0], moving)
    });
    if moving { ctx.request_repaint(); }
    x
}

fn ease_out(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); 1.0 - (1.0 - t).powi(4) }

// ───────────────────────────── drawing primitives ─────────────────────────────
pub fn bf() -> FontFamily { FontFamily::Name("bold".into()) }
pub fn hf() -> FontFamily { FontFamily::Name("heavy".into()) }
fn bold(text: impl Into<String>, size: f32) -> egui::RichText { RichText::new(text).family(bf()).size(size) }
/// Large-title style: heavy weight with tight tracking (SF Pro Display feel).
fn heavy(text: impl Into<String>, size: f32) -> egui::RichText { RichText::new(text).family(hf()).size(size).extra_letter_spacing(-size * 0.018) }
fn alpha(c: Color32, a: f32) -> Color32 { c.gamma_multiply(a.clamp(0.0, 1.0)) }
fn white(a: f32) -> Color32 { Color32::from_white_alpha((a.clamp(0.0, 1.0) * 255.0) as u8) }
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}
fn cr(r: f32) -> CornerRadius { CornerRadius::same(r.clamp(0.0, 255.0) as u8) }
fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>().trim_end()) }
}

fn rounded_points(rect: Rect, r: f32) -> Vec<Pos2> {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let corners = [
        (rect.right() - r, rect.bottom() - r, 0.0f32),
        (rect.left() + r, rect.bottom() - r, 90.0),
        (rect.left() + r, rect.top() + r, 180.0),
        (rect.right() - r, rect.top() + r, 270.0),
    ];
    let mut pts = Vec::with_capacity(28);
    for (cx, cy, start) in corners {
        for i in 0..=6 {
            let a = (start + i as f32 * 15.0).to_radians();
            pts.push(pos2(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    pts
}

/// Gradient inside a rounded rectangle (horizontal or vertical).
fn grad_shape(rect: Rect, radius: f32, a: Color32, b: Color32, vertical: bool) -> Shape {
    if rect.width() <= 0.5 || rect.height() <= 0.5 { return Shape::Noop; }
    let pts = rounded_points(rect, radius);
    let col = |p: Pos2| if vertical { lerp_color(a, b, (p.y - rect.top()) / rect.height()) } else { lerp_color(a, b, (p.x - rect.left()) / rect.width()) };
    let mut mesh = egui::Mesh::default();
    let c = rect.center();
    mesh.colored_vertex(c, col(c));
    for q in &pts { mesh.colored_vertex(*q, col(*q)); }
    let n = pts.len() as u32;
    for i in 0..n { mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n); }
    Shape::mesh(mesh)
}

fn draw_arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, stroke: Stroke) {
    let n = ((a1 - a0).abs() * 16.0).max(2.0) as usize;
    let pts: Vec<Pos2> = (0..=n).map(|i| { let a = a0 + (a1 - a0) * i as f32 / n as f32; pos2(c.x + r * a.cos(), c.y + r * a.sin()) }).collect();
    p.add(Shape::line(pts, stroke));
}

/// One soft light of the wallpaper: centre, radius, colour (0..255 rgb), strength.
type Blob = (Pos2, f32, [f32; 3], f32);

/// The wallpaper is an analytic function, so glass panes can sample (and "refract") exactly what lies beneath them.
fn scene_blobs(r: Rect, t: f32, theme: &Theme) -> [Blob; 6] {
    // where each light sits, how far it reaches and how fast it drifts
    const PLACES: [(f32, f32, f32, f32); 6] = [(0.10, 0.06, 0.72, 0.050), (0.55, 0.42, 0.55, 0.031), (0.94, 0.10, 0.60, 0.037), (0.84, 1.00, 0.56, 0.043), (0.04, 0.98, 0.52, 0.027), (0.46, 1.08, 0.38, 0.034)];
    let size = r.width().max(r.height());
    let mut out = [(Pos2::ZERO, 1.0, [0.0; 3], 0.0); 6];
    for (i, ((fx, fy, rad, sp), (c, a))) in PLACES.into_iter().zip(theme.lights).enumerate() {
        let ph = i as f32 * 1.7;
        let cx = r.left() + r.width() * (fx + 0.08 * (t * sp * 1.3 + ph).sin());
        let cy = r.top() + r.height() * (fy + 0.08 * (t * sp + ph).cos());
        let rr = size * rad * (1.0 + 0.06 * (t * sp * 0.8 + ph).sin());
        out[i] = (pos2(cx, cy), rr, [c.r() as f32, c.g() as f32, c.b() as f32], a);
    }
    out
}
fn scene(ctx: &egui::Context) -> [Blob; 6] {
    let look = theme::now();
    scene_blobs(ctx.screen_rect(), if look.motion { ctx.input(|i| i.time) as f32 } else { 0.0 }, look.theme())
}

/// Wallpaper colour at a point (rgb 0..255).
fn bg_rgb(blobs: &[Blob], base: [f32; 3], p: Pos2) -> [f32; 3] {
    let mut c = base;
    for (bc, r, col, a) in blobs {
        let k = (p - *bc).length() / r;
        if k < 1.0 {
            let w = a * (1.0 - k * k).powi(2);
            for (cj, colj) in c.iter_mut().zip(col.iter()) { *cj = colj * w + *cj * (1.0 - w); }
        }
    }
    c.map(|v| v * 0.80)
}
fn rgb(c: [f32; 3]) -> Color32 { Color32::from_rgb(c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8) }

/// The living wallpaper behind the glass (smooth grid mesh, slow Lissajous drift).
fn paint_aurora(p: &Painter, r: Rect, blobs: &[Blob], base: [f32; 3]) { p.add(aurora_mesh(r, 0.0, blobs, base, 44, 28)); }
fn aurora_mesh(r: Rect, radius: f32, blobs: &[Blob], base: [f32; 3], nx: u32, ny: u32) -> Shape {
    let mut mesh = egui::Mesh::default();
    for y in 0..=ny {
        for x in 0..=nx {
            let q = pos2(r.left() + r.width() * x as f32 / nx as f32, r.top() + r.height() * y as f32 / ny as f32);
            mesh.colored_vertex(if radius > 0.0 { clamp_rrect(q, r, radius) } else { q }, rgb(bg_rgb(blobs, base, q)));
        }
    }
    for y in 0..ny {
        for x in 0..nx {
            let i = y * (nx + 1) + x;
            mesh.add_triangle(i, i + 1, i + nx + 2);
            mesh.add_triangle(i, i + nx + 2, i + nx + 1);
        }
    }
    Shape::mesh(mesh)
}

// ───────────────────────────── native glass for the overlay window ─────────────────────────────
#[cfg(windows)]
mod win_glass {
    use std::ffi::c_void;
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const c_void, size: u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    }
    fn set(hwnd: isize, attr: u32, value: i32) -> bool {
        // SAFETY: `value` lives for the duration of the call and its size is passed explicitly.
        unsafe { DwmSetWindowAttribute(hwnd, attr, &value as *const i32 as *const c_void, 4) == 0 }
    }
    /// Finds the window by title, strips the caption styles and enables dark mode. The window itself stays
    /// per-pixel transparent (no blur), so the background is seen clearly through the glass.
    /// `None` = window not created yet (retry next frame); otherwise the window handle.
    pub fn apply(title: &str) -> Option<isize> {
        // only windows of this process (another NEXUS copy may have a window with the same title)
        let hwnd = crate::tray::own_window(title)?;
        // Drop caption/system-menu/min/max styles: with a transparent client area Windows would otherwise
        // paint its caption buttons through the glass.
        const GWL_STYLE: i32 = -16;
        // CAPTION | SYSMENU | THICKFRAME | MINIMIZEBOX | MAXIMIZEBOX — the thick frame is what gives the window
        // its square system shadow/border, which showed as square corners around the rounded glass
        const STRIP: isize = 0x00C0_0000 | 0x0008_0000 | 0x0004_0000 | 0x0002_0000 | 0x0001_0000;
        // SAFETY: plain Win32 calls on a window handle owned by this process.
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            SetWindowLongPtrW(hwnd, GWL_STYLE, style & !STRIP);
            SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0004 | 0x0010 | 0x0020); // NOSIZE|NOMOVE|NOZORDER|NOACTIVATE|FRAMECHANGED
        }
        set(hwnd, 2, 1); // DWMWA_NCRENDERING_POLICY = DWMNCRP_DISABLED: no system frame, border or drop shadow
        set(hwnd, 20, 1); // DWMWA_USE_IMMERSIVE_DARK_MODE
        set(hwnd, 33, 1); // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND (we draw our own rounded glass)
        set(hwnd, 34, -2); // DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE (no Windows 11 border line)
        Some(hwnd)
    }
}
#[cfg(not(windows))]
mod win_glass {
    pub fn apply(_title: &str) -> Option<isize> { Some(0) }
}

/// Size (points) of the tray mini-monitor.
const TRAY_POPUP_SIZE: [f32; 2] = [340.0, 276.0];

/// Places the tray popup centred above the tray icon (or below it if the taskbar is at the top).
fn tray_popup_pos(ctx: &egui::Context, a: [i32; 4]) -> [f32; 2] {
    let ppp = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(1.0).max(0.5);
    let mon = ctx.input(|i| i.viewport().monitor_size).unwrap_or(vec2(1920.0, 1080.0));
    let [w, h] = TRAY_POPUP_SIZE;
    let cx = (a[0] + a[2]) as f32 / 2.0 / ppp;
    let (top, bottom) = (a[1] as f32 / ppp, a[3] as f32 / ppp);
    let x = (cx - w / 2.0).clamp(8.0, (mon.x - w - 8.0).max(8.0));
    let y = if top > mon.y / 2.0 { top - h - 14.0 } else { bottom + 14.0 };
    [x, y]
}

/// Soft dark halo behind a line of text (a "text shadow") so it stays legible on any background
/// without tinting the whole glass.
fn text_halo(r: Rect) -> Shape {
    Shape::from(Shadow { offset: [0, 1], blur: 22, spread: 0, color: Color32::from_black_alpha(95) }.as_shape(r.shrink2(vec2(6.0, 4.0)), cr(10.0)))
}

/// Finish for the refracting glass: the optics are already real, so only a whisper of tint (user slider),
/// a faint top sheen and a thin specular rim — no bright frame, no smoke.
fn paint_glass_finish(p: &Painter, r: Rect, radius: f32, tint: f32) {
    let tint = tint.clamp(0.0, 1.0);
    let c = r.center();
    let (hw, hh) = ((r.width() / 2.0).max(1.0), (r.height() / 2.0).max(1.0));
    let light = vec2(-0.5, -0.866);
    if tint > 0.0 { p.rect_filled(r, cr(radius), Color32::from_rgba_unmultiplied(10, 12, 20, (150.0 * tint) as u8)); }
    p.add(grad_shape(Rect::from_min_max(r.min, pos2(r.right(), r.top() + r.height() * 0.35)), radius, white(0.045), Color32::TRANSPARENT, true));
    // thin inner glint just inside the rim (light travelling along the curved edge)
    p.add(Shape::closed_line(rounded_points(r.shrink(1.5), radius - 1.5), PathStroke::new_uv(1.0_f32, move |_r, q| {
        let d = vec2((q.x - c.x) / hw, (q.y - c.y) / hh).normalized().dot(light);
        white(0.10 * d.max(0.0).powi(2) + 0.06 * (-d).max(0.0).powi(3))
    })));
    // specular rim: bright only where the light hits, almost invisible elsewhere
    p.add(Shape::closed_line(rounded_points(r.shrink(0.5), radius), PathStroke::new_uv(1.0_f32, move |_r, q| {
        let d = vec2((q.x - c.x) / hw, (q.y - c.y) / hh).normalized().dot(light);
        white(0.05 + 0.42 * d.max(0.0).powi(5) + 0.22 * (-d).max(0.0).powi(6))
    })));
}

/// Clear "liquid glass" slab (like iOS widgets / the macOS Tahoe dock) for a window that is truly transparent:
/// the background stays sharp and visible, the glass shows itself through optics only:
/// a soft legibility scrim behind the content, a faint tint, light catching the upper surface,
/// a thick bright edge band (the glass "thickness") lit from the top-left with a bounce on the bottom-right,
/// and a crisp specular rim. `tint` 0..1 = how dense the glass is (0 = almost clear).
fn paint_clear_glass(p: &Painter, r: Rect, radius: f32, tint: f32) {
    let tint = tint.clamp(0.0, 1.0);
    let c = r.center();
    let (hw, hh) = ((r.width() / 2.0).max(1.0), (r.height() / 2.0).max(1.0));
    let light = vec2(-0.5, -0.866);
    // faint body tint (text legibility comes from per-line halos, not from smoking the whole glass)
    p.rect_filled(r, cr(radius), Color32::from_rgba_unmultiplied(14, 16, 28, (8.0 + 150.0 * tint) as u8));
    // light catching the upper surface
    p.add(grad_shape(Rect::from_min_max(r.min, pos2(r.right(), r.top() + r.height() * 0.42)), radius, white(0.085), Color32::TRANSPARENT, true));
    // a gentle reflection low on the glass (light bouncing inside the slab)
    p.add(grad_shape(Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * 0.22), r.max), radius, Color32::TRANSPARENT, white(0.035), true));
    // thickness: concentric bright band that fades inward, brightest where the light hits
    const BAND: usize = 11;
    for i in 0..BAND {
        let inset = 1.0 + i as f32;
        let k = (1.0 - i as f32 / BAND as f32).powi(3);
        p.add(Shape::closed_line(rounded_points(r.shrink(inset), (radius - inset).max(0.0)), PathStroke::new_uv(1.0_f32, move |_r, q| {
            let d = vec2((q.x - c.x) / hw, (q.y - c.y) / hh).normalized().dot(light);
            white(k * (0.010 + 0.10 * d.max(0.0).powi(2) + 0.06 * (-d).max(0.0).powi(2)))
        })));
    }
    // crisp specular rim
    p.add(Shape::closed_line(rounded_points(r.shrink(0.5), radius), PathStroke::new_uv(1.0_f32, move |_r, q| {
        let d = vec2((q.x - c.x) / hw, (q.y - c.y) / hh).normalized().dot(light);
        white(0.06 + 0.45 * d.max(0.0).powi(5) + 0.24 * (-d).max(0.0).powi(6))
    })));
    // dark outer hairline so the glass edge reads on bright backgrounds too
    p.add(Shape::closed_line(rounded_points(r.expand(0.5), radius + 0.5), Stroke::new(1.0_f32, Color32::from_black_alpha(70))));
}

// ───────────────────────────── pointer light ─────────────────────────────
/// Updates the smoothed cursor "light" once per frame: position glides after the pointer, intensity fades in/out.
fn update_pointer_light(ctx: &egui::Context) {
    // the user may not want any light under the mouse
    if !theme::now().glow { ctx.data_mut(|d| d.remove::<(Pos2, f32)>(Id::new("pl"))); return; }
    let target = ctx.input(|i| i.pointer.hover_pos());
    let a = smooth(ctx, Id::new("pl_a"), if target.is_some() { 1.0 } else { 0.0 }, 8.0);
    let last = ctx.data(|d| d.get_temp::<Pos2>(Id::new("pl_last")));
    let tgt = target.or(last).unwrap_or(Pos2::ZERO);
    if let Some(p) = target { ctx.data_mut(|d| d.insert_temp(Id::new("pl_last"), p)); }
    let x = smooth(ctx, Id::new("pl_x"), tgt.x, 18.0);
    let y = smooth(ctx, Id::new("pl_y"), tgt.y, 18.0);
    ctx.data_mut(|d| d.insert_temp(Id::new("pl"), (pos2(x, y), a)));
}
/// The smoothed pointer position and its intensity (0..1).
fn pointer_light(ctx: &egui::Context) -> Option<(Pos2, f32)> {
    ctx.data(|d| d.get_temp::<(Pos2, f32)>(Id::new("pl"))).filter(|(_, a)| *a > 0.01)
}

/// Size factor for the cursor light: 1.0 at a typical full window (~760 pt short side), smaller in small windows
/// (super-linear, so a compact window gets a clearly tighter glow), slightly larger on very big screens.
fn light_scale(ctx: &egui::Context) -> f32 {
    let s = ctx.screen_rect().size();
    (s.x.min(s.y) / 760.0).powf(1.6).clamp(0.3, 1.35)
}

/// Nearest point inside a rounded rectangle.
fn clamp_rrect(p: Pos2, rect: Rect, r: f32) -> Pos2 {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let inner = rect.shrink(r);
    let q = pos2(p.x.clamp(inner.left(), inner.right()), p.y.clamp(inner.top(), inner.bottom()));
    let d = p - q;
    let l = d.length();
    if l > r && l > 0.0 { q + d * (r / l) } else { p }
}

/// Soft radial light around `center`, clipped to a rounded rectangle (so it never spills past the glass).
fn glow_mesh(rect: Rect, radius: f32, center: Pos2, reach: f32, peak: Color32) -> Shape {
    const N: u32 = 56;
    let ks = [0.0f32, 0.15, 0.35, 0.55, 0.78, 1.0];
    let mut mesh = egui::Mesh::default();
    for &k in &ks {
        let w = (1.0 - k * k).powi(2);
        for i in 0..N {
            let ang = i as f32 / N as f32 * std::f32::consts::TAU;
            let p = center + vec2(ang.cos(), ang.sin()) * reach * k;
            mesh.colored_vertex(clamp_rrect(p, rect, radius), peak.gamma_multiply(w));
        }
    }
    for ri in 0..ks.len() as u32 - 1 {
        for i in 0..N {
            let j = (i + 1) % N;
            let (a, b, a2, b2) = (ri * N + i, ri * N + j, (ri + 1) * N + i, (ri + 1) * N + j);
            mesh.add_triangle(a, b, b2);
            mesh.add_triangle(a, b2, a2);
        }
    }
    Shape::mesh(mesh)
}

/// How strongly the cursor light affects `rect` (1 inside, fading to 0 within 40 px outside).
fn light_near(ctx: &egui::Context, rect: Rect) -> Option<(Pos2, f32)> {
    let (pl, a) = pointer_light(ctx)?;
    let q = pos2(pl.x.clamp(rect.left(), rect.right()), pl.y.clamp(rect.top(), rect.bottom()));
    let near = (1.0 - (pl - q).length() / 40.0).clamp(0.0, 1.0) * a;
    (near > 0.01).then_some((pl, near))
}

/// Shapes for one "liquid glass" pane:
/// a soft shadow, a body that re-samples the wallpaper through a lens (edges pull in light from outside,
/// like thick glass), a frosted tint, and a specular rim lit from the top-left with a faint back-reflection.
/// `dim` (0..1) darkens the pane when a modal backdrop sits underneath it.
fn glass_shapes(ctx: &egui::Context, rect: Rect, radius: f32, hover: f32, tint: Option<Color32>, dim: f32) -> Vec<Shape> {
    let blobs = scene(ctx);
    let Theme { base, pane, .. } = *theme::now().theme();
    let corner = cr(radius);
    let mut v = Vec::with_capacity(5);
    v.push(Shape::from(Shadow { offset: [0, 16], blur: (44.0 + 12.0 * hover) as u8, spread: 0, color: Color32::from_black_alpha((60.0 + 20.0 * hover) as u8) }.as_shape(rect, corner)));

    let c = rect.center();
    let perim = rounded_points(rect, radius);
    let rings = [1.0f32, 0.97, 0.92, 0.84, 0.70, 0.50, 0.26, 0.0];
    let tint_rgb = tint.map(|t| [t.r() as f32, t.g() as f32, t.b() as f32]);
    let lift = 0.022 + 0.022 * hover;
    let mut mesh = egui::Mesh::default();
    for &s in &rings {
        for q in &perim {
            let d = (*q - c) * s;
            let sample = c + d * (1.0 + 0.30 * s.powi(5));
            let b = bg_rgb(&blobs, base, sample);
            let edge = 0.06 * s.powi(14);
            let o: [f32; 3] = std::array::from_fn(|j| {
                let mut x = b[j] * 0.52 + pane[j] * 0.48;
                if let Some(t) = tint_rgb { x = x * 0.88 + t[j] * 0.12; }
                (x + 255.0 * (lift + edge)) * (1.0 - dim)
            });
            mesh.colored_vertex(c + d, rgb(o));
        }
    }
    let n = perim.len() as u32;
    for ri in 0..rings.len() as u32 - 1 {
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b, a2, b2) = (ri * n + i, ri * n + j, (ri + 1) * n + i, (ri + 1) * n + j);
            mesh.add_triangle(a, b, b2);
            mesh.add_triangle(a, b2, a2);
        }
    }
    v.push(Shape::mesh(mesh));

    // cursor light: a soft glow inside the glass that follows the pointer, and a brighter rim where it's close
    let light = light_near(ctx, rect);
    let ls = light_scale(ctx);
    if let Some((pl, near)) = light {
        // reach follows the window size and never exceeds ~60% of the pane itself
        let reach = (200.0 * ls).min(rect.width().max(rect.height()) * 0.6).max(50.0);
        v.push(glow_mesh(rect, radius, pl, reach, white(0.035 * near * (1.0 - dim))));
    }
    let (lp, ln) = light.unwrap_or((Pos2::ZERO, 0.0));
    let rim_reach = (150.0 * ls).max(45.0);

    let (hw, hh) = ((rect.width() / 2.0).max(1.0), (rect.height() / 2.0).max(1.0));
    let k = 1.0 - dim * 0.5;
    let rim = move |strength: f32| {
        PathStroke::new_uv(1.0_f32, move |_r, p| {
            let nrm = vec2((p.x - c.x) / hw, (p.y - c.y) / hh).normalized();
            let d = nrm.dot(vec2(-0.5, -0.866));
            let cursor = ln * (1.0 - (p - lp).length() / rim_reach).max(0.0).powi(2) * 0.30;
            white((0.025 + 0.62 * d.max(0.0).powi(4) + 0.20 * (-d).max(0.0).powi(5) + cursor) * strength * k)
        })
    };
    v.push(Shape::closed_line(rounded_points(rect.shrink(0.5), radius), rim(1.0 + 0.35 * hover)));
    v.push(Shape::closed_line(rounded_points(rect.shrink(1.5), (radius - 1.0).max(0.0)), rim(0.18)));
    v
}

/// A glass pane around `add`. The background is painted behind the content via a reserved shape slot.
fn glass<R>(ui: &mut Ui, id: Id, radius: f32, margin: Margin, hoverable: bool, tint: Option<Color32>, add: impl FnOnce(&mut Ui) -> R) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let hovered = hoverable && ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let h = smooth(ui.ctx(), id.with("hover"), if hovered { 1.0 } else { 0.0 }, 10.0);
    let ir = Frame::new().inner_margin(margin).show(ui, |ui| { ui.set_width(ui.available_width()); add(ui) });
    let rect = ir.response.rect;
    if hoverable {
        let hv = ui.rect_contains_pointer(rect);
        ui.ctx().data_mut(|d| d.insert_temp(id, hv));
    }
    let ctx = ui.ctx().clone();
    ui.painter().set(bg, Shape::Vec(glass_shapes(&ctx, rect, radius, h, tint, 0.0)));
    ir.inner
}

fn card<R>(ui: &mut Ui, id: Id, add: impl FnOnce(&mut Ui) -> R) -> R { glass(ui, id, 20.0, Margin::same(18), true, None, add) }

/// Apple "inset grouped" list container.
fn group<R>(ui: &mut Ui, id: Id, add: impl FnOnce(&mut Ui) -> R) -> R {
    glass(ui, id, 18.0, Margin::symmetric(0, 5), false, None, |ui| { ui.spacing_mut().item_spacing.y = 0.0; add(ui) })
}

/// Coloured rounded-square icon like in Apple Settings.
fn paint_squircle(p: &Painter, r: Rect, icon: &str, color: Color32) {
    let rad = r.width() * 0.25;
    p.add(grad_shape(r, rad, lerp_color(color, Color32::WHITE, 0.08), color, true));
    p.text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(r.width() * 0.56), Color32::WHITE);
}
fn squircle(ui: &mut Ui, icon: &str, color: Color32, size: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_squircle(ui.painter(), r, icon, color);
}

fn two_lines(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    let mut job = LayoutJob::single_section(tx(text), egui::TextFormat::simple(FontId::proportional(size), color));
    job.wrap.max_width = ui.available_width();
    job.wrap.max_rows = 2;
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('…');
    ui.label(job);
}

fn chevron(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::hover());
    let c = r.center();
    ui.painter().add(Shape::line(vec![c + vec2(-2.5, -5.0), c + vec2(2.5, 0.0), c + vec2(-2.5, 5.0)], Stroke::new(1.8_f32, DIM)));
}

struct RowSpec<'a> { icon: &'a str, color: Color32, title: &'a str, subtitle: &'a str, sep: bool, clickable: bool }

/// One row of a grouped list: icon · title / subtitle · trailing widgets (right-aligned).
fn row(ui: &mut Ui, spec: RowSpec, trailing: impl FnOnce(&mut Ui)) -> egui::Response {
    let h = if spec.subtitle.is_empty() { 50.0 } else { 68.0 };
    row_h(ui, h, spec, trailing)
}
fn row_h(ui: &mut Ui, h: f32, spec: RowSpec, trailing: impl FnOnce(&mut Ui)) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), if spec.clickable { Sense::click() } else { Sense::hover() });
    let resp = if spec.clickable { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    let hov = smooth(ui.ctx(), resp.id.with("h"), if spec.clickable && resp.hovered() { 1.0 } else { 0.0 }, 16.0);
    let press = smooth(ui.ctx(), resp.id.with("p"), if spec.clickable && resp.is_pointer_button_down_on() { 1.0 } else { 0.0 }, 30.0);
    let p = ui.painter().clone();
    if hov + press > 0.01 { p.rect_filled(rect.shrink2(vec2(6.0, 2.0)), cr(12.0), Color32::from_white_alpha((5.0 * hov + 6.0 * press) as u8)); }
    if spec.clickable { focus_ring(ui, &resp, rect.shrink2(vec2(6.0, 2.0)), 12.0); }
    if spec.sep { p.line_segment([pos2(rect.left() + 58.0, rect.bottom() - 0.5), pos2(rect.right() - 16.0, rect.bottom() - 0.5)], Stroke::new(1.0_f32, SEP)); }
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect.shrink2(vec2(16.0, 0.0))).layout(Layout::right_to_left(Align::Center)));
    trailing(&mut child);
    child.add_space(10.0);
    let rest = child.available_rect_before_wrap();
    let mut left = child.new_child(UiBuilder::new().max_rect(rest).layout(Layout::left_to_right(Align::Center)));
    squircle(&mut left, spec.icon, spec.color, 30.0);
    left.add_space(10.0);
    left.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        // centre the text block next to the icon, whether the subtitle takes one line or two
        let one = ui.painter().layout_no_wrap(tx(spec.subtitle), FontId::proportional(12.5), MUTED).size();
        let sub = if spec.subtitle.is_empty() { 0.0 } else { 2.0 + one.y * if one.x > ui.available_width() { 2.0 } else { 1.0 } };
        let title = ui.painter().layout_no_wrap("A".into(), FontId::proportional(15.0), TEXT).size().y;
        let top = rect.center().y - (title + sub) / 2.0;
        ui.add_space((top - ui.cursor().top()).max(0.0));
        ui.add(egui::Label::new(RichText::new(spec.title).size(15.0).color(TEXT)).truncate());
        if !spec.subtitle.is_empty() { two_lines(ui, spec.subtitle, 12.5, MUTED); }
    });
    resp
}

// ───────────────────────────── widgets ─────────────────────────────
#[derive(Clone, Copy, PartialEq)]
enum Btn { Primary, Ghost, Danger }

fn button(ui: &mut Ui, text: &str, kind: Btn, enabled: bool) -> egui::Response { button_w(ui, text, kind, enabled, None) }

/// Capsule button with sheen; presses sink with a spring.
fn button_w(ui: &mut Ui, text: &str, kind: Btn, enabled: bool, width: Option<f32>) -> egui::Response {
    let text_color = match (enabled, kind) {
        (false, _) => MUTED,
        (true, Btn::Primary | Btn::Danger) => Color32::WHITE,
        (true, Btn::Ghost) => TEXT,
    };
    let text = &tx(text);
    let galley = ui.painter().layout_no_wrap(text.clone(), FontId::new(14.0, bf()), text_color);
    let w = width.unwrap_or(galley.size().x + 36.0).max(galley.size().x + 24.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 36.0), if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, text));
    let hov = smooth(ui.ctx(), resp.id.with("hov"), if enabled && resp.hovered() { 1.0 } else { 0.0 }, 14.0);
    let press = spring(ui.ctx(), resp.id.with("press"), if enabled && resp.is_pointer_button_down_on() { 1.0 } else { 0.0 }, 0.002);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        // flat capsule that scales down slightly while pressed (no gloss)
        let s = press.clamp(-0.3, 1.3) * 0.035;
        let r = Rect::from_center_size(rect.center(), rect.size() * (1.0 - s));
        let rad = r.height() / 2.0;
        let fill = match (enabled, kind) {
            (false, _) => Color32::from_black_alpha(70),
            (true, Btn::Primary) => lerp_color(accent(), Color32::WHITE, 0.17 * hov),
            (true, Btn::Danger) => lerp_color(RED, Color32::from_rgb(255, 99, 88), hov),
            (true, Btn::Ghost) => white(0.05 + 0.06 * hov),
        };
        if enabled && hov > 0.01 && theme::now().glow {
            // bloom: the button softly lights up its surroundings while hovered
            let bloom = if kind == Btn::Ghost { white(0.04 * hov) } else { alpha(fill, 0.22 * hov) };
            p.add(Shape::from(Shadow { offset: [0, 0], blur: (8.0 + 8.0 * hov) as u8, spread: 0, color: bloom }.as_shape(r, cr(rad))));
        }
        p.rect_filled(r, cr(rad), fill);
        if enabled && hov > 0.01 {
            if let Some((pl, a)) = pointer_light(ui.ctx()) {
                p.add(glow_mesh(r, rad, pl, (r.width() * 0.6 * light_scale(ui.ctx()).max(0.6)).max(40.0), white(0.05 * hov * a)));
            }
        }
        if enabled && kind == Btn::Ghost { p.rect_stroke(r, cr(rad), Stroke::new(1.0_f32, white(0.22 + 0.22 * hov)), StrokeKind::Inside); }
        focus_ring(ui, &resp, r, rad);
        let p = ui.painter();
        p.galley(r.center() - galley.size() / 2.0, galley, text_color);
    }
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Outline for keyboard users: Tab moves between controls, Space or Enter activates them.
fn focus_ring(ui: &Ui, resp: &egui::Response, rect: Rect, radius: f32) {
    if resp.has_focus() { ui.painter().rect_stroke(rect.expand(2.0), cr(radius + 2.0), Stroke::new(2.0_f32, TEAL), StrokeKind::Outside); }
}

/// Compact outlined button for rows and messages.
fn pill_button(ui: &mut Ui, text: &str) -> egui::Response {
    let text = &tx(text);
    let g = ui.painter().layout_no_wrap(text.clone(), FontId::new(13.0, bf()), TEXT);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 30.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    let hov = smooth(ui.ctx(), resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 16.0);
    ui.painter().rect_filled(r, cr(15.0), alpha(accent(), 0.22 + 0.45 * hov));
    ui.painter().rect_stroke(r, cr(15.0), Stroke::new(1.0_f32, lerp_color(alpha(accent(), 0.9), white(0.75), hov)), StrokeKind::Inside);
    ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
    focus_ring(ui, &resp, r, 15.0);
    resp
}

/// What a recommendation means for the user, in one label.
fn rec_tag(name: &str, automatic: bool, en: bool) -> (&'static str, Color32) {
    let urgent = ["Microsoft Defender", "z błędami", "Windows Update", "zapełnia się"].iter().any(|k| name.contains(k));
    match (automatic, en) {
        (true, _) if name == "Zwolnij miejsce na dysku" => (if en { "Can't be undone" } else { "Nie do cofnięcia" }, ORANGE),
        (true, false) => ("Odwracalne", GREEN), (true, true) => ("Reversible", GREEN),
        (false, _) if urgent => (if en { "Needs attention" } else { "Wymaga uwagi" }, ORANGE),
        (false, false) => ("Skrypt", GRAY), (false, true) => ("Script", GRAY),
    }
}

/// iOS-style switch with a springy knob that stretches while pressed.
fn toggle(ui: &mut Ui, on: &mut bool, enabled: bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(48.0, 29.0), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.clicked() { *on = !*on; resp.mark_changed(); }
    let x = spring(ui.ctx(), resp.id.with("k"), if *on { 1.0 } else { 0.0 }, 0.001);
    let c = smooth(ui.ctx(), resp.id.with("c"), if *on { 1.0 } else { 0.0 }, 14.0);
    let press = smooth(ui.ctx(), resp.id.with("p"), if enabled && resp.is_pointer_button_down_on() { 1.0 } else { 0.0 }, 22.0);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let track = lerp_color(white(0.16), GREEN, c);
        p.rect_filled(rect, cr(14.5), if enabled { track } else { alpha(track, 0.4) });
        let kw = 25.0 + 6.0 * press;
        let travel = rect.width() - 4.0 - kw;
        let left = rect.left() + 2.0 + travel * x;
        let knob = Rect::from_min_size(pos2(left, rect.top() + 2.0), vec2(kw, 25.0));
        p.add(Shape::from(Shadow { offset: [0, 2], blur: 6, spread: 0, color: Color32::from_black_alpha(70) }.as_shape(knob, cr(12.5))));
        p.rect_filled(knob, cr(12.5), if enabled { Color32::WHITE } else { GRAY });
        focus_ring(ui, &resp, rect, 14.5);
    }
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Segmented control with a sliding glass thumb. Returns the newly clicked index.
fn segmented(ui: &mut Ui, id: Id, options: &[&str], selected: usize) -> Option<usize> {
    let font = FontId::new(13.0, bf());
    let seg_w = options.iter().map(|o| ui.painter().layout_no_wrap(tx(*o), font.clone(), TEXT).size().x + 26.0).fold(0.0f32, f32::max);
    let (rect, _) = ui.allocate_exact_size(vec2(seg_w * options.len() as f32 + 4.0, 32.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, cr(10.0), Color32::from_black_alpha(60));
    p.rect_stroke(rect, cr(10.0), Stroke::new(1.0_f32, white(0.06)), StrokeKind::Inside);
    let x = spring(ui.ctx(), id, selected as f32, 0.001);
    let thumb = Rect::from_min_size(pos2(rect.left() + 2.0 + x * seg_w, rect.top() + 2.0), vec2(seg_w, 28.0));
    p.add(Shape::from(Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(90) }.as_shape(thumb, cr(8.0))));
    p.rect_filled(thumb, cr(8.0), white(0.17));
    p.add(grad_shape(thumb, 8.0, white(0.10), Color32::TRANSPARENT, true));
    p.rect_stroke(thumb, cr(8.0), Stroke::new(1.0_f32, white(0.14)), StrokeKind::Inside);
    let mut out = None;
    for (i, o) in options.iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + 2.0 + i as f32 * seg_w, rect.top() + 2.0), vec2(seg_w, 28.0));
        if ui.interact(r, id.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { out = Some(i); }
        let sel = (1.0 - (x - i as f32).abs()).clamp(0.0, 1.0);
        p.text(r.center(), Align2::CENTER_CENTER, tx(*o), font.clone(), lerp_color(MUTED, TEXT, sel));
    }
    out
}

/// Capsule filter chip; returns true when clicked.
fn chip(ui: &mut Ui, text: &str, selected: bool) -> bool {
    let galley = ui.painter().layout_no_wrap(tx(text), FontId::new(13.0, if selected { bf() } else { FontFamily::Proportional }), Color32::WHITE);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 26.0, 30.0), Sense::click());
    let hov = smooth(ui.ctx(), resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 16.0);
    let sel = smooth(ui.ctx(), resp.id.with("s"), if selected { 1.0 } else { 0.0 }, 14.0);
    let p = ui.painter();
    p.rect_filled(rect, cr(15.0), lerp_color(white(0.07 + 0.05 * hov), accent(), sel));
    p.rect_stroke(rect, cr(15.0), Stroke::new(1.0_f32, white(0.08 + 0.06 * hov)), StrokeKind::Inside);
    p.galley(rect.center() - galley.size() / 2.0, galley, lerp_color(MUTED, Color32::WHITE, sel.max(hov * 0.5)));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn badge(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(alpha(color, 0.18))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| { ui.label(RichText::new(text).size(10.5).family(bf()).color(lerp_color(color, Color32::WHITE, 0.2)).extra_letter_spacing(0.4)); });
}

/// The same label for the trailing side of a row, where a frame would stretch to the row height.
fn row_badge(ui: &mut Ui, text: &str, color: Color32) {
    let g = ui.painter().layout_no_wrap(tx(text), FontId::new(11.5, bf()), lerp_color(color, Color32::WHITE, 0.35));
    let (r, _) = ui.allocate_exact_size(g.size() + vec2(16.0, 8.0), Sense::hover());
    ui.painter().rect_filled(r, cr(8.0), alpha(color, 0.22));
    ui.painter().galley(r.center() - g.size() / 2.0, g, TEXT);
}

/// A backend message split for display: one sentence, saved paths, and the rest behind "Technical details".
#[derive(PartialEq, Debug)]
struct StatusView { level: Level, headline: String, paths: Vec<String>, details: Option<String> }

fn status_view(s: &str) -> StatusView {
    let level = level_of(s);
    let text = s.trim().strip_prefix("Niepowodzenie: ").unwrap_or(s.trim());
    // Windows paths: from `X:\` to the end of the sentence, list item or line
    let (mut paths, mut plain, mut rest) = (vec![], String::new(), text);
    while let Some(at) = rest.char_indices().find(|(i, c)| c.is_ascii_alphabetic() && rest[*i + 1..].starts_with(":\\") && !rest[..*i].ends_with(|p: char| p.is_alphanumeric())).map(|(i, _)| i) {
        let tail = &rest[at..];
        let end = ["\n", "\"", "; ", ". ", ", "].iter().filter_map(|e| tail.find(e)).min().unwrap_or(tail.len());
        let path = tail[..end].trim_end_matches(['.', ')', ' ']);
        paths.push(path.to_string());
        plain += &rest[..at];
        rest = &tail[path.len()..];
    }
    plain += rest;
    let plain = plain.trim();
    let mut cut = plain.find(". ").or_else(|| plain.find('\n')).unwrap_or(plain.len());
    // in an error, everything after the first colon is the system's own wording
    if level == Level::Err { if let Some(c) = plain.find(": ").filter(|c| *c >= 12) { cut = cut.min(c); } }
    let headline = truncate(plain[..cut].trim_end_matches([':', '.', ' ']), 110);
    let left = plain[cut..].chars().filter(|c| c.is_alphanumeric()).count();
    let details = (left > 30 || headline.ends_with('…')).then(|| text.to_string());
    StatusView { level, headline, paths, details }
}

fn status_pill(v: &StatusView, s: &str, en: bool) -> &'static str {
    let l = s.to_lowercase();
    match v.level {
        Level::Err => if en { "Failed" } else { "Nie udało się" },
        Level::Warn if l.contains("częściow") || l.contains("potwierdz") => if en { "Partly verified" } else { "Weryfikacja częściowa" },
        Level::Warn => if en { "Check this" } else { "Wymaga uwagi" },
        _ if !v.paths.is_empty() && l.contains("kopi") && !l.contains("przywrócono") => if en { "Backup saved" } else { "Kopia zapisana" },
        _ if l.contains("zweryfikowan") || l.contains("sprawdz") => if en { "Verified" } else { "Sprawdzone" },
        _ => if en { "Done" } else { "Gotowe" },
    }
}

fn status_card(ui: &mut Ui, en: bool, s: &str) {
    let v = status_view(s);
    let color = match v.level { Level::Err => RED, Level::Warn => ORANGE, _ => GREEN };
    let id = Id::new(("status_open", s));
    Frame::new().fill(alpha(color, 0.14)).stroke(Stroke::new(1.0_f32, alpha(color, 0.45))).corner_radius(CornerRadius::same(14)).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut open = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), Layout::right_to_left(Align::Center), |ui| {
            row_badge(ui, status_pill(&v, s, en), color);
            if v.details.is_some() && pill_button(ui, if open { if en { "Hide details" } else { "Ukryj szczegóły" } } else if en { "Technical details" } else { "Szczegóły techniczne" }).clicked() { open = !open; }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label(RichText::new(v.level.icon()).color(color).size(15.0));
                ui.add(egui::Label::new(RichText::new(&v.headline).color(TEXT).size(14.5)).truncate());
            });
        });
        for p in &v.paths {
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), Layout::right_to_left(Align::Center), |ui| {
                if pill_button(ui, if en { "Copy path" } else { "Kopiuj ścieżkę" }).clicked() { ui.ctx().copy_text(p.clone()); }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| { ui.add(egui::Label::new(RichText::new(p).monospace().color(MUTED).size(12.0)).truncate()); });
            });
        }
        if let Some(d) = v.details.as_ref().filter(|_| open) {
            ui.add_space(4.0);
            Frame::new().fill(Color32::from_black_alpha(90)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().id_salt(id).max_height(180.0).show(ui, |ui| { ui.add(egui::Label::new(RichText::new(d).monospace().color(TEXT).size(12.0)).wrap()); });
            });
        }
        ui.ctx().data_mut(|d| d.insert_temp(id, open));
    });
}

/// Apple-style grouped-list section header.
fn section(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.horizontal(|ui| { ui.add_space(16.0); ui.label(RichText::new(tx(text).to_uppercase()).size(11.5).color(MUTED).extra_letter_spacing(0.6)); });
}

fn callout(ui: &mut Ui, color: Color32, icon: &str, text: &str) {
    Frame::new()
        .fill(alpha(color, 0.12))
        .stroke(Stroke::new(1.0_f32, alpha(color, 0.28)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(icon).color(color).size(15.0));
                ui.add(egui::Label::new(RichText::new(text).color(TEXT).size(14.0)).wrap());
            });
        });
}

fn bullet(ui: &mut Ui, color: Color32, icon: &str, text: &str) {
    ui.horizontal_top(|ui| {
        ui.label(RichText::new(icon).color(color).size(14.0));
        ui.add(egui::Label::new(RichText::new(text).color(MUTED).size(14.0)).wrap());
    });
}

/// Large-title page header (iOS/macOS style).
fn page_header(ui: &mut Ui, _page: Page, title: &str, subtitle: &str) {
    ui.label(heavy(title, 34.0).color(TEXT));
    if !subtitle.is_empty() { ui.add(egui::Label::new(RichText::new(subtitle).color(MUTED).size(14.5)).wrap()); }
    ui.add_space(18.0);
}

/// Apple activity indicator (eight fading spokes).
fn spinner(ui: &mut Ui, size: f32, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_spinner(ui.painter(), r.center(), size, color, ui.input(|i| i.time) as f32);
    ui.ctx().request_repaint();
}
fn paint_spinner(p: &Painter, c: Pos2, size: f32, color: Color32, t: f32) {
    let head = t * 10.0;
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        let phase = (head - i as f32).rem_euclid(8.0) / 8.0;
        let d = vec2(a.cos(), a.sin());
        p.line_segment([c + d * size * 0.22, c + d * size * 0.44], Stroke::new(size * 0.1, alpha(color, 1.0 - phase * 0.85)));
    }
}

fn pulse_dot(ui: &mut Ui, color: Color32, animate: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    let p = ui.painter();
    if animate {
        let t = (ui.input(|i| i.time) as f32 * 1.2).fract();
        p.circle_filled(r.center(), 4.0 + 6.0 * t, alpha(color, 0.35 * (1.0 - t)));
        ui.ctx().request_repaint();
    }
    p.circle_filled(r.center(), 4.0, color);
}

fn progress_bar(ui: &mut Ui, id: Id, frac: f32, height: f32, active: bool) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    let shown = smooth(ui.ctx(), id, frac.clamp(0.0, 1.0), 6.0);
    let p = ui.painter();
    p.rect_filled(r, cr(height / 2.0), white(0.10));
    if shown > 0.0 {
        let fr = Rect::from_min_size(r.min, vec2((r.width() * shown).max(height), height));
        p.add(grad_shape(fr, height / 2.0, accent(), if accent() == BLUE { TEAL } else { lerp_color(accent(), Color32::WHITE, 0.45) }, false));
        if active {
            let t = (ui.input(|i| i.time) as f32 * 0.6).fract();
            let x = fr.left() - 80.0 + (fr.width() + 160.0) * t;
            let sh = Rect::from_center_size(pos2(x, fr.center().y), vec2(80.0, height));
            p.with_clip_rect(fr).add(grad_shape(sh, 0.0, Color32::TRANSPARENT, white(0.35), false));
            ui.ctx().request_repaint();
        }
    }
}

/// Circular gauge (0..1). The value glides smoothly; with `center == None` the percentage is shown.
#[allow(clippy::too_many_arguments)]
fn ring(ui: &mut Ui, id: Id, size: f32, value: f32, color: Color32, center: Option<&str>, sub: &str, spinning: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let v = smooth(ui.ctx(), id, value.clamp(0.0, 1.0), 4.0);
    let t = ui.input(|i| i.time) as f32;
    let p = ui.painter();
    let c = rect.center();
    // Activity-ring style: thick tinted track, solid round-capped progress, no glow.
    let w = (size * 0.10).max(7.0);
    let r = size / 2.0 - w / 2.0 - 1.0;
    p.circle_stroke(c, r, Stroke::new(w, alpha(color, 0.20)));
    let a0 = -std::f32::consts::FRAC_PI_2;
    if spinning {
        let a = a0 + t * 3.2;
        draw_arc(p, c, r, a, a + 1.1, Stroke::new(w, alpha(color, 0.45)));
        ui.ctx().request_repaint();
    }
    if v > 0.002 {
        let a1 = a0 + v * std::f32::consts::TAU;
        draw_arc(p, c, r, a0, a1, Stroke::new(w, color));
        p.circle_filled(pos2(c.x + r * a0.cos(), c.y + r * a0.sin()), w / 2.0, color);
        p.circle_filled(pos2(c.x + r * a1.cos(), c.y + r * a1.sin()), w / 2.0, color);
    }
    let text = center.map(str::to_string).unwrap_or_else(|| format!("{:.0}%", v * 100.0));
    p.text(c - vec2(0.0, size * 0.045), Align2::CENTER_CENTER, tx(text), FontId::new(size * 0.24, hf()), TEXT);
    p.text(c + vec2(0.0, size * 0.16), Align2::CENTER_CENTER, tx(sub), FontId::proportional((size * 0.085).max(11.0)), MUTED);
}

/// Catmull-Rom subdivision for silky curves.
fn catmull(pts: &[Pos2], sub: usize) -> Vec<Pos2> {
    if pts.len() < 3 { return pts.to_vec(); }
    let n = pts.len();
    let mut out = Vec::with_capacity(n * sub);
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (pts[i.saturating_sub(1)], pts[i], pts[i + 1], pts[(i + 2).min(n - 1)]);
        for s in 0..sub {
            let t = s as f32 / sub as f32;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
            out.push(pos2(f(p0.x, p1.x, p2.x, p3.x), f(p0.y, p1.y, p2.y, p3.y)));
        }
    }
    out.push(pts[n - 1]);
    out
}

/// Live history chart that scrolls continuously: `frac` (0..1) is how far we are between two samples,
/// so the line glides left every frame instead of jumping once per second.
fn sparkline(ui: &mut Ui, history: &[OverlayMetrics], frac: f32, height: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, cr(14.0), INSET);
    for step in 1..4 {
        let y = rect.top() + rect.height() * step as f32 / 4.0;
        p.line_segment([pos2(rect.left() + 10.0, y), pos2(rect.right() - 10.0, y)], Stroke::new(1.0_f32, white(0.04)));
    }
    let n = history.len();
    if n < 2 {
        p.text(rect.center(), Align2::CENTER_CENTER, "…", FontId::proportional(16.0), DIM);
        return;
    }
    let inner = rect.shrink2(vec2(0.0, 10.0));
    let pulse = (ui.input(|i| i.time) as f32 * 1.6).fract();
    let series: [(Color32, Getter); 3] = [(PURPLE, ram_pct), (GREEN, |m| m.gpu), (TEAL, |m| Some(m.cpu))];
    for (color, get) in series { plot_series(&p, inner, rect.left(), history, frac, get, color, pulse); }
    ui.ctx().request_repaint();
}

type Getter = fn(&OverlayMetrics) -> Option<f32>;
fn ram_pct(m: &OverlayMetrics) -> Option<f32> { if m.ram_total_gb > 0.0 { Some(m.ram_used_gb / m.ram_total_gb * 100.0) } else { None } }

/// One smooth, continuously scrolling series (0..100). The newest segment eases in, so nothing ever jumps.
#[allow(clippy::too_many_arguments)]
fn plot_series(p: &Painter, inner: Rect, left_edge: f32, history: &[OverlayMetrics], frac: f32, get: Getter, color: Color32, pulse: f32) {
    let n = history.len();
    if n < 2 { return; }
    let step = inner.width() / 58.0;
    let frac = frac.clamp(0.0, 1.0);
    let x_of = |k: usize| inner.right() - ((n - 2 - k) as f32 + frac) * step;
    let y_of = |v: f32| inner.bottom() - inner.height() * (v / 100.0).clamp(0.0, 1.0);
    let mut pts: Vec<Pos2> = (0..n - 1).filter_map(|k| get(&history[k]).map(|v| pos2(x_of(k), y_of(v)))).collect();
    if let (Some(a), Some(b)) = (get(&history[n - 2]), get(&history[n - 1])) {
        let e = frac * frac * (3.0 - 2.0 * frac);
        pts.push(pos2(inner.right(), y_of(a + (b - a) * e)));
    }
    if pts.len() < 2 { return; }
    let dense: Vec<Pos2> = catmull(&pts, 8).into_iter().map(|q| pos2(q.x, q.y.clamp(inner.top(), inner.bottom()))).collect();
    paint_area(p, inner, left_edge, dense, color, Some(pulse));
}

/// A line that fades in from the left over a soft fill; `pulse` adds the live dot at its end.
fn paint_area(p: &Painter, inner: Rect, left_edge: f32, dense: Vec<Pos2>, color: Color32, pulse: Option<f32>) {
    let fade = |x: f32| ((x - left_edge) / 90.0).clamp(0.0, 1.0);
    let mut mesh = egui::Mesh::default();
    for wnd in dense.windows(2) {
        let (a, b) = (wnd[0], wnd[1]);
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(a, alpha(color, 0.30 * fade(a.x)));
        mesh.colored_vertex(b, alpha(color, 0.30 * fade(b.x)));
        mesh.colored_vertex(pos2(b.x, inner.bottom()), Color32::TRANSPARENT);
        mesh.colored_vertex(pos2(a.x, inner.bottom()), Color32::TRANSPARENT);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    p.add(Shape::mesh(mesh));
    let stroke = PathStroke::new_uv(2.2_f32, move |_r, q| alpha(color, ((q.x - left_edge) / 90.0).clamp(0.0, 1.0)));
    if let Some(last) = dense.last().copied() {
        p.add(Shape::line(dense, stroke));
        let Some(pulse) = pulse else { return };
        p.circle_filled(last, 3.5 + 6.0 * pulse, alpha(color, 0.3 * (1.0 - pulse)));
        p.circle_filled(last, 3.5, color);
    }
}

/// iOS-style metric widget: label, big number, and its own gliding area chart.
#[allow(clippy::too_many_arguments)]
fn metric_widget(ui: &mut Ui, label: &str, value: Option<f32>, unit: &str, detail: &str, color: Color32, history: &[OverlayMetrics], frac: f32, get: Getter) {
    glass(ui, Id::new(("metric", label)), 22.0, Margin { left: 18, right: 18, top: 16, bottom: 12 }, true, None, |ui| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 4.0, color);
            ui.label(bold(label, 13.0).color(lerp_color(color, Color32::WHITE, 0.25)));
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 18.0), Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(detail).size(12.0).color(MUTED)).truncate());
            });
        });
        let shown = value.map(|v| smooth(ui.ctx(), Id::new(("metric_v", label)), v, 4.0));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.label(heavy(shown.map(|v| format!("{v:.0}")).unwrap_or_else(|| "—".into()), 34.0).color(TEXT));
            if shown.is_some() { ui.label(bold(unit, 16.0).color(MUTED)); }
        });
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
        let p = ui.painter().with_clip_rect(rect.expand2(vec2(0.0, 6.0)).intersect(ui.clip_rect()));
        let pulse = (ui.input(|i| i.time) as f32 * 1.6).fract();
        plot_series(&p, rect.shrink2(vec2(0.0, 4.0)), rect.left(), history, frac, get, color, pulse);
        ui.ctx().request_repaint();
    });
}

fn result_card(ui: &mut Ui, id: Id, title: &str, detail: &str, default_open: bool) {
    let open_id = id.with("open");
    let mut open = ui.ctx().data_mut(|d| *d.get_temp_mut_or(open_id, default_open));
    let t = smooth(ui.ctx(), open_id.with("a"), if open { 1.0 } else { 0.0 }, 14.0);
    let rot = spring(ui.ctx(), open_id.with("rot"), if open { 1.0 } else { 0.0 }, 0.002);
    let lower = detail.to_lowercase();
    let color = if lower.starts_with("błąd") || lower.starts_with("nie można") { RED } else if lower.contains("brak") || lower.contains("niedostępn") { ORANGE } else { GREEN };
    glass(ui, id, 18.0, Margin::symmetric(16, 12), true, None, |ui| {
        let head = ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 4.5, color);
            ui.label(bold(title, 15.0).color(TEXT));
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 22.0), Layout::right_to_left(Align::Center), |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                let c = r.center();
                let a = rot * std::f32::consts::FRAC_PI_2;
                let rot2 = |v: egui::Vec2| c + vec2(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos());
                ui.painter().add(Shape::line(vec![rot2(vec2(-2.5, -5.0)), rot2(vec2(2.5, 0.0)), rot2(vec2(-2.5, 5.0))], Stroke::new(1.8_f32, MUTED)));
                if t < 0.5 { ui.add(egui::Label::new(RichText::new(detail.lines().next().unwrap_or("")).color(DIM).size(12.5)).truncate()); }
            });
        }).response;
        let head = ui.interact(head.rect, id.with("head"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if head.clicked() { open = !open; ui.ctx().data_mut(|d| d.insert_temp(open_id, open)); }
        if t > 0.01 {
            ui.add_space(4.0 * t);
            ui.scope(|ui| {
                ui.multiply_opacity(t);
                Frame::new().fill(INSET).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(detail).monospace().size(12.5).color(Color32::from_rgb(205, 210, 225))).wrap());
                });
            });
        }
    });
    ui.add_space(4.0);
}

fn stat_tile(ui: &mut Ui, label: &str, value: &str, color: Color32, icon: &str) {
    glass(ui, Id::new(("stat", label)), 18.0, Margin::symmetric(16, 14), true, None, |ui| {
        ui.horizontal(|ui| {
            squircle(ui, icon, color, 36.0);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_min_height(44.0);
                ui.label(heavy(value, 24.0).color(TEXT));
                ui.add(egui::Label::new(RichText::new(label).size(13.0).color(MUTED)).truncate());
            });
        });
    });
    // a hint of the tile's colour on its edge
    ui.painter().rect_stroke(ui.min_rect(), cr(18.0), Stroke::new(1.0_f32, alpha(color, 0.55)), StrokeKind::Inside);
}

struct ModalSpec<'a> { id: &'a str, icon: &'a str, title: &'a str, accent: Color32, width: f32, confirm: &'a str, cancel: &'a str, can_confirm: bool, danger: bool }

/// Glass sheet with dimmed backdrop that springs in. Returns Some(true) on confirm, Some(false) on cancel/Esc.
fn confirm_modal(ctx: &egui::Context, spec: ModalSpec, body: impl FnOnce(&mut Ui)) -> Option<bool> {
    let id = Id::new(spec.id);
    let now = ctx.input(|i| i.time);
    let t0 = ctx.data_mut(|d| *d.get_temp_mut_or(id.with("t0"), now));
    let t = ease_out(((now - t0) / 0.35) as f32);
    if t < 1.0 { ctx.request_repaint(); }
    let mut out = None;
    let resp = egui::Modal::new(id)
        .backdrop_color(Color32::from_black_alpha((120.0 * t) as u8))
        .frame(Frame::new().inner_margin(Margin::same(28)))
        .show(ctx, |ui| {
            let bg = ui.painter().add(Shape::Noop);
            ui.multiply_opacity(t);
            let w = spec.width.min(ctx.screen_rect().width() - 80.0);
            ui.set_width(w);
            ui.add_space((1.0 - t) * 14.0);
            ui.horizontal(|ui| {
                squircle(ui, spec.icon, spec.accent, 40.0);
                ui.add_space(6.0);
                ui.vertical(|ui| { ui.add_space(7.0); ui.label(heavy(spec.title, 21.0).color(TEXT)); });
            });
            ui.add_space(14.0);
            // a long body scrolls, so the buttons always stay on screen
            let room = (ctx.screen_rect().height() - 250.0).max(140.0);
            egui::ScrollArea::vertical().id_salt(id.with("body")).max_height(room).auto_shrink([false, true]).show(ui, body);
            ui.add_space(20.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 40.0), Layout::right_to_left(Align::Center), |ui| {
                if !spec.confirm.is_empty() && button(ui, spec.confirm, if spec.danger { Btn::Danger } else { Btn::Primary }, spec.can_confirm).clicked() { out = Some(true); }
                if !spec.cancel.is_empty() && button(ui, spec.cancel, Btn::Ghost, true).clicked() { out = Some(false); }
            });
            let r = ui.min_rect().expand(28.0);
            let s = 0.94 + 0.06 * t;
            let r = Rect::from_center_size(r.center(), r.size() * s);
            ui.painter().set(bg, Shape::Vec(glass_shapes(ctx, r, 28.0, 0.4, None, 0.47 * t)));
        });
    if out.is_none() && resp.should_close() { out = Some(false); }
    if out.is_some() { ctx.data_mut(|d| d.remove::<f64>(id.with("t0"))); }
    out
}

fn body_text(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(MUTED).size(14.5)).wrap());
    ui.add_space(4.0);
}

/// Floating glass action bar that springs up from the bottom of the content area.
fn floating_bar(ctx: &egui::Context, id: &str, area: Rect, visible: bool, text: &str, action: &str, enabled: bool) -> bool {
    let t = spring(ctx, Id::new(id), if visible { 1.0 } else { 0.0 }, 0.002);
    if t <= 0.002 { return false; }
    let mut clicked = false;
    egui::Area::new(Id::new(id).with("area"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(pos2(area.center().x, area.bottom() - 16.0 + (1.0 - t) * 70.0))
        .show(ctx, |ui| {
            ui.multiply_opacity(t.clamp(0.0, 1.0));
            let bg = ui.painter().add(Shape::Noop);
            let ir = Frame::new().inner_margin(Margin { left: 20, right: 7, top: 7, bottom: 7 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    pulse_dot(ui, accent(), true);
                    ui.label(bold(text, 15.0).color(TEXT));
                    ui.add_space(14.0);
                    if button(ui, action, Btn::Primary, enabled && visible).clicked() { clicked = true; }
                });
            });
            let r = ir.response.rect;
            ui.painter().set(bg, Shape::Vec(glass_shapes(ctx, r, r.height() / 2.0, 1.0, None, 0.0)));
        });
    clicked
}

/// Sidebar item; returns (rect, clicked). The selection capsule is painted separately so it can slide.
fn nav_item(ui: &mut Ui, page: Page, label: &str, selected: bool, badge: Option<(String, Color32)>) -> (Rect, bool) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hov = smooth(ui.ctx(), resp.id.with("h"), if resp.hovered() && !selected { 1.0 } else { 0.0 }, 16.0);
    let p = ui.painter();
    if hov > 0.01 { p.rect_filled(rect, cr(10.0), white(0.045 * hov)); }
    focus_ring(ui, &resp, rect.shrink(2.0), 8.0);
    let (icon, color) = page.icon();
    paint_squircle(p, Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(24.0, 24.0)), icon, color);
    p.text(pos2(rect.left() + 42.0, rect.center().y), Align2::LEFT_CENTER, tx(label), FontId::new(14.0, if selected { bf() } else { FontFamily::Proportional }), if selected { Color32::WHITE } else { TEXT });
    if let Some((b, c)) = badge {
        let g = p.layout_no_wrap(b, FontId::new(11.0, bf()), Color32::WHITE);
        // same right edge and minimum width for one and two digits
        let bw = (g.size().x + 12.0).max(22.0);
        let br = Rect::from_center_size(pos2(rect.right() - 10.0 - bw / 2.0, rect.center().y), vec2(bw, 20.0));
        p.rect_filled(br, cr(10.0), if selected { Color32::from_black_alpha(130) } else { c });
        p.galley(br.center() - g.size() / 2.0, g, Color32::WHITE);
    }
    (rect, resp.clicked())
}

pub fn paint_logo(p: &Painter, c: Pos2, r: f32, pulse: f32) {
    if pulse > 0.0 {
        for i in 0..3 {
            p.add(Shape::convex_polygon(hex_points(c, r + 3.0 + i as f32 * 3.0), Color32::TRANSPARENT, Stroke::new(1.0_f32, alpha(TEAL, 0.2 * pulse / (i + 1) as f32))));
        }
    }
    let pts = hex_points(c, r);
    let mut mesh = egui::Mesh::default();
    let col = |x: f32| lerp_color(TEAL, PURPLE, (x - (c.x - r)) / (2.0 * r));
    mesh.colored_vertex(c, col(c.x));
    for q in &pts { mesh.colored_vertex(*q, col(q.x)); }
    for i in 0..6u32 { mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 6); }
    p.add(Shape::mesh(mesh));
    p.add(Shape::convex_polygon(hex_points(c, r * 0.80), Color32::from_rgb(14, 14, 22), Stroke::NONE));
    let n = n_points(c, r);
    p.add(Shape::line(n.clone(), Stroke::new(r * 0.17, TEAL)));
    p.circle_filled(n[3], r * 0.085, PURPLE);
    p.circle_filled(n[0], r * 0.085, TEAL);
}

fn scan_icon(name: &str) -> (&'static str, Color32) {
    let n = name.to_lowercase();
    if n.contains("gaming") || n.contains("game") { ("🎮", PINK) }
    else if n.contains("plan") || n.contains("zasilan") { ("⚡", ORANGE) }
    else if n.contains("mysz") { ("🖱", INDIGO) }
    else if n.contains("menu") { ("⏱", BLUE) }
    else if n.contains("dysk") { ("🗑", GREEN) }
    else if n.contains("defender") || n.contains("ochron") { ("🛡", BLUE) }
    else if n.contains("sterown") || n.contains("urządzen") { ("🔧", ORANGE) }
    else if n.contains("ram") || n.contains("pamię") { ("📊", PURPLE) }
    else if n.contains("sieć") || n.contains("karty") { ("🌐", BLUE) }
    else if n.contains("temperatur") { ("🌡", RED) }
    else if n.contains("autostart") || n.contains("uruchamiane") { ("🚀", YELLOW) }
    else if n.contains("update") { ("⬇", GRAY) }
    else { ("✨", PURPLE) }
}

fn scan_name(k: Kind, en: bool) -> &'static str {
    match (k, en) {
        (Kind::System, false) => "Skan systemu", (Kind::System, true) => "System scan",
        (Kind::Hardware, false) => "Skan sprzętu", (Kind::Hardware, true) => "Hardware scan",
        (Kind::Drivers, false) => "Skan sterowników", (Kind::Drivers, true) => "Driver scan",
        (Kind::DriverUpdates, false) => "Wyszukiwanie aktualizacji sterowników", (Kind::DriverUpdates, true) => "Driver update search",
        (Kind::Monitor, _) => "Live Monitor",
        (Kind::Gaming, false) => "Wykrywanie gier", (Kind::Gaming, true) => "Game detection",
        (Kind::Privacy, false) => "Audyt prywatności", (Kind::Privacy, true) => "Privacy audit",
        (Kind::Apps, false) => "Skan aplikacji", (Kind::Apps, true) => "App scan",
        (Kind::Network, false) => "Testy sieci", (Kind::Network, true) => "Network checks",
    }
}

const AGREEMENT: [(&str, &str); 9] = [
    ("1. Charakter aplikacji", "NEXUS OPTIMIZER jest narzędziem diagnostycznym i pomocniczym. Wyniki oraz rekomendacje mogą być niepełne lub niedokładne. Aplikacja nie gwarantuje wzrostu wydajności ani stabilności."),
    ("2. Zgoda na zmiany", "Samo skanowanie jest odczytowe. Żadna optymalizacja nie powinna być wykonywana bez osobnego, świadomego zatwierdzenia. Zmiany rejestru i Wi-Fi wymagają dodatkowego potwierdzenia i kopii zapasowej."),
    ("3. Sterowniki i aktualizacje", "Driver Center skanuje sterowniki i sprawdza aktualizacje przez Windows Update. Instalacja wszystkich dostępnych aktualizacji wymaga osobnego, wyraźnego potwierdzenia użytkownika. Przed instalacją aplikacja wymaga utworzenia punktu przywracania Windows oraz eksportu obecnych pakietów sterowników; jeśli kopie nie powstaną, instalacja zostaje przerwana. Aktualizacje z niezaakceptowaną licencją są pomijane. Pobieranie i instalacja odbywa się przez usługę Windows Update. Proces może wymagać uprawnień administratora i restartu. Eksport pakietów nie jest pełnym obrazem systemu i nie gwarantuje cofnięcia każdej aktualizacji."),
    ("4. Kopie zapasowe i odpowiedzialność", "Użytkownik powinien mieć aktualną kopię ważnych danych. Rollback obejmuje obecnie wyłącznie kopię kluczy rejestru Gaming Mode. Eksport sterowników może zostać ponownie dodany przez pnputil z poziomu Rollback, ale nie jest pełnym obrazem systemu i nie gwarantuje cofnięcia każdej aktualizacji. Rollback może nie obejmować wszystkich ustawień, sterowników, aplikacji ani zmian zewnętrznych. Nie zastępuje pełnej kopii systemu."),
    ("5. Ryzyko", "Zmiana ustawień systemu, sieci, usług, rejestru lub planu zasilania może powodować utratę funkcji, problemy z łącznością albo niestabilność. Nie zatwierdzaj zmian, których skutków nie rozumiesz."),
    ("6. Uprawnienia i kompatybilność", "Użytkownik odpowiada za legalne korzystanie z aplikacji i posiadanie uprawnień do zarządzania komputerem. Obsługa zależy od wersji Windows, sterowników i sprzętu. Nie wymagaj uprawnień administratora, jeśli funkcja ich nie potrzebuje."),
    ("7. Prywatność", "Diagnostyka jest wykonywana lokalnie. Moduł aktualizacji łączy się z GitHub, aby sprawdzić wydanie. Jeśli jest nowsza wersja, program automatycznie pobiera EXE i sumę SHA-256 do lokalnego katalogu oraz weryfikuje plik; instalacja wymaga osobnego potwierdzenia albo wcześniejszego włączenia przez użytkownika opcji „Automatyczne aktualizacje” (domyślnie wyłączonej). Kopia poprzedniego EXE jest zachowywana do rollbacku. Wyniki skanowania nie są wysyłane do twórcy. Każda przyszła telemetria wymaga osobnej, dobrowolnej zgody."),
    ("8. Brak gwarancji", "Oprogramowanie jest udostępniane w stanie takim, w jakim jest, bez gwarancji nieprzerwanego działania, przydatności do określonego celu ani bezbłędności. Ograniczenia odpowiedzialności obowiązują wyłącznie w zakresie dozwolonym przez prawo."),
    ("9. Aktualizacje warunków", "Istotne zmiany warunków powinny być przedstawione użytkownikowi przed dalszym korzystaniem z odpowiedniej wersji aplikacji."),
];

// ───────────────────────────── app logic used by the UI ─────────────────────────────
impl App {
    fn tr(&self, pl: &'static str, en: &'static str) -> &'static str { if self.lang_en { en } else { pl } }

    pub fn log(&mut self, level: Level, text: impl Into<String>) {
        self.log.push(LogEntry { ts: now_secs(), level, text: text.into() });
        if self.log.len() > 600 { self.log.remove(0); }
        if self.tab != Page::Activity && level != Level::Step { self.unread_log += 1; }
    }
    pub fn toast(&mut self, level: Level, title: impl Into<String>, text: impl Into<String>) {
        self.toasts.push(Toast { level, title: title.into(), text: text.into(), born: None });
        if self.toasts.len() > 4 { self.toasts.remove(0); }
    }
    pub fn notify(&mut self, level: Level, title: &str, text: &str) {
        self.log(level, format!("{title}: {text}"));
        self.toast(level, title, text);
    }

    /// Fraction (0..1) of the way between the last metric sample and the expected next one.
    fn metrics_frac(&self) -> f32 {
        self.metrics_at.map(|t| (t.elapsed().as_secs_f32() / self.metrics_period.max(0.3)).clamp(0.0, 1.0)).unwrap_or(1.0)
    }

    /// True while something that must not overlap is running (Live Monitor refreshes don't count).
    fn locked(&self) -> bool {
        (self.busy && !matches!(self.active_kind, Some(Kind::Monitor))) || self.installing || self.bg_task.is_some()
    }
    fn scanning(&self) -> bool { self.busy && !matches!(self.active_kind, Some(Kind::Monitor)) }

    fn start_scan(&mut self, k: Kind) {
        if self.locked() { return; }
        self.log(Level::Info, format!("{} — {}", scan_name(k, self.lang_en), self.tr("start (tylko odczyt)", "started (read-only)")));
        self.start(k);
    }

    pub fn start_smart_scan(&mut self) {
        if self.locked() { return; }
        self.smart_stage = 1;
        self.smart_done = false;
        self.log(Level::Info, self.tr("Smart Scan: system → sprzęt → sterowniki. Skan tylko czyta dane — nic nie zostanie zmienione.", "Smart Scan: system → hardware → drivers. Read-only — nothing will be changed."));
        self.start(Kind::System);
    }

    pub fn on_check_started(&mut self, name: &str) {
        if !matches!(self.active_kind, Some(Kind::Monitor)) { self.log(Level::Step, format!("{} {name}", self.tr("Sprawdzam:", "Checking:"))); }
    }

    pub fn after_scan(&mut self, k: Kind) {
        if matches!(k, Kind::Monitor) { return; }
        let en = self.lang_en;
        let count = match k {
            Kind::System => self.system_rows.len(), Kind::Hardware => self.hardware_rows.len(), Kind::Drivers => self.driver_rows.len(),
            Kind::DriverUpdates => self.driver_update_count, Kind::Gaming => self.gaming_rows.len(), Kind::Privacy => self.privacy_rows.len(),
            Kind::Apps => self.app_rows.len(), Kind::Network => self.network_rows.len(), Kind::Monitor => 0,
        };
        if matches!(k, Kind::System | Kind::Hardware | Kind::Drivers) { self.refresh_recommendations(); }
        self.log(Level::Ok, format!("{} — {} ({count})", scan_name(k, en), if en { "finished" } else { "zakończono" }));
        match (self.smart_stage, k) {
            (1, Kind::System) => { self.smart_stage = 2; self.start(Kind::Hardware); return; }
            (2, Kind::Hardware) => { self.smart_stage = 3; self.start(Kind::Drivers); return; }
            (3, Kind::Drivers) => {
                self.smart_stage = 0;
                self.smart_done = true;
                let auto = self.changes.iter().filter(|c| SUPPORTED_TWEAKS.contains(&c.name.as_str())).count();
                let n = self.changes.len();
                let msg = if en { format!("Found {n} recommendations ({auto} can be applied automatically).") } else { format!("Znaleziono {n} zaleceń ({auto} do automatycznego zastosowania).") };
                self.notify(Level::Ok, "Smart Scan", &msg);
                self.tab = Page::Recommendations;
                // one click does it all: the quick checks follow the scan by themselves
                self.start_checkup(false);
                return;
            }
            _ => {}
        }
        let msg = match k {
            Kind::DriverUpdates => if en { format!("{count} driver updates found") } else { format!("Znalezione aktualizacje: {count}") },
            Kind::System | Kind::Hardware => if en { format!("{} recommendations available", self.changes.len()) } else { format!("Dostępne zalecenia: {}", self.changes.len()) },
            _ => if en { format!("{count} results") } else { format!("Wyników: {count}") },
        };
        self.toast(Level::Ok, scan_name(k, en), msg);
    }

    fn refresh_recommendations(&mut self) {
        let prev: Vec<String> = self.changes.iter().filter(|c| c.selected).map(|c| c.name.clone()).collect();
        let mut all = self.system_rows.clone();
        all.extend(self.hardware_rows.iter().cloned());
        all.extend(self.driver_rows.iter().cloned());
        let mut fresh = recommendations_from_scan(&all);
        for c in &mut fresh { c.selected = prev.contains(&c.name); }
        self.changes = fresh;
    }

    fn spawn_task(&mut self, label: String, kind: BgKind, names: Vec<String>, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
        if self.bg_task.is_some() { return; }
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || { let _ = tx.send(f()); });
        self.log(Level::Info, label.clone());
        for n in &names { self.log(Level::Step, format!("{} {n}", self.tr("W kolejce:", "Queued:"))); }
        self.bg_task = Some(BgTask { label, kind, names, rx });
    }

    fn poll_task(&mut self) {
        let Some(task) = &self.bg_task else { return };
        let Ok(result) = task.rx.try_recv() else { return };
        let task = self.bg_task.take().expect("task present");
        let en = self.lang_en;
        if task.kind == BgKind::Script { return self.script_done(&result); }
        if task.kind == BgKind::Checkup { return self.checkup_done(); }
        if task.kind == BgKind::Restart { return self.restart_done(result); }
        if task.kind == BgKind::Config { return self.config_done(result); }
        let repaired = task.kind == BgKind::Engine && result.is_ok();
        match (&result, task.kind) {
            (Ok(msg), BgKind::Tweaks) => {
                self.apply_selected_status = msg.clone();
                self.changes.retain(|c| !task.names.contains(&c.name));
                for n in &task.names { self.log(Level::Ok, format!("{} {n}", if en { "Applied:" } else { "Zastosowano:" })); }
            }
            (Ok(_), BgKind::Script | BgKind::Checkup | BgKind::Restart | BgKind::Config) => {}
            (Ok(msg), BgKind::Maintenance) => { self.maintenance_status = msg.clone(); }
            (Err(e), BgKind::Maintenance) => { self.maintenance_status = e.clone(); }
            (Ok(msg), BgKind::Setup) => { self.setup_status = msg.clone(); }
            (_, BgKind::Engine) => self.tw.refresh(),
            (Err(e), BgKind::Setup) => { self.setup_status = format!("Nie udało się: {e}"); }
            (Err(e), _) => { self.apply_selected_status = format!("Niepowodzenie: {e}"); }
        }
        let text = match &result { Ok(m) => m.clone(), Err(e) => e.clone() };
        let level = if result.is_ok() { level_of(&text) } else { Level::Err };
        self.notify(level, if en { "Changes" } else { "Zmiany" }, &truncate(&text, 400));
        self.recheck(repaired);
    }

    fn open_startup(&mut self) {
        match list_user_startup() {
            Ok(e) => { self.startup_selected = vec![false; e.len()]; self.startup_entries = e; self.startup_dialog = true; self.startup_status.clear(); }
            Err(e) => { self.startup_status = format!("Błąd odczytu autostartu: {e}"); let s = self.startup_status.clone(); self.notify(Level::Err, "Autostart", &s); }
        }
    }
    fn open_maintenance(&mut self) { self.maintenance_preview = preview_safe_maintenance(self.lang_en); self.maintenance_dialog = true; }

    fn health_score(&self) -> Option<u32> {
        if self.system_rows.is_empty() && self.hardware_rows.is_empty() { return None; }
        let auto = self.changes.iter().filter(|c| SUPPORTED_TWEAKS.contains(&c.name.as_str())).count() as i32;
        let manual = self.changes.len() as i32 - auto;
        Some((100 - auto * 7 - manual * 5).clamp(35, 100) as u32)
    }

    fn status_callout(ui: &mut Ui, en: bool, s: &str) {
        if s.is_empty() { return; }
        status_card(ui, en, s);
        ui.add_space(8.0);
    }
}

// ───────────────────────────── eframe entry ─────────────────────────────
impl eframe::App for App {
    // Transparent so the glass windows are see-through; the main window paints its own wallpaper.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] { [0.0, 0.0, 0.0, 0.0] }

    /// Automatic updates: a verified download is installed right after NEXUS closes (no restart).
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_games();
        self.st.quit();
        if self.settings.auto_update {
            if let Some(path) = &self.downloaded_update { let _ = schedule_self_update_with(path, None); }
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.limit_frames(ctx);
        self.ensure_metrics();
        self.poll();
        self.poll_overlay();
        self.poll_task();
        self.poll_games();
        self.poll_nettests(ctx);
        self.poll_stress();
        self.poll_gaming();
        self.poll_load(ctx);
        self.weekly_checkup(ctx.input(|i| i.time));
        self.desktop_integration(ctx);
        if self.in_tray {
            // hidden in the tray: draw only the overlay / tray popup and otherwise sleep
            self.overlay_viewport(ctx);
            self.tray_popup_viewport(ctx);
            let active = self.overlay_enabled || self.tray_popup.is_some();
            ctx.request_repaint_after(std::time::Duration::from_millis(if active { 16 } else { 3000 }));
            return;
        }
        if self.tab == Page::Monitor && !self.busy && (!self.monitor_started || self.last_monitor_refresh.elapsed() >= std::time::Duration::from_secs(5)) {
            self.monitor_started = true;
            self.start(Kind::Monitor);
        }
        let now = ctx.input(|i| i.time);
        if self.tab != self.last_tab {
            self.last_tab = self.tab;
            self.page_since = now;
            if self.tab == Page::Activity { self.unread_log = 0; }
        }
        // ~60 fps while focused (drifting background, gliding chart); idle-friendly when in the background.
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        // the overlay is drawn in the same frame, so keep the pace up while it's open (e.g. while gaming)
        ctx.request_repaint_after(std::time::Duration::from_millis(if focused || self.overlay_enabled { 16 } else { 250 }));

        // test hook: `NEXUS_OVERLAY_POS` also opens the overlay once at startup
        if std::env::var_os("NEXUS_OVERLAY_POS").is_some() && !ctx.data(|d| d.get_temp::<bool>(Id::new("dbg_ov")).unwrap_or(false)) {
            ctx.data_mut(|d| d.insert_temp(Id::new("dbg_ov"), true));
            self.set_overlay(true);
        }
        update_pointer_light(ctx);
        let bgp = ctx.layer_painter(egui::LayerId::background());
        paint_aurora(&bgp, ctx.screen_rect(), &scene(ctx), theme::now().theme().base);
        if let Some((pl, a)) = pointer_light(ctx) { bgp.add(glow_mesh(ctx.screen_rect(), 0.0, pl, 240.0 * light_scale(ctx), white(0.02 * a))); }
        self.overlay_viewport(ctx);
        if !self.agreement_accepted { self.agreement_screen(ctx); return; }
        if self.first_look { self.first_look_screen(ctx); return; }
        self.poll_config(ctx);

        self.sidebar(ctx);
        let area = ctx.available_rect();
        egui::CentralPanel::default()
            .frame(Frame::new().inner_margin(Margin { left: 34, right: 16, top: 66, bottom: 0 }))
            .show(ctx, |ui| {
                let t = ease_out(((now - self.page_since) / 0.5) as f32);
                if t < 1.0 { ctx.request_repaint(); }
                egui::ScrollArea::vertical().id_salt(("page", self.tab)).auto_shrink([false, false]).show(ui, |ui| {
                    let full = ui.available_width() - 18.0;
                    let width = full.min(1360.0);
                    let pad = ((full - width) / 2.0).max(0.0);
                    ui.horizontal(|ui| {
                        ui.add_space(pad);
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            ui.multiply_opacity(t.max(0.02));
                            ui.add_space((1.0 - t) * 22.0);
                            self.crash_bar(ui);
                            self.restart_bar(ui);
                            match self.tab {
                                Page::Dashboard => self.page_dashboard(ui),
                                Page::Recommendations => self.page_recommendations(ui),
                                Page::Activity => self.page_activity(ui),
                                Page::System => self.page_system(ui),
                                Page::Hardware => self.page_hardware(ui),
                                Page::Drivers => self.page_drivers(ui),
                                Page::Library => self.page_library(ui),
                                Page::Gaming | Page::Fps | Page::GpuTune | Page::Fans | Page::Cs2 => self.page_gaming(ui),
                                Page::Apps => self.page_apps(ui),
                                Page::Network | Page::GamePing => self.page_network(ui),
                                Page::Tweaks => self.page_tweaks(ui),
                                Page::Storage => self.page_storage(ui),
                                Page::Monitor => self.page_monitor(ui),
                                Page::Miners => self.page_miners(ui),
                                Page::Benchmark | Page::Stability | Page::Crashes | Page::Bios => self.page_stress(ui),
                                Page::Privacy => self.page_privacy(ui),
                                Page::Recovery => self.page_recovery(ui),
                                Page::Updates => self.page_updates(ui),
                                Page::Look => self.page_look(ui),
                                Page::Config => self.page_config(ui),
                            }
                            ui.add_space(100.0);
                        });
                    });
                });
            });
        self.island(ctx, area);
        self.floating_bars(ctx, area);
        self.dialogs(ctx);
        self.tweak_dialogs(ctx);
        self.draw_toasts(ctx);
    }
}

// ───────────────────────────── chrome: sidebar, status bar, toasts, overlay ─────────────────────────────
impl App {
    /// Waits when pictures come too fast. Windows stops pacing a window that another one covers, and NEXUS would
    /// then draw over a thousand times a second and take power from the game.
    fn limit_frames(&self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        // a running test shows gliding charts, often on a second monitor
        let least = std::time::Duration::from_micros(if focused { 3_000 } else if self.overlay_enabled || self.st.busy() || self.gaming_busy() { 15_000 } else { 33_000 });
        let last = ctx.data(|d| d.get_temp::<std::time::Instant>(Id::new("last_frame")));
        if let Some(left) = last.and_then(|t| least.checked_sub(t.elapsed())) { std::thread::sleep(left); }
        ctx.data_mut(|d| d.insert_temp(Id::new("last_frame"), std::time::Instant::now()));
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let en = self.lang_en;
        egui::SidePanel::left("nexus_nav")
            .exact_width(280.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(Margin { left: 12, right: 0, top: 12, bottom: 12 }))
            .show(ctx, |ui| {
                let bg = ui.painter().add(Shape::Noop);
                ui.painter().set(bg, Shape::Vec(glass_shapes(ctx, ui.max_rect(), 26.0, 0.0, None, 0.0)));
                Frame::new().inner_margin(Margin::symmetric(12, 14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // account-style header
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                        let pulse = if self.scanning() { (ui.input(|i| i.time) as f32 * 2.0).sin() * 0.5 + 0.5 } else { 0.0 };
                        paint_logo(ui.painter(), r.center(), 19.0, pulse);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(3.0);
                            ui.label(bold("NEXUS Optimizer", 17.0).color(TEXT));
                            ui.label(RichText::new(format!("Gaming Edition · v{}", crate::version_label(VERSION))).size(12.0).color(MUTED));
                        });
                    });
                    ui.add_space(12.0);
                    // search field (filters the sidebar)
                    Frame::new().fill(Color32::from_black_alpha(55)).stroke(Stroke::new(1.0_f32, white(0.07))).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("🔍").size(13.0).color(MUTED));
                            ui.add(egui::TextEdit::singleline(&mut self.nav_search).frame(false).hint_text(RichText::new(if en { "Search" } else { "Szukaj" }).color(MUTED)).desired_width(f32::INFINITY));
                        });
                    });
                    ui.add_space(10.0);
                    let label = if self.smart_stage > 0 { if en { "Scanning…" } else { "Skanowanie…" } } else { "⚡  Smart Scan" };
                    if button_w(ui, label, Btn::Primary, !self.locked(), Some(ui.available_width())).clicked() { self.start_smart_scan(); self.tab = Page::Dashboard; }
                    ui.add_space(8.0);

                    let rec_badge = if self.changes.is_empty() { None } else { Some((self.changes.len().to_string(), PURPLE)) };
                    let log_badge = if self.unread_log == 0 { None } else { Some((self.unread_log.min(99).to_string(), Color32::from_rgb(72, 72, 84))) };
                    type NavItem = (Page, &'static str, Option<(String, Color32)>);
                    // Grouped by what a player wants to do, with a visible heading over each group.
                    let sections: Vec<(&str, Vec<NavItem>)> = vec![
                        ("", vec![
                            (Page::Dashboard, if en { "Dashboard" } else { "Pulpit" }, None),
                            (Page::Recommendations, if en { "Recommendations" } else { "Zalecenia" }, rec_badge),
                        ]),
                        (if en { "Gaming" } else { "Granie" }, vec![
                            (Page::Gaming, if en { "Games and profiles" } else { "Gry i profile" }, None),
                            (Page::Fps, if en { "FPS counter" } else { "Licznik FPS" }, None),
                            (Page::GamePing, if en { "Game ping" } else { "Ping w grach" }, None),
                            (Page::Cs2, if en { "CS2 and pro configs" } else { "CS2 i configi zawodowców" }, None),
                        ]),
                        (if en { "Overclocking and tests" } else { "Podkręcanie i testy" }, vec![
                            (Page::GpuTune, if en { "GPU overclocking" } else { "Podkręcanie karty" }, None),
                            (Page::Fans, if en { "Fans" } else { "Wentylatory" }, None),
                            (Page::Benchmark, "Benchmark", None),
                            (Page::Stability, if en { "Stability test" } else { "Test stabilności" }, None),
                            (Page::Monitor, if en { "Live monitor" } else { "Monitor na żywo" }, None),
                        ]),
                        (if en { "Optimize" } else { "Optymalizacja" }, vec![
                            (Page::Tweaks, if en { "Tweaks" } else { "Tweaki" }, None),
                            (Page::Library, if en { "Tweak library" } else { "Biblioteka" }, None),
                            (Page::Apps, if en { "Apps & startup" } else { "Aplikacje i autostart" }, None),
                            (Page::Network, if en { "Network and DNS" } else { "Sieć i DNS" }, None),
                            (Page::Storage, if en { "Cleanup" } else { "Czyszczenie" }, None),
                            (Page::Privacy, if en { "Privacy" } else { "Prywatność" }, None),
                        ]),
                        (if en { "This PC" } else { "Ten komputer" }, vec![
                            (Page::System, "System", None),
                            (Page::Hardware, if en { "Hardware" } else { "Sprzęt" }, None),
                            (Page::Drivers, if en { "Drivers" } else { "Sterowniki" }, if self.driver_update_count > 0 { Some((self.driver_update_count.to_string(), ORANGE)) } else { None }),
                            (Page::Crashes, if en { "Crashes and blue screens" } else { "Awarie i niebieskie ekrany" }, None),
                            (Page::Bios, if en { "CPU, RAM and GPU (BIOS)" } else { "Procesor, RAM i karta (BIOS)" }, None),
                        ]),
                        (if en { "Your NEXUS" } else { "Twój NEXUS" }, vec![
                            (Page::Look, if en { "Appearance" } else { "Wygląd" }, None),
                            (Page::Config, if en { "Configuration file" } else { "Plik konfiguracji" }, None),
                        ]),
                        (if en { "Safety" } else { "Bezpieczeństwo" }, vec![
                            (Page::Miners, if en { "Hidden miners" } else { "Ukryte koparki" }, None),
                            (Page::Recovery, if en { "Backups & restore" } else { "Kopie i przywracanie" }, None),
                            (Page::Activity, if en { "Activity log" } else { "Dziennik zdarzeń" }, log_badge),
                            (Page::Updates, if en { "Updates" } else { "Aktualizacje" }, if self.downloaded_update.is_some() { Some(("1".into(), GREEN)) } else { None }),
                        ]),
                    ];
                    let query = self.nav_search.to_lowercase();
                    egui::ScrollArea::vertical().max_height((ui.available_height() - 96.0).max(120.0)).auto_shrink([false, true]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let origin = ui.min_rect().top();
                        let hl = ui.painter().add(Shape::Noop);
                        let mut selected_rect = None;
                        for (title, items) in sections {
                            let items: Vec<NavItem> = items.into_iter().filter(|(p, l, _)| query.is_empty() || tx(*l).to_lowercase().contains(&query) || p.keywords().split(' ').any(|k| k.starts_with(query.as_str()))).collect();
                            if items.is_empty() { continue; }
                            // a small heading over each group, so it's clear where things live
                            if !title.is_empty() {
                                ui.add_space(10.0);
                                ui.horizontal(|ui| { ui.add_space(10.0); ui.label(RichText::new(tx(title).to_uppercase()).size(10.5).family(bf()).color(DIM).extra_letter_spacing(0.7)); });
                                ui.add_space(2.0);
                            }
                            for (page, label, badge) in items {
                                let (rect, clicked) = nav_item(ui, page, label, self.tab == page, badge);
                                if self.tab == page {
                                    selected_rect = Some(rect);
                                    // when a page is opened from elsewhere (a dashboard tile), bring it into view in the menu
                                    let shown = ui.ctx().data(|d| d.get_temp::<Page>(Id::new("nav_shown")));
                                    if shown != Some(page) { ui.scroll_to_rect(rect, None); ui.ctx().data_mut(|d| d.insert_temp(Id::new("nav_shown"), page)); }
                                }
                                if clicked { self.tab = page; self.nav_search.clear(); }
                            }
                        }
                        // sliding selection capsule (springs between items)
                        if let Some(r) = selected_rect {
                            let y = spring(ui.ctx(), Id::new("nav_hl"), r.top() - origin, 0.05);
                            let hr = Rect::from_min_size(pos2(r.left(), origin + y), r.size());
                            ui.painter().set(hl, Shape::Vec(vec![
                                Shape::from(Shadow { offset: [0, 2], blur: 14, spread: 0, color: alpha(accent(), 0.35) }.as_shape(hr, cr(10.0))),
                                Shape::rect_filled(hr, cr(10.0), lerp_color(Color32::from_rgb(24, 34, 60), accent(), 0.55)),
                                Shape::closed_line(rounded_points(hr.shrink(0.5), 10.0), PathStroke::new_uv(1.0_f32, move |_r, p| {
                                    let d = (hr.center().y - p.y) / (hr.height() / 2.0);
                                    white(0.04 + 0.14 * d.max(0.0))
                                })),
                            ]));
                        }
                    });
                    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            self.language_menu(ui);
                            ui.allocate_ui_with_layout(vec2(ui.available_width(), 32.0), Layout::right_to_left(Align::Center), |ui| {
                                badge(ui, &self.profile.to_uppercase(), if self.profile == "Gaming" { PINK } else { BLUE });
                            });
                        });
                        ui.add_space(4.0);
                        if button_w(ui, if en { "Report a bug or idea" } else { "Zgłoś błąd lub pomysł" }, Btn::Ghost, true, Some(ui.available_width())).clicked() { self.open_feedback(None); }
                    });
                });
            });
    }

    /// "Dynamic Island"-style activity pill at the top of the content area. Compact when idle
    /// (status + live CPU/RAM); springs wider while something runs. Click → activity log.
    fn island(&mut self, ctx: &egui::Context, area: Rect) {
        let en = self.lang_en;
        let scanning = self.scanning();
        let active = scanning || self.bg_task.is_some() || self.installing || self.st.busy() || self.gaming_busy() || self.load_busy();
        let t = spring(ctx, Id::new("island"), if active { 1.0 } else { 0.0 }, 0.002);
        let ta = t.clamp(0.0, 1.0);
        let w = (230.0 + 250.0 * t).min(area.width() - 40.0);
        let m = self.overlay_metrics.clone();
        let cpu = smooth(ctx, Id::new("isl_cpu"), m.cpu, 3.0);
        let ram = smooth(ctx, Id::new("isl_ram"), ram_pct(&m).unwrap_or(0.0), 3.0);
        let (title, progress) = if scanning {
            let stage = if self.smart_stage > 0 { format!("Smart Scan {}/3", self.smart_stage) } else { scan_name(self.active_kind.unwrap_or(Kind::System), en).to_string() };
            let now_txt = if self.now.is_empty() { self.tr("Przygotowanie…", "Preparing…").to_string() } else { self.now.clone() };
            let overall = if self.smart_stage > 0 { (self.smart_stage as f32 - 1.0 + self.p) / 3.0 } else { self.p };
            (format!("{stage}  ·  {now_txt}"), Some(overall))
        } else if let Some(task) = &self.bg_task {
            (task.label.clone(), None)
        } else if self.installing {
            (self.install_status.clone(), None)
        } else if let Some(s) = self.stress_status().or_else(|| self.gaming_status()).or_else(|| self.load_status()) {
            s
        } else {
            (String::new(), None)
        };
        let mut open_log = false;
        egui::Area::new(Id::new("island_area"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(pos2(area.center().x, area.top() + 13.0))
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 40.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() { open_log = true; }
                let hov = smooth(ctx, Id::new("isl_hov"), if resp.hovered() { 1.0 } else { 0.0 }, 14.0);
                let p = ui.painter();
                p.add(Shape::from(Shadow { offset: [0, 8], blur: 26, spread: 0, color: Color32::from_black_alpha(110) }.as_shape(rect, cr(20.0))));
                p.rect_filled(rect, cr(20.0), Color32::from_rgba_premultiplied(0, 0, 0, 238));
                p.rect_stroke(rect, cr(20.0), Stroke::new(1.0_f32, white(0.07 + 0.06 * hov)), StrokeKind::Inside);
                let inner = rect.shrink2(vec2(16.0, 0.0));
                let y = rect.center().y;
                // idle layer
                if ta < 0.99 {
                    let a = 1.0 - ta;
                    let pulse = (ui.input(|i| i.time) as f32 * 1.1).fract();
                    let dot = pos2(inner.left() + 4.0, y);
                    p.circle_filled(dot, 3.5 + 5.0 * pulse, alpha(GREEN, 0.35 * (1.0 - pulse) * a));
                    p.circle_filled(dot, 3.5, alpha(GREEN, a));
                    p.text(pos2(inner.left() + 16.0, y), Align2::LEFT_CENTER, tx(self.tr("Gotowy", "Ready")), FontId::new(13.5, bf()), alpha(TEXT, a));
                    p.text(pos2(inner.right(), y), Align2::RIGHT_CENTER, format!("CPU {cpu:.0}%   RAM {ram:.0}%"), FontId::proportional(12.5), alpha(MUTED, a));
                }
                // active layer
                if ta > 0.01 {
                    let a = ta;
                    paint_spinner(p, pos2(inner.left() + 8.0, y), 16.0, alpha(Color32::WHITE, a), ui.input(|i| i.time) as f32);
                    let mut right = inner.right();
                    if let Some(f) = progress {
                        let shown = smooth(ctx, Id::new("isl_pct"), f.clamp(0.0, 1.0), 5.0);
                        let g = p.layout_no_wrap(format!("{:.0}%", shown * 100.0), FontId::new(13.0, bf()), alpha(TEAL, a));
                        p.galley(pos2(right - g.size().x, y - g.size().y / 2.0), g.clone(), alpha(TEAL, a));
                        right -= g.size().x + 10.0;
                        let bar = Rect::from_min_size(pos2(right - 64.0, y - 2.5), vec2(64.0, 5.0));
                        p.rect_filled(bar, cr(2.5), alpha(white(0.16), a));
                        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * shown, 5.0)), cr(2.5), alpha(TEAL, a));
                        right -= 74.0;
                    }
                    let mut job = LayoutJob::single_section(tx(&title), egui::TextFormat::simple(FontId::new(13.5, bf()), alpha(TEXT, a)));
                    job.wrap.max_width = (right - inner.left() - 28.0).max(10.0);
                    job.wrap.max_rows = 1;
                    job.wrap.break_anywhere = true;
                    job.wrap.overflow_character = Some('…');
                    let g = p.layout_job(job);
                    p.galley(pos2(inner.left() + 26.0, y - g.size().y / 2.0), g, alpha(TEXT, a));
                    ui.ctx().request_repaint();
                }
            });
        if open_log { self.tab = if self.st.busy() && !scanning && self.bg_task.is_none() { Page::from_stress_tab(self.st.tab) } else if self.gaming_busy() { Page::from_gaming_tab(self.gm.tab) } else if self.load_busy() && !scanning && self.bg_task.is_none() { Page::Miners } else { Page::Activity }; }
    }

    fn draw_toasts(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        for t in &mut self.toasts { if t.born.is_none() { t.born = Some(now); } }
        const LIFE: f64 = 5.5;
        self.toasts.retain(|t| now - t.born.unwrap_or(now) < LIFE);
        if self.toasts.is_empty() { return; }
        ctx.request_repaint();
        let mut dismiss = None;
        egui::Area::new(Id::new("nexus_toasts"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-24.0, -24.0))
            .show(ctx, |ui| {
                ui.set_max_width(390.0);
                for (i, t) in self.toasts.iter().enumerate() {
                    let born = t.born.unwrap_or(now);
                    let age = (now - born) as f32;
                    let enter = ease_out(age / 0.4);
                    let leave = ease_out((age - (LIFE as f32 - 0.45)) / 0.45);
                    let resp = ui.scope(|ui| {
                        ui.multiply_opacity((enter * (1.0 - leave)).clamp(0.0, 1.0));
                        ui.horizontal(|ui| {
                            ui.add_space((1.0 - enter) * 60.0 + leave * 60.0);
                            let bg = ui.painter().add(Shape::Noop);
                            let ir = Frame::new().inner_margin(Margin::symmetric(16, 13)).show(ui, |ui| {
                                ui.set_width(330.0);
                                ui.horizontal_top(|ui| {
                                    let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                                    ui.painter().circle_filled(r.center(), 13.0, t.level.color());
                                    ui.painter().text(r.center(), Align2::CENTER_CENTER, t.level.icon(), FontId::proportional(13.0), Color32::WHITE);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(bold(&t.title, 14.5).color(TEXT));
                                        ui.add(egui::Label::new(RichText::new(truncate(&t.text, 200)).color(MUTED).size(13.0)).wrap());
                                    });
                                });
                            });
                            let r = ir.response.rect;
                            ui.painter().set(bg, Shape::Vec(glass_shapes(ctx, r, 22.0, 0.6, Some(t.level.color()), 0.0)));
                            ir.response
                        })
                        .inner
                    });
                    if resp.inner.interact(Sense::click()).clicked() { dismiss = Some(i); }
                    ui.add_space(6.0);
                }
            });
        if let Some(i) = dismiss { self.toasts.remove(i); }
    }

    /// Always-on-top performance overlay. Rendered as an *immediate* viewport (a deferred one froze both windows
    /// on Windows/glow). The window is per-pixel transparent. With refraction on, the screen behind it is captured
    /// and bent by the GPU like real liquid glass (see `glass.rs`); otherwise a clear glass slab is drawn.
    fn overlay_viewport(&mut self, ctx: &egui::Context) {
        let hwnd_key = Id::new("ov_hwnd");
        if !self.overlay_enabled {
            ctx.data_mut(|d| d.remove::<i64>(hwnd_key));
            self.overlay_glass = None;
            return;
        }
        // start/stop the backdrop capture once the overlay window exists
        let hwnd = ctx.data(|d| d.get_temp::<i64>(hwnd_key));
        if !self.overlay_refract {
            self.overlay_glass = None;
        } else if self.overlay_glass.is_none() {
            if let Some(h) = hwnd.filter(|h| *h != 0) { self.overlay_glass = glass::GlassState::start(h as isize, "nexus_glass_overlay"); }
        }
        let backdrop = self.overlay_glass.as_mut().and_then(|g| g.backdrop(ctx));
        let en = self.lang_en;
        let m = self.overlay_metrics.clone();
        let history = &self.overlay_history;
        let close = self.overlay_close.clone();
        let frac = self.metrics_frac();
        let tint = self.overlay_tint;
        let rate = self.overlay_fps();
        const TITLE: &str = "NEXUS Performance Overlay";
        // start position; `NEXUS_OVERLAY_POS=x,y` overrides it (used for testing)
        let start = std::env::var("NEXUS_OVERLAY_POS").ok().and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some([x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?])
        }).unwrap_or([24.0, 24.0]);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("nexus_performance_overlay"),
            egui::ViewportBuilder::default().with_title(TITLE).with_inner_size([300.0, if rate.is_some() { 382.0 } else { 340.0 }]).with_position(start).with_decorations(false).with_transparent(true).with_always_on_top().with_resizable(false),
            |ctx, _class| {
                // strip the native caption once the window exists (it would show through the clear glass)
                if hwnd.is_none() {
                    if let Some(h) = win_glass::apply(TITLE) { ctx.data_mut(|d| d.insert_temp(hwnd_key, h as i64)); }
                }
                egui::CentralPanel::default().frame(Frame::new()).show(ctx, |ui| {
                    let full = ui.max_rect().shrink(1.0);
                    let radius = 24.0;
                    match backdrop {
                        Some(b) => {
                            glass::paint_refraction(ui.painter(), full, radius, b, ctx.pixels_per_point(), 22.0);
                            paint_glass_finish(ui.painter(), full, radius, tint);
                        }
                        None => paint_clear_glass(ui.painter(), full, radius, tint),
                    }
                    let inner = full.shrink2(vec2(18.0, 15.0));
                    let mut ui = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
                    let ui = &mut ui;
                    // header: drag handle + live pill + close
                    let head_shadow = ui.painter().add(Shape::Noop);
                    let head = ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        paint_logo(ui.painter(), r.center(), 8.5, 0.0);
                        ui.label(bold("NEXUS", 13.5).color(TEXT));
                        let pulse = (ui.input(|i| i.time) as f32 * 1.2).fract();
                        Frame::new().fill(alpha(GREEN, 0.16)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(7, 1)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                ui.painter().circle_filled(r.center(), 2.5 + 3.0 * pulse, alpha(GREEN, 0.4 * (1.0 - pulse)));
                                ui.painter().circle_filled(r.center(), 2.5, GREEN);
                                ui.label(RichText::new("LIVE").size(10.0).family(bf()).color(GREEN).extra_letter_spacing(0.6));
                            });
                        });
                        ui.allocate_ui_with_layout(vec2(ui.available_width(), 22.0), Layout::right_to_left(Align::Center), |ui| {
                            let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                            let hov = smooth(ui.ctx(), Id::new("ov_x"), if resp.hovered() { 1.0 } else { 0.0 }, 16.0);
                            ui.painter().circle_filled(r.center(), 11.0, lerp_color(white(0.12), alpha(RED, 0.85), hov));
                            let s = 3.8;
                            let col = lerp_color(Color32::from_gray(215), Color32::WHITE, hov);
                            ui.painter().line_segment([r.center() + vec2(-s, -s), r.center() + vec2(s, s)], Stroke::new(2.0_f32, col));
                            ui.painter().line_segment([r.center() + vec2(-s, s), r.center() + vec2(s, -s)], Stroke::new(2.0_f32, col));
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { close.store(true, Ordering::Relaxed); }
                        });
                    }).response;
                    ui.painter().set(head_shadow, text_halo(Rect::from_min_max(head.rect.min, pos2(head.rect.min.x + 120.0, head.rect.max.y))));
                    let drag_rect = Rect::from_min_max(head.rect.min, pos2(head.rect.right() - 30.0, head.rect.bottom()));
                    if ui.interact(drag_rect, Id::new("ov_drag"), Sense::drag()).drag_started() { ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag); }
                    ui.add_space(8.0);

                    // metric rows: label · big value · detail, with a thin animated bar
                    let opt = |v: Option<String>| v.unwrap_or_else(|| "—".into());
                    let metric = |ui: &mut Ui, label: &str, value: Option<f32>, detail: String, color: Color32| {
                        let shown = value.map(|v| smooth(ui.ctx(), Id::new(("ov", label)), v.clamp(0.0, 100.0), 5.0));
                        let halo = ui.painter().add(Shape::Noop);
                        let row = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.add_sized(vec2(38.0, 20.0), egui::Label::new(RichText::new(label).family(bf()).size(11.5).color(lerp_color(color, Color32::WHITE, 0.25))));
                            ui.label(heavy(shown.map(|v| format!("{v:.0}%")).unwrap_or_else(|| "—".into()), 17.0).color(TEXT));
                            ui.allocate_ui_with_layout(vec2(ui.available_width(), 20.0), Layout::right_to_left(Align::Center), |ui| {
                                ui.add(egui::Label::new(RichText::new(detail).size(11.0).color(Color32::from_gray(225))).truncate());
                            });
                        }).response;
                        ui.painter().set(halo, text_halo(row.rect));
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
                        ui.painter().rect_filled(r, cr(2.0), Color32::from_rgba_unmultiplied(255, 255, 255, 46));
                        if let Some(v) = shown {
                            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * v / 100.0, 4.0)), cr(2.0), color);
                        }
                        ui.add_space(3.0);
                    };
                    if let Some(s) = rate {
                        let halo = ui.painter().add(Shape::Noop);
                        let r = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.add_sized(vec2(38.0, 26.0), egui::Label::new(RichText::new("FPS").family(bf()).size(11.5).color(lerp_color(YELLOW, Color32::WHITE, 0.25))));
                            ui.label(heavy(format!("{:.0}", s.avg), 25.0).color(TEXT));
                            ui.allocate_ui_with_layout(vec2(ui.available_width(), 26.0), Layout::right_to_left(Align::Center), |ui| { ui.label(RichText::new(format!("1% low {:.0} · {:.1} ms", s.low, 1000.0 / s.avg.max(0.1))).size(11.0).color(Color32::from_gray(225))); });
                        }).response;
                        ui.painter().set(halo, text_halo(r.rect));
                        ui.add_space(4.0);
                    }
                    metric(ui, "CPU", Some(m.cpu), match (crate::board::cpu_temp(), m.cpu_clock_mhz) { (Some(t), Some(v)) => format!("{t:.0}°C · {:.2} GHz", v as f32 / 1000.0), (_, v) => opt(v.map(|v| format!("{:.2} GHz", v as f32 / 1000.0))) }, TEAL);
                    metric(ui, "RAM", ram_pct(&m), format!("{:.1} / {:.0} GB", m.ram_used_gb, m.ram_total_gb), PURPLE);
                    metric(ui, "GPU", m.gpu, if m.gpu.is_some() { format!("{} · {} MHz", opt(m.gpu_temp.map(|v| format!("{v:.0}°C"))), opt(m.gpu_clock.map(|v| v.to_string()))) } else { (if en { "no NVIDIA telemetry" } else { "brak danych NVIDIA" }).to_string() }, GREEN);
                    if let (Some(u), Some(t)) = (m.vram_used_gb, m.vram_total_gb) { metric(ui, "VRAM", Some(if t > 0.0 { u / t * 100.0 } else { 0.0 }), format!("{u:.1} / {t:.0} GB"), PINK); }
                    // gliding CPU/GPU history
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                    let cp = ui.painter().with_clip_rect(r.expand2(vec2(0.0, 5.0)));
                    let pulse = (ui.input(|i| i.time) as f32 * 1.6).fract();
                    plot_series(&cp, r, r.left(), history, frac, |m| m.gpu, GREEN, pulse);
                    plot_series(&cp, r, r.left(), history, frac, |m| Some(m.cpu), TEAL, pulse);
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            },
        );
    }

    /// Tray icon, close-to-tray, start-in-tray, pausing work while hidden and automatic updates.
    fn desktop_integration(&mut self, ctx: &egui::Context) {
        let en = self.lang_en;
        let tried = Id::new("tray_tried");
        if self.tray.is_none() && self.agreement_accepted && !ctx.data(|d| d.get_temp::<bool>(tried).unwrap_or(false)) {
            ctx.data_mut(|d| d.insert_temp(tried, true));
            let labels = if en { ["Open NEXUS", "Live monitor", "Performance overlay", "Quit NEXUS"] } else { ["Otwórz NEXUS", "Monitor na żywo", "Overlay wydajności", "Zakończ NEXUS"] };
            self.tray = tray::Tray::start(ctx, "NEXUS Optimizer", labels.map(tx).each_ref().map(|s| s.as_str()));
            let added = self.tray.as_ref().map(|t| t.icon_added).unwrap_or(false);
            self.log(if added { Level::Ok } else { Level::Warn }, match (added, en) {
                (true, false) => "Ikona NEXUS dodana do zasobnika (obok zegara, także w ukrytych ikonach)",
                (true, true) => "NEXUS icon added to the tray (next to the clock, also under hidden icons)",
                (false, false) => "Nie udało się dodać ikony do zasobnika",
                (false, true) => "Couldn't add the tray icon",
            });
            // test hook: `NEXUS_TRAY_TEST=1` hides into the tray and opens the mini-monitor like a click on the icon
            if added && std::env::var_os("NEXUS_TRAY_TEST").is_some() {
                self.start_in_tray = true;
                let s = ctx.input(|i| i.viewport().monitor_size).unwrap_or(vec2(1920.0, 1080.0));
                let ppp = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(1.0);
                let (x, y) = ((s.x - 60.0) * ppp, (s.y - 30.0) * ppp);
                self.tray_popup = Some(tray_popup_pos(ctx, [x as i32 - 10, y as i32 - 10, x as i32 + 10, y as i32 + 10]));
            }
        }
        let quitting = Id::new("quitting");
        let now = ctx.input(|i| i.time);
        for ev in self.tray.as_ref().map(|t| t.take_events()).unwrap_or_default() {
            match ev {
                tray::TrayEvent::TogglePopup { anchor } => {
                    // a click on the icon also steals focus from an open popup; don't instantly reopen it
                    let closed_at = ctx.data(|d| d.get_temp::<f64>(Id::new("tp_closed_at"))).unwrap_or(-10.0);
                    if self.tray_popup.is_some() { self.tray_popup = None; }
                    else if now - closed_at > 0.4 { self.tray_popup = Some(tray_popup_pos(ctx, anchor)); }
                }
                tray::TrayEvent::Open => self.leave_tray(ctx),
                tray::TrayEvent::OpenMonitor => { self.tab = Page::Monitor; self.leave_tray(ctx); }
                tray::TrayEvent::ToggleOverlay => { let on = !self.overlay_enabled; self.set_overlay(on); }
                tray::TrayEvent::Quit => {
                    ctx.data_mut(|d| d.insert_temp(quitting, true));
                    if self.in_tray { tray::show_main_window(); self.in_tray = false; }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        // the window's ✕ keeps NEXUS running in the tray (quit from the tray menu)
        let quit = ctx.data(|d| d.get_temp::<bool>(quitting).unwrap_or(false));
        if ctx.input(|i| i.viewport().close_requested()) && self.tray.is_some() && self.settings.close_to_tray && self.agreement_accepted && !quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.go_to_tray();
        }
        if self.start_in_tray && self.agreement_accepted && self.tray.is_some() { self.start_in_tray = false; self.go_to_tray(); }
        // nothing on screen needs metrics → the sampler (incl. nvidia-smi) sleeps
        self.metrics_paused.store(self.in_tray && self.tray_popup.is_none() && !self.overlay_enabled, Ordering::Relaxed);
        // automatic updates: re-check every 6 h; install right away while NEXUS idles in the tray
        if self.settings.auto_update && self.agreement_accepted {
            let key = Id::new("upd_last");
            match ctx.data(|d| d.get_temp::<std::time::Instant>(key)) {
                None => ctx.data_mut(|d| d.insert_temp(key, std::time::Instant::now())),
                Some(t) if t.elapsed() > std::time::Duration::from_secs(6 * 3600) && self.urx.is_none() && !self.downloading_update => {
                    ctx.data_mut(|d| d.insert_temp(key, std::time::Instant::now()));
                    self.updates();
                }
                _ => {}
            }
            if self.in_tray && self.tray_popup.is_none() && !self.overlay_enabled && self.bg_task.is_none() && !self.installing {
                if let Some(path) = self.downloaded_update.clone() {
                    let once = Id::new("upd_auto_tried");
                    if !ctx.data(|d| d.get_temp::<bool>(once).unwrap_or(false)) {
                        ctx.data_mut(|d| d.insert_temp(once, true));
                        if schedule_self_update_with(&path, Some("--tray")).is_ok() {
                            self.tray = None; // removes the icon; the updated NEXUS puts it back
                            std::thread::sleep(std::time::Duration::from_millis(150));
                            std::process::exit(0);
                        }
                    }
                }
            }
        }
    }

    fn go_to_tray(&mut self) {
        if tray::hide_main_window() {
            self.in_tray = true;
            let en = self.lang_en;
            self.log(Level::Info, if en { "NEXUS is running in the tray (next to the clock)" } else { "NEXUS działa w zasobniku (obok zegara)" });
        }
    }

    fn leave_tray(&mut self, ctx: &egui::Context) {
        self.tray_popup = None;
        if self.in_tray && tray::show_main_window() { self.in_tray = false; self.page_since = ctx.input(|i| i.time); }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// The glass mini-monitor that pops up above the tray icon.
    fn tray_popup_viewport(&mut self, ctx: &egui::Context) {
        let hwnd_key = Id::new("tp_hwnd");
        let Some(pos) = self.tray_popup else {
            self.tray_glass = None;
            ctx.data_mut(|d| {
                d.remove::<i64>(hwnd_key);
                d.remove::<bool>(Id::new("tp_focus"));
                d.remove::<f64>(Id::new("tp_t0"));
            });
            return;
        };
        let hwnd = ctx.data(|d| d.get_temp::<i64>(hwnd_key));
        if !self.overlay_refract {
            self.tray_glass = None;
        } else if self.tray_glass.is_none() {
            if let Some(h) = hwnd.filter(|h| *h != 0) { self.tray_glass = glass::GlassState::start(h as isize, "nexus_glass_tray"); }
        }
        let backdrop = self.tray_glass.as_mut().and_then(|g| g.backdrop(ctx));
        let en = self.lang_en;
        let m = self.overlay_metrics.clone();
        let history = &self.overlay_history;
        let frac = self.metrics_frac();
        let tint = self.overlay_tint;
        let overlay_on = self.overlay_enabled;
        let now = ctx.input(|i| i.time);
        let mut action: Option<u8> = None; // 0 close · 1 open app · 2 toggle overlay
        const TITLE: &str = "NEXUS Monitor";
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("nexus_tray_popup"),
            egui::ViewportBuilder::default().with_title(TITLE).with_inner_size(TRAY_POPUP_SIZE).with_position(pos).with_decorations(false).with_transparent(true).with_always_on_top().with_resizable(false).with_taskbar(false),
            |ctx, _class| {
                if hwnd.is_none() {
                    if let Some(h) = win_glass::apply(TITLE) {
                        ctx.data_mut(|d| d.insert_temp(hwnd_key, h as i64));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                }
                // closes like a flyout: when it loses focus, or on Esc
                let focused = ctx.input(|i| i.viewport().focused).unwrap_or(false);
                let fk = Id::new("tp_focus");
                if focused { ctx.data_mut(|d| d.insert_temp(fk, true)); }
                else if ctx.data(|d| d.get_temp::<bool>(fk).unwrap_or(false)) { action = Some(0); }
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) { action = Some(0); }
                let t0 = ctx.data_mut(|d| *d.get_temp_mut_or(Id::new("tp_t0"), now));
                let t = ease_out(((now - t0) / 0.25) as f32);
                egui::CentralPanel::default().frame(Frame::new()).show(ctx, |ui| {
                    ui.multiply_opacity(t.max(0.05));
                    let full = ui.max_rect().shrink(1.0);
                    let radius = 24.0;
                    match backdrop {
                        Some(b) => {
                            glass::paint_refraction(ui.painter(), full, radius, b, ctx.pixels_per_point(), 20.0);
                            paint_glass_finish(ui.painter(), full, radius, tint);
                        }
                        None => paint_clear_glass(ui.painter(), full, radius, tint),
                    }
                    let inner = full.shrink2(vec2(18.0, 14.0));
                    let mut ui = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
                    let ui = &mut ui;
                    let halo = ui.painter().add(Shape::Noop);
                    let head = ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        paint_logo(ui.painter(), r.center(), 8.5, 0.0);
                        ui.label(bold("NEXUS", 13.5).color(TEXT));
                        ui.label(RichText::new(if en { "Live monitor" } else { "Monitor na żywo" }).size(12.5).color(Color32::from_gray(220)));
                        ui.allocate_ui_with_layout(vec2(ui.available_width(), 20.0), Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(clock_at(now_secs())[..5].to_string()).size(12.0).color(Color32::from_gray(220)));
                        });
                    }).response;
                    ui.painter().set(halo, text_halo(head.rect));
                    ui.add_space(8.0);
                    let ram = ram_pct(&m);
                    let items: [(&str, Option<f32>, Color32, String); 3] = [
                        ("CPU", Some(m.cpu), TEAL, m.cpu_clock_mhz.map(|v| format!("{:.2} GHz", v as f32 / 1000.0)).unwrap_or_default()),
                        ("RAM", ram, PURPLE, format!("{:.1} / {:.0} GB", m.ram_used_gb, m.ram_total_gb)),
                        ("GPU", m.gpu, GREEN, m.gpu_temp.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "—".into())),
                    ];
                    ui.columns(3, |c| {
                        for (i, (label, v, color, sub)) in items.into_iter().enumerate() {
                            c[i].vertical_centered(|ui| {
                                let h = ui.painter().add(Shape::Noop);
                                ring(ui, Id::new(("tp_ring", label)), 76.0, v.unwrap_or(0.0) / 100.0, color, if v.is_some() { None } else { Some("—") }, label, false);
                                let s = ui.label(RichText::new(sub).size(11.0).color(Color32::from_gray(225)));
                                ui.painter().set(h, text_halo(s.rect.union(Rect::from_center_size(s.rect.center() - vec2(0.0, 44.0), vec2(56.0, 40.0)))));
                            });
                        }
                    });
                    ui.add_space(4.0);
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
                    let cp = ui.painter().with_clip_rect(r.expand2(vec2(0.0, 5.0)));
                    let pulse = (ui.input(|i| i.time) as f32 * 1.6).fract();
                    plot_series(&cp, r, r.left(), history, frac, |m| m.gpu, GREEN, pulse);
                    plot_series(&cp, r, r.left(), history, frac, |m| Some(m.cpu), TEAL, pulse);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if button(ui, if en { "Open NEXUS" } else { "Otwórz NEXUS" }, Btn::Primary, true).clicked() { action = Some(1); }
                        let ov = match (overlay_on, en) { (true, false) => "Overlay: wł.", (false, false) => "Overlay: wył.", (true, true) => "Overlay: on", (false, true) => "Overlay: off" };
                        if button(ui, ov, Btn::Ghost, true).clicked() { action = Some(2); }
                    });
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            },
        );
        match action {
            Some(0) => { self.tray_popup = None; ctx.data_mut(|d| d.insert_temp(Id::new("tp_closed_at"), now)); }
            Some(1) => self.leave_tray(ctx),
            Some(2) => { let on = !self.overlay_enabled; self.set_overlay(on); }
            _ => {}
        }
    }

    fn agreement_screen(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(Frame::new().inner_margin(Margin::same(24))).show(ctx, |ui| {
            let w = ui.available_width().min(780.0);
            let h = ui.available_height();
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
                paint_logo(ui.painter(), r.center(), 32.0, 1.0);
                ui.add_space(6.0);
                ui.label(bold("NEXUS Optimizer", 30.0).color(TEXT));
                ui.label(RichText::new("Umowa użytkownika · przeczytaj przed pierwszym użyciem").color(MUTED));
                ui.add_space(6.0);
                self.language_menu(ui);
                ui.add_space(14.0);
                ui.allocate_ui_with_layout(vec2(w, h - 230.0), Layout::top_down(Align::Min), |ui| {
                    glass(ui, Id::new("agreement"), 24.0, Margin::same(22), false, None, |ui| {
                        egui::ScrollArea::vertical().max_height((h - 400.0).max(160.0)).auto_shrink([false, false]).show(ui, |ui| {
                            for (head, text) in AGREEMENT {
                                ui.label(bold(head, 15.5).color(TEXT));
                                ui.add(egui::Label::new(RichText::new(text).color(MUTED).size(14.0)).wrap());
                                ui.add_space(10.0);
                            }
                        });
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            toggle(ui, &mut self.agreement_checked, true);
                            ui.label(RichText::new("Przeczytałem(-am) i akceptuję User Agreement.").color(TEXT));
                        });
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if button(ui, "Akceptuję i przechodzę dalej", Btn::Primary, self.agreement_checked).clicked() {
                                match save_agreement_acceptance() {
                                    Ok(()) => { self.agreement_accepted = true; self.first_look = true; self.log(Level::Ok, "Zaakceptowano User Agreement"); self.updates(); }
                                    Err(e) => self.rollback_note = format!("Nie udało się zapisać akceptacji: {e}"),
                                }
                            }
                            ui.label(RichText::new("Jeśli nie akceptujesz warunków, zamknij aplikację.").color(DIM).size(12.5));
                        });
                    });
                });
            });
        });
    }

    /// Button with the current language; the list shows each one under its own name.
    fn language_menu(&mut self, ui: &mut Ui) {
        let key = Id::new("lang_open");
        let open = ui.ctx().data(|d| d.get_temp::<bool>(key)).unwrap_or_else(|| std::env::var_os("NEXUS_TEST_LANGMENU").is_some());
        let b = pill_button(ui, &format!("🌐  {}", lang::current().name()));
        if b.clicked() { ui.ctx().data_mut(|d| d.insert_temp(key, !open)); }
        if !open { return; }
        let up = b.rect.top() > 300.0;
        let at = if up { b.rect.left_top() - vec2(0.0, 8.0) } else { b.rect.left_bottom() + vec2(0.0, 8.0) };
        let area = egui::Area::new(Id::new("lang_menu")).order(egui::Order::Foreground).pivot(if up { Align2::LEFT_BOTTOM } else { Align2::LEFT_TOP }).fixed_pos(at).show(ui.ctx(), |ui| {
            Frame::new().fill(Color32::from_rgb(28, 30, 44)).stroke(Stroke::new(1.0_f32, Color32::from_rgb(70, 74, 100))).corner_radius(cr(14.0)).inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.set_width(170.0);
                for l in Lang::ALL {
                    if nav_choice(ui, l.name(), l == lang::current()) {
                        lang::set(l);
                        self.lang_en = l != Lang::Pl;
                        self.sc.forget_view();
                        if let Err(e) = lang::save(l) { self.notify(Level::Err, "language.txt", &e.to_string()); }
                        ui.ctx().data_mut(|d| d.insert_temp(key, false));
                    }
                }
            });
        });
        if ui.input(|i| i.pointer.any_pressed()) && !area.response.rect.contains(ui.input(|i| i.pointer.interact_pos()).unwrap_or_default()) && !b.hovered() { ui.ctx().data_mut(|d| d.insert_temp(key, false)); }
    }

    fn floating_bars(&mut self, ctx: &egui::Context, area: Rect) {
        let en = self.lang_en;
        let any_modal = self.apply_selected_dialog || self.catalog_apply_dialog || self.script_open() || self.fix_all_open();
        let rec_sel = self.changes.iter().filter(|c| c.selected && SUPPORTED_TWEAKS.contains(&c.name.as_str())).count();
        let text = if en { format!("{rec_sel} change(s) selected") } else { format!("Wybrano zmian: {rec_sel}") };
        if floating_bar(ctx, "fb_rec", area, self.tab == Page::Recommendations && rec_sel > 0 && !any_modal, &text, if en { "Review & apply" } else { "Przejrzyj i zastosuj" }, !self.locked()) {
            self.apply_selected_dialog = true;
        }
        let items = optimization_catalog::catalog();
        let chosen: Vec<&str> = items.iter().enumerate().filter(|(i, it)| self.catalog_selected.get(*i).copied().unwrap_or(false) && can_batch(it.title)).map(|(_, it)| it.title).collect();
        let lib_sel = chosen.len();
        let time = crate::scripts::show_time(self.total_time(&chosen), en);
        let text = if en { format!("{lib_sel} item(s) selected, {time}") } else { format!("Wybrano pozycji: {lib_sel}, {time}") };
        if floating_bar(ctx, "fb_lib", area, self.tab == Page::Library && lib_sel > 0 && !any_modal, &text, if en { "Review & run" } else { "Przejrzyj i uruchom" }, !self.locked()) {
            self.catalog_apply_dialog = true;
        }
    }
}

/// One line of a small menu.
fn nav_choice(ui: &mut Ui, text: &str, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, text));
    if selected || resp.hovered() { ui.painter().rect_filled(rect, cr(9.0), if selected { alpha(accent(), 0.45) } else { white(0.08) }); }
    ui.painter().text(pos2(rect.left() + 12.0, rect.center().y), Align2::LEFT_CENTER, text, FontId::new(14.0, if selected { bf() } else { FontFamily::Proportional }), TEXT);
    focus_ring(ui, &resp, rect, 9.0);
    resp.clicked()
}

/// Can this library item run together with others, without asking anything on the way?
fn can_batch(title: &str) -> bool { match crate::scripts::target(title) { Some(Target::Script(s)) => s.batch(), Some(Target::Tweak(_)) => true, _ => false } }

// ───────────────────────────── pages ─────────────────────────────
impl App {
    fn page_dashboard(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        ui.label(heavy(if en { "Optimization center" } else { "Centrum optymalizacji" }, 34.0).color(TEXT));
        ui.label(RichText::new(if en { "Scan your PC, review what NEXUS suggests, and approve only what you want. Every change gets a backup." } else { "Przeskanuj komputer, przejrzyj propozycje NEXUS i zatwierdź tylko to, co chcesz. Każda zmiana ma kopię zapasową." }).color(MUTED).size(14.5));
        ui.add_space(18.0);

        // ── HERO: smart scan ──
        let scanning = self.smart_stage > 0;
        let overall = if scanning { (self.smart_stage as f32 - 1.0 + self.p) / 3.0 } else { 0.0 };
        let score = self.health_score();
        let mut start = false;
        let mut go_rec = false;
        glass(ui, Id::new("hero"), 28.0, Margin::same(28), true, None, |ui| {
            ui.horizontal(|ui| {
                let ring_size = 170.0;
                ui.allocate_ui_with_layout(vec2(ui.available_width() - ring_size - 30.0, ring_size), Layout::top_down(Align::Min), |ui| {
                    ui.label(RichText::new(if en { "SMART SCAN  ·  READ-ONLY" } else { "SMART SCAN  ·  TYLKO ODCZYT" }).size(11.5).family(bf()).color(TEAL).extra_letter_spacing(0.8));
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(heavy(if en { "Find the best optimizations for this PC" } else { "Znajdź najlepsze optymalizacje dla tego komputera" }, 26.0).color(TEXT)).wrap());
                    ui.add(egui::Label::new(RichText::new(if en { "NEXUS checks Windows, hardware and drivers, then prepares a list of suggestions. Nothing changes until you confirm it." } else { "NEXUS sprawdzi Windows, sprzęt i sterowniki, a potem przygotuje listę propozycji. Nic się nie zmieni, dopóki tego nie potwierdzisz." }).color(MUTED)).wrap());
                    ui.add_space(12.0);
                    let scanned = self.smart_done || !self.system_rows.is_empty();
                    let steps = [
                        (if en { "Scan" } else { "Skan" }, if scanning { 1 } else if scanned { 2 } else { 0 }),
                        (if en { "Review" } else { "Przegląd" }, if scanned && !scanning { if self.apply_selected_status.is_empty() { 1 } else { 2 } } else { 0 }),
                        (if en { "Approve" } else { "Zatwierdzenie" }, if self.bg_task.is_some() { 1 } else if !self.apply_selected_status.is_empty() { 2 } else { 0 }),
                    ];
                    ui.horizontal(|ui| {
                        for (i, (label, state)) in steps.iter().enumerate() {
                            let color = match state { 2 => GREEN, 1 => BLUE, _ => GRAY };
                            let k = smooth(ui.ctx(), Id::new(("step", i)), if *state > 0 { 1.0 } else { 0.0 }, 8.0);
                            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                            let p = ui.painter();
                            if *state == 1 {
                                let t = (ui.input(|i| i.time) as f32 * 1.1).fract();
                                p.circle_filled(r.center(), 13.0 + 6.0 * t, alpha(color, 0.25 * (1.0 - t)));
                                ui.ctx().request_repaint();
                            }
                            p.circle_filled(r.center(), 13.0, lerp_color(white(0.10), color, k));
                            p.text(r.center(), Align2::CENTER_CENTER, if *state == 2 { "✔".to_string() } else { (i + 1).to_string() }, FontId::new(12.5, bf()), Color32::WHITE);
                            ui.label(RichText::new(*label).color(if *state > 0 { TEXT } else { MUTED }).size(13.5));
                            if i < 2 {
                                let (r, _) = ui.allocate_exact_size(vec2(28.0, 26.0), Sense::hover());
                                ui.painter().line_segment([pos2(r.left(), r.center().y), pos2(r.right(), r.center().y)], Stroke::new(1.5_f32, if *state == 2 { alpha(GREEN, 0.7) } else { white(0.12) }));
                            }
                        }
                    });
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        let label = if scanning { if en { "Scanning…" } else { "Skanowanie…" } } else if self.smart_done { if en { "Scan again" } else { "Skanuj ponownie" } } else if en { "Run Smart Scan" } else { "Uruchom Smart Scan" };
                        if button(ui, label, Btn::Primary, !self.locked()).clicked() { start = true; }
                        if !self.changes.is_empty() && button(ui, &if en { format!("View recommendations ({})", self.changes.len()) } else { format!("Zobacz zalecenia ({})", self.changes.len()) }, Btn::Ghost, true).clicked() { go_rec = true; }
                    });
                });
                ui.add_space(20.0);
                let (value, center, sub, color) = if scanning {
                    (overall, None, if en { format!("stage {}/3", self.smart_stage) } else { format!("etap {}/3", self.smart_stage) }, BLUE)
                } else if let Some(s) = score {
                    (s as f32 / 100.0, Some(s.to_string()), (if en { "optimization score" } else { "wynik optymalizacji" }).to_string(), if s >= 85 { GREEN } else if s >= 65 { ORANGE } else { RED })
                } else {
                    (0.0, Some("—".to_string()), (if en { "no scan yet" } else { "brak skanu" }).to_string(), BLUE)
                };
                ring(ui, Id::new("hero_ring"), ring_size, value, color, center.as_deref(), &sub, scanning);
            });
            if scanning {
                ui.add_space(12.0);
                ui.label(RichText::new(format!("{} {}", if en { "Now:" } else { "Teraz:" }, if self.now.is_empty() { "…" } else { &self.now })).color(MUTED).size(13.0));
                progress_bar(ui, Id::new("hero_pb"), overall, 6.0, true);
            }
        });
        if start { self.start_smart_scan(); }
        if go_rec { self.tab = Page::Recommendations; }
        ui.add_space(8.0);

        // ── the main tools, one click away ──
        section(ui, if en { "Top tools" } else { "Najważniejsze narzędzia" });
        let tools: [(Page, &str, &str); 6] = [
            (Page::GpuTune, if en { "GPU overclocking" } else { "Podkręcanie karty" }, if en { "More FPS or less heat" } else { "Więcej FPS albo mniej ciepła" }),
            (Page::Benchmark, "Benchmark", if en { "How fast your PC is" } else { "Jak szybki jest Twój PC" }),
            (Page::Fps, if en { "FPS counter" } else { "Licznik FPS" }, if en { "FPS and 1% low in any game" } else { "FPS i 1% low w każdej grze" }),
            (Page::Stability, if en { "Stability test" } else { "Test stabilności" }, if en { "Looks for errors under load" } else { "Szuka błędów pod obciążeniem" }),
            (Page::GamePing, if en { "Game ping" } else { "Ping w grach" }, if en { "Ping to your games' servers" } else { "Ping do serwerów Twoich gier" }),
            (Page::Cs2, if en { "CS2 and pro configs" } else { "CS2 i configi zawodowców" }, if en { "Settings of the best players" } else { "Ustawienia najlepszych graczy" }),
        ];
        let mut go = None;
        for pair in tools.chunks(3) {
            ui.columns(3, |c| {
                for (col, (page, title, sub)) in c.iter_mut().zip(pair) {
                    let inner = glass(col, Id::new(("tool", *page)), 20.0, Margin::same(16), true, None, |ui| {
                        ui.horizontal(|ui| {
                            let (icon, color) = page.icon();
                            squircle(ui, icon, color, 40.0);
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(bold(*title, 15.5).color(TEXT));
                                ui.add(egui::Label::new(RichText::new(*sub).size(12.5).color(MUTED)).truncate());
                            });
                        });
                        ui.min_rect()
                    });
                    let r = col.interact(inner.expand(16.0), Id::new(("tool_click", *page)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked() { go = Some(*page); }
                }
            });
            ui.add_space(8.0);
        }
        if let Some(p) = go { self.tab = p; }

        // ── live metrics ──
        section(ui, if en { "Live" } else { "Na żywo" });
        let m = self.overlay_metrics.clone();
        let frac = self.metrics_frac();
        let hist = &self.overlay_history;
        let cpu_detail = m.cpu_clock_mhz.map(|v| format!("{:.1} GHz", v as f32 / 1000.0)).unwrap_or_default();
        let ram_detail = format!("{:.1} / {:.0} GB", m.ram_used_gb, m.ram_total_gb);
        let gpu_detail = match (m.gpu_temp, m.gpu) { (Some(t), _) => format!("{t:.0}°C"), (None, Some(_)) => String::new(), _ => (if en { "no telemetry" } else { "brak danych" }).to_string() };
        ui.columns(3, |c| {
            metric_widget(&mut c[0], "CPU", Some(m.cpu), "%", &cpu_detail, TEAL, hist, frac, |m| Some(m.cpu));
            metric_widget(&mut c[1], "RAM", ram_pct(&m), "%", &ram_detail, PURPLE, hist, frac, ram_pct);
            metric_widget(&mut c[2], "GPU", m.gpu, "%", &gpu_detail, GREEN, hist, frac, |m| m.gpu);
        });
        ui.add_space(8.0);

        // ── quick actions (grouped list, Settings-style) ──
        section(ui, if en { "Quick actions" } else { "Szybkie akcje" });
        let locked = self.locked();
        let gaming_on = self.profile == "Gaming";
        let overlay_on = self.overlay_enabled;
        let mut action = None;
        let mut overlay_toggle = overlay_on;
        group(ui, Id::new("qa"), |ui| {
            let rows: [(u8, &str, Color32, &str, &str); 6] = [
                (0, "🎮", PINK, "Gaming Mode", if gaming_on { if en { "Active — Game Mode on, Game DVR off" } else { "Aktywny — Game Mode włączony, Game DVR wyłączony" } } else if en { "Game Mode on, Game DVR off. Backed up and reversible." } else { "Włącza Game Mode i wyłącza Game DVR. Z kopią i cofaniem." }),
                (1, "🗑", GREEN, if en { "Safe cleanup" } else { "Bezpieczne czyszczenie" }, if en { "Old TEMP files (7+ days) and DNS cache. Preview first." } else { "Stare pliki TEMP (7+ dni) i pamięć DNS. Najpierw podgląd." }),
                (2, "🚀", YELLOW, if en { "Startup apps" } else { "Autostart" }, if en { "Pick apps that should not start with Windows." } else { "Wybierz aplikacje, które nie muszą startować z Windowsem." }),
                (3, "📈", RED, if en { "Performance overlay" } else { "Overlay wydajności" }, if en { "Always-on-top CPU / RAM / GPU window for gaming." } else { "Okno CPU / RAM / GPU zawsze na wierzchu, do gier." }),
                (4, "🔧", ORANGE, if en { "Driver updates" } else { "Aktualizacje sterowników" }, if en { "Search Windows Update for newer drivers." } else { "Szuka nowszych sterowników w Windows Update." }),
                (5, "♻", MINT, if en { "Backups & restore" } else { "Kopie i przywracanie" }, if en { "Undo any change made by NEXUS." } else { "Cofnij dowolną zmianę wykonaną przez NEXUS." }),
            ];
            for (id, icon, color, title, sub) in rows {
                let clickable = !(id == 0 && gaming_on) && !(locked && matches!(id, 0 | 1));
                let r = row(ui, RowSpec { icon, color, title, subtitle: sub, sep: id < 5, clickable }, |ui| {
                    if id == 3 { toggle(ui, &mut overlay_toggle, true); } else if id == 0 && gaming_on { ui.label(RichText::new("✔").color(GREEN).size(16.0)); } else { chevron(ui); }
                });
                if r.clicked() { action = Some(id); }
            }
        });
        if action == Some(3) { overlay_toggle = !overlay_toggle; }
        if overlay_toggle != overlay_on { self.set_overlay(overlay_toggle); self.log(Level::Info, if overlay_toggle { "Overlay wydajności włączony" } else { "Overlay wydajności wyłączony" }); }
        match action {
            Some(0) => self.gaming_dialog = true,
            Some(1) => self.open_maintenance(),
            Some(2) => self.open_startup(),
            Some(4) => self.tab = Page::Drivers,
            Some(5) => self.tab = Page::Recovery,
            _ => {}
        }
        ui.add_space(8.0);

        // ── recent activity ──
        section(ui, if en { "Recent activity" } else { "Ostatnie zdarzenia" });
        let mut open_log = false;
        group(ui, Id::new("dash_log"), |ui| {
            let recent: Vec<(String, Level, String)> = self.log.iter().rev().filter(|l| l.level != Level::Step).take(5).map(|l| (l.at(), l.level, l.text.clone())).collect();
            if recent.is_empty() { ui.add_space(12.0); ui.horizontal(|ui| { ui.add_space(16.0); ui.label(RichText::new(if en { "Nothing yet." } else { "Na razie pusto." }).color(DIM)); }); ui.add_space(12.0); }
            for (at, level, text) in recent {
                row(ui, RowSpec { icon: level.icon(), color: level.color(), title: &text, subtitle: "", sep: true, clickable: false }, |ui| { ui.label(RichText::new(at).monospace().size(12.0).color(DIM)); });
            }
            if row(ui, RowSpec { icon: "📜", color: GRAY, title: if en { "Full activity log" } else { "Pełny dziennik zdarzeń" }, subtitle: "", sep: false, clickable: true }, chevron).clicked() { open_log = true; }
        });
        if open_log { self.tab = Page::Activity; }
    }

    fn page_recommendations(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Recommendations, if en { "Recommendations" } else { "Zalecenia" }, if en { "What NEXUS found on this PC. Switch on what you want to change — nothing happens until you confirm." } else { "To, co NEXUS znalazł na tym komputerze. Włącz to, co chcesz zmienić — nic się nie wydarzy bez Twojego potwierdzenia." });
        Self::status_callout(ui, en, &self.apply_selected_status.clone());
        for s in [self.power_status.clone(), self.startup_status.clone(), self.mouse_status.clone()] { Self::status_callout(ui, en, &s); }
        self.checkup_card(ui);
        if self.changes.is_empty() {
            if self.checkup_known() { return; }
            let scanned = !self.system_rows.is_empty() || !self.hardware_rows.is_empty();
            let mut start = false;
            card(ui, Id::new("rec_empty"), |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(20.0);
                    squircle(ui, if scanned { "✔" } else { "🔍" }, if scanned { GREEN } else { BLUE }, 64.0);
                    ui.add_space(10.0);
                    ui.label(bold(if scanned { if en { "Everything looks good" } else { "Wszystko wygląda dobrze" } } else if en { "No scan yet" } else { "Brak skanu" }, 21.0).color(TEXT));
                    ui.label(RichText::new(if scanned { if en { "The last scan found nothing that needs attention." } else { "Ostatni skan nie znalazł niczego, co wymaga uwagi." } } else if en { "Run Smart Scan to get personalized recommendations." } else { "Uruchom Smart Scan, aby dostać propozycje dopasowane do tego komputera." }).color(MUTED));
                    ui.add_space(12.0);
                    if button(ui, if en { "Run Smart Scan" } else { "Uruchom Smart Scan" }, Btn::Primary, !self.locked()).clicked() { start = true; }
                    ui.add_space(20.0);
                });
            });
            if start { self.start_smart_scan(); self.tab = Page::Dashboard; }
            return;
        }
        let is_auto = |c: &Change| SUPPORTED_TWEAKS.contains(&c.name.as_str());
        let auto = self.changes.iter().filter(|c| is_auto(c)).count();
        let manual = self.changes.len() - auto;
        let selected = self.changes.iter().filter(|c| c.selected && is_auto(c)).count();
        ui.columns(3, |c| {
            stat_tile(&mut c[0], if en { "Quick changes" } else { "Szybkie zmiany" }, &auto.to_string(), BLUE, "⚡");
            stat_tile(&mut c[1], if en { "With a script" } else { "Ze skryptem" }, &manual.to_string(), ORANGE, "🔍");
            stat_tile(&mut c[2], if en { "Selected" } else { "Zaznaczone" }, &selected.to_string(), GREEN, "✔");
        });
        if auto > 0 {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if selected < auto && button(ui, if en { "Select all quick changes" } else { "Zaznacz wszystkie szybkie zmiany" }, Btn::Ghost, true).clicked() { for c in &mut self.changes { c.selected = is_auto(c); } }
                if selected > 0 && button(ui, if en { "Clear selection" } else { "Odznacz" }, Btn::Ghost, true).clicked() { for c in &mut self.changes { c.selected = false; } }
            });
        }
        let mut script = None;
        for (title, automatic) in [(if en { "Quick changes" } else { "Szybkie zmiany" }, true), (if en { "With a script" } else { "Ze skryptem" }, false)] {
            let n = self.changes.iter().filter(|c| is_auto(c) == automatic).count();
            if n == 0 { continue; }
            ui.add_space(6.0);
            section(ui, title);
            group(ui, Id::new(("recgrp", automatic)), |ui| {
                for (i, c) in self.changes.iter_mut().filter(|c| is_auto(c) == automatic).enumerate() {
                    let (icon, color) = scan_icon(&c.name);
                    let (tag, tag_color) = rec_tag(&c.name, automatic, en);
                    let (mut sel, mut open) = (c.selected, false);
                    let runs = crate::scripts::target(&c.name).is_some();
                    let r = row_h(ui, 80.0, RowSpec { icon, color, title: &c.name, subtitle: &c.description, sep: i + 1 < n, clickable: automatic || runs }, |ui| {
                        if automatic { toggle(ui, &mut sel, true); }
                        if runs { open = pill_button(ui, match (automatic, en) { (true, false) => "Skrypt  ›", (true, true) => "Script  ›", (false, false) => "Wykonaj  ›", _ => "Run  ›" }).clicked(); }
                        row_badge(ui, tag, tag_color);
                    });
                    // the row shows two lines; offer the full text only when there is more
                    let r = if c.description.chars().count() > 160 { r.on_hover_text(tx(&c.description)) } else { r };
                    if automatic && r.clicked() { sel = !sel; }
                    if runs && (open || !automatic && r.clicked()) { script = Some(c.name.clone()); }
                    c.selected = sel;
                }
            });
        }
        if let Some(n) = script { self.open_script(&n); }
    }

    fn page_activity(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Activity, if en { "Activity log" } else { "Dziennik zdarzeń" }, if en { "Everything NEXUS does on this PC — every check, change, backup and error — in real time." } else { "Wszystko, co NEXUS robi na tym komputerze — każde sprawdzenie, zmiana, kopia i błąd — na bieżąco." });
        if self.history_view(ui) { return; }
        ui.horizontal(|ui| {
            badge(ui, &format!("{} {}", self.log.len(), if en { "EVENTS" } else { "ZDARZEŃ" }), BLUE);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 36.0), Layout::right_to_left(Align::Center), |ui| {
                if button(ui, if en { "Clear" } else { "Wyczyść" }, Btn::Ghost, !self.log.is_empty()).clicked() { self.log.clear(); }
            });
        });
        ui.add_space(6.0);
        glass(ui, Id::new("activity"), 18.0, Margin::symmetric(18, 14), false, None, |ui| {
            let mut report = None;
            if self.log.is_empty() { ui.label(RichText::new(if en { "Nothing yet." } else { "Na razie pusto." }).color(DIM)); }
            for l in self.log.iter().rev() {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new(l.at()).monospace().size(12.0).color(DIM));
                    ui.label(RichText::new(l.level.icon()).color(l.level.color()).size(13.5));
                    let text = egui::Label::new(RichText::new(&l.text).color(if l.level == Level::Step { MUTED } else { TEXT }).size(13.5)).wrap();
                    if l.level != Level::Err { ui.add(text); return; }
                    // an error can be reported right from here, with its code
                    ui.allocate_ui_with_layout(vec2(ui.available_width() - 180.0, 0.0), Layout::top_down(Align::Min), |ui| ui.add(text));
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if pill_button(ui, if en { "Report it" } else { "Zgłoś" }).clicked() { report = Some(l.text.clone()); }
                        ui.label(RichText::new(crate::feedback::code(&l.text)).monospace().size(12.0).color(DIM));
                    });
                });
            }
            if let Some(e) = report { self.open_feedback(Some(&e)); }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn scan_hero(&mut self, ui: &mut Ui, kind: Kind, icon: &str, color: Color32, title: &str, desc: &str, cta: &str) -> bool {
        let mut go = false;
        let active = self.active_kind == Some(kind) && self.busy;
        let locked = self.locked();
        let (p, now) = (self.p, self.now.clone());
        let en = self.lang_en;
        card(ui, Id::new(("hero", title)), |ui| {
            ui.horizontal(|ui| {
                squircle(ui, icon, color, 44.0);
                ui.allocate_ui_with_layout(vec2(ui.available_width() - 200.0, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(bold(title, 16.5).color(TEXT));
                    ui.add(egui::Label::new(RichText::new(desc).color(MUTED).size(13.5)).wrap());
                });
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 44.0), Layout::right_to_left(Align::Center), |ui| {
                    if active { spinner(ui, 24.0, TEXT); } else if button(ui, cta, Btn::Primary, !locked).clicked() { go = true; }
                });
            });
            if active {
                ui.add_space(10.0);
                progress_bar(ui, Id::new(("pb", title)), p, 6.0, true);
                ui.label(RichText::new(format!("{} {}", if en { "Now:" } else { "Teraz:" }, if now.is_empty() { "…" } else { &now })).color(MUTED).size(13.0));
            }
        });
        ui.add_space(10.0);
        go
    }

    fn page_system(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::System, "System", if en { "Windows version, memory, startup, services and security status." } else { "Wersja Windows, pamięć, autostart, usługi i stan zabezpieczeń." });
        if self.scan_hero(ui, Kind::System, "🖥", INDIGO, if en { "Read-only system check" } else { "Sprawdzenie systemu (tylko odczyt)" }, if en { "10 checks, about 10–30 seconds. Nothing is changed." } else { "10 kontroli, ok. 10–30 sekund. Nic nie zostanie zmienione." }, if en { "Start scan" } else { "Rozpocznij skan" }) { self.start_scan(Kind::System); }
        self.export_row(ui, true);
        section(ui, if en { "Windows and security" } else { "Windows i zabezpieczenia" });
        self.script_rows(ui, "sys_safety", &[("⬇", "windows_support_check", BLUE), ("🛡", "secure_boot_check", INDIGO), ("🔒", "antivirus_count_check", GREEN)]);
        ui.add_space(6.0);
        if !self.system_rows.is_empty() { section(ui, if en { "Results" } else { "Wyniki" }); }
        for (n, d) in &self.system_rows { result_card(ui, Id::new(("sys", n)), n, d, false); }
    }

    fn export_row(&mut self, ui: &mut Ui, system: bool) {
        let rows = if system { &self.system_rows } else { &self.hardware_rows };
        if rows.is_empty() || self.busy { return; }
        let rows = rows.clone();
        let en = self.lang_en;
        ui.horizontal(|ui| {
            if button(ui, if en { "Export report (.txt)" } else { "Eksportuj raport (.txt)" }, Btn::Ghost, true).clicked() {
                self.export_note = match export_report(&rows) { Ok(p) => format!("Raport zapisany: {}", p.display()), Err(e) => format!("Nie udało się zapisać raportu: {e}") };
                let note = self.export_note.clone();
                self.notify(level_of(&note), if en { "Report" } else { "Raport" }, &note);
            }
            if !self.export_note.is_empty() { ui.label(RichText::new(&self.export_note).color(DIM).size(12.5)); }
        });
        ui.add_space(6.0);
    }

    fn page_hardware(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Hardware, if en { "Hardware" } else { "Sprzęt" }, if en { "CPU, GPU, motherboard, RAM, drives, network and devices reporting errors." } else { "Procesor, karta graficzna, płyta główna, RAM, dyski, sieć i urządzenia z błędami." });
        if self.scan_hero(ui, Kind::Hardware, "🔩", TEAL, "Hardware Intelligence", if en { "Detects every component and its state. Read-only." } else { "Wykrywa każdy podzespół i jego stan. Tylko odczyt." }, if en { "Scan hardware" } else { "Skanuj sprzęt" }) { self.start_scan(Kind::Hardware); }
        self.export_row(ui, false);
        section(ui, if en { "Health" } else { "Stan" });
        self.script_rows(ui, "hw_health", &[("🖥", "display_gpu_check", INDIGO), ("⚡", "power_mode_check", ORANGE), ("🎮", "gpu_driver_age_check", GREEN), ("🔩", "cpu_microcode_check", PURPLE), ("💾", "ssd_check", TEAL), ("📂", "games_hdd_check", YELLOW), ("🔋", "battery_check", GREEN)]);
        ui.add_space(6.0);
        if self.hardware_rows.is_empty() { return; }
        section(ui, if en { "Components" } else { "Podzespoły" });
        let rows = self.hardware_rows.clone();
        let cols = if ui.available_width() > 900.0 { 2 } else { 1 };
        for chunk in rows.chunks(cols) {
            ui.columns(cols, |c| { for (i, (n, d)) in chunk.iter().enumerate() { result_card(&mut c[i], Id::new(("hw", n)), n, d, true); } });
        }
    }

    fn page_drivers(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Drivers, if en { "Drivers" } else { "Sterowniki" }, if en { "All PnP drivers, devices with errors, Driver Store packages and Windows Update driver offers." } else { "Wszystkie sterowniki PnP, urządzenia z błędami, pakiety Driver Store i oferty sterowników z Windows Update." });
        let pnp = self.driver_rows.iter().find(|(n, _)| n == "Wszystkie wykryte sterowniki PnP").map(|(_, d)| d.matches("Urządzenie:").count());
        let errors = self.driver_rows.iter().find(|(n, _)| n.starts_with("Urządzenia z błędami")).map(|(_, d)| d.matches("Urządzenie:").count());
        ui.columns(3, |c| {
            stat_tile(&mut c[0], if en { "PnP drivers" } else { "sterowników PnP" }, &pnp.map(|v| v.to_string()).unwrap_or_else(|| "—".into()), ORANGE, "🔧");
            stat_tile(&mut c[1], if en { "devices with errors" } else { "urządzeń z błędami" }, &errors.map(|v| v.to_string()).unwrap_or_else(|| "—".into()), if errors.unwrap_or(0) > 0 { RED } else { GREEN }, "⚠");
            stat_tile(&mut c[2], if en { "updates available" } else { "dostępnych aktualizacji" }, &if self.driver_updates_checked { self.driver_update_count.to_string() } else { "—".into() }, if self.driver_update_count > 0 { ORANGE } else { BLUE }, "⬇");
        });
        ui.add_space(10.0);
        if self.scan_hero(ui, Kind::Drivers, "🔍", BLUE, if en { "Scan all drivers" } else { "Skanuj wszystkie sterowniki" }, if en { "Read-only inventory of drivers and Driver Store." } else { "Odczyt listy sterowników i magazynu Driver Store." }, if en { "Scan" } else { "Skanuj" }) { self.start_scan(Kind::Drivers); }
        if self.scan_hero(ui, Kind::DriverUpdates, "⬇", GRAY, if en { "Check for driver updates" } else { "Sprawdź aktualizacje sterowników" }, if en { "Asks Windows Update for newer drivers. Installing is a separate, confirmed step." } else { "Pyta Windows Update o nowsze sterowniki. Instalacja to osobny, potwierdzany krok." }, if en { "Check" } else { "Sprawdź" }) { self.start_scan(Kind::DriverUpdates); }
        if self.driver_updates_checked && self.driver_update_count > 0 {
            let mut open = false;
            let locked = self.locked();
            group(ui, Id::new("drv_install"), |ui| {
                let title = if en { format!("{} driver update(s) ready", self.driver_update_count) } else { format!("Gotowe aktualizacje sterowników: {}", self.driver_update_count) };
                row(ui, RowSpec { icon: "⬇", color: ORANGE, title: &title, subtitle: if en { "Before installing, NEXUS creates a restore point and exports current drivers." } else { "Przed instalacją NEXUS utworzy punkt przywracania i wyeksportuje obecne sterowniki." }, sep: false, clickable: false }, |ui| {
                    if button(ui, if en { "Install…" } else { "Zainstaluj…" }, Btn::Primary, !locked).clicked() { open = true; }
                });
            });
            if open { self.install_dialog = true; }
            ui.add_space(10.0);
        }
        if self.installing { ui.horizontal(|ui| { spinner(ui, 20.0, ORANGE); ui.label(RichText::new(if en { "Preparing backups and installing drivers…" } else { "Przygotowanie kopii i instalacja sterowników…" }).color(TEXT)); }); }
        Self::status_callout(ui, en, &self.install_status.clone());
        let rows: Vec<(String, String)> = self.driver_update_rows.iter().chain(self.driver_rows.iter()).cloned().collect();
        if !rows.is_empty() { section(ui, if en { "Results" } else { "Wyniki" }); }
        for (n, d) in &rows { result_card(ui, Id::new(("drv", n)), n, d, false); }
    }

    fn page_library(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        let items = optimization_catalog::catalog();
        if self.catalog_selected.len() != items.len() { self.catalog_selected.resize(items.len(), false); }
        let kind_of = |title: &str| -> u8 { match crate::scripts::target(title).map(scripts_ui::kind_of) { Some(ScriptKind::Change) => 1, Some(ScriptKind::Check) => 2, _ => 3 } };
        let auto = items.iter().filter(|i| kind_of(i.title) == 1).count();
        let diag = items.iter().filter(|i| kind_of(i.title) == 2).count();
        let opens = items.len() - auto - diag;
        page_header(ui, Page::Library, if en { "Tweak library" } else { "Biblioteka" }, if en { "NEXUS checks and judges the results itself. Every item has a script you can open." } else { "NEXUS sam sprawdza i ocenia wyniki. Każda pozycja ma skrypt, który możesz otworzyć." });
        self.checkup_card(ui);
        ui.columns(4, |c| {
            stat_tile(&mut c[0], if en { "items" } else { "pozycji" }, &items.len().to_string(), BLUE, "📚");
            stat_tile(&mut c[1], if en { "make changes" } else { "wykonuje zmiany" }, &auto.to_string(), GREEN, "⚡");
            stat_tile(&mut c[2], if en { "check" } else { "sprawdza" }, &diag.to_string(), PURPLE, "🔍");
            stat_tile(&mut c[3], if en { "window or restart" } else { "okno lub restart" }, &opens.to_string(), ORANGE, "↗");
        });
        ui.add_space(10.0);
        // search + filters
        glass(ui, Id::new("lib_filters"), 18.0, Margin::same(16), false, None, |ui| {
            Frame::new().fill(Color32::from_black_alpha(70)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("🔍").size(14.0).color(MUTED));
                    ui.add(egui::TextEdit::singleline(&mut self.catalog_search).frame(false).hint_text(tx(if en { "Search: RAM, ping, GPU, startup…" } else { "Szukaj: RAM, ping, GPU, autostart…" })).desired_width(f32::INFINITY));
                });
            });
            ui.add_space(8.0);
            let opts = [if en { "All" } else { "Wszystkie" }, if en { "Make changes" } else { "Zmieniają" }, if en { "Check" } else { "Sprawdzają" }, if en { "Window or restart" } else { "Okno lub restart" }];
            if let Some(i) = segmented(ui, Id::new("lib_kind"), &opts, self.catalog_kind_filter as usize) { self.catalog_kind_filter = i as u8; }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                if chip(ui, if en { "Every category" } else { "Każda kategoria" }, self.catalog_category == "Wszystkie") { self.catalog_category = "Wszystkie".into(); }
                for c in CATEGORIES { if chip(ui, c, self.catalog_category == c) { self.catalog_category = c.into(); } }
            });
        });
        ui.add_space(8.0);
        let mut export = false;
        ui.horizontal(|ui| {
            if button(ui, if en { "Select all checks" } else { "Zaznacz wszystkie sprawdzenia" }, Btn::Ghost, true).clicked() { for (i, it) in items.iter().enumerate() { self.catalog_selected[i] = kind_of(it.title) == 2 && can_batch(it.title); } }
            if button(ui, if en { "Clear" } else { "Odznacz" }, Btn::Ghost, self.catalog_selected.iter().any(|x| *x)).clicked() { self.catalog_selected.fill(false); }
            if button(ui, if en { "Save all scripts" } else { "Zapisz wszystkie skrypty" }, Btn::Ghost, true).clicked() { export = true; }
        });
        if export { self.export_scripts(); }
        let query = self.catalog_search.to_lowercase();
        let filtered: Vec<(usize, optimization_catalog::Optimization)> = items.iter().copied().enumerate().filter(|(_, it)| {
            (self.catalog_category == "Wszystkie" || it.category == self.catalog_category)
                && (self.catalog_kind_filter == 0 || kind_of(it.title) == self.catalog_kind_filter)
                && (query.is_empty() || tx(it.title).to_lowercase().contains(&query) || tx(it.category).to_lowercase().contains(&query))
        }).collect();
        ui.label(RichText::new(if en { format!("{} of {} items", filtered.len(), items.len()) } else { format!("{} z {} pozycji", filtered.len(), items.len()) }).color(DIM).size(12.5));
        let mut detail = None;
        let judged: Vec<Option<bool>> = items.iter().map(|it| crate::scripts::target(it.title).and_then(|t| self.judged(t))).collect();
        let done: Vec<Option<(String, bool)>> = items.iter().map(|it| crate::scripts::target(it.title).and_then(|t| self.last_done(t))).collect();
        let times: Vec<(f32, bool)> = items.iter().map(|it| crate::scripts::target(it.title).map_or((0.0, false), |t| self.time_of(t))).collect();
        for cat in CATEGORIES {
            let in_cat: Vec<&(usize, optimization_catalog::Optimization)> = filtered.iter().filter(|(_, it)| it.category == cat).collect();
            if in_cat.is_empty() { continue; }
            section(ui, cat);
            let n = in_cat.len();
            group(ui, Id::new(("libgrp", cat)), |ui| {
                for (i, (idx, it)) in in_cat.into_iter().enumerate() {
                    let Some(t) = crate::scripts::target(it.title) else { continue };
                    let (icon, color, kind) = scripts_ui::kind_look(scripts_ui::kind_of(t), en);
                    let about = match t { Target::Script(s) => s.about, Target::Tweak(id) => crate::tweaks::defs::find(id).map_or("", |t| t.description(en)), Target::UndoLast => if en { "Undoes the newest tweak made by NEXUS." } else { "Cofa najnowszy tweak wykonany przez NEXUS." } };
                    let mut sel = self.catalog_selected[*idx];
                    let mut open = false;
                    let r = row_h(ui, 74.0, RowSpec { icon, color, title: it.title, subtitle: about, sep: i + 1 < n, clickable: true }, |ui| {
                        if can_batch(it.title) { toggle(ui, &mut sel, true); } else { ui.add_space(46.0); }
                        open = pill_button(ui, if en { "Script  ›" } else { "Skrypt  ›" }).on_hover_text(tx(kind)).clicked();
                        if let Some(good) = judged[*idx] { row_badge(ui, match (good, en) { (true, false) => "W porządku", (true, true) => "OK", (false, false) => "Do naprawy", _ => "Needs repair" }, if good { GREEN } else { ORANGE }); }
                        let (text, color) = match &done[*idx] {
                            Some((at, true)) => (format!("{} {at}", if en { "Last:" } else { "Ostatnio:" }), MUTED),
                            Some((at, false)) => (format!("{} {at}", if en { "Failed:" } else { "Nieudane:" }), RED),
                            None => (if en { "Not yet" } else { "Jeszcze nie" }.to_string(), DIM),
                        };
                        ui.allocate_ui_with_layout(vec2(170.0, 38.0), Layout::top_down(Align::Max), |ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            let (secs, pick) = times[*idx];
                            ui.label(RichText::new(format!("{}{}", crate::scripts::show_time(secs, en), match (pick, en) { (false, _) => "", (_, false) => " + Twój wybór", _ => " + your choice" })).size(12.5).color(TEXT));
                            ui.label(RichText::new(text).size(12.5).color(color));
                        });
                    });
                    if r.clicked() || open { detail = Some(it.title); }
                    self.catalog_selected[*idx] = sel;
                }
            });
        }
        if let Some(d) = detail { self.open_script(d); }
    }

    fn games_page(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Gaming, if en { "Games and profiles" } else { "Gry i profile" }, if en { "Profiles, Windows Game Mode and running-game detection. No guaranteed FPS gain — every change is reversible." } else { "Profile, Windows Game Mode i wykrywanie gier. Bez gwarancji wzrostu FPS — każda zmiana jest odwracalna." });
        section(ui, if en { "Profile" } else { "Profil" });
        let mut choose = None;
        let locked = self.locked();
        group(ui, Id::new("profiles"), |ui| {
            for (i, (name, icon, color, title, desc)) in [
                ("Balanced", "⚖", BLUE, if en { "Balanced" } else { "Zrównoważony" }, if en { "Restores the Game Mode settings saved before NEXUS changed them." } else { "Przywraca ustawienia Game Mode zapisane przed zmianą przez NEXUS." }),
                ("Gaming", "🎮", PINK, "Gaming", if en { "Enables Windows Game Mode and disables Game DVR background recording." } else { "Włącza Windows Game Mode i wyłącza nagrywanie w tle Game DVR." }),
            ].into_iter().enumerate() {
                let active = self.profile == name;
                let r = row(ui, RowSpec { icon, color, title, subtitle: desc, sep: i == 0, clickable: !active && !locked }, |ui| {
                    let k = smooth(ui.ctx(), Id::new(("prof_ck", name)), if active { 1.0 } else { 0.0 }, 12.0);
                    ui.label(RichText::new("✔").color(alpha(BLUE, k)).size(18.0));
                });
                if r.clicked() { choose = Some(name); }
            }
        });
        match choose {
            Some("Gaming") => self.gaming_dialog = true,
            Some("Balanced") => {
                if gaming_undo_available() { self.restore_gaming_only = true; self.restore_dialog = true; } else {
                    self.profile = "Balanced".into();
                    let _ = save_profile(&self.profile);
                    self.rollback_note = "Brak kopii Gaming Mode — nie było zmian do cofnięcia.".into();
                    let n = self.rollback_note.clone();
                    self.notify(Level::Info, "Profil", &n);
                }
            }
            _ => {}
        }
        if self.rollback_note != "Brak zapisanych kopii ustawień." { ui.add_space(8.0); Self::status_callout(ui, en, &self.rollback_note.clone()); }
        ui.add_space(8.0);
        self.games_section(ui);
        self.anticheat_section(ui, en);
        section(ui, if en { "Game detection" } else { "Wykrywanie gier" });
        if self.scan_hero(ui, Kind::Gaming, "🕹", PINK, if en { "Detect running games" } else { "Wykryj uruchomione gry" }, if en { "Looks for known game processes. Never closes anything." } else { "Szuka znanych procesów gier. Niczego nie zamyka." }, if en { "Detect" } else { "Wykryj" }) { self.start_scan(Kind::Gaming); }
        for (n, d) in &self.gaming_rows { result_card(ui, Id::new(("game", n)), n, d, true); }
    }

    fn page_apps(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Apps, if en { "Apps & startup" } else { "Aplikacje i autostart" }, if en { "Installed desktop apps and the apps that start with Windows. Uninstalling is never automated." } else { "Zainstalowane programy i aplikacje startujące z Windowsem. Odinstalowanie nigdy nie jest automatyczne." });
        let mut open = false;
        group(ui, Id::new("apps_startup"), |ui| {
            if row(ui, RowSpec { icon: "🚀", color: YELLOW, title: if en { "Startup manager" } else { "Menedżer autostartu" }, subtitle: if en { "Turn off apps that don't need to start with Windows. A backup is saved first." } else { "Wyłącz aplikacje, które nie muszą startować z Windowsem. Najpierw zapisywana jest kopia." }, sep: false, clickable: true }, chevron).clicked() { open = true; }
        });
        if open { self.open_startup(); }
        ui.add_space(8.0);
        section(ui, if en { "Windows start" } else { "Start Windows" });
        self.script_rows(ui, "boot", &[("🚀", "boot_check", ORANGE), ("⏱", "uptime_check", BLUE)]);
        ui.add_space(8.0);
        Self::status_callout(ui, en, &self.startup_status.clone());
        if self.scan_hero(ui, Kind::Apps, "📦", YELLOW, if en { "Installed apps" } else { "Zainstalowane aplikacje" }, if en { "Lists up to 100 installed desktop apps." } else { "Pokazuje do 100 zainstalowanych programów." }, if en { "Scan apps" } else { "Skanuj aplikacje" }) { self.start_scan(Kind::Apps); }
        for (n, d) in &self.app_rows { result_card(ui, Id::new(("app", n)), n, d, true); }
    }

    fn page_simple_scan(&mut self, ui: &mut Ui, kind: Kind) {
        let en = self.lang_en;
        let (page, icon, color, title, sub, hero, desc, cta) =
            (Page::Network, "🌐", BLUE, if en { "Network" } else { "Sieć" }, if en { "Adapter status, latency and packet loss. Results depend on router load and Wi-Fi quality." } else { "Stan kart sieciowych, opóźnienia i utrata pakietów. Wyniki zależą od obciążenia routera i jakości Wi-Fi." }, if en { "Network checks" } else { "Testy sieci" }, if en { "Pings your router and 1.1.1.1. Read-only." } else { "Ping do routera i 1.1.1.1. Tylko odczyt." }, if en { "Run checks" } else { "Uruchom testy" });
        page_header(ui, page, title, sub);
        if self.scan_hero(ui, kind, icon, color, hero, desc, cta) { self.start_scan(kind); }
        for (n, d) in &self.network_rows { result_card(ui, Id::new(("simple", n)), n, d, true); }
    }

    fn page_storage(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Storage, if en { "Cleanup" } else { "Czyszczenie" }, if en { "RAM, old temporary files, and caches that programs rebuild by themselves." } else { "RAM, stare pliki tymczasowe i pamięć podręczna, którą programy tworzą ponownie." });
        self.ram_card(ui);
        let mut open = false;
        let locked = self.locked();
        let running = self.bg_task.as_ref().map(|t| t.kind == BgKind::Maintenance).unwrap_or(false);
        group(ui, Id::new("storage"), |ui| {
            row(ui, RowSpec { icon: "🗑", color: GREEN, title: if en { "Safe maintenance" } else { "Bezpieczna konserwacja" }, subtitle: if en { "You will see how many files and how much space before anything is deleted." } else { "Zanim cokolwiek zostanie usunięte, zobaczysz liczbę plików i ile miejsca się zwolni." }, sep: true, clickable: false }, |ui| {
                if running { spinner(ui, 22.0, TEXT); } else if button(ui, if en { "Preview…" } else { "Podgląd…" }, Btn::Primary, !locked).clicked() { open = true; }
            });
            row(ui, RowSpec { icon: "📁", color: BLUE, title: if en { "Documents, Downloads, Recycle Bin" } else { "Dokumenty, Pobrane, Kosz" }, subtitle: "", sep: true, clickable: false }, |ui| { ui.label(RichText::new(if en { "Never touched" } else { "Nigdy nie ruszane" }).color(MUTED)); });
            row(ui, RowSpec { icon: "🔒", color: INDIGO, title: if en { "Files in use" } else { "Pliki w użyciu" }, subtitle: "", sep: true, clickable: false }, |ui| { ui.label(RichText::new(if en { "Skipped" } else { "Pomijane" }).color(MUTED)); });
            row(ui, RowSpec { icon: "⚠", color: ORANGE, title: if en { "Deleted TEMP files" } else { "Usunięte pliki TEMP" }, subtitle: "", sep: false, clickable: false }, |ui| { ui.label(RichText::new(if en { "Cannot be restored" } else { "Nie do przywrócenia" }).color(MUTED)); });
        });
        if open { self.open_maintenance(); }
        ui.add_space(8.0);
        Self::status_callout(ui, en, &self.maintenance_status.clone());
        self.cache_section(ui);
        ui.add_space(8.0);
        section(ui, if en { "Bigger cleanup" } else { "Większe sprzątanie" });
        self.script_rows(ui, "big_clean", &[("🔍", "big_check", BLUE), ("🗑", "big_clean", GREEN)]);
    }

    fn page_monitor(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Monitor, if en { "Live monitor" } else { "Monitor na żywo" }, if en { "Real-time CPU, RAM and GPU (NVIDIA via nvidia-smi). System details refresh every 5 seconds." } else { "CPU, RAM i GPU w czasie rzeczywistym (NVIDIA przez nvidia-smi). Szczegóły systemu odświeżają się co 5 sekund." });
        let m = self.overlay_metrics.clone();
        let frac = self.metrics_frac();
        card(ui, Id::new("mon_live"), |ui| {
            let ram = if m.ram_total_gb > 0.0 { m.ram_used_gb / m.ram_total_gb } else { 0.0 };
            let vram = match (m.vram_used_gb, m.vram_total_gb) { (Some(u), Some(t)) if t > 0.0 => Some(u / t), _ => None };
            ui.columns(4, |c| {
                let items: [(&str, f32, bool, String, Color32); 4] = [
                    ("CPU", m.cpu / 100.0, true, m.cpu_clock_mhz.map(|v| format!("{v} MHz")).unwrap_or_else(|| "—".into()), TEAL),
                    ("RAM", ram, true, format!("{:.1} / {:.1} GB", m.ram_used_gb, m.ram_total_gb), PURPLE),
                    ("GPU", m.gpu.unwrap_or(0.0) / 100.0, m.gpu.is_some(), m.gpu_temp.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| if en { "no telemetry".into() } else { "brak danych".into() }), GREEN),
                    ("VRAM", vram.unwrap_or(0.0), vram.is_some(), match (m.vram_used_gb, m.vram_total_gb) { (Some(u), Some(t)) => format!("{u:.1} / {t:.1} GB"), _ => "—".into() }, PINK),
                ];
                for (i, (label, v, has, sub, color)) in items.into_iter().enumerate() {
                    c[i].vertical_centered(|ui| {
                        ring(ui, Id::new(("mon", label)), 124.0, v, color, if has { None } else { Some("—") }, label, false);
                        ui.label(RichText::new(sub).color(MUTED).size(12.5));
                    });
                }
            });
            ui.add_space(10.0);
            sparkline(ui, &self.overlay_history, frac, 130.0);
        });
        ui.add_space(8.0);
        self.ram_card(ui);
        let mut on = self.overlay_enabled;
        let mut clear = (1.0 - self.overlay_tint) * 100.0;
        let mut refract = self.overlay_refract;
        group(ui, Id::new("mon_overlay"), |ui| {
            row(ui, RowSpec { icon: "📺", color: RED, title: if en { "Performance overlay" } else { "Overlay wydajności" }, subtitle: if en { "Small always-on-top glass window with CPU, RAM and GPU — useful while gaming. Drag it by the header. To see FPS, turn on the FPS counter." } else { "Małe szklane okno zawsze na wierzchu z CPU, RAM i GPU — przydatne podczas gry. Przeciągnij je za nagłówek. FPS pokaże się po włączeniu Licznika FPS." }, sep: true, clickable: false }, |ui| { toggle(ui, &mut on, true); });
            let glass_mode = self.overlay_glass.as_ref().map(|g| g.mode());
            let glass_sub = match (glass_mode, en) {
                (Some(glass::Mode::VisibleInCapture), false) => "Załamuje obraz pod overlayem jak Liquid Glass w Apple. ✔ Widoczne w OBS, Discordzie i na zrzutach ekranu.",
                (Some(glass::Mode::VisibleInCapture), true) => "Bends what's behind the overlay like Apple's Liquid Glass. ✔ Visible in OBS, Discord and screenshots.",
                (Some(glass::Mode::HiddenFromCapture), false) => "Załamuje obraz pod overlayem jak Liquid Glass w Apple. ⚠ Ten system nie pozwala pokazać szkła w nagraniach — overlay jest ukryty w OBS i na zrzutach. Wyłącz, żeby go nagrać.",
                (Some(glass::Mode::HiddenFromCapture), true) => "Bends what's behind the overlay like Apple's Liquid Glass. ⚠ This system can't show the glass in recordings — the overlay is hidden from OBS and screenshots. Turn off to record it.",
                (_, false) => "Załamuje obraz pod overlayem jak Liquid Glass w Apple. Widoczne w OBS i Discordzie, jeśli system na to pozwala.",
                (_, true) => "Bends what's behind the overlay like Apple's Liquid Glass. Visible in OBS and Discord where the system allows it.",
            };
            row(ui, RowSpec { icon: "🔮", color: PURPLE, title: if en { "Real glass (GPU refraction)" } else { "Prawdziwe szkło (załamanie na GPU)" }, subtitle: glass_sub, sep: true, clickable: false }, |ui| { toggle(ui, &mut refract, true); });
            row(ui, RowSpec { icon: "💧", color: TEAL, title: if en { "Overlay transparency" } else { "Przezroczystość overlaya" }, subtitle: if en { "Higher = clearer glass, the game shows through more." } else { "Więcej = czystsze szkło, gra bardziej prześwituje." }, sep: false, clickable: false }, |ui| {
                ui.label(RichText::new(format!("{clear:.0}%")).color(TEXT).family(bf()).size(13.0));
                ui.spacing_mut().slider_width = 180.0;
                ui.add(egui::Slider::new(&mut clear, 0.0..=100.0).show_value(false));
            });
        });
        self.overlay_tint = (1.0 - clear / 100.0).clamp(0.0, 1.0);
        self.overlay_refract = refract;
        // remember overlay settings (saved once the slider is released)
        let changed = (self.overlay_tint - self.settings.overlay_tint).abs() > 0.001 || self.overlay_refract != self.settings.overlay_refract;
        if changed && !ui.input(|i| i.pointer.any_down()) {
            self.settings.overlay_tint = self.overlay_tint;
            self.settings.overlay_refract = self.overlay_refract;
            let _ = self.settings.save();
        }
        if on != self.overlay_enabled { self.set_overlay(on); self.log(Level::Info, if on { "Overlay wydajności włączony" } else { "Overlay wydajności wyłączony" }); }
        ui.horizontal(|ui| {
            section(ui, if en { "System details" } else { "Szczegóły systemu" });
            if self.busy && matches!(self.active_kind, Some(Kind::Monitor)) { spinner(ui, 14.0, MUTED); }
        });
        let rows = self.monitor_rows.clone();
        let cols = if ui.available_width() > 900.0 { 2 } else { 1 };
        for chunk in rows.chunks(cols) {
            ui.columns(cols, |c| { for (i, (n, d)) in chunk.iter().enumerate() { result_card(&mut c[i], Id::new(("monr", n)), n, d, true); } });
        }
    }

    fn page_privacy(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Privacy, if en { "Privacy" } else { "Prywatność" }, if en { "Read-only audit of advertising ID, telemetry and app permissions. Security services are never disabled." } else { "Odczytowy audyt identyfikatora reklam, telemetrii i uprawnień aplikacji. Usługi zabezpieczeń nigdy nie są wyłączane." });
        if self.scan_hero(ui, Kind::Privacy, "🔒", INDIGO, if en { "Privacy audit" } else { "Audyt prywatności" }, if en { "Checks current-user privacy settings." } else { "Sprawdza ustawienia prywatności bieżącego użytkownika." }, if en { "Audit" } else { "Sprawdź" }) { self.start_scan(Kind::Privacy); }
        let mut open = false;
        group(ui, Id::new("priv_link"), |ui| {
            if row(ui, RowSpec { icon: "⚙", color: GRAY, title: if en { "Open Windows privacy settings" } else { "Otwórz ustawienia prywatności Windows" }, subtitle: "", sep: false, clickable: true }, chevron).clicked() { open = true; }
        });
        if open { let _ = open_url("ms-settings:privacy"); }
        ui.add_space(8.0);
        for (n, d) in &self.privacy_rows { result_card(ui, Id::new(("priv", n)), n, d, true); }
    }

    fn page_recovery(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Recovery, if en { "Backups & restore" } else { "Kopie i przywracanie" }, if en { "Every change NEXUS makes is backed up first. Restore any of them here. A registry backup is not a full system image." } else { "Każda zmiana NEXUS ma najpierw kopię. Tutaj możesz ją cofnąć. Kopia rejestru nie jest pełnym obrazem systemu." });
        if self.rollback_note != "Brak zapisanych kopii ustawień." { Self::status_callout(ui, en, &self.rollback_note.clone()); }
        Self::status_callout(ui, en, &self.startup_status.clone());
        let reg = latest_backup().is_some();
        let gaming = latest_gaming_backup().is_some();
        let power = latest_power_backup().is_some();
        let drivers = latest_driver_backup();
        let exe = self.previous_update.as_ref().map(|p| p.is_file()).unwrap_or(false);
        let installing = self.installing;
        let mut action = None;
        let items: [(u8, &str, Color32, &str, &str, bool); 6] = [
            (0, "🗝", PURPLE, if en { "Latest registry backup" } else { "Ostatnia kopia rejestru" }, if en { "Game Mode, mouse and menu-delay keys saved before the last change." } else { "Klucze Game Mode, myszy i opóźnienia menu zapisane przed ostatnią zmianą." }, reg),
            (1, "🎮", PINK, if en { "Gaming Mode settings" } else { "Ustawienia Gaming Mode" }, if en { "Restores GameBar and GameConfigStore; switches profile to Balanced." } else { "Przywraca GameBar i GameConfigStore; przełącza profil na Zrównoważony." }, gaming),
            (2, "⚡", ORANGE, if en { "Previous power plan" } else { "Poprzedni plan zasilania" }, if en { "Switches back to the plan active before High performance." } else { "Wraca do planu aktywnego przed Wysoką wydajnością." }, power),
            (3, "🚀", YELLOW, if en { "Startup entries" } else { "Wpisy autostartu" }, if en { "Re-adds Run/RunOnce entries that NEXUS disabled." } else { "Przywraca wpisy Run/RunOnce wyłączone przez NEXUS." }, true),
            (4, "🔧", BLUE, if en { "Exported driver packages" } else { "Wyeksportowane sterowniki" }, if en { "Re-adds drivers from the last export via pnputil. May need UAC and restart." } else { "Ponownie dodaje sterowniki z ostatniego eksportu (pnputil). Może wymagać UAC i restartu." }, drivers.is_some()),
            (5, "⬇", GRAY, if en { "Previous NEXUS version" } else { "Poprzednia wersja NEXUS" }, if en { "Rolls back the last program update." } else { "Cofa ostatnią aktualizację programu." }, exe),
        ];
        group(ui, Id::new("recovery"), |ui| {
            for (id, icon, color, title, desc, available) in items {
                row(ui, RowSpec { icon, color, title, subtitle: desc, sep: id < 5, clickable: false }, |ui| {
                    if button(ui, if en { "Restore…" } else { "Przywróć…" }, Btn::Ghost, available && !installing).clicked() { action = Some(id); }
                    if !available { ui.label(RichText::new(if en { "No backup" } else { "Brak kopii" }).color(DIM).size(12.5)); }
                });
            }
        });
        if let Some(p) = &drivers { ui.add_space(4.0); ui.label(RichText::new(format!("{} {}", if en { "Last driver export:" } else { "Ostatni eksport sterowników:" }, p.display())).color(DIM).size(12.5)); }
        match action {
            Some(0) => { self.restore_gaming_only = false; self.restore_dialog = true; }
            Some(1) => { self.restore_gaming_only = true; self.restore_dialog = true; }
            Some(2) => self.power_rollback_dialog = true,
            Some(3) => {
                self.startup_status = match restore_latest_startup() { Ok(p) => format!("Przywrócono wpisy autostartu z kopii: {}", p.display()), Err(e) => format!("Rollback autostartu nie powiódł się: {e}") };
                let s = self.startup_status.clone();
                self.notify(level_of(&s), "Autostart", &s);
            }
            Some(4) => self.driver_restore_dialog = true,
            Some(5) => self.update_rollback_dialog = true,
            _ => {}
        }
        ui.add_space(10.0);
        callout(ui, BLUE, "ℹ", if en { "Wi-Fi settings are never modified by NEXUS." } else { "Ustawienia Wi-Fi nie są modyfikowane przez NEXUS." });
    }

    fn page_updates(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Updates, if en { "Updates" } else { "Aktualizacje" }, if en { "NEXUS checks GitHub releases, downloads the EXE and verifies its SHA-256. Installing always needs your confirmation." } else { "NEXUS sprawdza wydania na GitHub, pobiera EXE i weryfikuje SHA-256. Instalacja zawsze wymaga Twojego potwierdzenia." });
        let checking = self.urx.is_some() || self.downloading_update;
        let mut check = false;
        let mut install = false;
        let mut rollback = false;
        let mut link = None;
        card(ui, Id::new("upd"), |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                paint_logo(ui.painter(), r.center(), 28.0, if checking { 1.0 } else { 0.0 });
                ui.allocate_ui_with_layout(vec2(ui.available_width() - 230.0, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(bold(format!("NEXUS Optimizer {}", crate::version_label(VERSION)), 20.0).color(TEXT));
                    ui.label(RichText::new(if self.update.is_empty() { if en { "Not checked yet" } else { "Jeszcze nie sprawdzono" } } else { &self.update }).color(MUTED));
                });
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 46.0), Layout::right_to_left(Align::Center), |ui| {
                    if checking { spinner(ui, 24.0, TEXT); } else if button(ui, if en { "Check for updates" } else { "Sprawdź aktualizacje" }, Btn::Primary, !self.installing).clicked() { check = true; }
                });
            });
            if !self.update_status.is_empty() { ui.add_space(8.0); callout(ui, if level_of(&self.update_status) == Level::Err { RED } else { BLUE }, "ℹ", &self.update_status); }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if self.downloaded_update.is_some() && !self.downloading_update && button(ui, if en { "Install downloaded update…" } else { "Zainstaluj pobraną aktualizację…" }, Btn::Primary, true).clicked() { install = true; }
                if self.previous_update.as_ref().map(|p| p.is_file()).unwrap_or(false) && button(ui, if en { "Roll back last update…" } else { "Cofnij ostatnią aktualizację…" }, Btn::Ghost, true).clicked() { rollback = true; }
                if let Some(url) = &self.url { if button(ui, "GitHub Releases  ↗", Btn::Ghost, true).clicked() { link = Some(url.clone()); } }
            });
        });
        if check { self.log(Level::Info, "Sprawdzanie aktualizacji NEXUS…"); self.updates(); }
        if install { self.update_install_dialog = true; }
        if rollback { self.update_rollback_dialog = true; }
        if let Some(u) = link { let _ = open_url(&u); }
        ui.add_space(8.0);
        self.setup_section(ui);
    }

    /// Install location, shortcuts, start with Windows, tray and automatic updates.
    fn setup_section(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        // re-check what's set up when the page opens and after every action
        let seen = Id::new("setup_seen");
        if ui.ctx().data(|d| d.get_temp::<String>(seen)).as_deref() != Some(self.setup_status.as_str()) {
            ui.ctx().data_mut(|d| d.insert_temp(seen, self.setup_status.clone()));
            install::refresh_status(ui.ctx());
        }
        let st = install::status();
        let known = st.is_some();
        let st = st.unwrap_or_default();
        let busy = self.bg_task.is_some();
        section(ui, if en { "Install & shortcuts" } else { "Instalacja i skróty" });
        Self::status_callout(ui, en, &self.setup_status.clone());
        let mut act: Option<u8> = None;
        let mut autostart = st.autostart;
        let mut close_tray = self.settings.close_to_tray;
        let mut auto_upd = self.settings.auto_update;
        let mut check_upd = self.settings.check_updates;
        let mut weekly = self.settings.auto_checkup;
        let done = |ui: &mut Ui, text: &str| { ui.label(RichText::new(format!("✔ {text}")).color(GREEN).size(13.0)); };
        group(ui, Id::new("setup"), |ui| {
            let install_sub = if st.running_installed {
                if en { "Running from the install folder. Shortcuts and updates use this copy." } else { "Uruchomiono z folderu instalacji. Skróty i aktualizacje używają tej kopii." }
            } else if st.installed {
                if en { "Installed, but this copy runs from elsewhere (e.g. Downloads). Update the installed copy, then use the shortcut." } else { "Zainstalowany, ale ta kopia działa z innego miejsca (np. Pobrane). Zaktualizuj kopię i uruchamiaj ze skrótu." }
            } else if en { "Copies NEXUS to %LOCALAPPDATA%\\Programs (no admin rights). Shortcuts and updates will point there." } else { "Kopiuje NEXUS do %LOCALAPPDATA%\\Programs (bez uprawnień administratora). Skróty i aktualizacje będą wskazywać tę kopię." };
            row(ui, RowSpec { icon: "💾", color: BLUE, title: if en { "Install NEXUS on this PC" } else { "Zainstaluj NEXUS na tym komputerze" }, subtitle: install_sub, sep: true, clickable: false }, |ui| {
                if st.running_installed { done(ui, if en { "Installed" } else { "Zainstalowany" }); }
                else if button(ui, if st.installed { if en { "Update copy" } else { "Zaktualizuj kopię" } } else if en { "Install" } else { "Zainstaluj" }, Btn::Primary, !busy && known).clicked() { act = Some(0); }
            });
            for (id, icon, color, title, sub, exists) in [
                (1u8, "🖥", INDIGO, if en { "Desktop shortcut" } else { "Skrót na pulpicie" }, if en { "NEXUS icon on the desktop." } else { "Ikona NEXUS na pulpicie." }, st.desktop),
                (2u8, "📋", PURPLE, if en { "Start menu" } else { "Menu Start" }, if en { "Find NEXUS by typing its name in Start." } else { "Znajdziesz NEXUS, wpisując jego nazwę w menu Start." }, st.start_menu),
            ] {
                row(ui, RowSpec { icon, color, title, subtitle: sub, sep: true, clickable: false }, |ui| {
                    if button(ui, if exists { if en { "Refresh" } else { "Odśwież" } } else if en { "Create" } else { "Utwórz" }, Btn::Ghost, !busy && known).clicked() { act = Some(id); }
                    if exists { done(ui, ""); }
                });
            }
            row(ui, RowSpec { icon: "📌", color: ORANGE, title: if en { "Taskbar" } else { "Pasek zadań" }, subtitle: if en { "Windows doesn't let apps pin themselves. With NEXUS open: right-click its taskbar icon → “Pin to taskbar”." } else { "Windows nie pozwala programom przypinać się samemu. Gdy NEXUS jest otwarty: prawy klik na jego ikonie na pasku zadań → „Przypnij do paska zadań”." }, sep: true, clickable: false }, |_ui| {});
            row(ui, RowSpec { icon: "🚀", color: GREEN, title: if en { "Start with Windows" } else { "Uruchamiaj z Windows" }, subtitle: if en { "Starts hidden in the tray next to the clock — almost no resources." } else { "Startuje schowany w zasobniku obok zegara — prawie nie zużywa zasobów." }, sep: true, clickable: false }, |ui| { toggle(ui, &mut autostart, !busy && known); });
            row(ui, RowSpec { icon: "🗂", color: TEAL, title: if en { "Close to tray" } else { "Zamykanie chowa do zasobnika" }, subtitle: if en { "The window's ✕ keeps NEXUS in the tray. Quit from the tray icon menu (right-click)." } else { "Przycisk ✕ zostawia NEXUS w zasobniku. Zakończysz go z menu ikony (prawy klik)." }, sep: true, clickable: false }, |ui| { toggle(ui, &mut close_tray, true); });
            row(ui, RowSpec { icon: "📋", color: GREEN, title: if en { "Weekly check-up" } else { "Cotygodniowa kontrola" }, subtitle: if en { "Once a week NEXUS runs the quick checks by itself (read-only, never during a game) and tells you only about problems." } else { "Raz w tygodniu NEXUS sam robi szybkie sprawdzenie (tylko odczyt, nigdy w trakcie gry) i daje znać tylko o problemach." }, sep: true, clickable: false }, |ui| { toggle(ui, &mut weekly, true); });
            row(ui, RowSpec { icon: "🔍", color: INDIGO, title: if en { "Check for new versions" } else { "Sprawdzaj nowe wersje" }, subtitle: if en { "Asks GitHub when NEXUS starts. Turned off, NEXUS connects to nothing by itself." } else { "Pyta GitHuba przy starcie. Gdy wyłączone, NEXUS sam z niczym się nie łączy." }, sep: true, clickable: false }, |ui| { toggle(ui, &mut check_upd, true); });
            row(ui, RowSpec { icon: "⬇", color: BLUE, title: if en { "Automatic updates" } else { "Automatyczne aktualizacje" }, subtitle: if en { "Verified (SHA-256) GitHub releases install themselves: after you close NEXUS, or right away while it sits in the tray. The previous version is kept for rollback." } else { "Zweryfikowane (SHA-256) wydania z GitHuba instalują się same: po zamknięciu NEXUS albo od razu, gdy jest w zasobniku. Poprzednia wersja zostaje do cofnięcia." }, sep: false, clickable: false }, |ui| { toggle(ui, &mut auto_upd, true); });
        });
        if weekly != self.settings.auto_checkup { self.settings.auto_checkup = weekly; let _ = self.settings.save(); }
        if known && autostart != st.autostart { act = Some(if autostart { 3 } else { 4 }); }
        if check_upd != self.settings.check_updates {
            self.settings.check_updates = check_upd;
            // nothing can install itself when nothing is looked for
            if !check_upd { self.settings.auto_update = false; auto_upd = false; }
            let _ = self.settings.save();
        }
        if auto_upd && !self.settings.check_updates { self.settings.check_updates = true; }
        if close_tray != self.settings.close_to_tray || auto_upd != self.settings.auto_update {
            self.settings.close_to_tray = close_tray;
            self.settings.auto_update = auto_upd;
            let _ = self.settings.save();
            let msg = match (auto_upd, en) { (true, false) => "Automatyczne aktualizacje: włączone", (false, false) => "Automatyczne aktualizacje: wyłączone", (true, true) => "Automatic updates: on", (false, true) => "Automatic updates: off" };
            self.log(Level::Info, msg);
        }
        if let Some(a) = act {
            let label = match (a, en) {
                (0, false) => "Instalowanie NEXUS…", (0, true) => "Installing NEXUS…",
                (1 | 2, false) => "Tworzenie skrótu…", (1 | 2, true) => "Creating shortcut…",
                (_, false) => "Zmiana uruchamiania z Windows…", (_, true) => "Changing start with Windows…",
            };
            self.spawn_task(label.into(), BgKind::Setup, vec![], move || match a {
                0 => install::install().map(|p| format!("Zainstalowano: {}", p.display())),
                1 => install::create_shortcut(install::Shortcut::Desktop).map(|p| format!("Utworzono skrót: {}", p.display())),
                2 => install::create_shortcut(install::Shortcut::StartMenu).map(|p| format!("Dodano do menu Start: {}", p.display())),
                3 => install::set_autostart(true).map(|_| "NEXUS będzie startował z Windows (schowany w zasobniku).".to_string()),
                _ => install::set_autostart(false).map(|_| "Wyłączono uruchamianie z Windows.".to_string()),
            });
        }
    }
}

// ───────────────────────────── confirmation dialogs ─────────────────────────────
impl App {
    fn dialogs(&mut self, ctx: &egui::Context) {
        self.script_dialog(ctx);
        self.fix_all_dialog(ctx);
        self.restart_dialog(ctx);
        self.feedback_dialog(ctx);
        self.analyse_dialog(ctx);
        self.picture_dialog(ctx);
        let en = self.lang_en;
        let tr = move |pl: &'static str, e: &'static str| if en { e } else { pl };

        if self.apply_selected_dialog {
            let names: Vec<String> = self.changes.iter().filter(|c| c.selected && SUPPORTED_TWEAKS.contains(&c.name.as_str())).map(|c| c.name.clone()).collect();
            let has_cleanup = names.iter().any(|n| n == "Zwolnij miejsce na dysku");
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_apply", icon: "⚡", title: tr("Zastosować wybrane zmiany?", "Apply selected changes?"), accent: BLUE, width: 560.0, confirm: tr("Utwórz kopie i zastosuj", "Back up & apply"), cancel: tr("Anuluj", "Cancel"), can_confirm: !names.is_empty() && !self.locked(), danger: false }, |ui| {
                body_text(ui, tr("NEXUS dla każdej pozycji zapisze kopię, wykona zmianę i sprawdzi wynik. Jeśli coś się nie uda, wcześniejsze zmiany zostaną automatycznie cofnięte.", "For each item NEXUS saves a backup, applies the change and verifies it. If anything fails, earlier changes are rolled back automatically."));
                for n in &names { bullet(ui, BLUE, "●", n); }
                if has_cleanup { ui.add_space(6.0); callout(ui, ORANGE, "⚠", tr("Czyszczenie usuwa pliki TEMP starsze niż 7 dni i czyści DNS. Usunięcia plików nie można cofnąć.", "Cleanup deletes TEMP files older than 7 days and flushes DNS. Deleted files cannot be restored.")); }
            });
            if let Some(ok) = r {
                self.apply_selected_dialog = false;
                if ok {
                    let n2 = names.clone();
                    self.spawn_task(tr("Stosowanie wybranych zmian…", "Applying selected changes…").into(), BgKind::Tweaks, names, move || apply_selected_tweaks(&n2));
                }
            }
        }

        if self.catalog_apply_dialog {
            let items = optimization_catalog::catalog();
            let names: Vec<&str> = items.iter().enumerate().filter(|(i, it)| self.catalog_selected.get(*i).copied().unwrap_or(false) && can_batch(it.title)).map(|(_, it)| it.title).collect();
            let targets: Vec<Target> = names.iter().filter_map(|n| crate::scripts::target(n)).collect();
            let changes = targets.iter().filter(|t| scripts_ui::kind_of(**t) == ScriptKind::Change).count();
            let admin = targets.iter().any(|t| matches!(t, Target::Script(s) if s.admin));
            let mut warnings: Vec<&str> = targets.iter().filter_map(|t| if let Target::Script(s) = t { s.warning } else { None }).collect();
            warnings.dedup();
            let time = crate::scripts::show_time(self.total_time(&names), en);
            let each: Vec<String> = targets.iter().zip(&names).map(|(t, n)| format!("{n}: {}", crate::scripts::show_time(self.time_of(*t).0, en))).collect();
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_lib", icon: "📚", title: tr("Uruchomić wybrane skrypty?", "Run selected scripts?"), accent: BLUE, width: 620.0, confirm: tr("Uruchom", "Run"), cancel: tr("Anuluj", "Cancel"), can_confirm: !names.is_empty() && !self.locked(), danger: false }, |ui| {
                ui.horizontal(|ui| { badge(ui, &format!("{}: {changes}", tr("Zmiany", "Changes")), GREEN); badge(ui, &format!("{}: {}", tr("Sprawdzenia", "Checks"), names.len() - changes), PURPLE); badge(ui, &format!("{} {time}", tr("Razem", "Total")), GRAY); });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for (n, t) in each.iter().zip(&targets) { let (icon, color, _) = scripts_ui::kind_look(scripts_ui::kind_of(*t), en); bullet(ui, color, icon, n); }
                });
                for w in &warnings { ui.add_space(4.0); callout(ui, ORANGE, "⚠", w); }
                if admin { ui.add_space(6.0); body_text(ui, tr("Windows raz zapyta o zgodę administratora.", "Windows will ask once for administrator approval.")); }
            });
            if let Some(ok) = r {
                self.catalog_apply_dialog = false;
                if ok { self.catalog_selected.fill(false); self.run_batch(&names); }
            }
        }

        if self.gaming_dialog {
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_gaming", icon: "🎮", title: tr("Włączyć Gaming Mode?", "Enable Gaming Mode?"), accent: PINK, width: 520.0, confirm: tr("Utwórz kopię i włącz", "Back up & enable"), cancel: tr("Anuluj", "Cancel"), can_confirm: !self.locked(), danger: false }, |ui| {
                body_text(ui, tr("NEXUS utworzy kopię rejestru, a następnie zmieni trzy wartości w HKCU:", "NEXUS backs up the registry, then changes three HKCU values:"));
                bullet(ui, GREEN, "✔", tr("Włączy Windows Game Mode", "Turns on Windows Game Mode"));
                bullet(ui, GREEN, "✔", tr("Wyłączy nagrywanie w tle Game DVR", "Turns off Game DVR background recording"));
                bullet(ui, BLUE, "↶", tr("Możesz to cofnąć w zakładce Tweaki", "You can undo it in Tweaks"));
            });
            if let Some(ok) = r {
                self.gaming_dialog = false;
                if ok {
                    self.rollback_note = match apply_gaming_mode() {
                        Ok(p) => { self.profile = "Gaming".into(); let _ = save_profile(&self.profile); format!("Gaming Mode włączony. Kopia rejestru: {}", p.display()) }
                        Err(e) => format!("Nie udało się bezpiecznie włączyć Gaming Mode: {e}"),
                    };
                    let n = self.rollback_note.clone();
                    self.notify(level_of(&n), "Gaming Mode", &n);
                }
            }
        }

        if self.restore_dialog {
            let gaming_only = self.restore_gaming_only;
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_restore", icon: "♻", title: if gaming_only { tr("Przywrócić Gaming Mode?", "Restore Gaming Mode?") } else { tr("Przywrócić ostatnią kopię rejestru?", "Restore latest registry backup?") }, accent: MINT, width: 520.0, confirm: tr("Przywróć teraz", "Restore now"), cancel: tr("Anuluj", "Cancel"), can_confirm: true, danger: false }, |ui| {
                body_text(ui, if gaming_only { tr("Przywrócone zostaną klucze GameBar i GameConfigStore z najnowszej kopii Gaming Mode.", "GameBar and GameConfigStore keys will be restored from the latest Gaming Mode backup.") } else { tr("Przywrócone zostaną klucze rejestru zapisane w najnowszej kopii NEXUS. Bieżące wartości tych kluczy zostaną zastąpione.", "Registry keys from the latest NEXUS backup will be restored. Current values of these keys will be replaced.") });
            });
            if let Some(ok) = r {
                self.restore_dialog = false;
                if ok {
                    let result = if gaming_only { restore_latest_gaming_backup() } else { restore_latest_backup() };
                    self.rollback_note = match result {
                        Ok(p) => {
                            let restored_gaming = gaming_only || p.file_name().map(|n| n.to_string_lossy().starts_with("gaming-")).unwrap_or(false);
                            if restored_gaming { self.profile = "Balanced".into(); let _ = save_profile(&self.profile); }
                            format!("Przywrócono kopię: {}", p.display())
                        }
                        Err(e) => format!("Przywracanie nie powiodło się: {e}"),
                    };
                    let n = self.rollback_note.clone();
                    self.notify(level_of(&n), tr("Przywracanie", "Restore"), &n);
                }
            }
        }

        if self.maintenance_dialog {
            let preview = self.maintenance_preview.clone();
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_maint", icon: "🗑", title: tr("Uruchomić bezpieczną konserwację?", "Run safe maintenance?"), accent: GREEN, width: 560.0, confirm: tr("Uruchom konserwację", "Run maintenance"), cancel: tr("Anuluj", "Cancel"), can_confirm: !self.locked(), danger: true }, |ui| {
                body_text(ui, tr("NEXUS wyczyści stare pliki z głównego folderu TEMP użytkownika (starsze niż 7 dni; pliki używane zostaną pominięte) i odświeży pamięć DNS. Nie usuwa dokumentów, pobranych plików ani zawartości Kosza.", "NEXUS deletes old files from your main TEMP folder (older than 7 days; files in use are skipped) and flushes DNS. It never touches documents, downloads or the Recycle Bin."));
                Frame::new().fill(INSET).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(12)).show(ui, |ui| { ui.set_width(ui.available_width()); ui.label(RichText::new(preview).monospace().color(TEXT)); });
                ui.add_space(6.0);
                callout(ui, ORANGE, "⚠", tr("Usuniętych plików nie można przywrócić.", "Deleted files cannot be restored."));
            });
            if let Some(ok) = r {
                self.maintenance_dialog = false;
                if ok { self.spawn_task(tr("Bezpieczna konserwacja…", "Safe maintenance…").into(), BgKind::Maintenance, vec![], || Ok(run_safe_maintenance())); }
            }
        }

        if self.startup_dialog {
            let count = self.startup_selected.iter().filter(|x| **x).count();
            let entries = &self.startup_entries;
            let selected = &mut self.startup_selected;
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_startup", icon: "🚀", title: tr("Autostart — bieżący użytkownik", "Startup — current user"), accent: YELLOW, width: 640.0, confirm: tr("Zapisz kopię i wyłącz", "Back up & disable"), cancel: tr("Anuluj", "Cancel"), can_confirm: count > 0, danger: false }, |ui| {
                body_text(ui, tr("Włącz przełącznik przy aplikacjach, których NIE chcesz uruchamiać razem z Windowsem. Obsługiwane są tylko wpisy Run i RunOnce bieżącego konta.", "Switch on the apps you DON'T want to start with Windows. Only Run and RunOnce entries of the current account are supported."));
                if entries.is_empty() { callout(ui, GREEN, "✔", tr("Brak wpisów autostartu bieżącego użytkownika.", "No startup entries for the current user.")); }
                egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                    Frame::new().fill(INSET).corner_radius(CornerRadius::same(14)).inner_margin(Margin::symmetric(0, 4)).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let n = entries.len();
                        for (i, (name, path, kind, cmd)) in entries.iter().enumerate() {
                            let sub = format!("{kind} · {path} · {cmd}");
                            let mut sel = selected.get(i).copied().unwrap_or(false);
                            let r = row(ui, RowSpec { icon: "🚀", color: YELLOW, title: name, subtitle: &sub, sep: i + 1 < n, clickable: true }, |ui| { toggle(ui, &mut sel, true); });
                            if r.clicked() { sel = !sel; }
                            if let Some(s) = selected.get_mut(i) { *s = sel; }
                        }
                    });
                });
                ui.label(RichText::new(format!("{} {count}", tr("Wybrane:", "Selected:"))).color(MUTED));
            });
            if let Some(ok) = r {
                self.startup_dialog = false;
                if ok {
                    self.startup_status = match disable_startup(&self.startup_entries, &self.startup_selected) { Ok(p) => format!("Wpisy wyłączone i zweryfikowane. Kopia: {}", p.display()), Err(e) => format!("Błąd autostartu: {e}") };
                    let s = self.startup_status.clone();
                    self.notify(level_of(&s), "Autostart", &s);
                }
            }
        }

        if self.install_dialog {
            let n = self.driver_update_count;
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_drv", icon: "🔧", title: tr("Zainstalować aktualizacje sterowników?", "Install driver updates?"), accent: ORANGE, width: 580.0, confirm: tr("Zgadzam się — utwórz kopie i instaluj", "I agree — back up & install"), cancel: tr("Anuluj", "Cancel"), can_confirm: !self.locked(), danger: true }, |ui| {
                body_text(ui, &if en { format!("Windows Update reported {n} driver update(s).") } else { format!("Windows Update zgłosił aktualizacje sterowników: {n}.") });
                bullet(ui, GREEN, "1.", tr("Utworzenie punktu przywracania Windows", "Create a Windows restore point"));
                bullet(ui, GREEN, "2.", tr("Eksport obecnych pakietów sterowników", "Export current driver packages"));
                bullet(ui, BLUE, "3.", tr("Prośba o uprawnienia administratora (UAC)", "Ask for administrator rights (UAC)"));
                bullet(ui, BLUE, "4.", tr("Pobranie i instalacja przez Windows Update", "Download and install via Windows Update"));
                callout(ui, ORANGE, "⚠", tr("Aktualizacje z niezaakceptowaną licencją zostaną pominięte. Komputer może wymagać restartu — nie wyłączaj go w trakcie.", "Updates with unaccepted licenses are skipped. A restart may be needed — don't turn the PC off during install."));
            });
            if let Some(ok) = r {
                self.install_dialog = false;
                if ok { self.log(Level::Info, "Instalacja sterowników: tworzenie kopii i punktu przywracania…"); self.begin_driver_install(); }
            }
        }

        if self.driver_restore_dialog {
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_drv_restore", icon: "♻", title: tr("Przywrócić sterowniki?", "Restore drivers?"), accent: MINT, width: 520.0, confirm: tr("Tak, przywróć pakiety", "Yes, restore packages"), cancel: tr("Anuluj", "Cancel"), can_confirm: !self.installing, danger: false }, |ui| {
                body_text(ui, tr("NEXUS ponownie doda pakiety sterowników z ostatniego eksportu przez pnputil. Windows może wybrać je dla podłączonych urządzeń. Operacja może wymagać administratora i restartu.", "NEXUS re-adds driver packages from the last export using pnputil. Windows may pick them for connected devices. May require administrator rights and a restart."));
            });
            if let Some(ok) = r { self.driver_restore_dialog = false; if ok { self.log(Level::Info, "Przywracanie pakietów sterowników…"); self.begin_driver_restore(); } }
        }

        if self.power_dialog {
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_power", icon: "⚡", title: tr("Włączyć plan wysokiej wydajności?", "Enable High performance plan?"), accent: ORANGE, width: 520.0, confirm: tr("Zapisz kopię i zastosuj", "Back up & apply"), cancel: tr("Anuluj", "Cancel"), can_confirm: true, danger: false }, |ui| {
                if crate::power::here().best() != crate::power::Plan::High { callout(ui, ORANGE, "⚠", crate::power::here().text(self.lang_en)); ui.add_space(6.0); }
                body_text(ui, tr("NEXUS zapisze GUID obecnego planu, przełączy Windows na Wysoka wydajność i sprawdzi wynik. Może to zwiększyć pobór energii i temperatury; nie gwarantuje wzrostu FPS.", "NEXUS saves the current plan GUID, switches to High performance and verifies it. May increase power draw and temperatures; no guaranteed FPS gain."));
            });
            if let Some(ok) = r {
                self.power_dialog = false;
                if ok { self.power_status = match apply_high_performance() { Ok(p) => format!("Plan Wysoka wydajność aktywny i zweryfikowany. Kopia poprzedniego planu: {}", p.display()), Err(e) => format!("Nie udało się zastosować planu: {e}") }; let s = self.power_status.clone(); self.notify(level_of(&s), tr("Zasilanie", "Power"), &s); }
            }
        }

        if self.power_rollback_dialog {
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_power_rb", icon: "⚡", title: tr("Przywrócić plan zasilania?", "Restore power plan?"), accent: ORANGE, width: 480.0, confirm: tr("Przywróć poprzedni plan", "Restore previous plan"), cancel: tr("Anuluj", "Cancel"), can_confirm: true, danger: false }, |ui| {
                body_text(ui, tr("NEXUS przywróci GUID zapisany przed zmianą i zweryfikuje aktywny plan.", "NEXUS restores the GUID saved before the change and verifies the active plan."));
            });
            if let Some(ok) = r {
                self.power_rollback_dialog = false;
                if ok { self.power_status = match restore_latest_power_backup() { Ok(p) => format!("Przywrócono poprzedni plan: {}", p.display()), Err(e) => format!("Rollback planu nie powiódł się: {e}") }; let s = self.power_status.clone(); self.notify(level_of(&s), tr("Zasilanie", "Power"), &s); }
            }
        }

        if self.mouse_dialog {
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_mouse", icon: "🖱", title: tr("Wyłączyć akcelerację myszy?", "Disable mouse acceleration?"), accent: INDIGO, width: 520.0, confirm: tr("Zapisz kopię i wyłącz", "Back up & disable"), cancel: tr("Anuluj", "Cancel"), can_confirm: true, danger: false }, |ui| {
                body_text(ui, tr("NEXUS zapisze kopię klucza myszy, ustawi MouseSpeed, MouseThreshold1 i MouseThreshold2 na 0, a następnie zweryfikuje wartości. Zmieni to odczucie ruchu myszy.", "NEXUS backs up the mouse key, sets MouseSpeed, MouseThreshold1 and MouseThreshold2 to 0 and verifies them. Pointer feel will change."));
            });
            if let Some(ok) = r {
                self.mouse_dialog = false;
                if ok { self.mouse_status = match apply_mouse_precision() { Ok(p) => format!("Akceleracja myszy wyłączona i zweryfikowana. Kopia: {}", p.display()), Err(e) => format!("Nie udało się zmienić ustawień myszy: {e}") }; let s = self.mouse_status.clone(); self.notify(level_of(&s), tr("Mysz", "Mouse"), &s); }
            }
        }

        if self.update_install_dialog {
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_upd", icon: "⬇", title: tr("Zainstalować aktualizację NEXUS?", "Install NEXUS update?"), accent: BLUE, width: 520.0, confirm: tr("Zainstaluj i uruchom ponownie", "Install & restart"), cancel: tr("Anuluj", "Cancel"), can_confirm: true, danger: false }, |ui| {
                body_text(ui, tr("Pobrany plik został zweryfikowany sumą SHA256 z wydania GitHub. Instalator zapisze kopię obecnego EXE, podmieni plik po zamknięciu programu i uruchomi nową wersję.", "The download was verified against the GitHub release SHA256. The installer keeps a copy of the current EXE, swaps the file after the app closes and starts the new version."));
                callout(ui, ORANGE, "⚠", tr("Jeśli podmiana się nie powiedzie, skrypt spróbuje przywrócić poprzedni plik. Nie wyłączaj komputera podczas aktualizacji.", "If the swap fails, the script tries to restore the previous file. Don't turn off the PC during the update."));
            });
            if let Some(ok) = r {
                self.update_install_dialog = false;
                if ok { if let Some(path) = self.downloaded_update.clone() { match schedule_self_update(&path) { Ok(()) => std::process::exit(0), Err(e) => { self.update_status = format!("Nie można uruchomić aktualizatora: {e}"); let s = self.update_status.clone(); self.notify(Level::Err, "Aktualizacja", &s); } } } }
            }
        }

        if self.update_rollback_dialog {
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_upd_rb", icon: "↶", title: tr("Cofnąć aktualizację NEXUS?", "Roll back NEXUS update?"), accent: ORANGE, width: 480.0, confirm: tr("Przywróć poprzednią wersję", "Restore previous version"), cancel: tr("Anuluj", "Cancel"), can_confirm: true, danger: false }, |ui| {
                body_text(ui, tr("NEXUS przywróci poprzedni plik EXE zapisany przed ostatnią aktualizacją i ponownie uruchomi program.", "NEXUS restores the EXE saved before the last update and restarts."));
            });
            if let Some(ok) = r {
                self.update_rollback_dialog = false;
                if ok { if let Some(path) = self.previous_update.clone() { match schedule_self_update(&path) { Ok(()) => std::process::exit(0), Err(e) => { self.update_status = format!("Nie można uruchomić rollbacku: {e}"); let s = self.update_status.clone(); self.notify(Level::Err, "Aktualizacja", &s); } } } }
            }
        }

        if self.backup_dialog {
            let mut choice = self.backup_choice;
            let r = confirm_modal(ctx, ModalSpec { id: "dlg_backup", icon: "🗝", title: tr("Kopia zapasowa przed zmianą", "Backup before change"), accent: PURPLE, width: 480.0, confirm: tr("Kontynuuj", "Continue"), cancel: tr("Anuluj", "Cancel"), can_confirm: true, danger: false }, |ui| {
                body_text(ui, tr("Wybrano zmianę rejestru lub Wi-Fi. Czy zapisać obecne ustawienia przed kontynuowaniem?", "A registry or Wi-Fi change was selected. Save current settings before continuing?"));
                ui.horizontal(|ui| { toggle(ui, &mut choice, true); ui.label(tr("Zapisz kopię obecnych ustawień", "Save a copy of current settings")); });
            });
            self.backup_choice = choice;
            if let Some(ok) = r {
                self.backup_dialog = false;
                if ok { self.rollback_note = if self.backup_choice { "Kopia zapasowa NIE została utworzona. Silnik backupu i zmian nie jest jeszcze gotowy — żadna zmiana nie została zastosowana.".into() } else { "Anulowano: bez kopii zapasowej zmiany rejestru i Wi-Fi nie mogą być zastosowane.".into() }; }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sign that no font has shows as an empty square.
    #[test]
    fn every_icon_is_in_the_fonts() {
        let ctx = egui::Context::default();
        setup(&ctx);
        let _ = ctx.run(Default::default(), |_| {});
        for f in std::fs::read_dir("src").unwrap().flatten().filter(|f| f.path().is_file()) {
            for (n, line) in std::fs::read_to_string(f.path()).unwrap().lines().enumerate().filter(|(_, l)| !l.trim_start().starts_with("//")) {
                for c in line.chars().filter(|c| *c as u32 >= 0x2000 && *c != '\u{fe0f}') {
                    assert!(ctx.fonts(|x| x.has_glyph(&FontId::proportional(14.0), c)), "{c} in {:?}, line {}", f.path(), n + 1);
                }
            }
        }
    }
    #[test]
    fn messages_become_one_sentence() {
        let v = status_view("Niepowodzenie: Windows Defender nie potwierdził aktualizacji: Update-MpSignature : update was completed with errors. At line:1 char:33");
        assert_eq!((v.level, v.headline.as_str(), v.paths.len(), v.details.is_some()), (Level::Err, "Windows Defender nie potwierdził aktualizacji", 0, true));
        let v = status_view("Plan Wysoka wydajność aktywny i zweryfikowany. Kopia poprzedniego planu: C:\\Users\\Żółw A\\AppData\\Roaming\\NEXUS\\power.txt");
        assert_eq!((v.headline.as_str(), v.paths[0].as_str(), v.details), ("Plan Wysoka wydajność aktywny i zweryfikowany", "C:\\Users\\Żółw A\\AppData\\Roaming\\NEXUS\\power.txt", None));
        let v = status_view("Przywrócono poprzedni plan: D:\\x\\y.txt");
        assert_eq!((v.headline.as_str(), v.paths.len()), ("Przywrócono poprzedni plan", 1));
        assert_eq!(status_view("Wyczyszczono pamięć DNS.").headline, "Wyczyszczono pamięć DNS");
        assert_eq!(status_view("żółć ąę: ").paths.len(), 0);
    }
}
