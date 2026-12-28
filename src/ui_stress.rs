//! Screen for the hardware tests: stability under load, and the benchmark.
use super::*;
use crate::stress::{self, cpu::{Isa, Mode}, gpu::Adapter, BenchRun, Config, End, Fault, Metric, Record, Sample, Shared, Test, Verdict};
use std::{sync::atomic::Ordering as Atomic, time::Duration};

pub struct StressUi {
    /// 0 stability, 1 benchmark, 2 crashes, 3 guide
    pub(super) tab: usize,
    test: Test,
    /// Index into [`TIMES`].
    time: usize,
    mode: Mode,
    /// `None` = the strongest one the processor has.
    isa: Option<Isa>,
    adapters: Option<Vec<Adapter>>,
    gpu: usize,
    gpu_limit: f32,
    run: Option<Arc<Shared>>,
    /// The finished run, once it is in the history.
    last: Option<Record>,
    bench: Option<Arc<BenchRun>>,
    bench_saved: bool,
    history: Option<Vec<Record>>,
    picture: Option<egui::TextureHandle>,
}
impl Default for StressUi {
    fn default() -> Self {
        StressUi { tab: 0, test: Test::Cpu, time: 1, mode: Mode::Small, isa: None, adapters: None, gpu: 0, gpu_limit: 90.0, run: None, last: None, bench: None, bench_saved: false, history: None, picture: None }
    }
}
impl StressUi {
    /// The test that is loading the computer now.
    pub(super) fn active(&self) -> Option<&Arc<Shared>> { self.run.as_ref().filter(|_| self.last.is_none()) }
    fn benching(&self) -> bool { self.bench.is_some() && !self.bench_saved }
    pub(super) fn busy(&self) -> bool { self.active().is_some() || self.benching() }
    /// Closing NEXUS on purpose is not a crash.
    pub(super) fn quit(&self) { if let Some(r) = self.active() { r.stop(); stress::forget_marker(); } }
    fn adapter(&self) -> Option<Adapter> { self.adapters.as_ref().and_then(|a| a.get(self.gpu).or(a.first())).cloned() }
}

const TIMES: [(Option<u64>, &str, &str); 5] = [(Some(5), "5 min", "5 min"), (Some(15), "15 min", "15 min"), (Some(30), "30 min", "30 min"), (Some(60), "1 h", "1 h"), (None, "Bez limitu", "No limit")];
const MODES: [(Mode, &str, &str, &str, &str); 4] = [
    (Mode::Small, "Najwięcej ciepła", "Most heat", "Sprawdza chłodzenie i stabilność pod pełnym obciążeniem.", "Checks the cooling and stability at full load."),
    (Mode::Large, "Z pamięcią", "With memory", "Duże dane: pracuje też kontroler pamięci.", "Large data: the memory controller works too."),
    (Mode::Variable, "Zmienne", "Changing", "Obciążenie skacze i szarpie napięciem. Wykrywa błędy, których stałe nie pokaże.", "The load jumps and shakes the voltage. Finds errors a steady load won't."),
    (Mode::Cores, "Po rdzeniu", "One by one", "Każdy rdzeń po kolei na najwyższym zegarze, po 20 s. Najlepsze do Curve Optimizera.", "Each core in turn at its highest clock, 20 s each. Best for Curve Optimizer."),
];

