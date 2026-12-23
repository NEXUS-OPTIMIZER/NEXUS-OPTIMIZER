//! Gaming page: frame rate with before/after measurements, graphics card tuning, CS2 settings of professional players,
//! and the profile of a single game.
use super::*;
use crate::{agent::{self, Ask, Status}, board, cs2, fans, fps::{self, Kind}, gputune::{self, Change, Goal, Outcome as Step, Reading, Stage}, nvidia, power::{self, Plan}, stress};

type Outcome = Result<(), String>;
/// Work that must not freeze the window, with the message shown when it succeeds.
struct Job { rx: Receiver<Outcome>, done: &'static str }

pub struct GamesUi {
    pub(super) tab: usize,
    job: Option<Job>,
    /// The user wants the frame counter on.
    counting: bool,
    measure: Option<fps::Measure>,
    phase: fps::Phase,
    measured_at: Option<std::time::Instant>,
    records: Option<Vec<fps::Record>>,
    playing: Option<fps::Game>,
    card: Option<Result<gputune::Card, String>>,
    /// Filled by a job, then copied to the clipboard.
    report: Arc<std::sync::Mutex<Option<String>>>,
    draft: Change,
    memory: gputune::Memory,
    goal: Goal,
    search: Option<Arc<gputune::Search>>,
    player: usize,
    parts: cs2::Parts,
    dpi: u32,
    cs2_undo: Option<bool>,
    /// The game whose profile is open, and its driver settings.
    pub(super) open: Option<String>,
    fans: Option<fans::Settings>,
    fan_state: Option<Result<fans::Now, String>>,
    fan_read: Option<std::time::Instant>,
    fan_checked: Option<std::time::Instant>,
    dragged: bool,
    /// The user wants the motherboard sensors.
    board: bool,
    /// Own names of the motherboard fans, by sensor id.
    names: std::collections::BTreeMap<String, String>,
    naming: Option<String>,
    driver: Option<(String, Result<Vec<Option<u32>>, String>)>,
    /// Shader cache size in the NVIDIA global settings.
    shader: Option<Result<Option<u32>, String>>,
}
impl Default for GamesUi {
    fn default() -> Self {
        GamesUi { tab: 0, job: None, counting: false, measure: None, phase: fps::Phase::Waiting, measured_at: None, records: None, playing: None, card: None, report: Arc::default(), draft: Change::default(), memory: gputune::Memory::default(), goal: Goal::Quiet, search: None, player: 0, parts: cs2::Parts::default(), dpi: 800, cs2_undo: None, open: None, fans: None, fan_state: None, fan_read: None, fan_checked: None, dragged: false, board: false, names: Default::default(), naming: None, driver: None, shader: None }
    }
}

fn n1(v: f32) -> String { format!("{v:.1}").trim_end_matches(".0").to_string() }
/// A caption with a big value under it.
fn figure(ui: &mut Ui, label: &str, value: &str, unit: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.set_min_width(96.0);
        ui.label(RichText::new(label).size(12.5).color(MUTED));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(heavy(value, 24.0).color(color));
            ui.label(RichText::new(unit).size(12.5).color(MUTED));
        });
    });
}
/// Value before → after with the difference; `good` tells whether more is better.
fn compare(ui: &mut Ui, label: &str, unit: &str, before: f32, after: f32, good: bool, noise: f32) {
    let p = fps::percent(before, after);
    let color = if p.abs() < noise { MUTED } else if (p > 0.0) == good { GREEN } else { ORANGE };
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(170.0, 26.0), Layout::left_to_right(Align::Center), |ui| { ui.set_min_width(170.0); ui.label(RichText::new(label).color(MUTED)); });
        ui.label(bold(format!("{} → {} {unit}", n1(before), n1(after)), 15.0));
        row_badge(ui, &format!("{p:+.0}%"), color);
    });
}

impl GamesUi {
    /// The card was changed elsewhere: read it and the saved result again.
    pub(super) fn forget_card(&mut self) { self.card = None; self.shader = None; self.memory = gputune::load(); }
}

impl App {
    fn job(&mut self, done: &'static str, f: impl FnOnce() -> Outcome + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || { let _ = tx.send(f()); });
        self.gm.job = Some(Job { rx, done });
    }
    pub(super) fn gaming_busy(&self) -> bool { self.gm.search.as_ref().is_some_and(|s| s.get().end.is_none()) }
    pub(super) fn gaming_status(&self) -> Option<(String, Option<f32>)> {
        let p = self.gm.search.as_ref()?.get();
        p.end.is_none().then(|| (tx(stage_text(p.stage, self.lang_en)), None))
    }
    /// Frame rate for the overlay.
    pub(super) fn overlay_fps(&self) -> Option<fps::Stats> { self.gm.playing.as_ref().and_then(|g| fps::stats(&fps::recent(g.pid, 2.0))) }

    /// Called every frame, whatever page is open.
    pub(super) fn poll_gaming(&mut self) {
        let en = self.lang_en;
        if self.gm.records.is_none() {
            self.gm.records = Some(fps::load());
            self.gm.memory = gputune::load();
            if let Some(v) = gputune::take_freeze() {
                self.gm.memory = gputune::load();
                self.notify(Level::Warn, self.tr("Karta graficzna", "Graphics card"), &format!("{} +{v} MHz. {}", self.tr("Komputer zawiesił się przy próbie", "The PC froze while testing"), self.tr("Ustawienie zniknęło po restarcie, następne szukanie zatrzyma się niżej.", "The setting was gone after the restart, and the next search will stop lower.")));
            }
        }
        if self.gm.fans.is_none() {
            let mut s = fans::load();
            // NEXUS did not close properly: the helper gives the fans back by itself, this is the second lock
            if s.on && fans::now().is_ok_and(|n| n.manual) { self.job("", || agent::ask(Ask::Fans(None))); }
            s.on = false;
            let _ = fans::save(&s);
            self.gm.fans = Some(s);
            self.gm.names = std::fs::read_to_string(names_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        }
        self.watch_fans();
        if let Some((r, done)) = self.gm.job.as_ref().and_then(|j| j.rx.try_recv().ok().map(|r| (r, j.done))) {
            self.gm.job = None;
            // silent jobs change nothing that is shown here, and re-reading would reset the sliders
            if !done.is_empty() { self.gm.card = None; self.gm.driver = None; self.gm.cs2_undo = None; }
            match r { Ok(()) if done.is_empty() => {} Ok(()) => self.notify(Level::Ok, "Gaming", done), Err(e) => self.notify(Level::Err, "Gaming", &e) }
        }
        if let Some(end) = self.gm.search.as_ref().and_then(|s| s.get().end) {
            if self.gm.search.take().is_some() {
                self.gm.memory = gputune::load();
                self.gm.card = None;
                match end {
                    Ok(f) => { let t = summary(&f, en); self.notify(Level::Ok, self.tr("Karta graficzna", "Graphics card"), &t); }
                    Err(e) => self.notify(if e == gputune::STOPPED { Level::Info } else { Level::Err }, self.tr("Karta graficzna", "Graphics card"), &e),
                }
            }
        }
        // the helper ended or never started: say so instead of waiting for a game forever
        if self.gm.counting && self.gm.job.is_none() && !matches!(agent::status(), Status::Ready | Status::Starting) {
            self.gm.counting = false;
            self.gm.playing = None;
            self.gm.measure = None;
        }
        if self.gm.board && self.gm.job.is_none() && !matches!(agent::status(), Status::Ready | Status::Starting) { self.gm.board = false; }
        // four times a second is enough to follow a game
        if !self.gm.counting || self.gm.measured_at.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(250)) { return; }
        self.gm.measured_at = Some(std::time::Instant::now());
        self.gm.playing = fps::game();
        let Some(mut m) = self.gm.measure.take() else { return };
        match m.poll() {
            fps::Step::Going(p) => { self.gm.phase = p; self.gm.measure = Some(m); }
            fps::Step::Broken => self.notify(Level::Warn, self.tr("Pomiar FPS", "FPS measurement"), self.tr("Gra zeszła z pierwszego planu. Pomiar przerwany.", "The game left the foreground. Measurement cancelled.")),
            fps::Step::Done(r) => {
                beep();
                self.notify(Level::Ok, self.tr("Pomiar FPS gotowy", "FPS measured"), &format!("{}: {:.0} FPS, 1% low {:.0}", r.exe, r.stats.avg, r.stats.low));
                let list = self.gm.records.get_or_insert_default();
                list.insert(0, r);
                if let Err(e) = fps::save(list) { self.notify(Level::Err, "FPS", &e); }
            }
        }
    }