fn look(t: Test) -> (&'static str, Color32) {
    match t { Test::Cpu => ("🔥", ORANGE), Test::Ram => ("📏", GREEN), Test::Gpu => ("🎮", PURPLE), Test::Dx12 => ("🎯", BLUE), Test::Vram => ("💾", TEAL), Test::Power => ("⚡", YELLOW) }
}
fn name(t: Test, en: bool) -> &'static str {
    match (t, en) {
        (Test::Cpu, false) => "Procesor", (Test::Cpu, true) => "Processor", (Test::Ram, false) => "Pamięć RAM", (Test::Ram, true) => "Memory",
        (Test::Gpu, false) => "Karta graficzna", (Test::Gpu, true) => "Graphics card", (Test::Vram, false) => "Pamięć karty", (Test::Vram, true) => "Video memory",
        (Test::Dx12, false) => "Karta w DirectX 12", (Test::Dx12, true) => "Card in DirectX 12", (Test::Power, false) => "Zasilacz", (Test::Power, true) => "Power supply",
    }
}
fn about(t: Test, en: bool) -> &'static str {
    match (t, en) {
        (Test::Cpu, false) => "Liczy na wszystkich rdzeniach i porównuje każdy wynik ze wzorem. Pokaże, który rdzeń się myli.",
        (Test::Cpu, true) => "Calculates on every core and compares each result with the known answer. Shows which core is wrong.",
        (Test::Ram, false) => "Zapisuje prawie całą wolną pamięć i sprawdza, czy wróci to samo. Zajętej przez Windows sprawdzić się nie da.",
        (Test::Ram, true) => "Fills almost all free memory and checks that the same comes back. Memory used by Windows can't be tested.",
        (Test::Gpu, false) => "Rysuje te same sceny 3D i porównuje je bit po bicie. Rozgrzewa kartę mocniej niż większość gier.",
        (Test::Gpu, true) => "Draws the same 3D scenes and compares them bit by bit. Heats the card more than most games.",
        (Test::Dx12, false) => "Obciąża kartę tak jak nowe gry: rysuje, liczy i przenosi pamięć naraz, a obciążenie ciągle skacze. Znajduje błędy, których zwykły test nie pokaże.",
        (Test::Dx12, true) => "Loads the card like new games do: it draws, calculates and moves memory at once, and the load keeps jumping. Finds errors the plain test won't show.",
        (Test::Vram, false) => "Zapisuje wolną pamięć karty i sprawdza, czy wróci to samo.",
        (Test::Vram, true) => "Fills the card's free memory and checks that the same comes back.",
        (Test::Power, false) => "Procesor i karta naraz, czyli największy pobór prądu. Słaby zasilacz wyłączy lub zrestartuje komputer.",
        (Test::Power, true) => "Processor and graphics card at once, for the highest power draw. A weak power supply will shut down or restart the PC.",
    }
}
fn metric_name(m: Metric, en: bool) -> (&'static str, &'static str) {
    match (m, en) {
        (Metric::SortOne, false) => ("Jeden rdzeń", "Sortowanie liczb, miliony na sekundę"), (Metric::SortOne, true) => ("One core", "Sorting numbers, millions per second"),
        (Metric::SortAll, false) => ("Wszystkie rdzenie", "Sortowanie liczb, miliony na sekundę"), (Metric::SortAll, true) => ("All cores", "Sorting numbers, millions per second"),
        (Metric::FlopsOne, false) => ("Jeden rdzeń, obliczenia", "Podwójna precyzja"), (Metric::FlopsOne, true) => ("One core, calculations", "Double precision"),
        (Metric::FlopsAll, false) => ("Wszystkie rdzenie, obliczenia", "Podwójna precyzja"), (Metric::FlopsAll, true) => ("All cores, calculations", "Double precision"),
        (Metric::RamRead, false) => ("Odczyt", "Wszystkie rdzenie naraz"), (Metric::RamRead, true) => ("Read", "All cores at once"),
        (Metric::RamWrite, false) => ("Zapis", "Wszystkie rdzenie naraz"), (Metric::RamWrite, true) => ("Write", "All cores at once"),
        (Metric::RamCopy, false) => ("Kopiowanie", "Wszystkie rdzenie naraz"), (Metric::RamCopy, true) => ("Copy", "All cores at once"),
        (Metric::RamLatency, false) => ("Opóźnienie", "Losowe miejsca w 256 MB, mniej znaczy lepiej"), (Metric::RamLatency, true) => ("Latency", "Random places in 256 MB, lower is better"),
        (Metric::GpuFlops, false) => ("Moc obliczeniowa", "Pojedyncza precyzja"), (Metric::GpuFlops, true) => ("Computing power", "Single precision"),
        (Metric::GpuScene, false) => ("Scena 3D", "Fraktal w 1920×1080"), (Metric::GpuScene, true) => ("3D scene", "A fractal at 1920×1080"),
        (Metric::GpuCopy, false) => ("Pamięć karty", "Kopiowanie"), (Metric::GpuCopy, true) => ("Video memory", "Copying"),
    }
}
fn clock(seconds: f32) -> String { let s = seconds.max(0.0) as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
/// 1234 as "1 234".
fn whole(v: f64) -> String {
    let n = format!("{v:.0}");
    n.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or("")).collect::<Vec<_>>().join("\u{a0}")
}
fn pretty(v: f64) -> String { if v < 100.0 { format!("{v:.1}") } else { whole(v) } }
fn pretty_short(v: f32) -> String { if v < 10.0 { format!("{v:.1}") } else { whole(v as f64) } }

/// Title, explanation, symbol and colour of a finished test.
fn summary(r: &Record, en: bool) -> (&'static str, Vec<String>, &'static str, Color32) {
    let t = |pl: &'static str, e: &'static str| if en { e } else { pl };
    let mut lines: Vec<String> = vec![];
    let (title, icon, color) = match stress::verdict(r) {
        Verdict::Unstable => (t("Niestabilny", "Unstable"), "✖", RED),
        Verdict::Hot => (t("Za gorąco", "Too hot"), "🌡", RED),
        Verdict::Slower => (t("Bez błędów, ale zwalnia", "No errors, but it slows down"), "⚠", ORANGE),
        Verdict::Clean => (t("Bez błędów", "No errors"), "✔", GREEN),
        Verdict::Incomplete => (t("Przerwany", "Interrupted"), "■", GRAY),
    };
    let unsteady = t("Zwykle winne jest podkręcanie, undervolting, przegrzanie albo zasilacz.", "The usual causes are overclocking, undervolting, overheating or the power supply.");
    for f in &r.found {
        let (what, advice) = match f.fault {
            Fault::Cpu { core } => (format!("{} {}", t("Rdzeń", "Core"), core + 1), ""),
            Fault::Ram { .. } => (t("Pamięć RAM", "Memory").into(), t("Wyłącz XMP/EXPO i powtórz test. Jeśli błędy zostaną, sprawdź kości pojedynczo.", "Turn off XMP/EXPO and repeat the test. If errors stay, test the sticks one at a time.")),
            Fault::Gpu { .. } => (t("Karta graficzna", "Graphics card").into(), t("Cofnij podkręcanie karty i powtórz test. Jeśli błędy zostaną, karta może być uszkodzona.", "Undo the card's overclock and repeat the test. If errors stay, the card may be faulty.")),
            Fault::Vram { .. } => (t("Pamięć karty", "Video memory").into(), t("Cofnij podkręcanie karty i powtórz test. Jeśli błędy zostaną, karta może być uszkodzona.", "Undo the card's overclock and repeat the test. If errors stay, the card may be faulty.")),
        };
        lines.push(format!("{what}: {} {}, {} {}", t("błędy", "errors"), f.count, t("pierwszy po", "the first after"), clock(f.at)));
        if !advice.is_empty() { lines.push(advice.into()); }
    }
    if r.found.iter().any(|f| matches!(f.fault, Fault::Cpu { .. })) { lines.push(t("Cofnij podkręcanie lub undervolting procesora (PBO, Curve Optimizer) i powtórz test.", "Undo the processor's overclock or undervolt (PBO, Curve Optimizer) and repeat the test.").into()); }
    if let Some((whea, driver)) = r.logged.filter(|(w, d)| w + d > 0) {
        if whea > 0 { lines.push(format!("{} {whea}", t("Błędy sprzętu zapisane przez Windows:", "Hardware errors logged by Windows:"))); }
        if driver > 0 { lines.push(format!("{} {driver}", t("Restarty sterownika karty:", "Graphics driver restarts:"))); }
        if r.found.is_empty() { lines.push(unsteady.into()); }
    }
    match &r.end {
        Some(End::Hot(v)) => lines.push(format!("{} {v:.0}°C. {}", t("Karta doszła do", "The card reached"), t("Sprawdź wentylatory i kurz.", "Check the fans and dust."))),
        Some(End::NoMemory) => lines.push(t("Za mało wolnej pamięci. Zamknij kilka programów i spróbuj ponownie.", "Not enough free memory. Close some programs and try again.").into()),
        Some(End::NotStarted(e)) => lines.push(format!("{} {e}", t("Karta nie uruchomiła testu:", "The card didn't start the test:"))),
        Some(End::GpuLost(e)) => { lines.push(format!("{} {e}", t("Karta przestała odpowiadać:", "The card stopped responding:"))); lines.push(unsteady.into()); }
        Some(End::Crash { restarted: true }) => { lines.push(t("Komputer wyłączył się lub zrestartował w trakcie testu.", "The PC shut down or restarted during the test.").into()); lines.push(unsteady.into()); }
        Some(End::Crash { restarted: false }) => lines.push(t("NEXUS został zamknięty w trakcie testu.", "NEXUS was closed during the test.").into()),
        Some(End::Stopped) if r.found.is_empty() => lines.push(t("Do tego momentu bez błędów.", "No errors up to that point.").into()),
        Some(End::Done) if r.found.is_empty() && r.seconds < 1500.0 => lines.push(t("Dla pewności zrób też test na 30 minut lub dłużej.", "To be sure, also run a test of 30 minutes or more.").into()),
        _ => {}
    }
    if let Some(s) = r.slower.filter(|s| *s >= stress::SLOWER) { lines.push(format!("{} {s:.0}%. {}", t("Pod koniec wolniej o", "Slower at the end by"), t("Sprawdź chłodzenie i limity mocy.", "Check the cooling and power limits."))); }
    (title, lines, icon, color)
}