    pub(super) fn page_gaming(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        // every screen has its own place in the menu now
        if let Some(i) = self.tab.gaming_tab() { self.gm.tab = i; }
        match self.gm.tab { 1 => self.fps_page(ui, en), 2 => self.card_page(ui, en), 3 => self.fan_page(ui, en), 4 => self.cs2_page(ui, en), _ => self.games_page(ui) }
    }

    // ───────────────────────────── frame rate ─────────────────────────────

    fn fps_page(&mut self, ui: &mut Ui, en: bool) {
        page_header(ui, Page::Fps, if en { "FPS counter" } else { "Licznik FPS" }, if en { "Measure a game before and after a change, and see whether it really helped." } else { "Zmierz grę przed zmianą i po niej, a zobaczysz, czy naprawdę pomogła." });
        let status = agent::status();
        let (mut on, mut off) = (false, false);
        let mut start = None;
        let stats = self.overlay_fps();
        card(ui, Id::new("fps_card"), |ui| {
            ui.set_width(ui.available_width());
            if !self.gm.counting {
                ui.horizontal(|ui| {
                    squircle(ui, "⏱", PINK, 46.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(heavy(if en { "Frame rate of any game" } else { "Klatki w każdej grze" }, 21.0));
                        ui.add(egui::Label::new(RichText::new(if en { "NEXUS reads times that Windows records itself. Nothing is loaded into the game." } else { "NEXUS czyta czasy, które zapisuje sam Windows. Do gry nic nie jest ładowane." }).color(MUTED)).wrap());
                    });
                });
                ui.add_space(8.0);
                on = button(ui, if en { "Turn on (administrator)" } else { "Włącz (administrator)" }, Btn::Primary, self.gm.job.is_none()).clicked();
                return;
            }
            match (&self.gm.playing, &stats) {
                (Some(g), Some(s)) => {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| { ui.set_min_width(150.0); ui.label(bold(g.exe.clone(), 17.0)); ui.label(RichText::new(if g.front { if en { "In front" } else { "Na pierwszym planie" } } else if en { "In the background" } else { "W tle" }).size(12.5).color(MUTED)); });
                        figure(ui, "FPS", &format!("{:.0}", s.avg), "", GREEN);
                        figure(ui, "1% low", &format!("{:.0}", s.low), "", TEAL);
                        figure(ui, if en { "Frame" } else { "Klatka" }, &format!("{:.1}", 1000.0 / s.avg.max(0.1)), "ms", TEXT);
                    });
                    ui.add_space(6.0);
                    frame_chart(ui, g.pid, en);
                }
                _ if status == Status::Starting => { ui.horizontal(|ui| { spinner(ui, 18.0, TEXT); ui.label(if en { tx("Starting…") } else { tx("Uruchamianie…") }); }); }
                _ => { ui.label(bold(if en { "Start a game" } else { "Uruchom grę" }, 17.0)); ui.label(RichText::new(if en { "The counter finds it by itself." } else { "Licznik sam ją znajdzie." }).color(MUTED)); }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let mut shown = self.overlay_enabled;
                toggle(ui, &mut shown, true);
                if shown != self.overlay_enabled { self.set_overlay(shown); }
                ui.label(RichText::new(if en { "Show in the overlay" } else { "Pokaż w overlayu" }));
                ui.add_space(14.0);
                off = button(ui, if en { "Turn off" } else { "Wyłącz" }, Btn::Ghost, self.gm.job.is_none()).clicked();
            });
        });
        ui.add_space(10.0);
        section(ui, if en { "Before and after" } else { "Przed i po" });
        card(ui, Id::new("fps_compare"), |ui| {
            ui.set_width(ui.available_width());
            match &self.gm.measure {
                Some(m) => {
                    let kind = m.kind;
                    let text = match self.gm.phase {
                        fps::Phase::Waiting => if en { "Go to the game. The measurement starts by itself.".to_string() } else { "Przejdź do gry. Pomiar zacznie się sam.".into() },
                        fps::Phase::WarmUp(s) => format!("{} {s:.0} s", if en { "Starts in" } else { "Start za" }),
                        fps::Phase::Running(f) => format!("{} {:.0} s", if en { "Measuring, left" } else { "Mierzę, zostało" }, (1.0 - f) * fps::LENGTH.as_secs_f32()),
                    };
                    ui.horizontal(|ui| { spinner(ui, 20.0, TEXT); ui.label(bold(text, 16.0)); row_badge(ui, kind_text(kind, en), BLUE); });
                    ui.add_space(6.0);
                    if button(ui, if en { "Cancel" } else { "Anuluj" }, Btn::Ghost, true).clicked() { self.gm.measure = None; }
                }
                None => {
                    ui.add(egui::Label::new(RichText::new(if en { "Measure, make one change, then measure again in the same place of the game. Each takes 70 seconds, and a sound tells you when it ends." } else { "Zmierz, zrób jedną zmianę i zmierz ponownie w tym samym miejscu gry. Każdy pomiar trwa 70 sekund, a koniec usłyszysz." }).color(MUTED)).wrap());
                    ui.add_space(6.0);
                    let has_before = self.gm.records.as_ref().is_some_and(|r| fps::pair(r).is_some());
                    ui.horizontal(|ui| {
                        if button(ui, if en { "Measure before" } else { "Zmierz przed" }, if has_before { Btn::Ghost } else { Btn::Primary }, self.gm.counting).clicked() { start = Some(Kind::Before); }
                        if button(ui, if en { "Measure after" } else { "Zmierz po" }, if has_before { Btn::Primary } else { Btn::Ghost }, self.gm.counting && has_before).clicked() { start = Some(Kind::After); }
                    });
                }
            }
            if let Some((b, Some(a))) = self.gm.records.as_ref().and_then(|r| fps::pair(r)) {
                ui.add_space(10.0);
                let gain = fps::percent(b.stats.avg, a.stats.avg);
                let low = fps::percent(b.stats.low, a.stats.low);
                let best = if gain.abs() > low.abs() { gain } else { low };
                let (text, color) = if best.abs() < fps::NOISE { (if en { "No real difference" } else { "Bez realnej różnicy" }, GRAY) } else if best > 0.0 { (if en { "It helped" } else { "Pomogło" }, GREEN) } else { (if en { "It got worse" } else { "Jest gorzej" }, ORANGE) };
                ui.horizontal(|ui| { ui.label(heavy(text, 20.0).color(lerp_color(color, Color32::WHITE, 0.35))); ui.label(RichText::new(b.exe.clone()).color(MUTED)); });
                compare(ui, if en { "Average FPS" } else { "Średni FPS" }, "FPS", b.stats.avg, a.stats.avg, true, fps::NOISE);
                compare(ui, "1% low", "FPS", b.stats.low, a.stats.low, true, fps::NOISE);
                compare(ui, if en { "Longest frame" } else { "Najdłuższa klatka" }, "ms", b.stats.worst, a.stats.worst, false, 25.0);
            }
        });
        let list = self.gm.records.clone().unwrap_or_default();
        if !list.is_empty() {
            ui.add_space(8.0);
            section(ui, if en { "Measurements" } else { "Pomiary" });
            group(ui, Id::new("fps_hist"), |ui| for (i, r) in list.iter().take(10).enumerate() {
                row(ui, RowSpec { icon: "⏱", color: PINK, title: &format!("{}: {:.0} FPS, 1% low {:.0}", r.exe, r.stats.avg, r.stats.low), subtitle: &format!("{} · {}: {}", tweaks_ui::local_time(&r.at), tx(if en { "Stutters" } else { "Przycięcia" }), r.stats.stutters), sep: i + 1 < list.len().min(10), clickable: false }, |ui| row_badge(ui, kind_text(r.kind, en), if r.kind == Kind::Before { GRAY } else { BLUE }));
            });
            ui.add_space(8.0);
            if button(ui, if en { "Clear history" } else { "Wyczyść historię" }, Btn::Ghost, true).clicked() { let mut v = vec![]; let _ = fps::save(&mut v); self.gm.records = Some(v); }
        }
        if on { self.start_counting(); }
        if off { self.gm.counting = false; self.gm.playing = None; self.gm.measure = None; self.job("", || agent::ask(Ask::Frames(false))); }
        if let Some(k) = start { self.gm.measure = Some(fps::Measure::new(k)); }
    }
    pub(super) fn start_counting(&mut self) { self.gm.counting = true; self.job("", || agent::ask(Ask::Frames(true))); }

    // ───────────────────────────── graphics card ─────────────────────────────

    fn card_page(&mut self, ui: &mut Ui, en: bool) {
        page_header(ui, Page::GpuTune, if en { "GPU overclocking" } else { "Podkręcanie karty" }, if en { "Undervolting and light overclocking. Everything goes back to factory settings after a restart." } else { "Undervolting i lekkie podkręcanie. Po restarcie wszystko wraca do ustawień fabrycznych." });
        self.read_card();
        let info = match self.gm.card.clone().expect("just read") {
            Ok(c) => c,
            Err(e) => { callout(ui, GRAY, "ℹ", &format!("{} {e}", tx(if en { "This works only with NVIDIA cards." } else { "To działa tylko z kartami NVIDIA." }))); return; }
        };
        if let Some(s) = self.gm.search.clone() { self.search_view(ui, en, &s); return; }
        let idle = self.gm.job.is_none() && !self.st.busy();
        let (mut begin, mut set) = (None, None);
        let changed = info.power.is_some_and(|r| r.now != info.power_default) || info.core.is_some_and(|r| r.now != 0) || info.memory.is_some_and(|r| r.now != 0);
        card(ui, Id::new("gpu_now"), |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| { ui.label(heavy(info.name.clone(), 21.0)); row_badge(ui, if changed { if en { "Changed" } else { "Zmieniona" } } else if en { "Factory settings" } else { "Ustawienia fabryczne" }, if changed { BLUE } else { GRAY }); });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(r) = info.power { figure(ui, if en { "Power limit" } else { "Limit mocy" }, &r.now.to_string(), "W", TEXT); }
                if let Some(r) = info.core { figure(ui, if en { "Core" } else { "Rdzeń" }, &format!("{:+}", r.now), "MHz", TEXT); }
                if let Some(r) = info.memory { figure(ui, if en { "Memory" } else { "Pamięć" }, &format!("{:+}", r.now), "MHz", TEXT); }
            });
            if changed { ui.add_space(8.0); if button(ui, if en { "Restore factory settings" } else { "Przywróć fabryczne" }, Btn::Danger, idle).clicked() { set = Some(gputune::stock(&info)); } }
        });
        self.driver_section(ui, en, &info, idle);
        if crate::games::processes().iter().any(|p| p == "msiafterburner.exe") { ui.add_space(8.0); callout(ui, ORANGE, "⚠", if en { "MSI Afterburner is running and may overwrite these settings. Use only one of the two." } else { "Działa MSI Afterburner i może nadpisać te ustawienia. Używaj tylko jednego z nich." }); }
        ui.add_space(10.0);
        section(ui, if en { "Find the best settings" } else { "Znajdź najlepsze ustawienia" });
        card(ui, Id::new("gpu_auto"), |ui| {
            ui.set_width(ui.available_width());
            if let Some(i) = segmented(ui, Id::new("gpu_goal"), &[if en { "Quieter and cooler" } else { "Ciszej i chłodniej" }, if en { "More FPS" } else { "Więcej FPS" }], (self.gm.goal == Goal::Faster) as usize) { self.gm.goal = if i == 1 { Goal::Faster } else { Goal::Quiet }; }
            ui.add_space(6.0);
            let text = match (self.gm.goal, en) {
                (Goal::Quiet, false) => "Undervolting: prawie ta sama szybkość przy niższym napięciu. Mniej ciepła i hałasu.",
                (Goal::Quiet, true) => "Undervolting: almost the same speed at a lower voltage. Less heat and noise.",
                (Goal::Faster, false) => "Podkręcanie rdzenia i pamięci z najwyższym limitem mocy. Zwykle kilka procent FPS, za to cieplej i głośniej.",
                (Goal::Faster, true) => "Overclocks the core and memory at the highest power limit. Usually a few percent more FPS, but hotter and louder.",
            };
            ui.add(egui::Label::new(RichText::new(text)).wrap());
            ui.add(egui::Label::new(RichText::new(if en { "NEXUS raises the clock step by step, checks every calculation and measures whether the card really works faster. When it doesn't, or makes an error, NEXUS steps back and runs a longer test. Close games and videos for that time. The PC may freeze once, so save your work. After a restart the card is normal again." } else { "NEXUS podnosi zegar krok po kroku, sprawdza każde obliczenie i mierzy, czy karta naprawdę pracuje szybciej. Jeśli nie albo gdy pojawi się błąd, cofa się i robi dłuższy test. Na ten czas zamknij gry i filmy. Komputer może się raz zawiesić, więc zapisz pracę. Po restarcie karta znów działa normalnie." }).size(13.0).color(MUTED)).wrap());
            ui.add_space(8.0);
            if button(ui, if en { "Search · about 10 min" } else { "Szukaj · około 10 min" }, Btn::Primary, idle).clicked() { begin = Some(self.gm.goal); }
        });
        if let Some(f) = self.gm.memory.found.clone().filter(|f| f.card == info.name) {
            ui.add_space(8.0);
            section(ui, match (f.imported, en) { (true, false) => "Z pliku konfiguracji", (true, true) => "From a configuration file", (false, false) => "Znalezione dla Twojej karty", (false, true) => "Found for your card" });
            card(ui, Id::new("gpu_found"), |ui| {
                ui.set_width(ui.available_width());
                ui.label(bold(describe(&f.change, en), 16.0));
                ui.label(RichText::new(format!("{} · {}", tweaks_ui::local_time(&f.at), tx(if f.goal == Goal::Quiet { if en { "Quieter and cooler" } else { "Ciszej i chłodniej" } } else if en { "More FPS" } else { "Więcej FPS" }))).size(13.0).color(MUTED));
                ui.add_space(6.0);
                readings(ui, &f.before, &f.after, en);
                ui.add_space(8.0);
                let active = changed && gputune::active(&f.change, &info);
                ui.horizontal(|ui| {
                    if button(ui, if active { if en { "Active" } else { "Działa" } } else if en { "Apply" } else { "Zastosuj" }, Btn::Primary, idle && !active).clicked() { set = Some(f.change); }
                    ui.add(egui::Label::new(RichText::new(if en { "Apply again after every restart. Check your games: if one crashes, restore factory settings." } else { "Zastosuj ponownie po każdym restarcie. Sprawdź w grach: jeśli któraś się wysypie, przywróć fabryczne." }).size(13.0).color(MUTED)).wrap());
                });
            });
        }
        ui.add_space(8.0);
        section(ui, if en { "Manually" } else { "Ręcznie" });
        card(ui, Id::new("gpu_manual"), |ui| {
            ui.set_width(ui.available_width());
            let d = &mut self.gm.draft;
            let line = |ui: &mut Ui, label: &str, v: &mut i32, range: std::ops::RangeInclusive<i32>, step: f64, unit: &str| {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(vec2(130.0, 28.0), Layout::left_to_right(Align::Center), |ui| { ui.set_min_width(130.0); ui.label(RichText::new(label).color(MUTED)); });
                    ui.spacing_mut().slider_width = (ui.available_width() - 110.0).clamp(120.0, 420.0);
                    ui.add(egui::Slider::new(v, range).step_by(step).suffix(format!(" {unit}")));
                });
            };
            if let (Some(v), Some(r)) = (&mut d.power, info.power) { line(ui, if en { "Power limit" } else { "Limit mocy" }, v, r.min..=r.max, 1.0, "W"); }
            if let Some(v) = &mut d.core { line(ui, if en { "Core" } else { "Rdzeń" }, v, -300..=300, 15.0, "MHz"); }
            if let Some(v) = &mut d.memory { line(ui, if en { "Memory" } else { "Pamięć" }, v, -500..=1500, 50.0, "MHz"); }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if button(ui, if en { "Apply" } else { "Zastosuj" }, Btn::Primary, idle).clicked() { set = Some(*d); }
                ui.add(egui::Label::new(RichText::new(if en { "A lower power limit is always safe. After changing the clocks run the stability test." } else { "Niższy limit mocy jest zawsze bezpieczny. Po zmianie zegarów zrób test stabilności." }).size(13.0).color(MUTED)).wrap());
            });
        });
        ui.add_space(8.0);
        let mut tell = false;
        ui.horizontal(|ui| {
            tell = button(ui, if en { "Copy card report" } else { "Kopiuj raport o karcie" }, Btn::Ghost, idle).clicked();
            ui.add(egui::Label::new(RichText::new(if en { "Something doesn't work? Send us this text: it says what your card and driver accept. It holds no personal data." } else { "Coś nie działa? Wyślij nam ten tekst: mówi, co przyjmuje Twoja karta i sterownik. Nie ma w nim danych osobowych." }).size(13.0).color(MUTED)).wrap());
        });
        if tell { let out = self.gm.report.clone(); self.job("", move || { *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(agent::ask_text(Ask::GpuReport(true))?); Ok(()) }); }
        let text = self.gm.report.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(t) = text { ui.ctx().copy_text(t); self.toast(Level::Ok, self.tr("Skopiowano", "Copied"), self.tr("Raport o karcie jest w schowku.", "The card report is on the clipboard.")); }
        if let Some(c) = set { self.job("Ustawienia karty zapisane i sprawdzone.", move || agent::ask(Ask::Gpu(c))); }
        if let Some(g) = begin {
            match stress::gpu::adapters().into_iter().find(|a| a.nvidia) { Some(a) => self.gm.search = Some(gputune::start(g, a)), None => self.notify(Level::Err, "Gaming", self.tr("Nie znaleziono karty NVIDIA.", "No NVIDIA card found.")) }
        }
    }

    /// Reads the card once; a finished change clears it, so the next frame reads it again.
    fn read_card(&mut self) {
        if self.gm.card.is_some() { return; }
        let c = gputune::read();
        if let Ok(c) = &c { self.gm.draft = Change { power: c.power.map(|r| r.now), core: c.core.map(|r| r.now), memory: c.memory.map(|r| r.now), ceiling: None }; }
        self.gm.card = Some(c);
        self.gm.shader = Some(nvidia::shader_cache());
    }
    /// The NVIDIA card of this computer, if there is one.
    pub(super) fn card_name(&mut self) -> Option<String> { self.read_card(); self.gm.card.as_ref()?.as_ref().ok().map(|c| c.name.clone()) }
    /// Something is using the card or its settings right now.
    pub(super) fn config_blocked(&self) -> bool { self.gm.job.is_some() || self.st.busy() || self.gaming_busy() }
    pub(super) fn fan_curve(&self) -> fans::Curve { self.gm.fans.as_ref().map_or_else(|| fans::load().curve, |f| f.curve.clone()) }
    /// A curve from a configuration file. Fans that follow a curve now switch to the new one.
    pub(super) fn take_curve(&mut self, curve: fans::Curve) -> Result<(), String> {
        let mut s = self.gm.fans.clone().unwrap_or_else(fans::load);
        s.curve = curve;
        fans::save(&s)?;
        let on = s.on;
        self.gm.fans = Some(s);
        if on { self.set_fans(true); }
        Ok(())
    }
    pub(super) fn rebar_now(&mut self) -> Option<bool> { self.read_card(); self.gm.card.as_ref()?.as_ref().ok()?.rebar() }

    /// Two settings outside the card's clocks that matter in games: Resizable BAR and the shader cache.
    fn driver_section(&mut self, ui: &mut Ui, en: bool, info: &gputune::Card, idle: bool) {
        ui.add_space(10.0);
        section(ui, if en { "Driver and BIOS" } else { "Sterownik i BIOS" });
        let (mut guide, mut cache) = (false, None);
        let shader = self.gm.shader.clone().unwrap_or(Ok(None));
        group(ui, Id::new("gpu_driver"), |ui| {
            let (sub, state) = match info.rebar() {
                Some(true) => (if en { "On. The processor reaches all video memory at once." } else { "Włączony. Procesor ma dostęp do całej pamięci karty naraz." }, Some(true)),
                Some(false) => (if en { "Off. In some games it gives a few percent FPS. It is turned on in the BIOS." } else { "Wyłączony. W części gier daje kilka procent FPS. Włącza się go w BIOS-ie." }, Some(false)),
                None => (if en { "The driver doesn't report it for this card." } else { "Sterownik nie podaje tego dla tej karty." }, None),
            };
            let r = row(ui, RowSpec { icon: "🔓", color: BLUE, title: "Resizable BAR", subtitle: sub, sep: true, clickable: state == Some(false) }, |ui| match state {
                Some(true) => { ui.label(RichText::new("✔").color(GREEN).size(16.0)); }
                Some(false) => { row_badge(ui, if en { "How to turn on" } else { "Jak włączyć" }, ORANGE); chevron(ui); }
                None => {}
            });
            if r.clicked() { guide = true; }
            let (sub, on) = match &shader {
                Ok(v) => (if en { "Games keep compiled shaders, so there is less stutter after updates and driver changes. Takes more disk space." } else { "Gry trzymają gotowe shadery, więc mniej się przycinają po aktualizacjach i zmianie sterownika. Zajmuje więcej miejsca na dysku." }, Some(*v == Some(nvidia::UNLIMITED))),
                Err(_) => (if en { "Only with NVIDIA drivers." } else { "Tylko ze sterownikiem NVIDIA." }, None),
            };
            row(ui, RowSpec { icon: "💽", color: GREEN, title: if en { "Unlimited shader cache" } else { "Pamięć shaderów bez limitu" }, subtitle: sub, sep: false, clickable: false }, |ui| {
                if let Some(on) = on { let mut v = on; toggle(ui, &mut v, idle); if v != on { cache = Some(v); } }
            });
        });
        if guide { self.tab = Page::Bios; }
        if let Some(v) = cache {
            self.gm.shader = Some(Ok(v.then_some(nvidia::UNLIMITED)));
            self.job(if v { "Pamięć shaderów NVIDIA bez limitu." } else { "Przywrócono poprzedni rozmiar pamięci shaderów." }, move || nvidia::set_shader_cache(v));
        }
    }

    /// Notices when the curve is no longer followed, for example because the helper was killed.
    fn watch_fans(&mut self) {
        let every = |t: Option<std::time::Instant>, s: u64| t.is_none_or(|t| t.elapsed().as_secs() >= s);
        let on = self.gm.fans.as_ref().is_some_and(|f| f.on);
        if on && self.gm.job.is_none() && self.gm.search.is_none() && every(self.gm.fan_checked, 15) {
            self.gm.fan_checked = Some(std::time::Instant::now());
            let curve = self.gm.fans.as_ref().map(|f| f.curve.clone());
            self.job("", move || if agent::status() == Status::Ready && agent::ask(Ask::FansAlive).is_ok() { Ok(()) } else { agent::ask(Ask::Fans(curve)) });
        }
        if on && matches!(agent::status(), Status::Failed(_)) { self.set_fans(false); }
    }
    fn set_fans(&mut self, on: bool) {
        let Some(s) = self.gm.fans.as_mut() else { return };
        s.on = on;
        let saved = fans::save(s);
        let curve = on.then(|| s.curve.clone());
        self.gm.fan_checked = Some(std::time::Instant::now());
        if let Err(e) = saved { self.notify(Level::Err, "fans.json", &e); }
        self.job("", move || agent::ask(Ask::Fans(curve)));
    }

    fn board_section(&mut self, ui: &mut Ui, en: bool) {
        section(ui, if en { "Processor and motherboard" } else { "Procesor i płyta główna" });
        let Some(driver) = board::pawnio() else {
            card(ui, Id::new("board_none"), |ui| {
                ui.set_width(ui.available_width());
                ui.label(bold(if en { "The PawnIO driver is needed" } else { "Potrzebny jest sterownik PawnIO" }, 16.0));
                ui.add(egui::Label::new(RichText::new(if en { "Windows doesn't let normal programs read these sensors. PawnIO is an open, signed driver that FanControl uses too. Install it and come back here." } else { "Windows nie pozwala zwykłym programom czytać tych czujników. PawnIO to otwarty, podpisany sterownik, którego używa też FanControl. Zainstaluj go i wróć tutaj." }).color(MUTED)).wrap());
                ui.add_space(6.0);
                if button(ui, if en { "Open pawnio.eu" } else { "Otwórz pawnio.eu" }, Btn::Primary, true).clicked() { let _ = crate::open_url("https://pawnio.eu/"); }
            });
            return;
        };
        let (mut on, free) = (self.gm.board, self.gm.job.is_none());
        let r = board::now().filter(|_| self.gm.board);
        let mut rename = None;
        card(ui, Id::new("board"), |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                toggle(ui, &mut on, free);
                ui.label(bold(if en { "Read the sensors" } else { "Czytaj czujniki" }, 16.0));
                if let Some(r) = &r { ui.label(RichText::new(r.board.clone()).color(MUTED)); }
            });
            match &r {
                Some(r) if !r.error.is_empty() => { ui.add_space(6.0); callout(ui, ORANGE, "⚠", &r.error); }
                Some(r) => {
                    ui.add_space(8.0);
                    let hot = r.cpu.map_or(MUTED, |t| if t >= 90.0 { RED } else if t >= 80.0 { ORANGE } else { TEXT });
                    let t = r.cpu.map(|t| smooth(ui.ctx(), Id::new("board_cpu"), t, 3.0));
                    figure(ui, if en { "Processor temperature" } else { "Temperatura procesora" }, &t.map_or("—".into(), |t| format!("{t:.0}")), if t.is_some() { "°C" } else { "" }, hot);
                    ui.add_space(8.0);
                    let columns = ((ui.available_width() / 210.0) as usize).clamp(1, 4);
                    let w = (ui.available_width() - 10.0 * (columns - 1) as f32) / columns as f32;
                    for part in r.fans.chunks(columns) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            for f in part { if fan_tile(ui, vec2(w, 84.0), f, self.gm.names.get(&f.id).map(String::as_str), en) { rename = Some(f.id.clone()); } }
                        });
                        ui.add_space(2.0);
                    }
                    if r.fans.is_empty() { ui.label(RichText::new(if en { "This motherboard shows no fans. Its chip is not supported yet." } else { "Ta płyta nie pokazuje wentylatorów. Jej układ nie jest jeszcze obsługiwany." }).color(MUTED)); }
                    else { ui.add(egui::Label::new(RichText::new(if en { "Click a fan to name it. For now NEXUS only reads them; the BIOS controls the speed." } else { "Kliknij wentylator, żeby go nazwać. Na razie NEXUS tylko je odczytuje, a obrotami steruje BIOS." }).size(13.0).color(MUTED)).wrap()); }
                }
                None if self.gm.board => { ui.add_space(6.0); ui.horizontal(|ui| { spinner(ui, 18.0, TEXT); ui.label(RichText::new(if en { "Looking for sensors…" } else { "Szukam czujników…" })); }); }
                None => { ui.add_space(4.0); ui.add(egui::Label::new(RichText::new(if en { "The real processor temperature and the speed of the case fans and the pump. Needs administrator rights." } else { "Prawdziwa temperatura procesora oraz obroty wentylatorów obudowy i pompy. Wymaga administratora." }).color(MUTED)).wrap()); }
            }
            if let Some(id) = self.gm.naming.clone() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let name = self.gm.names.entry(id).or_default();
                    ui.label(RichText::new(if en { "Name" } else { "Nazwa" }).color(MUTED));
                    let e = ui.add(egui::TextEdit::singleline(name).char_limit(24).desired_width(200.0));
                    if button(ui, if en { "Save" } else { "Zapisz" }, Btn::Primary, true).clicked() || e.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.gm.naming = None;
                        self.gm.names.retain(|_, n| !n.trim().is_empty());
                        if let Ok(t) = serde_json::to_string(&self.gm.names) { let _ = std::fs::write(names_file(), t); }
                    }
                });
            }
        });
        if rename.is_some() { self.gm.naming = rename; }
        if board::too_old(&driver) { ui.add_space(8.0); callout(ui, ORANGE, "⚠", if en { "Your PawnIO is old and FACEIT may block it. Update it from pawnio.eu." } else { "Masz starego PawnIO i FACEIT może go blokować. Zaktualizuj go z pawnio.eu." }); }
        if on != self.gm.board { self.read_board(on); }
        if self.gm.board { ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)); }
    }
    fn read_board(&mut self, on: bool) { self.gm.board = on; self.job("", move || agent::ask(Ask::Board(if on { Some(board::program()?.to_string_lossy().into_owned()) } else { None }))); }

    fn fan_page(&mut self, ui: &mut Ui, en: bool) {
        page_header(ui, Page::Fans, if en { "Fans" } else { "Wentylatory" }, if en { "Your own curve for the graphics card, and the speed of every fan in the PC." } else { "Własna krzywa dla karty graficznej i obroty wszystkich wentylatorów w komputerze." });
        self.board_section(ui, en);
        ui.add_space(8.0);
        section(ui, if en { "Graphics card" } else { "Karta graficzna" });
        if self.gm.fan_read.is_none_or(|t| t.elapsed().as_millis() > 900) { self.gm.fan_read = Some(std::time::Instant::now()); self.gm.fan_state = Some(fans::now()); }
        if let Some(Err(e)) = &self.gm.fan_state { callout(ui, GRAY, "ℹ", e); return; }
        let now = self.gm.fan_state.as_ref().and_then(|r| r.as_ref().ok()).copied().unwrap_or_default();
        let Some(mut s) = self.gm.fans.clone() else { return };
        let (mut on, mut send) = (s.on, false);
        let free = self.gm.job.is_none();
        card(ui, Id::new("gpu_fans"), |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                toggle(ui, &mut on, free);
                ui.label(bold(if en { "NEXUS controls the fans" } else { "NEXUS steruje wentylatorami" }, 16.0));
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 26.0), Layout::right_to_left(Align::Center), |ui| {
                    if let (Some(t), Some(v)) = (now.temp, now.speed) { ui.label(bold(format!("{t:.0}°C · {v:.0}%"), 16.0)); }
                });
            });
            ui.add_space(6.0);
            let which = fans::Curve::PRESETS.iter().position(|p| p[..] == s.curve.points[..]).unwrap_or(3);
            if let Some(i) = segmented(ui, Id::new("fan_preset"), &[if en { "Quiet" } else { "Cicho" }, if en { "Balanced" } else { "Zrównoważona" }, if en { "Cool" } else { "Chłodno" }, if en { "My own" } else { "Własna" }], which).filter(|i| *i < 3) { s.curve.points = fans::Curve::PRESETS[i].to_vec(); send = true; }
            ui.add_space(6.0);
            let (dragging, released) = fan_editor(ui, &mut s.curve, now, s.on, en);
            if dragging { self.gm.dragged = true; }
            if released && std::mem::take(&mut self.gm.dragged) { send = true; }
            ui.add_space(6.0);
            let mut rest = s.curve.rest.is_some();
            ui.horizontal(|ui| {
                toggle(ui, &mut rest, true);
                ui.label(RichText::new(if en { "Let them stop below 50°C" } else { "Pozwól im stanąć poniżej 50°C" }));
            });
            if rest != s.curve.rest.is_some() { s.curve.rest = rest.then_some(50.0); send = true; }
            ui.add(egui::Label::new(RichText::new(if en { "Drag the points. From 85°C the fans always run at full speed. When NEXUS closes, the driver takes over again." } else { "Przeciągaj punkty. Od 85°C wentylatory zawsze pracują na 100%. Gdy zamkniesz NEXUSA, steruje znów sterownik." }).size(13.0).color(MUTED)).wrap());
        });
        if crate::games::processes().iter().any(|p| p == "fancontrol.exe") { ui.add_space(8.0); callout(ui, ORANGE, "⚠", if en { "FanControl is running. Two programs would fight over the fans, so use only one." } else { "Działa FanControl. Dwa programy walczyłyby o wentylatory, więc używaj jednego." }); }
        let switched = on != s.on;
        if self.gm.fans.as_ref() != Some(&s) { self.gm.fans = Some(s.clone()); }
        if switched { self.set_fans(on); } else if send {
            if s.on && free { self.set_fans(true); } else { let _ = fans::save(&s); self.gm.fan_checked = None; }
        }
    }

    fn search_view(&mut self, ui: &mut Ui, en: bool, s: &Arc<gputune::Search>) {
        let p = s.get();
        card(ui, Id::new("gpu_search"), |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| { spinner(ui, 22.0, TEXT); ui.add_space(4.0); ui.label(heavy(stage_text(p.stage, en), 21.0)); });
            if p.stage != Stage::Baseline { ui.label(bold(describe(&p.now, en), 15.0)); }
            if let Some(l) = gputune_load(s) {
                let live = l.live();
                if let Some(last) = live.samples.last() {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if let Some(v) = last.r.gpu_temp { figure(ui, if en { "Temperature" } else { "Temperatura" }, &format!("{v:.0}"), "°C", TEXT); }
                        if let Some(v) = last.r.gpu_watts { figure(ui, if en { "Power" } else { "Pobór prądu" }, &format!("{v:.0}"), "W", TEXT); }
                        if let Some(v) = last.r.gpu_mhz { figure(ui, if en { "Clock" } else { "Zegar" }, &format!("{v:.0}"), "MHz", TEXT); }
                    });
                }
            }
            ui.add_space(8.0);
            if button(ui, if en { "Stop and restore" } else { "Przerwij i przywróć" }, Btn::Danger, true).clicked() { s.stop(); }
        });
        if !p.tried.is_empty() {
            ui.add_space(8.0);
            section(ui, if en { "Checked so far" } else { "Sprawdzone" });
            group(ui, Id::new("gpu_tried"), |ui| for (i, (c, o)) in p.tried.iter().enumerate().rev() {
                let (icon, color, text) = outcome_text(*o, en);
                let why = if *o != Step::Slower { "" } else if en { "No errors, but the card did less work than it should." } else { "Bez błędów, ale karta wykonała mniej pracy, niż powinna." };
                row(ui, RowSpec { icon, color, title: &describe(c, en), subtitle: why, sep: i > 0, clickable: false }, |ui| row_badge(ui, text, color));
            });
        }
    }

    // ───────────────────────────── CS2 ─────────────────────────────

    fn cs2_page(&mut self, ui: &mut Ui, en: bool) {
        page_header(ui, Page::Cs2, "Counter-Strike 2", if en { "Settings of the ten best players of 2025 by HLTV, put straight into your game." } else { "Ustawienia dziesięciu najlepszych graczy 2025 według HLTV, prosto do Twojej gry." });
        let list = cs2::players();
        let gap = 10.0;
        let columns = (((ui.available_width() + gap) / (140.0 + gap)).floor() as usize).clamp(2, 5);
        let w = (ui.available_width() - gap * (columns - 1) as f32) / columns as f32;
        for (r, part) in list.chunks(columns).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (i, p) in part.iter().enumerate() { if player_card(ui, vec2(w, 96.0), p, self.gm.player == r * columns + i) { self.gm.player = r * columns + i; } }
            });
            ui.add_space(2.0);
        }
        ui.add_space(8.0);
        let p = &list[self.gm.player.min(list.len() - 1)];
        let (mut go, mut undo, mut copy) = (false, false, false);
        let has_undo = *self.gm.cs2_undo.get_or_insert_with(|| cs2::originals().is_some());
        let idle = self.gm.job.is_none();
        card(ui, Id::new("cs2_player"), |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(150.0, 110.0), Sense::hover());
                ui.painter().rect_filled(r, cr(14.0), Color32::from_rgb(92, 104, 112));
                paint_crosshair(ui.painter(), r.center(), &p.crosshair, 2.0);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.label(heavy(p.name.clone(), 24.0));
                    ui.label(RichText::new(p.team.clone()).color(MUTED));
                    ui.label(RichText::new(format!("{} DPI · {} · {}×{}", p.dpi, p.sens, p.width, p.height)));
                    ui.label(RichText::new(format!("prosettings.net · {}", p.date)).size(12.5).color(DIM));
                });
            });
            ui.add_space(8.0);
            let parts = &mut self.gm.parts;
            let part = |ui: &mut Ui, on: &mut bool, name: &str, about: &str| { ui.horizontal(|ui| { toggle(ui, on, true); ui.label(bold(name, 14.5)); ui.add(egui::Label::new(RichText::new(about).size(13.0).color(MUTED)).truncate()); }); };
            part(ui, &mut parts.crosshair, if en { "Crosshair" } else { "Celownik" }, "");
            part(ui, &mut parts.viewmodel, if en { "Weapon position" } else { "Ustawienie broni" }, "");
            part(ui, &mut parts.sens, if en { "Sensitivity" } else { "Czułość" }, &format!("{} {}", tx(if en { "In your game:" } else { "W Twojej grze:" }), (cs2::sens_for(p, self.gm.dpi) * 1000.0).round() / 1000.0));
            if parts.sens {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(58.0);
                    ui.label(RichText::new(if en { "Your mouse DPI" } else { "DPI Twojej myszy" }).color(MUTED));
                    for d in [400, 800, 1600, 3200] { if chip(ui, &d.to_string(), self.gm.dpi == d) { self.gm.dpi = d; } }
                    ui.add(egui::DragValue::new(&mut self.gm.dpi).range(100..=32000).speed(10));
                });
            }
            part(ui, &mut parts.graphics, if en { "Graphics and FPS limit" } else { "Grafika i limit FPS" }, if en { "Detail levels, not the resolution" } else { "Poziom detali, bez rozdzielczości" });
            part(ui, &mut parts.resolution, if en { "Resolution" } else { "Rozdzielczość" }, if p.width * 9 == p.height * 16 { "16:9" } else if en { "4:3. Set stretching in the NVIDIA panel" } else { "4:3. Rozciągnięcie ustawisz w panelu NVIDIA" });
            ui.add_space(10.0);
            let any = parts.crosshair || parts.viewmodel || parts.sens || parts.graphics || parts.resolution;
            ui.horizontal(|ui| {
                go = button(ui, &format!("{} {}", tx(if en { "Use settings of" } else { "Ustaw jak" }), p.name), Btn::Primary, idle && any).clicked();
                copy = button(ui, if en { "Copy for the console" } else { "Kopiuj do konsoli" }, Btn::Ghost, any).clicked();
                undo = button(ui, if en { "Restore mine" } else { "Przywróć moje" }, Btn::Ghost, idle && has_undo).clicked();
            });
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(if en { "Close CS2 first. Your settings are saved and can be restored. If Steam Cloud brings the old ones back, type exec nexus in the console." } else { "Najpierw zamknij CS2. Twoje ustawienia są zapisywane i możesz je przywrócić. Jeśli chmura Steam przywróci stare, wpisz w konsoli exec nexus." }).size(13.0).color(MUTED)).wrap());
        });
        let (parts, dpi) = (self.gm.parts, self.gm.dpi);
        if copy { ui.ctx().copy_text(cs2::console(p, parts, dpi)); self.toast(Level::Ok, self.tr("Skopiowano", "Copied"), self.tr("Wklej w konsoli CS2.", "Paste it into the CS2 console.")); }
        if go { self.job("Ustawienia gracza zapisane w CS2.", move || cs2::apply(p, parts, dpi)); }
        if undo { self.job("Przywrócono Twoje ustawienia CS2.", cs2::undo); }
    }

    // ───────────────────────────── profile of one game ─────────────────────────────

    /// The open part of a game's row. Returns the changed game and, when changed, the list of programs to hold back.
    pub(super) fn game_profile(&mut self, ui: &mut Ui, g: &crate::tweaks::state::Game, eco_apps: &[String], locked: bool) -> (Option<crate::tweaks::state::Game>, Option<Vec<String>>) {
        let en = self.lang_en;
        let exe = crate::games::exe_name(&g.path);
        let (mut game, mut apps) = (g.clone(), None);
        let label = |ui: &mut Ui, t: &str| { ui.allocate_ui_with_layout(vec2(170.0, 30.0), Layout::left_to_right(Align::Center), |ui| { ui.set_min_width(170.0); ui.label(RichText::new(t).color(MUTED)); }); };
        ui.add_space(4.0);
        ui.label(bold(if en { "While the game is running" } else { "Na czas gry" }, 14.5));
        ui.horizontal_wrapped(|ui| {
            label(ui, if en { "Power plan" } else { "Plan zasilania" });
            let at = match g.plan { None => 0, Some(Plan::Balanced) => 1, Some(Plan::High) => 2 };
            if let Some(i) = segmented(ui, Id::new(("plan", &g.path)), &[if en { "No change" } else { "Bez zmian" }, if en { "Balanced" } else { "Zrównoważony" }, if en { "High performance" } else { "Wysoka wydajność" }], at).filter(|_| !locked) { game.plan = [None, Some(Plan::Balanced), Some(Plan::High)][i]; }
        });
        let fit = power::here();
        if g.plan.is_some_and(|p| p != fit.best()) { callout(ui, ORANGE, "⚠", fit.text(en)); }
        ui.horizontal(|ui| {
            label(ui, if en { "Hold back programs" } else { "Przytrzymaj programy" });
            toggle(ui, &mut game.eco, !locked);
            ui.label(RichText::new(if en { "They keep working, but at lower clocks" } else { "Działają dalej, ale na niższych zegarach" }).size(13.0).color(MUTED));
        });
        if g.eco {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(178.0);
                for (name, title) in crate::games::ECO_CHOICES {
                    let on = eco_apps.iter().any(|a| a == name);
                    if chip(ui, title, on) { let mut v = eco_apps.to_vec(); if on { v.retain(|a| a != name) } else { v.push(name.into()) } apps = Some(v); }
                }
            });
        }
        ui.add_space(6.0);
        ui.label(bold(if en { "NVIDIA settings for this game" } else { "Ustawienia NVIDIA tej gry" }, 14.5));
        if self.gm.driver.as_ref().is_none_or(|(e, _)| *e != exe) { self.gm.driver = Some((exe.clone(), nvidia::read(&exe))); }
        let now = self.gm.driver.as_ref().map(|d| d.1.clone()).expect("just read");
        let mut change = None;
        match now {
            Err(e) => { ui.label(RichText::new(e).color(MUTED)); }
            Ok(values) => for (s, v) in nvidia::SETTINGS.iter().zip(values) {
                ui.horizontal_wrapped(|ui| {
                    label(ui, if en { s.en } else { s.pl });
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if chip(ui, if en { "As in the driver" } else { "Jak w sterowniku" }, v.is_none()) { change = Some((s.id, None)); }
                    for c in s.choices { if chip(ui, if en { c.en } else { c.pl }, v == Some(c.value)) { change = Some((s.id, Some(c.value))); } }
                }).response.on_hover_text(tx(if en { s.about_en } else { s.about_pl }));
            },
        }
        if nvidia::originals().contains_key(&exe) {
            ui.add_space(4.0);
            if button(ui, if en { "Undo NVIDIA changes" } else { "Cofnij zmiany NVIDIA" }, Btn::Ghost, self.gm.job.is_none()).clicked() { let e = exe.clone(); self.job("Przywrócono ustawienia NVIDIA tej gry.", move || nvidia::undo(&e)); }
        }
        if let Some((id, v)) = change.filter(|_| self.gm.job.is_none()) { self.job("Ustawienie NVIDIA zapisane.", move || nvidia::change(&exe, id, v)); }
        ui.add_space(6.0);
        ((game != *g).then_some(game), apps)
    }

    /// Test hook: `gaming[:fps|:card|:fans|:cs2|:profile|:search]`.
    pub(super) fn open_test_gaming(&mut self, what: &str) {
        if what == "search" {
            // only the first stage, which keeps the factory clocks; stopped before any of them is raised
            self.tab = Page::GpuTune;
            if let Some(a) = stress::gpu::adapters().into_iter().find(|a| a.nvidia) {
                let s = gputune::start(Goal::Quiet, a);
                self.gm.search = Some(s.clone());
                thread::spawn(move || { thread::sleep(std::time::Duration::from_secs(14)); s.stop(); });
            }
            return;
        }
        self.tab = Page::from_gaming_tab(match what { "fps" => { self.start_counting(); 1 } "card" => 2, "fans" => { if std::env::var_os("NEXUS_TEST_BOARD").is_some() { self.read_board(true); } 3 } "cs2" => 4, _ => 0 });
        if what == "profile" {
            let path = "C:\\Games\\Counter-Strike 2\\cs2.exe".to_string();
            let _ = self.change_state(|s| { s.eco_apps = vec!["chrome.exe".into()]; s.games = vec![crate::tweaks::state::Game { name: "Counter-Strike 2".into(), path: path.clone(), plan: None, eco: true }]; });
            self.gm.open = Some(path);
        }
    }
}