/// A card that picks a test.
fn test_card(ui: &mut Ui, size: egui::Vec2, t: Test, en: bool, selected: bool, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, selected, tx(name(t, en))));
    let hov = smooth(ui.ctx(), resp.id.with("h"), if resp.hovered() && enabled { 1.0 } else { 0.0 }, 16.0);
    let sel = smooth(ui.ctx(), resp.id.with("s"), if selected { 1.0 } else { 0.0 }, 14.0);
    let (icon, color) = look(t);
    let p = ui.painter();
    p.rect_filled(rect, cr(16.0), Color32::from_black_alpha((80.0 - 25.0 * hov) as u8));
    p.rect_filled(rect, cr(16.0), alpha(accent(), 0.38 * sel));
    p.rect_stroke(rect, cr(16.0), Stroke::new(1.0_f32, white(0.03 + 0.04 * hov)), StrokeKind::Inside);
    p.rect_stroke(rect, cr(16.0), Stroke::new(1.5_f32, alpha(accent(), 0.95 * sel)), StrokeKind::Inside);
    paint_squircle(p, Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(28.0, 28.0)), icon, color);
    let text = p.layout(tx(name(t, en)), FontId::new(13.5, bf()), if enabled { TEXT } else { MUTED }, size.x - 20.0);
    p.with_clip_rect(rect.intersect(ui.clip_rect())).galley(pos2(rect.left() + 12.0, rect.bottom() - 12.0 - text.size().y), text, TEXT);
    focus_ring(ui, &resp, rect, 16.0);
    resp.clicked()
}

type Get = fn(&Sample) -> Option<f32>;
struct Graph { title: &'static str, unit: &'static str, color: Color32, get: Get, /** The scale never ends below this. */ top: f32 }

/// Seconds visible while a test runs.
const WINDOW: f32 = 60.0;
/// The chart runs this far behind the clock, so the readings on its right edge are already known and it never waits for one.
const LAG: f32 = 2.2;

/// The part of a smooth line left of `right`, ending exactly on it.
fn cut(mut line: Vec<Pos2>, right: f32) -> Vec<Pos2> {
    let Some(i) = line.iter().position(|p| p.x > right) else { return line };
    if i == 0 { return vec![]; }
    let (a, b) = (line[i - 1], line[i]);
    line.truncate(i);
    line.push(pos2(right, a.y + (b.y - a.y) * (right - a.x) / (b.x - a.x).max(0.001)));
    line
}