fn names_file() -> std::path::PathBuf { crate::install::app_data_dir().join("fan-names.json") }
/// A fan with its speed and a slowly turning symbol. Returns true when clicked.
fn fan_tile(ui: &mut Ui, size: egui::Vec2, f: &board::Item, name: Option<&str>, en: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let rpm = f.value.unwrap_or(0.0);
    let hov = smooth(ui.ctx(), resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 16.0);
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, cr(14.0), INSET);
    p.rect_stroke(rect, cr(14.0), Stroke::new(1.0_f32, white(0.02 + 0.05 * hov)), StrokeKind::Inside);
    let c = pos2(rect.left() + 34.0, rect.center().y);
    let color = if rpm > 0.0 { TEAL } else { GRAY };
    p.circle_stroke(c, 19.0, Stroke::new(1.5_f32, alpha(color, 0.5)));
    // the turning follows the real speed, slowed down so that the eye can see it
    let id = resp.id.with("turn");
    // read before `data_mut`: asking the context for anything inside it would wait forever
    let step = frame_dt(ui.ctx()) * rpm / 400.0;
    let angle = ui.ctx().data_mut(|d| { let a: &mut f32 = d.get_temp_mut_or(id, 0.0); *a = (*a + step) % std::f32::consts::TAU; *a });
    for k in 0..5 {
        let a = angle + k as f32 * std::f32::consts::TAU / 5.0;
        let at = |r: f32, d: f32| c + vec2((a + d).cos(), (a + d).sin()) * r;
        p.add(Shape::convex_polygon(vec![at(4.0, -0.5), at(15.0, -0.1), at(15.5, 0.45), at(4.0, 0.5)], alpha(color, 0.75), Stroke::NONE));
    }
    p.circle_filled(c, 4.5, color);
    let title = name.map(str::to_string).unwrap_or_else(|| f.name.replace("Fan #", &format!("{} ", tx(if en { "Fan" } else { "Wentylator" }))));
    p.text(pos2(rect.left() + 64.0, rect.center().y - 12.0), Align2::LEFT_CENTER, &title, FontId::proportional(13.0), MUTED);
    let shown = smooth(ui.ctx(), resp.id.with("v"), rpm, 4.0);
    let r = p.text(pos2(rect.left() + 64.0, rect.center().y + 10.0), Align2::LEFT_CENTER, format!("{shown:.0}"), FontId::new(20.0, hf()), TEXT);
    p.text(r.right_bottom() + vec2(4.0, -3.0), Align2::LEFT_BOTTOM, "RPM", FontId::proportional(11.5), MUTED);
    if rpm > 0.0 { ui.ctx().request_repaint(); }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &title));
    resp.clicked()
}

/// The curve with its five points. Returns whether a point is being dragged and whether it was just let go.
fn fan_editor(ui: &mut Ui, c: &mut fans::Curve, now: fans::Now, on: bool, en: bool) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::hover());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, cr(14.0), INSET);
    let plot = Rect::from_min_max(rect.min + vec2(46.0, 16.0), rect.max - vec2(22.0, 28.0));
    let (t0, t1) = fans::TEMPS;
    let at = |t: f32, s: f32| pos2(plot.left() + plot.width() * (t - t0) / (t1 - t0), plot.bottom() - plot.height() * s / 100.0);
    let font = FontId::proportional(11.0);
    for s in (0..=100).step_by(25) {
        let y = at(t0, s as f32).y;
        p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0_f32, white(0.025)));
        p.text(pos2(plot.left() - 8.0, y), Align2::RIGHT_CENTER, format!("{s}%"), font.clone(), MUTED);
    }
    for t in (30..=90).step_by(10) { p.text(pos2(at(t as f32, 0.0).x, plot.bottom() + 14.0), Align2::CENTER_CENTER, format!("{t}°C"), font.clone(), MUTED); }
    let (mut dragging, mut released) = (false, false);
    for i in 0..c.points.len() {
        let pos = at(c.points[i].0, c.points[i].1);
        let r = ui.interact(Rect::from_center_size(pos, vec2(34.0, 34.0)), Id::new(("fan_point", i)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
        if let Some(m) = r.interact_pointer_pos().filter(|_| r.dragged()) {
            c.drag(i, (t0 + (m.x - plot.left()) / plot.width() * (t1 - t0), (plot.bottom() - m.y) / plot.height() * 100.0));
            dragging = true;
        }
        released |= r.drag_stopped();
        let hov = smooth(ui.ctx(), Id::new(("fan_hov", i)), if r.hovered() || r.dragged() { 1.0 } else { 0.0 }, 16.0);
        ui.ctx().data_mut(|d| d.insert_temp(Id::new(("fan_h", i)), hov));
        if r.dragged() || r.hovered() { let (t, s) = c.points[i]; p.text(pos + vec2(0.0, -22.0), Align2::CENTER_CENTER, format!("{t:.0}°C · {s:.0}%"), FontId::new(12.5, bf()), TEXT); }
    }
    let first = c.points[0];
    let last = *c.points.last().expect("five points");
    let mut line = vec![at(t0, first.1)];
    line.extend(c.points.iter().map(|(t, s)| at(*t, *s)));
    if last.0 < fans::FULL_AT { line.push(at(fans::FULL_AT, last.1)); line.push(at(fans::FULL_AT, 100.0)); }
    line.push(at(t1, 100.0));
    let color = if on { TEAL } else { GRAY };
    // where the driver decides instead of the curve
    if let Some(r) = c.rest { let x = at(r, 0.0).x; p.rect_filled(Rect::from_min_max(plot.min, pos2(x, plot.bottom())), 0.0, white(0.014)); p.text(pos2(plot.left() + 8.0, plot.top() + 4.0), Align2::LEFT_TOP, tx(if en { "driver" } else { "sterownik" }), font, MUTED); }
    paint_area(&p, plot, plot.left() - 90.0, line, color, None);
    for (i, (t, s)) in c.points.iter().enumerate() {
        let hov: f32 = ui.ctx().data(|d| d.get_temp(Id::new(("fan_h", i)))).unwrap_or(0.0);
        p.circle_filled(at(*t, *s), 7.0 + 2.5 * hov, Color32::WHITE);
        p.circle_filled(at(*t, *s), 4.5 + 1.5 * hov, color);
    }
    if let (Some(t), Some(s)) = (now.temp, now.speed) {
        let (t, s) = (smooth(ui.ctx(), Id::new("fan_t"), t, 3.0), smooth(ui.ctx(), Id::new("fan_s"), s, 3.0));
        let here = at(t.clamp(t0, t1), s);
        p.extend(Shape::dashed_line(&[pos2(here.x, plot.bottom()), here], Stroke::new(1.2_f32, alpha(ORANGE, 0.7)), 4.0, 4.0));
        let pulse = (ui.input(|i| i.time) as f32 * 1.2).fract();
        p.circle_filled(here, 5.0 + 6.0 * pulse, alpha(ORANGE, 0.3 * (1.0 - pulse)));
        p.circle_filled(here, 5.0, ORANGE);
        ui.ctx().request_repaint();
    }
    (dragging, released)
}

fn gputune_load(s: &gputune::Search) -> Option<Arc<stress::Shared>> { s.load.lock().unwrap_or_else(|e| e.into_inner()).clone() }
fn beep() {
    use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
    // SAFETY: plays a system sound.
    unsafe { MessageBeep(0x40); }
}
fn kind_text(k: Kind, en: bool) -> &'static str { match (k, en) { (Kind::Before, false) => "Przed", (Kind::Before, true) => "Before", (Kind::After, false) => "Po", (Kind::After, true) => "After" } }
fn outcome_text(o: Step, en: bool) -> (&'static str, Color32, &'static str) {
    match (o, en) {
        (Step::Passed, false) => ("✔", GREEN, "W porządku"), (Step::Passed, true) => ("✔", GREEN, "Fine"),
        (Step::Errors, false) => ("✖", RED, "Błędy"), (Step::Errors, true) => ("✖", RED, "Errors"),
        (Step::Slower, false) => ("✖", ORANGE, "Za wolno"), (Step::Slower, true) => ("✖", ORANGE, "Too slow"),
        (Step::Refused, false) => ("✖", MUTED, "Karta odmówiła"), (Step::Refused, true) => ("✖", MUTED, "Card refused"),
    }
}
fn stage_text(s: Stage, en: bool) -> &'static str {
    match (s, en) {
        (Stage::Baseline, false) => "Mierzę kartę na fabrycznych ustawieniach", (Stage::Baseline, true) => "Measuring the card at factory settings",
        (Stage::Core, false) => "Szukam granicy rdzenia", (Stage::Core, true) => "Looking for the limit of the core",
        (Stage::Memory, false) => "Szukam granicy pamięci", (Stage::Memory, true) => "Looking for the limit of the memory",
        (Stage::Final, false) => "Długi test końcowy", (Stage::Final, true) => "Long final test",
    }
}
pub(super) fn describe(c: &Change, en: bool) -> String {
    let mut v = vec![];
    if let Some(p) = c.power { v.push(format!("{p} W")); }
    if let Some(x) = c.core { v.push(format!("{} {x:+} MHz", tx(if en { "core" } else { "rdzeń" }))); }
    if let Some(x) = c.memory.filter(|x| *x != 0) { v.push(format!("{} {x:+} MHz", tx(if en { "memory" } else { "pamięć" }))); }
    if let Some(x) = c.ceiling.filter(|x| *x != 0) { v.push(format!("{} {x} MHz", tx(if en { "clock up to" } else { "zegar do" }))); }
    v.join(" · ")
}
fn summary(f: &gputune::Found, en: bool) -> String { format!("{}: {:.0} W → {:.0} W, {:.0}°C → {:.0}°C", describe(&f.change, en), f.before.watts, f.after.watts, f.before.temp, f.after.temp) }
fn readings(ui: &mut Ui, b: &Reading, a: &Reading, en: bool) {
    compare(ui, if en { "Power" } else { "Pobór prądu" }, "W", b.watts, a.watts, false, 1.0);
    compare(ui, if en { "Temperature" } else { "Temperatura" }, "°C", b.temp, a.temp, false, 1.0);
    compare(ui, if en { "Clock" } else { "Zegar" }, "MHz", b.mhz, a.mhz, true, 1.0);
    compare(ui, if en { "Speed" } else { "Szybkość" }, "GFLOPS", b.speed, a.speed, true, 2.0);
}