/// Title, value now, highest so far, and the line: gliding like the live monitor while `clock` runs, the whole test after it.
fn graph(ui: &mut Ui, size: egui::Vec2, g: &Graph, samples: &[Sample], clock: Option<f32>, en: bool) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, cr(14.0), INSET);
    let values: Vec<(f32, f32)> = samples.iter().filter_map(|s| (g.get)(s).map(|v| (s.t, v))).collect();
    let max = values.iter().fold(0.0f32, |a, v| a.max(v.1));
    let id = Id::new(("stress_graph", g.title));
    let now = smooth(ui.ctx(), id.with("v"), values.last().map_or(0.0, |v| v.1), 4.0);
    p.text(rect.min + vec2(14.0, 12.0), Align2::LEFT_TOP, tx(g.title), FontId::proportional(12.5), MUTED);
    let big = p.text(rect.min + vec2(14.0, 28.0), Align2::LEFT_TOP, pretty_short(now), FontId::new(21.0, hf()), TEXT);
    p.text(big.right_bottom() + vec2(4.0, -3.0), Align2::LEFT_BOTTOM, g.unit, FontId::proportional(12.0), MUTED);
    p.text(pos2(rect.right() - 14.0, rect.top() + 12.0), Align2::RIGHT_TOP, format!("{} {}", tx(if en { "max." } else { "maks." }), pretty_short(max)), FontId::proportional(12.0), MUTED);
    let plot = Rect::from_min_max(pos2(rect.left(), rect.top() + 62.0), pos2(rect.right() - if clock.is_some() { 10.0 } else { 0.0 }, rect.bottom() - 10.0));
    let top = smooth(ui.ctx(), id.with("top"), (max * 1.12).max(g.top), 4.0).max(0.001);
    let y = |v: f32| plot.bottom() - plot.height() * (v / top).clamp(0.0, 1.0);
    let line = if let Some(clock) = clock {
        let right = clock - LAG;
        let from = values.partition_point(|v| v.0 < right - WINDOW).saturating_sub(2);
        let pts: Vec<Pos2> = values[from..].iter().map(|(t, v)| pos2(plot.right() - (right - t) / WINDOW * plot.width(), y(*v))).collect();
        cut(catmull(&pts, 8), plot.right())
    } else {
        let end = values.last().map_or(1.0, |v| v.0);
        let start = values.first().map_or(0.0, |v| v.0);
        // at most one point for three pixels
        let each = values.len().div_ceil((plot.width() / 3.0) as usize).max(1);
        let pts: Vec<Pos2> = values.chunks(each).map(|c| { let n = c.len() as f32; pos2(plot.left() + plot.width() * (c.iter().map(|v| v.0).sum::<f32>() / n - start) / (end - start).max(1.0), y(c.iter().map(|v| v.1).sum::<f32>() / n)) }).collect();
        catmull(&pts, 4)
    };
    if line.len() < 2 { return; }
    let line = line.into_iter().map(|q| pos2(q.x, q.y.clamp(plot.top(), plot.bottom()))).collect();
    // a finished test shows its beginning too, so nothing fades there
    let (left, pulse) = if clock.is_some() { (plot.left(), Some((ui.input(|i| i.time) as f32 * 1.6).fract())) } else { (plot.left() - 90.0, None) };
    paint_area(&p, plot, left, line, g.color, pulse);
    if clock.is_some() { ui.ctx().request_repaint(); }
}