/// Frame times of the last ten seconds, gliding left. Shorter is better, so the line should be low and flat.
fn frame_chart(ui: &mut Ui, pid: u32, en: bool) {
    const SECONDS: f64 = 10.0;
    // readings come four times a second, so the right edge shows a moment that is surely complete
    const LAG: f64 = 1.3;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 110.0), Sense::hover());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, cr(14.0), INSET);
    p.text(rect.min + vec2(14.0, 10.0), Align2::LEFT_TOP, tx(if en { "Frame time" } else { "Czas klatki" }), FontId::proportional(12.0), MUTED);
    // the clock of Windows events: units of 100 ns since 1601
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) + 11_644_473_600.0 - LAG;
    let plot = Rect::from_min_max(rect.min + vec2(0.0, 30.0), rect.max - vec2(10.0, 8.0));
    let mut pts: Vec<(f32, f32)> = vec![];
    {
        let all = agent::frames();
        let Some(s) = all.get(&pid) else { return };
        let mut last: Option<i64> = None;
        for t in s.times.iter().rev() {
            let at = *t as f64 / 1e7;
            if let Some(l) = last { let x = plot.right() - ((now - at) / SECONDS) as f32 * plot.width(); pts.push((x, (l - t) as f32 / 10_000.0)); }
            last = Some(*t);
            if now - at > SECONDS { break; }
        }
    }
    pts.reverse();
    // two pixels per point keep the slowest frame of each group, so a stutter never disappears
    let mut line: Vec<Pos2> = vec![];
    let worst = pts.iter().fold(0.0f32, |a, b| a.max(b.1)).clamp(8.0, 100.0);
    let top = smooth(ui.ctx(), Id::new("frame_top"), worst * 1.2, 5.0);
    for (x, ms) in pts.into_iter().filter(|q| q.0 <= plot.right()) {
        let y = plot.bottom() - plot.height() * (ms / top).clamp(0.0, 1.0);
        match line.last_mut() { Some(l) if x - l.x < 2.0 => l.y = l.y.min(y), _ => line.push(pos2(x, y)) }
    }
    p.text(pos2(rect.right() - 14.0, rect.top() + 10.0), Align2::RIGHT_TOP, format!("{} {worst:.1} ms", tx(if en { "max." } else { "maks." })), FontId::proportional(12.0), MUTED);
    if line.len() > 1 { paint_area(&p, plot, plot.left(), line, TEAL, None); }
    ui.ctx().request_repaint();
}