impl App {
    /// Saves finished tests. Called every frame, so nothing is lost when another page is open.
    pub(super) fn poll_stress(&mut self) {
        if self.st.history.is_none() {
            let mut list = stress::load_history(&stress::history_path());
            if let Some(r) = stress::take_crash() {
                let restarted = r.end == Some(End::Crash { restarted: true });
                list.insert(0, r);
                self.st.history = Some(list);
                self.save_tests();
                if restarted { self.notify(Level::Err, self.tr("Test sprzętu", "Hardware test"), self.tr("Komputer wyłączył się lub zrestartował w trakcie testu.", "The PC shut down or restarted during the test.")); }
            } else { self.st.history = Some(list); }
        }
        let en = self.lang_en;
        if let Some(sh) = self.st.active().cloned() {
            let cfg = &sh.cfg;
            let mut detail = vec![];
            if cfg.test.uses_cpu() { detail.push(format!("{}, {}", MODES.iter().find(|m| m.0 == cfg.mode).map_or("", |m| if en { m.2 } else { m.1 }), cfg.isa.name())); }
            if let Some(g) = cfg.gpu.as_ref().filter(|_| cfg.test.uses_gpu()) { detail.push(g.name.clone()); }
            if let Some(r) = stress::record(&sh, detail.join(" · ")) {
                let (title, lines, _, _) = summary(&r, en);
                let level = match stress::verdict(&r) { Verdict::Unstable | Verdict::Hot => Level::Err, Verdict::Slower => Level::Warn, Verdict::Clean => Level::Ok, Verdict::Incomplete => Level::Info };
                self.notify(level, name(cfg.test, en), &format!("{title}. {}", lines.first().cloned().unwrap_or_default()));
                self.st.history.get_or_insert_default().insert(0, r.clone());
                self.st.last = Some(r);
                self.save_tests();
            }
        }
        if let Some(b) = self.st.bench.clone().filter(|_| !self.st.bench_saved) {
            let p = b.get();
            if p.done {
                self.st.bench_saved = true;
                if let Some(e) = &p.error { self.notify(Level::Warn, "Benchmark", e); }
                if !b.stopped() && !p.results.is_empty() {
                    let r = Record { at: crate::tweaks::state::now(), hardware: self.hardware(), results: p.results, ..Default::default() };
                    self.st.history.get_or_insert_default().insert(0, r);
                    self.save_tests();
                }
            }
        }
    }
    fn save_tests(&mut self) {
        let Some(list) = self.st.history.as_mut() else { return };
        if let Err(e) = stress::save_history(&stress::history_path(), list) { self.notify(Level::Err, self.tr("Historia", "History"), &e); }
    }
    /// What the benchmark measured, so that only the same hardware is compared.
    fn hardware(&self) -> String {
        let cpu: String = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0").and_then(|k| k.get_value("ProcessorNameString")).unwrap_or_default();
        [cpu.trim().to_string(), self.st.adapter().map(|a| a.name).unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
    }

    fn begin_stress(&mut self, limit: Option<Duration>) {
        let isa = self.st.isa.or(Isa::available().last().copied()).unwrap_or(Isa::Sse);
        let cfg = Config { test: self.st.test, limit, mode: if self.st.test == Test::Power { Mode::Small } else { self.st.mode }, isa, gpu: self.st.adapter(), gpu_limit: self.st.gpu_limit, light: false, burn: None, timed: false };
        self.log(Level::Step, format!("{}: {}", self.tr("Test sprzętu", "Hardware test"), name(cfg.test, self.lang_en)));
        self.st.last = None;
        self.st.picture = None;
        self.st.run = Some(stress::start(cfg));
    }
    /// Opens the stability page with this test chosen.
    pub(super) fn choose_test(&mut self, t: Test) { self.tab = Page::Stability; self.st.tab = 0; self.st.test = t; }
    fn begin_bench(&mut self) {
        self.st.bench = Some(stress::start_bench(self.st.adapter()));
        self.st.bench_saved = false;
    }

    /// Test hook: `stress[:cpu|:ram|:gpu|:vram|:power|:bench]`, for `NEXUS_SECONDS` seconds.
    pub(super) fn start_test_stress(&mut self, what: &str) {
        self.st.adapters = Some(stress::gpu::adapters());
        self.st.test = match what { "ram" => Test::Ram, "gpu" => Test::Gpu, "vram" => Test::Vram, "dx12" => Test::Dx12, "power" => Test::Power, _ => Test::Cpu };
        match what {
            "" => {}
            "crashes" => self.st.tab = 2,
            "guide" => self.st.tab = 3,
            "bench" => { self.st.tab = 1; self.begin_bench(); }
            _ => self.begin_stress(Some(Duration::from_secs(std::env::var("NEXUS_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(10)))),
        }
        self.tab = Page::from_stress_tab(self.st.tab);
    }

    /// Title and progress for the status bar.
    pub(super) fn stress_status(&self) -> Option<(String, Option<f32>)> {
        let en = self.lang_en;
        if let Some(sh) = self.st.active() {
            let t = sh.started.elapsed();
            return Some((format!("{}  ·  {}", tx(name(sh.cfg.test, en)), clock(t.as_secs_f32())), sh.cfg.limit.map(|l| t.as_secs_f32() / l.as_secs_f32())));
        }
        self.st.bench.as_ref().filter(|_| self.st.benching()).map(|b| ("Benchmark".into(), Some(b.get().results.len() as f32 / Metric::ALL.len() as f32)))
    }

    pub(super) fn page_stress(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        if self.st.adapters.is_none() { self.st.adapters = Some(stress::gpu::adapters()); }
        if let Some(i) = self.tab.stress_tab() { self.st.tab = i; }
        match self.st.tab { 1 => self.bench_page(ui, en), 2 => self.crashes_page(ui, en), 3 => self.guide_page(ui, en), _ => self.stability_page(ui, en) }
    }

    fn stability_page(&mut self, ui: &mut Ui, en: bool) {
        page_header(ui, Page::Stability, if en { "Stability test" } else { "Test stabilności" }, if en { "Loads the hardware and checks every result. One wrong bit means unstable hardware." } else { "Obciąża sprzęt i sprawdza każdy wynik. Jeden zły bit oznacza niestabilny sprzęt." });
        let active = self.st.active().is_some();
        if self.st.run.is_some() { self.stress_view(ui, en); }
        if !active { self.stress_setup(ui, en); }
        if !active { self.stress_history(ui, en); }
    }

    fn stress_setup(&mut self, ui: &mut Ui, en: bool) {
        let gpus = self.st.adapters.clone().unwrap_or_default();
        let gap = 10.0;
        // six tests: one row, two or three, never a single one left over
        let columns = match ((ui.available_width() + gap) / (150.0 + gap)) as u32 { 6.. => 6.0, 3..=5 => 3.0, _ => 2.0_f32 };
        let size = vec2((ui.available_width() - gap * (columns - 1.0)) / columns, 84.0);
        for tests in Test::ALL.chunks(columns as usize) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &t in tests { if test_card(ui, size, t, en, self.st.test == t, !t.uses_gpu() || !gpus.is_empty()) { self.st.test = t; } }
            });
            ui.add_space(2.0);
        }
        ui.add_space(8.0);
        let test = self.st.test;
        let mut go = false;
        card(ui, Id::new("stress_setup"), |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(about(test, en)).size(14.5)).wrap());
            ui.add_space(10.0);
            let line = |ui: &mut Ui, label: &str, add: &mut dyn FnMut(&mut Ui)| {
                ui.horizontal_wrapped(|ui| {
                    ui.allocate_ui_with_layout(vec2(130.0, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.set_min_width(130.0); ui.label(RichText::new(label).color(MUTED)); });
                    add(ui);
                });
                ui.add_space(4.0);
            };
            let s = &mut self.st;
            line(ui, if en { "Time" } else { "Czas" }, &mut |ui| {
                let names: Vec<&str> = TIMES.iter().map(|t| if en { t.2 } else { t.1 }).collect();
                if let Some(i) = segmented(ui, Id::new("stress_time"), &names, s.time) { s.time = i; }
            });
            if test == Test::Cpu {
                let at = MODES.iter().position(|m| m.0 == s.mode).unwrap_or(0);
                line(ui, if en { "Load" } else { "Obciążenie" }, &mut |ui| {
                    let names: Vec<&str> = MODES.iter().map(|m| if en { m.2 } else { m.1 }).collect();
                    if let Some(i) = segmented(ui, Id::new("stress_mode"), &names, at) { s.mode = MODES[i].0; }
                });
                ui.horizontal(|ui| { ui.add_space(138.0); ui.add(egui::Label::new(RichText::new(if en { MODES[at].4 } else { MODES[at].3 }).size(13.0).color(MUTED)).wrap()); });
                ui.add_space(6.0);
            }
            if test.uses_cpu() {
                let all = Isa::available();
                let at = s.isa.and_then(|i| all.iter().position(|a| *a == i)).unwrap_or(all.len() - 1);
                if all.len() > 1 { line(ui, if en { "Instructions" } else { "Instrukcje" }, &mut |ui| {
                    if let Some(i) = segmented(ui, Id::new("stress_isa"), &all.iter().map(|i| i.name()).collect::<Vec<_>>(), at) { s.isa = Some(all[i]); }
                }); }
            }
            if test.uses_gpu() {
                if gpus.len() > 1 { line(ui, if en { "Card" } else { "Karta" }, &mut |ui| for (i, g) in gpus.iter().enumerate() { if chip(ui, &g.name, s.gpu == i) { s.gpu = i; } }); }
                const LIMITS: [f32; 3] = [80.0, 85.0, 90.0];
                line(ui, if en { "Stop the test at" } else { "Przerwij test przy" }, &mut |ui| {
                    if let Some(i) = segmented(ui, Id::new("stress_limit"), &["80°C", "85°C", "90°C"], LIMITS.iter().position(|l| *l == s.gpu_limit).unwrap_or(2)) { s.gpu_limit = LIMITS[i]; }
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                go = button(ui, if en { "Start" } else { "Uruchom test" }, Btn::Primary, !s.busy()).clicked();
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(if en { "Save your work first: unstable hardware may restart the PC. Fans will get loud." } else { "Najpierw zapisz pracę: niestabilny sprzęt może zrestartować komputer. Będzie głośno." }).size(13.0).color(MUTED)).wrap());
            });
        });
        if stress::on_battery() { ui.add_space(8.0); callout(ui, ORANGE, "⚠", if en { "Running on battery. Plug in the charger, or the result will be lower." } else { "Komputer działa na baterii. Podłącz ładowarkę, inaczej wynik będzie zaniżony." }); }
        if go { self.begin_stress(TIMES[self.st.time].0.map(|m| Duration::from_secs(m * 60))); }
        ui.add_space(14.0);
    }

    /// The running test, or the last finished one.
    fn stress_view(&mut self, ui: &mut Ui, en: bool) {
        let Some(sh) = self.st.run.clone() else { return };
        let cfg = &sh.cfg;
        let running = self.st.last.is_none();
        let fresh = sh.live().preview.take();
        if let Some(p) = fresh {
            let image = egui::ColorImage::from_rgba_unmultiplied(p.size, &p.rgba);
            match &mut self.st.picture { Some(t) => t.set(image, egui::TextureOptions::LINEAR), None => self.st.picture = Some(ui.ctx().load_texture("stress", image, egui::TextureOptions::LINEAR)) }
        }
        let elapsed = if running { sh.started.elapsed().as_secs_f32() } else { sh.live().seconds };
        let errors: u64 = sh.live().found.iter().map(|f| f.count).sum();
        let (tested, checks, stopping) = (sh.tested_bytes.load(Atomic::Relaxed), sh.checks.load(Atomic::Relaxed), sh.stopping());
        let mut stop = false;
        card(ui, Id::new("stress_run"), |ui| {
            ui.set_width(ui.available_width());
            let picture = self.st.picture.clone().filter(|_| running && ui.available_width() > 620.0);
            ui.horizontal_top(|ui| {
                let side = if picture.is_some() { 340.0 } else { 0.0 };
                ui.allocate_ui_with_layout(vec2(ui.available_width() - side, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(r) = &self.st.last {
                        let (title, lines, icon, color) = summary(r, en);
                        ui.horizontal(|ui| {
                            squircle(ui, icon, color, 46.0);
                            ui.add_space(6.0);
                            ui.vertical(|ui| { ui.label(heavy(title, 24.0)); ui.label(RichText::new(format!("{} · {}", tx(name(cfg.test, en)), clock(r.seconds))).color(MUTED)); });
                        });
                        for l in &lines { ui.add(egui::Label::new(RichText::new(l).size(14.5)).wrap()); }
                    } else {
                        ui.horizontal(|ui| {
                            let f = cfg.limit.map_or(0.0, |l| elapsed / l.as_secs_f32());
                            ring(ui, Id::new("stress_ring"), 92.0, f, if errors > 0 { RED } else { look(cfg.test).1 }, Some(&clock(elapsed)), "", cfg.limit.is_none());
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                ui.label(heavy(name(cfg.test, en), 24.0));
                                if errors > 0 { ui.label(bold(format!("{} {errors}", if en { "Errors:" } else { "Błędy:" }), 15.0).color(RED)); } else { ui.label(bold(if en { "No errors so far" } else { "Na razie bez błędów" }, 15.0).color(GREEN)); }
                                let what = if cfg.test == Test::Cpu && cfg.mode == Mode::Cores { format!("{} {}/{}", if en { "Core" } else { "Rdzeń" }, stress::cpu::active_core(sh.started.elapsed(), sh.cores) + 1, sh.cores) }
                                    else if tested > 0 { format!("{}: {:.1} GB", if en { "Memory under test" } else { "Testowana pamięć" }, tested as f64 / (1u64 << 30) as f64) }
                                    else if matches!(cfg.test, Test::Ram | Test::Vram) { if en { "Preparing…" } else { "Przygotowanie…" }.into() }
                                    else { format!("{}: {}", if en { "Results checked" } else { "Sprawdzone wyniki" }, whole(checks as f64)) };
                                ui.label(RichText::new(what).color(MUTED));
                            });
                        });
                        ui.add_space(6.0);
                        stop = button(ui, if stopping { if en { "Stopping…" } else { "Zatrzymywanie…" } } else if en { "Stop" } else { "Zatrzymaj" }, Btn::Danger, !stopping).clicked();
                    }
                });
                if let Some(t) = picture { ui.add(egui::Image::new((t.id(), vec2(320.0, 180.0))).corner_radius(cr(14.0))); }
            });
        });
        if stop { sh.stop(); }
        ui.add_space(10.0);
        let live = sh.live();
        let graphs = [
            Graph { title: if en { "Processor temperature" } else { "Temperatura procesora" }, unit: "°C", color: RED, get: |s| s.r.cpu_temp, top: 100.0 },
            Graph { title: if en { "Processor clock" } else { "Zegar procesora" }, unit: "MHz", color: ORANGE, get: |s| s.r.cpu_mhz, top: 0.0 },
            Graph { title: if en { "Processor speed" } else { "Szybkość procesora" }, unit: "GFLOPS", color: YELLOW, get: |s| Some(s.cpu_speed), top: 0.0 },
            Graph { title: if en { "Card temperature" } else { "Temperatura karty" }, unit: "°C", color: RED, get: |s| s.r.gpu_temp, top: 100.0 },
            Graph { title: if en { "Card power" } else { "Pobór prądu karty" }, unit: "W", color: YELLOW, get: |s| s.r.gpu_watts, top: 0.0 },
            Graph { title: if en { "Card clock" } else { "Zegar karty" }, unit: "MHz", color: PURPLE, get: |s| s.r.gpu_mhz, top: 0.0 },
            Graph { title: if en { "Card speed" } else { "Szybkość karty" }, unit: "GFLOPS", color: BLUE, get: |s| Some(s.gpu_speed), top: 0.0 },
            Graph { title: if en { "Memory speed" } else { "Szybkość pamięci" }, unit: "GB/s", color: GREEN, get: |s| Some(s.memory_speed), top: 0.0 },
        ];
        let wanted = |i: usize| match i { 0 | 1 => cfg.test.uses_cpu() || cfg.test == Test::Ram, 2 => cfg.test.uses_cpu(), 3..=5 => cfg.test.uses_gpu(), 6 => matches!(cfg.test, Test::Gpu | Test::Power), _ => matches!(cfg.test, Test::Ram | Test::Vram | Test::Dx12) };
        let shown: Vec<&Graph> = graphs.iter().enumerate().filter(|(i, g)| wanted(*i) && live.samples.iter().any(|s| (g.get)(s).is_some())).map(|(_, g)| g).collect();
        if !shown.is_empty() {
            let gap = 10.0;
            let columns = (((ui.available_width() + gap) / (230.0 + gap)).floor() as usize).clamp(1, shown.len().min(if shown.len() == 4 { 2 } else { 3 }).max(1));
            let width = (ui.available_width() - gap * (columns - 1) as f32) / columns as f32;
            for part in shown.chunks(columns) {
                ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = gap; for g in part { graph(ui, vec2(width, 132.0), g, &live.samples, running.then(|| sh.started.elapsed().as_secs_f32()), en); } });
                ui.add_space(2.0);
            }
        }
        if cfg.test.uses_cpu() && live.samples.iter().all(|s| s.r.cpu_temp.is_none()) {
            ui.label(RichText::new(if en { "Turn on the sensors in Gaming → Fans to see the processor temperature here." } else { "Włącz czujniki w Gaming → Wentylatory, a zobaczysz tu temperaturę procesora." }).size(13.0).color(MUTED));
        }
        if live.samples.last().is_some_and(|s| s.r.gpu_hot) { callout(ui, ORANGE, "🌡", if en { "The card is slowing down because of heat." } else { "Karta zwalnia z powodu temperatury." }); }
        if cfg.test.uses_cpu() {
            ui.add_space(6.0);
            let one = (cfg.mode == Mode::Cores && running).then(|| stress::cpu::active_core(sh.started.elapsed(), sh.cores));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for c in 0..sh.cores {
                    let bad = live.found.iter().any(|f| f.fault == Fault::Cpu { core: c as u32 });
                    let color = if bad { RED } else if one.is_none_or(|o| o == c) { GREEN } else { GRAY };
                    let (r, _) = ui.allocate_exact_size(vec2(38.0, 30.0), Sense::hover());
                    ui.painter().rect_filled(r, cr(9.0), alpha(color, 0.16));
                    ui.painter().rect_stroke(r, cr(9.0), Stroke::new(1.0_f32, alpha(color, 0.5)), StrokeKind::Inside);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, if bad { format!("✖ {}", c + 1) } else { (c + 1).to_string() }, FontId::new(12.5, bf()), lerp_color(color, Color32::WHITE, 0.5));
                }
            });
        }
        drop(live);
        ui.add_space(10.0);
    }

    fn stress_history(&mut self, ui: &mut Ui, en: bool) {
        let list: Vec<&Record> = self.st.history.iter().flatten().filter(|r| r.test.is_some()).take(12).collect();
        if list.is_empty() { return; }
        section(ui, if en { "Recent tests" } else { "Ostatnie testy" });
        group(ui, Id::new("stress_hist"), |ui| for (i, r) in list.iter().enumerate() {
            let (title, lines, _, color) = summary(r, en);
            let test = r.test.unwrap_or(Test::Cpu);
            let heat = r.max_gpu_temp.filter(|_| test.uses_gpu()).or(r.max_cpu_temp).map(|t| format!(" · {} {t:.0}°C", tx(if en { "max." } else { "maks." }))).unwrap_or_default();
            let detail = if r.detail.is_empty() { String::new() } else { format!(" · {}", tx(&r.detail)) };
            let sub = match (stress::verdict(r), lines.first()) { (Verdict::Unstable | Verdict::Hot, Some(l)) => tx(l), _ => format!("{}{heat}{detail}", tweaks_ui::local_time(&r.at)) };
            let (icon, c) = look(test);
            row(ui, RowSpec { icon, color: c, title: &format!("{} · {}", tx(name(test, en)), clock(r.seconds)), subtitle: &sub, sep: i + 1 < list.len(), clickable: false }, |ui| row_badge(ui, title, color));
        });
        ui.add_space(8.0);
        if button(ui, if en { "Clear history" } else { "Wyczyść historię" }, Btn::Ghost, true).clicked() {
            if let Some(h) = self.st.history.as_mut() { h.retain(|r| r.test.is_none()); }
            self.save_tests();
        }
    }

    fn bench_page(&mut self, ui: &mut Ui, en: bool) {
        page_header(ui, Page::Benchmark, "Benchmark", if en { "Measures the speed of the processor, memory and graphics card. Close games and other programs first." } else { "Mierzy szybkość procesora, pamięci i karty graficznej. Najpierw zamknij gry i inne programy." });
        let running = self.st.benching();
        let progress = self.st.bench.as_ref().map(|b| b.get());
        let saved: Vec<Record> = self.st.history.iter().flatten().filter(|r| r.test.is_none()).cloned().collect();
        let (mut go, mut stop) = (false, false);
        let hardware = self.hardware();
        card(ui, Id::new("bench_head"), |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                squircle(ui, "⏱", ORANGE, 46.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(heavy(if let Some(m) = progress.as_ref().and_then(|p| p.now) { metric_name(m, en).0 } else if en { "Measure this PC" } else { "Zmierz ten komputer" }, 21.0));
                    ui.add(egui::Label::new(RichText::new(&hardware).color(MUTED)).wrap());
                });
            });
            ui.add_space(8.0);
            if let Some(p) = progress.as_ref().filter(|_| running) {
                progress_bar(ui, Id::new("bench_bar"), p.results.len() as f32 / Metric::ALL.len() as f32, 8.0, true);
                ui.add_space(8.0);
                stop = button(ui, if en { "Stop" } else { "Zatrzymaj" }, Btn::Ghost, true).clicked();
            } else {
                go = button(ui, if en { "Measure · about 30 s" } else { "Zmierz · około 30 s" }, Btn::Primary, !self.st.busy()).clicked();
            }
        });
        if stop { if let Some(b) = &self.st.bench { b.stop(); } }
        if go { self.begin_bench(); }
        let (now, older): (Vec<(Metric, f64)>, &[Record]) = match &progress { Some(p) if running => (p.results.clone(), &saved), _ => (saved.first().map(|r| r.results.clone()).unwrap_or_default(), saved.get(1..).unwrap_or_default()) };
        if now.is_empty() { return; }
        let hw = if running { hardware } else { saved.first().map(|r| r.hardware.clone()).unwrap_or_default() };
        ui.add_space(8.0);
        for (title, icon, color, metrics) in [(if en { "Processor" } else { "Procesor" }, "🔥", ORANGE, &Metric::ALL[..4]), (if en { "Memory" } else { "Pamięć RAM" }, "📏", GREEN, &Metric::ALL[4..8]), (if en { "Graphics card" } else { "Karta graficzna" }, "🎮", PURPLE, &Metric::ALL[8..])] {
            let rows: Vec<(Metric, f64)> = metrics.iter().filter_map(|m| now.iter().find(|(k, _)| k == m).copied()).collect();
            if rows.is_empty() { continue; }
            section(ui, title);
            group(ui, Id::new(("bench", icon)), |ui| for (i, (m, v)) in rows.iter().enumerate() {
                let (n, d) = metric_name(*m, en);
                row(ui, RowSpec { icon, color, title: n, subtitle: d, sep: i + 1 < rows.len(), clickable: false }, |ui| {
                    ui.label(RichText::new(m.unit()).size(13.0).color(MUTED));
                    ui.label(heavy(pretty(*v), 20.0));
                    // smaller differences are common between two runs
                    if let Some(c) = stress::change(older, &hw, *m, *v).filter(|c| c.abs() >= 6.0) { row_badge(ui, &format!("{c:+.0}%"), if c > 0.0 { GREEN } else { ORANGE }); }
                });
            });
            ui.add_space(6.0);
        }
        if older.iter().any(|r| r.hardware == hw) { ui.label(RichText::new(if en { "Percentages compare with your previous measurement." } else { "Procenty to różnica względem Twojego poprzedniego pomiaru." }).size(13.0).color(MUTED)); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_readable() {
        assert_eq!((pretty(81.87), pretty(1338.4), pretty(18609.3)), ("81.9".into(), "1\u{a0}338".into(), "18\u{a0}609".into()));
        assert_eq!([3.21, 49.6, 161.4, 2850.0, 0.0].map(pretty_short), ["3.2", "50", "161", "2\u{a0}850", "0.0"].map(String::from));
        assert_eq!((clock(65.4), clock(3700.0)), ("1:05".into(), "1:01:40".into()));
    }

    #[test]
    fn line_ends_on_the_edge() {
        let l = vec![pos2(0.0, 0.0), pos2(10.0, 10.0), pos2(20.0, 30.0)];
        assert_eq!(cut(l.clone(), 15.0), [pos2(0.0, 0.0), pos2(10.0, 10.0), pos2(15.0, 20.0)]);
        assert_eq!(cut(l.clone(), 50.0), l);
        assert!(cut(l, -5.0).is_empty());
    }

    #[test]
    fn every_result_is_explained() {
        for end in [End::Done, End::Stopped, End::Hot(91.0), End::NoMemory, End::NotStarted("x".into()), End::GpuLost("x".into()), End::Crash { restarted: true }, End::Crash { restarted: false }] {
            for en in [false, true] { assert!(!summary(&Record { end: Some(end.clone()), seconds: 60.0, ..Default::default() }, en).1.is_empty(), "{end:?}"); }
        }
        let found = |f| summary(&Record { end: Some(End::Done), found: vec![stress::Found { at: 61.0, fault: f, count: 3 }], ..Default::default() }, false);
        assert_eq!(found(Fault::Cpu { core: 4 }).1[0], "Rdzeń 5: błędy 3, pierwszy po 1:01");
        assert_eq!(found(Fault::Ram { bits: 1 }).0, "Niestabilny");
    }
}