/// Draws the crosshair pixel by pixel, `scale` screen points for each of its pixels.
fn paint_crosshair(p: &Painter, c: Pos2, x: &cs2::Crosshair, scale: f32) {
    let color = Color32::from_rgba_unmultiplied(x.rgb[0], x.rgb[1], x.rgb[2], x.alpha);
    let (t, l, g) = (x.thickness as f32 * scale, x.length as f32 * scale, x.gap as f32 * scale);
    let mut bars = vec![];
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let mid = c + vec2(dx, dy) * (g + l / 2.0);
        bars.push(Rect::from_center_size(mid, if dx != 0.0 { vec2(l, t) } else { vec2(t, l) }));
    }
    if x.dot { bars.push(Rect::from_center_size(c, vec2(t, t))); }
    if x.outline != 0 { for b in &bars { p.rect_filled(b.expand(scale / 2.0), 0.0, Color32::from_black_alpha(x.outline_alpha)); } }
    for b in bars { p.rect_filled(b, 0.0, color); }
}
fn player_card(ui: &mut Ui, size: egui::Vec2, pl: &cs2::Player, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &pl.name));
    let hov = smooth(ui.ctx(), resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 16.0);
    let sel = smooth(ui.ctx(), resp.id.with("s"), if selected { 1.0 } else { 0.0 }, 14.0);
    let p = ui.painter();
    p.rect_filled(rect, cr(16.0), Color32::from_black_alpha((80.0 - 25.0 * hov) as u8));
    p.rect_filled(rect, cr(16.0), alpha(accent(), 0.38 * sel));
    p.rect_stroke(rect, cr(16.0), Stroke::new(1.0_f32, white(0.03 + 0.04 * hov)), StrokeKind::Inside);
    p.rect_stroke(rect, cr(16.0), Stroke::new(1.5_f32, alpha(accent(), 0.95 * sel)), StrokeKind::Inside);
    let box_ = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(38.0, 38.0));
    p.rect_filled(box_, cr(10.0), Color32::from_rgb(92, 104, 112));
    paint_crosshair(p, box_.center(), &pl.crosshair, 1.5);
    p.text(rect.left_bottom() + vec2(12.0, -28.0), Align2::LEFT_BOTTOM, &pl.name, FontId::new(14.5, bf()), TEXT);
    p.text(rect.left_bottom() + vec2(12.0, -11.0), Align2::LEFT_BOTTOM, &pl.team, FontId::proportional(12.0), MUTED);
    focus_ring(ui, &resp, rect, 16.0);
    resp.clicked()
}
