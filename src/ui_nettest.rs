//! Screen for the connection tests: speed, and the 60-second ping run with its chart.
use super::*;
use crate::gameping::{self, Basis, Game, GameResult, Method, Progress, Rating, RegionResult};
use crate::nettest::{self, Cancel, Phase, Probe, Record, Speed, SpeedResult, Stability, StabilityResult, Verdict, SERVERS};
use std::{collections::HashMap, net::Ipv4Addr, sync::Mutex};

/// A running or finished test and the token that stops it.
struct Run<T> { data: Arc<Mutex<T>>, cancel: Cancel, recorded: bool, label: String }
impl<T: Clone> Run<T> {
    fn get(&self) -> T { self.data.lock().unwrap_or_else(|e| e.into_inner()).clone() }
}

#[derive(Default)]
pub struct NetUi {
    server: usize,
    /// `None` until the connection is known; a phone's shared internet starts in the data-saving mode.
    saving: Option<bool>,
    speed: Option<Run<Speed>>,
    target: usize,
    host: String,
    host_error: String,
    resolving: Option<Receiver<Option<Ipv4Addr>>>,
    stability: Option<Run<Stability>>,
    history: Option<Vec<Record>>,
    /// Bring the 60-second chart into view (set when another tab starts it).
    show_chart: bool,
    games: Option<(Vec<Game>, Option<String>)>,
    /// The user's own server addresses.
    own: Option<Vec<String>>,
    /// Id of the chosen game; empty means the first one.
    game: String,
    game_run: Option<Run<Progress>>,
    /// Which rows of the run belong to which game (id, name, first row, count).
    plan: Vec<(String, String, usize, usize)>,
    /// Last finished results of each game.
    results: HashMap<String, Vec<gameping::Row>>,
    own_server: String,
    own_error: bool,
}

const TARGETS: [(&str, Ipv4Addr); 2] = [("Cloudflare 1.1.1.1", Ipv4Addr::new(1, 1, 1, 1)), ("Google 8.8.8.8", Ipv4Addr::new(8, 8, 8, 8))];

fn num(v: Option<f32>, digits: usize) -> String { v.map_or("—".into(), |v| format!("{v:.digits$}")) }
/// Speeds keep one decimal only while it means something.
fn mbps(v: Option<f32>) -> String { num(v, if v.is_some_and(|v| v < 100.0) { 1 } else { 0 }) }

/// One figure with its caption.
fn figure(ui: &mut Ui, label: &str, value: &str, unit: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add(egui::Label::new(RichText::new(label).size(12.5).color(MUTED)).truncate());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(heavy(value, 22.0).color(color));
            if !unit.is_empty() && value != "—" { ui.label(RichText::new(unit).size(12.5).color(MUTED)); }
        });
    });
}

fn big_figure(ui: &mut Ui, label: &str, value: Option<f32>, running: bool, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(bold(label, 13.0).color(lerp_color(color, Color32::WHITE, 0.3)));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.label(heavy(mbps(value), 38.0).color(if running { color } else { TEXT }));
            ui.label(bold("Mb/s", 14.0).color(MUTED));
        });
    });
}

/// 60 seconds, left to right: replies as a line, lost probes as red marks, the average and the spike limit dashed.
fn ping_chart(ui: &mut Ui, samples: &[Probe], avg: Option<f32>, running: bool, en: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 190.0), Sense::hover());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, cr(14.0), INSET);
    let plot = Rect::from_min_max(rect.min + vec2(48.0, 14.0), rect.max - vec2(16.0, 24.0));
    let top = samples.iter().filter_map(|s| if let Probe::Reply(v) = s { Some(*v) } else { None }).fold(40.0f32, f32::max) * 1.15;
    let step = [10.0, 20.0, 50.0, 100.0, 200.0, 500.0].into_iter().find(|s| top / s <= 5.0).unwrap_or(1000.0);
    let scale = smooth(ui.ctx(), Id::new("ping_scale"), (top / step).ceil() * step, 8.0);
    let x = |i: f32| plot.left() + plot.width() * i / (nettest::PROBES - 1) as f32;
    let y = |v: f32| plot.bottom() - plot.height() * (v / scale).clamp(0.0, 1.0);
    let font = FontId::proportional(11.0);
    let mut v = 0.0;
    while v <= scale + 0.5 {
        p.line_segment([pos2(plot.left(), y(v)), pos2(plot.right(), y(v))], Stroke::new(1.0_f32, white(0.04)));
        p.text(pos2(plot.left() - 8.0, y(v)), Align2::RIGHT_CENTER, format!("{v:.0}"), font.clone(), MUTED);
        v += step;
    }
    for s in (0..=60).step_by(10) { p.text(pos2(x(s as f32 * 2.0).min(plot.right()), plot.bottom() + 12.0), Align2::CENTER_CENTER, format!("{s} s"), font.clone(), MUTED); }
    if samples.is_empty() {
        p.text(plot.center(), Align2::CENTER_CENTER, tx(if en { "Start the test to see the chart" } else { "Uruchom test, aby zobaczyć wykres" }), FontId::proportional(14.0), MUTED);
        return;
    }
    for (i, s) in samples.iter().enumerate() {
        if *s == Probe::Lost {
            p.line_segment([pos2(x(i as f32), plot.top()), pos2(x(i as f32), plot.bottom())], Stroke::new(2.0_f32, alpha(RED, 0.55)));
            p.circle_filled(pos2(x(i as f32), plot.bottom()), 3.5, RED);
        }
    }
    let dashed = |v: f32, c: Color32| p.extend(Shape::dashed_line(&[pos2(plot.left(), y(v)), pos2(plot.right(), y(v))], Stroke::new(1.2_f32, c), 6.0, 5.0));
    if scale > nettest::SPIKE_MS { dashed(nettest::SPIKE_MS, alpha(ORANGE, 0.8)); }
    if let Some(a) = avg { dashed(a, alpha(Color32::WHITE, 0.45)); }
    // a lost or pending probe breaks the line: nothing is drawn where nothing was measured
    let mut last = None;
    for run in samples.iter().enumerate().collect::<Vec<_>>().split(|(_, s)| !matches!(s, Probe::Reply(_))) {
        let pts: Vec<Pos2> = run.iter().filter_map(|(i, s)| if let Probe::Reply(v) = s { Some(pos2(x(*i as f32), y(*v))) } else { None }).collect();
        let Some(end) = pts.last().copied() else { continue };
        last = Some(end);
        if pts.len() == 1 { p.circle_filled(end, 2.2, TEAL); continue; }
        let mut mesh = egui::Mesh::default();
        for w in pts.windows(2) {
            let b = mesh.vertices.len() as u32;
            mesh.colored_vertex(w[0], alpha(TEAL, 0.28));
            mesh.colored_vertex(w[1], alpha(TEAL, 0.28));
            mesh.colored_vertex(pos2(w[1].x, plot.bottom()), Color32::TRANSPARENT);
            mesh.colored_vertex(pos2(w[0].x, plot.bottom()), Color32::TRANSPARENT);
            mesh.add_triangle(b, b + 1, b + 2);
            mesh.add_triangle(b, b + 2, b + 3);
        }
        p.add(Shape::mesh(mesh));
        p.add(Shape::line(pts, Stroke::new(2.2_f32, TEAL)));
    }
    if let Some(l) = last.filter(|_| running) {
        let pulse = (ui.input(|i| i.time) as f32 * 1.6).fract();
        p.circle_filled(l, 3.5 + 6.0 * pulse, alpha(TEAL, 0.3 * (1.0 - pulse)));
        p.circle_filled(l, 3.5, TEAL);
    }
}

fn error_text(e: &str, en: bool) -> String {
    match e {
        "cancelled" => if en { "Test stopped." } else { "Test zatrzymany." }.into(),
        "connect" => if en { "No connection to the test server. Check the internet connection or pick another server." } else { "Brak połączenia z serwerem testowym. Sprawdź internet albo wybierz inny serwer." }.into(),
        e if e.contains("429") => if en { "The server is limiting tests right now. Pick another one or wait a few minutes." } else { "Serwer chwilowo ogranicza liczbę testów. Wybierz inny albo odczekaj kilka minut." }.into(),
        _ => if en { "The test was interrupted. Try again or pick another server." } else { "Test został przerwany. Spróbuj ponownie albo wybierz inny serwer." }.into(),
    }
}

/// Neutral symbols: the games' logos are trademarks.
fn game_icon(id: &str) -> (&'static str, Color32) {
    match id { "faceit" => ("🎯", ORANGE), "cs2" => ("💣", YELLOW), "fortnite" => ("🔨", PURPLE), "valorant" => ("◆", RED), "lol" => ("⚔", TEAL), gameping::CUSTOM => ("➕", GRAY), _ => ("🎮", BLUE) }
}
fn ping_color(ms: f32) -> Color32 { if ms < 30.0 { GREEN } else if ms <= 55.0 { YELLOW } else { RED } }

/// A card that picks a game: symbol, name and the best ping so far.
fn game_card(ui: &mut Ui, size: egui::Vec2, game: &Game, en: bool, best: Option<f32>, selected: bool, running: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, game.title(en)));
    let hov = smooth(ui.ctx(), resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 16.0);
    let sel = smooth(ui.ctx(), resp.id.with("s"), if selected { 1.0 } else { 0.0 }, 14.0);
    let (icon, color) = game_icon(&game.game_id);
    let p = ui.painter();
    p.rect_filled(rect, cr(16.0), Color32::from_black_alpha((80.0 - 25.0 * hov) as u8));
    p.rect_filled(rect, cr(16.0), alpha(accent(), 0.38 * sel));
    p.rect_stroke(rect, cr(16.0), Stroke::new(1.0_f32, white(0.03 + 0.04 * hov)), StrokeKind::Inside);
    p.rect_stroke(rect, cr(16.0), Stroke::new(1.5_f32, alpha(accent(), 0.95 * sel)), StrokeKind::Inside);
    paint_squircle(p, Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(28.0, 28.0)), icon, color);
    let name = ui.painter().layout(tx(game.title(en)), FontId::new(13.5, bf()), TEXT, size.x - 20.0);
    p.with_clip_rect(rect.intersect(ui.clip_rect())).galley(pos2(rect.left() + 12.0, rect.bottom() - 12.0 - name.size().y), name, TEXT);
    let right = pos2(rect.right() - 12.0, rect.top() + 26.0);
    match best {
        Some(ms) => { p.text(right, Align2::RIGHT_CENTER, format!("{ms:.0} ms"), FontId::new(14.0, bf()), ping_color(ms.round())); }
        None => { p.text(right, Align2::RIGHT_CENTER, if running { "…" } else { "" }, FontId::proportional(14.0), MUTED); }
    }
    focus_ring(ui, &resp, rect, 16.0);
    resp.clicked()
}

fn verdict_color(v: Verdict) -> Color32 { match v { Verdict::Stable => GREEN, Verdict::HighPing | Verdict::Unsteady => ORANGE, Verdict::Loss => RED, Verdict::NoReply | Verdict::TooShort => GRAY } }

impl App {
    /// Stores finished tests. Called every frame, so a result is kept even if another page is open.
    pub(super) fn poll_nettests(&mut self, ctx: &egui::Context) {
        let n = &self.net;
        let waiting = n.speed.as_ref().is_some_and(|r| !r.recorded) || n.stability.as_ref().is_some_and(|r| !r.recorded) || n.game_run.as_ref().is_some_and(|r| !r.recorded);
        if !waiting { return; }
        // a result is saved with its adapter and DNS, so it waits until those are known
        self.poll_dns(ctx);
        if self.dns_loading() { return; }
        let mut new = vec![];
        if let Some(r) = self.net.speed.as_mut().filter(|r| !r.recorded) {
            let s = r.get();
            if s.phase == Phase::Finished {
                r.recorded = true;
                if s.down_mbps.is_some() { new.push((None, None, Some(SpeedResult { server: r.label.clone(), saving_mode: self.net.saving == Some(true), down_mbps: s.down_mbps, up_mbps: s.up_mbps, idle_ms: s.idle_ms, down_ms: s.down_ms, up_ms: s.up_ms }))); }
            }
        }
        if let Some(r) = self.net.stability.as_mut().filter(|r| !r.recorded) {
            let s = r.get();
            if s.done {
                r.recorded = true;
                let stats = nettest::stats(&s.samples);
                if stats.sent > 0 {
                    let router = nettest::stats(&s.router);
                    let samples = s.samples.iter().filter(|p| **p != Probe::Waiting).map(|p| if let Probe::Reply(v) = p { Some(*v) } else { None }).collect();
                    new.push((None, Some(StabilityResult { target: r.label.clone(), interval_ms: nettest::INTERVAL.as_millis() as u32, stats, router: (router.received > 0).then_some(router), samples }), None));
                }
            }
        }
        let en = self.lang_en;
        if let Some(r) = self.net.game_run.as_mut().filter(|r| !r.recorded) {
            let p = r.get();
            if p.done {
                r.recorded = true;
                // a cancelled run is incomplete and would look like bad places
                if !r.cancel.is_cancelled() {
                    // reversed, so the first game ends up on top of the history
                    for (id, game, first, count) in self.net.plan.iter().rev() {
                        let rows = p.rows[*first..first + count].to_vec();
                        let all: Vec<RegionResult> = rows.iter().map(|x| gameping::result(x, en)).collect();
                        self.net.results.insert(id.clone(), rows);
                        if all.iter().any(|x| x.median_ms.is_some()) { new.push((Some(GameResult { game_id: id.clone(), game: game.clone(), regions: gameping::order(&all).into_iter().map(|i| all[i].clone()).collect() }), None, None)); }
                    }
                }
            }
        }
        if new.is_empty() { return; }
        let link = self.current_link();
        let path = nettest::history_path();
        let list = self.net.history.get_or_insert_with(|| nettest::load_history(&path));
        for (game, stability, speed) in new { list.insert(0, Record { at: crate::tweaks::state::now(), adapter: link.name.clone(), dns: link.dns.clone(), stability, speed, game, ..Default::default() }); }
        if let Err(e) = nettest::save_history(&path, list) { self.notify(Level::Err, self.tr("Historia", "History"), &e); }
    }

    /// Test hook: starts the ping run, and a data-saving speed test when asked.
    pub(super) fn start_test_run(&mut self, speed: bool) {
        self.begin_stability(TARGETS[0].0.into(), TARGETS[0].1);
        if speed { self.net.saving = Some(true); self.begin_speed(); }
    }

    fn begin_speed(&mut self) {
        let cancel = Cancel::default();
        let server = &SERVERS[self.net.server];
        self.net.speed = Some(Run { data: nettest::start_speed(server, self.net.saving == Some(true), cancel.clone()), cancel, recorded: false, label: server.name(self.lang_en).into() });
    }
    fn begin_stability(&mut self, label: String, target: Ipv4Addr) {
        let cancel = Cancel::default();
        let router = self.current_link().router;
        self.net.stability = Some(Run { data: nettest::start_stability(target, router, cancel.clone()), cancel, recorded: false, label });
    }

    pub(super) fn page_nettest(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Network, if en { "Connection test" } else { "Test łącza" }, if en { "Speed, ping and packet loss on your current connection." } else { "Prędkość, ping i straty pakietów na Twoim obecnym łączu." });
        self.poll_dns(ui.ctx());
        let link = self.current_link();
        if self.net.saving.is_none() && !link.name.is_empty() { self.net.saving = Some(link.phone); }
        self.net.history.get_or_insert_with(|| nettest::load_history(&nettest::history_path()));
        self.speed_card(ui, en, link.phone);
        ui.add_space(14.0);
        self.stability_card(ui, en, link.router);
        self.test_history(ui, en);
    }

    fn speed_card(&mut self, ui: &mut Ui, en: bool, phone: bool) {
        let state = self.net.speed.as_ref().map(|r| r.get());
        let running = state.as_ref().is_some_and(|s| s.phase != Phase::Finished);
        let pinging = self.net.stability.as_ref().is_some_and(|r| !r.get().done);
        let s = state.clone().unwrap_or_default();
        let (mut start, mut stop) = (false, false);
        section(ui, if en { "Speed" } else { "Prędkość" });
        glass(ui, Id::new("net_speed"), 20.0, Margin::same(18), false, None, |ui| {
            ui.columns(4, |c| {
                let down = running && s.phase == Phase::Download;
                let up = running && s.phase == Phase::Upload;
                big_figure(&mut c[0], if en { "Download" } else { "Pobieranie" }, s.down_mbps.or(down.then_some(s.live_mbps)), down, TEAL);
                big_figure(&mut c[1], if en { "Upload" } else { "Wysyłanie" }, s.up_mbps.or(up.then_some(s.live_mbps)), up, PURPLE);
                c[2].add_space(4.0);
                figure(&mut c[2], if en { "Idle ping" } else { "Ping bez obciążenia" }, &num(s.idle_ms, 0), "ms", TEXT);
                c[3].add_space(4.0);
                let rise = nettest::bufferbloat(s.idle_ms, s.down_ms, s.up_ms);
                figure(&mut c[3], if en { "Rise under load" } else { "Wzrost pod obciążeniem" }, &rise.map_or("—".into(), |r| format!("+{r:.0}")), "ms", match rise { Some(r) if r >= 100.0 => RED, Some(r) if r >= 30.0 => ORANGE, Some(_) => GREEN, None => TEXT });
            });
            if !running && s.error.is_none() && s.down_mbps.is_some() {
                ui.add_space(6.0);
                ui.label(RichText::new(if en { "Counted like the common speed tests: without the slowest 30% and the fastest 10% of half-second readings, so a short stall of Wi-Fi or a phone doesn't sink the result." } else { "Liczone jak w popularnych testach: bez najwolniejszych 30% i najszybszych 10% półsekundowych odczytów, żeby chwilowy przestój Wi-Fi czy telefonu nie zaniżał wyniku." }).color(MUTED).size(12.0));
            }
            ui.add_space(12.0);
            if running {
                let name = match (s.phase, en) { (Phase::Latency, false) => "Mierzenie pingu", (Phase::Latency, true) => "Measuring ping", (Phase::Download, false) => "Pobieranie", (Phase::Download, true) => "Downloading", (_, false) => "Wysyłanie", (_, true) => "Uploading" };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).color(TEXT).size(13.5));
                    ui.label(RichText::new(format!("{:.0} MB", s.bytes as f32 / 1e6)).color(MUTED).size(12.5));
                });
                ui.add_space(4.0);
                progress_bar(ui, Id::new(("speed_bar", s.phase as u8)), s.frac, 8.0, true);
                ui.add_space(10.0);
            } else if let Some(e) = &s.error {
                callout(ui, if e == "cancelled" { GRAY } else { RED }, if e == "cancelled" { "■" } else { "✖" }, &error_text(e, en));
                ui.add_space(10.0);
            } else if let Some(r) = nettest::bufferbloat(s.idle_ms, s.down_ms, s.up_ms) {
                let (c, t) = if r >= 100.0 { (RED, if en { "The ping rises a lot while the line is busy. A download during a game can cause lag." } else { "Ping mocno rośnie przy obciążonym łączu. Pobieranie w trakcie gry może powodować lagi." }) }
                    else if r >= 30.0 { (ORANGE, if en { "The ping rises noticeably while the line is busy." } else { "Ping wyraźnie rośnie przy obciążonym łączu." }) }
                    else { (GREEN, if en { "The ping stays low even when the line is busy." } else { "Ping pozostaje niski nawet przy obciążonym łączu." }) };
                callout(ui, c, "●", t);
                ui.add_space(10.0);
            }
            ui.add_enabled_ui(!running, |ui| ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (i, v) in SERVERS.iter().enumerate() { if chip(ui, v.name(en), self.net.server == i) && !running { self.net.server = i; } }
            }));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if running { if button(ui, if en { "Stop" } else { "Zatrzymaj" }, Btn::Danger, true).clicked() { stop = true; } }
                else if button(ui, if en { "Start speed test" } else { "Rozpocznij test prędkości" }, Btn::Primary, !pinging).clicked() { start = true; }
                ui.add_space(10.0);
                let mut saving = self.net.saving == Some(true);
                if toggle(ui, &mut saving, !running).clicked() { self.net.saving = Some(saving); }
                ui.label(RichText::new(if en { "Save data" } else { "Oszczędzaj dane" }).color(TEXT).size(13.5));
                ui.add(egui::Label::new(RichText::new(match (saving, phone, en) {
                    (true, _, false) => "Zużyje do ok. 50 MB. Na szybkim łączu wynik jest mniej dokładny.", (true, _, true) => "Uses up to about 50 MB. Less accurate on a fast line.",
                    (false, true, false) => "Internet z telefonu: test może zużyć setki MB z pakietu.", (false, true, true) => "Phone internet: the test can use hundreds of MB of your plan.",
                    (false, false, false) => "Test trwa ok. 20 s. Na szybkim łączu może zużyć ponad 1 GB.", (false, false, true) => "Takes about 20 s. Can use over 1 GB on a fast line.",
                }).color(if phone && !saving { ORANGE } else { MUTED }).size(12.5)).truncate());
            });
        });
        if start { self.begin_speed(); }
        if stop { if let Some(r) = &self.net.speed { r.cancel.cancel(); } }
    }

    fn stability_card(&mut self, ui: &mut Ui, en: bool, router: Option<Ipv4Addr>) {
        if let Some(r) = self.net.resolving.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.net.resolving = None;
            match r { Some(a) => { let h = self.net.host.trim().to_string(); self.begin_stability(if h == a.to_string() { h } else { format!("{h} ({a})") }, a); } None => self.net.host_error = if en { "Can't find this address." } else { "Nie można znaleźć tego adresu." }.into() }
        }
        let data = self.net.stability.as_ref().map(|r| (r.get(), r.label.clone()));
        let running = data.as_ref().is_some_and(|d| !d.0.done);
        let speeding = self.net.speed.as_ref().is_some_and(|r| r.get().phase != Phase::Finished);
        let (s, label) = data.unwrap_or_default();
        let st = nettest::stats(&s.samples);
        let (mut start, mut stop) = (false, false);
        let options: Vec<(String, Option<Ipv4Addr>)> = TARGETS.iter().map(|t| (t.0.to_string(), Some(t.1))).chain(router.map(|r| ("Router".to_string(), Some(r)))).chain([((if en { "Own address" } else { "Własny adres" }).to_string(), None)]).collect();
        self.net.target = self.net.target.min(options.len() - 1);
        if std::mem::take(&mut self.net.show_chart) { ui.scroll_to_cursor(Some(Align::Min)); }
        section(ui, if en { "60-second stability" } else { "Stabilność przez 60 s" });
        glass(ui, Id::new("net_stab"), 20.0, Margin::same(18), false, None, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (i, (n, _)) in options.iter().enumerate() { if chip(ui, n, self.net.target == i) && !running { self.net.target = i; self.net.host_error.clear(); } }
                ui.add_space(8.0);
                if running { if button(ui, if en { "Stop" } else { "Zatrzymaj" }, Btn::Danger, true).clicked() { stop = true; } }
                else if button(ui, if en { "Start 60 s test" } else { "Rozpocznij test 60 s" }, Btn::Primary, !speeding && self.net.resolving.is_none()).clicked() { start = true; }
                if running { ui.label(RichText::new(format!("{} s / 60 s", s.samples.len() / 2)).color(MUTED)); }
            });
            if options[self.net.target].1.is_none() {
                ui.add_space(6.0);
                tweaks_ui::search_box(ui, &mut self.net.host, if en { "Address or name, e.g. example.com" } else { "Adres lub nazwa, np. example.com" });
                if !self.net.host_error.is_empty() { ui.label(RichText::new(&self.net.host_error).color(RED)); }
            }
            ui.add_space(10.0);
            ping_chart(ui, &s.samples, st.avg_ms, running, en);
            ui.add_space(12.0);
            ui.columns(4, |c| {
                figure(&mut c[0], if en { "Ping now" } else { "Ping teraz" }, &num(st.current_ms.filter(|_| st.lost_in_row == 0), 0), "ms", TEAL);
                figure(&mut c[1], if en { "Average" } else { "Średni" }, &num(st.avg_ms, 0), "ms", TEXT);
                figure(&mut c[2], if en { "Lowest / highest" } else { "Najniższy / najwyższy" }, &if st.received > 0 { format!("{} / {}", num(st.min_ms, 0), num(st.max_ms, 0)) } else { "—".into() }, "ms", TEXT);
                figure(&mut c[3], if en { "Jitter" } else { "Wahania (jitter)" }, &num(st.jitter_ms, 1), "ms", if st.jitter_ms.is_some_and(|j| j >= 15.0) { ORANGE } else { TEXT });
            });
            ui.add_space(8.0);
            ui.columns(4, |c| {
                let none = st.sent == 0;
                let show = |v: String| if none { "—".to_string() } else { v };
                figure(&mut c[0], if en { "Packet loss" } else { "Straty pakietów" }, &show(format!("{:.1}", st.loss_percent)), "%", if st.loss_percent >= 1.0 { RED } else { TEXT });
                figure(&mut c[1], if en { "Lost / sent" } else { "Zgubione / wysłane" }, &show(format!("{} / {}", st.sent - st.received, st.sent)), "", TEXT);
                figure(&mut c[2], if en { "Timeouts in a row (now / most)" } else { "Timeouty z rzędu (teraz / najwięcej)" }, &show(format!("{} / {}", st.lost_in_row, st.longest_lost_run)), "", if st.lost_in_row >= 2 { RED } else { TEXT });
                figure(&mut c[3], if en { "Spikes over 100 ms" } else { "Skoki powyżej 100 ms" }, &show(st.spikes.to_string()), "", if st.spikes > 0 { ORANGE } else { TEXT });
            });
            if s.done && st.sent > 0 {
                let v = nettest::verdict(&st);
                let r = nettest::stats(&s.router);
                ui.add_space(12.0);
                callout(ui, verdict_color(v), "●", &format!("{}. {}", v.title(en), v.advice(Some(&r), en)));
            }
            ui.add_space(10.0);
            let method = if en { "Two pings per second, each waits up to 1 s for a reply. Some servers and routers skip pings on purpose, so a missing reply doesn't always mean lost game traffic." } else { "Dwa pingi na sekundę, każdy czeka na odpowiedź do 1 s. Niektóre serwery i routery celowo pomijają ping, więc brak odpowiedzi nie zawsze oznacza utratę danych gry." };
            ui.add(egui::Label::new(RichText::new(if label.is_empty() { method.to_string() } else { format!("{}: {label}. {method}", if en { "Target" } else { "Cel" }) }).size(12.5).color(MUTED)).wrap());
        });
        if running { ui.ctx().request_repaint(); }
        if stop { if let Some(r) = &self.net.stability { r.cancel.cancel(); } }
        if start {
            self.net.host_error.clear();
            match options[self.net.target].clone() {
                (n, Some(a)) => self.begin_stability(if n.contains('.') { n } else { format!("{n} {a}") }, a),
                (_, None) => {
                    let (tx, rx) = mpsc::channel();
                    let (host, ctx) = (self.net.host.clone(), ui.ctx().clone());
                    thread::spawn(move || { let _ = tx.send(nettest::resolve(&host)); ctx.request_repaint(); });
                    self.net.resolving = Some(rx);
                }
            }
        }
    }

    fn test_history(&mut self, ui: &mut Ui, en: bool) {
        let list = self.net.history.clone().unwrap_or_default();
        if list.is_empty() { return; }
        ui.add_space(10.0);
        section(ui, if en { "Recent tests" } else { "Ostatnie testy" });
        let (mut copy, mut json, mut csv, mut clear) = (None, None, None, false);
        group(ui, Id::new("net_hist"), |ui| {
            let shown = list.len().min(15);
            for (i, r) in list.iter().take(15).enumerate() {
                let (icon, color, title) = match (&r.stability, &r.speed) {
                    _ if r.game.as_ref().is_some_and(|g| !g.regions.is_empty()) => { let g = r.game.as_ref().expect("checked"); let (icon, color) = game_icon(&g.game_id); (icon, color, format!("{}: {} {} ms", g.game, g.regions[0].name, num(g.regions[0].median_ms, 0))) }
                    (Some(s), _) => { let v = nettest::verdict(&s.stats); ("📈", verdict_color(v), format!("{}: {} ms, jitter {} ms, {} {:.1}%", v.title(en), num(s.stats.avg_ms, 0), num(s.stats.jitter_ms, 1), if en { "loss" } else { "straty" }, s.stats.loss_percent)) }
                    (_, Some(s)) => ("⚡", TEAL, format!("↓ {}  ↑ {} Mb/s, ping {} ms", mbps(s.down_mbps), mbps(s.up_mbps), num(s.idle_ms, 0))),
                    _ => continue,
                };
                let what = r.stability.as_ref().map(|s| s.target.clone()).or(r.speed.as_ref().map(|s| s.server.clone())).unwrap_or_else(|| format!("{} {}", r.game.as_ref().map_or(0, |g| g.regions.len()), if en { "places" } else { "miejsc" }));
                row(ui, RowSpec { icon, color, title: &title, subtitle: &format!("{} · {what} · {} · DNS: {}", tweaks_ui::local_time(&r.at), r.adapter, r.dns), sep: i + 1 < shown, clickable: false }, |ui| {
                    if pill_button(ui, "CSV").clicked() { csv = Some(i); }
                    if pill_button(ui, "JSON").clicked() { json = Some(i); }
                    if pill_button(ui, if en { "Copy" } else { "Kopiuj" }).clicked() { copy = Some(i); }
                });
            }
        });
        ui.add_space(8.0);
        if button(ui, if en { "Clear history" } else { "Wyczyść historię" }, Btn::Ghost, true).clicked() { clear = true; }
        if let Some(i) = copy { ui.ctx().copy_text(nettest::summary(&list[i], en)); self.toast(Level::Ok, self.tr("Skopiowano", "Copied"), self.tr("Wynik testu jest w schowku.", "The result is on the clipboard.")); }
        if let Some((i, ext)) = json.map(|i| (i, "json")).or(csv.map(|i| (i, "csv"))) {
            let r = &list[i];
            let text = if ext == "json" { serde_json::to_string_pretty(r).unwrap_or_default() } else { nettest::csv(r) };
            let dir = crate::install::app_data_dir().join("exports");
            let path = dir.join(format!("nexus-lacze-{}.{ext}", r.at.replace([':', '-'], "")));
            match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, text)) {
                Ok(()) => { let _ = hidden_command("explorer.exe").arg("/select,").arg(&path).spawn(); }
                Err(e) => self.notify(Level::Err, self.tr("Eksport", "Export"), &e.to_string()),
            }
        }
        if clear {
            self.net.history = Some(vec![]);
            if let Err(e) = nettest::save_history(&nettest::history_path(), &mut vec![]) { self.notify(Level::Err, self.tr("Historia", "History"), &e); }
        }
    }

    /// Every profile, with the user's own addresses last, and what is wrong with the user's list if anything.
    fn all_games(&mut self) -> (Vec<Game>, Option<String>) {
        let (mut list, problem) = self.net.games.get_or_insert_with(|| gameping::load(&gameping::user_file())).clone();
        list.push(gameping::own_game(self.net.own.get_or_insert_with(|| gameping::load_own(&gameping::own_file()))));
        (list, problem)
    }

    fn begin_games(&mut self, games: &[Game]) {
        let (mut regions, mut plan) = (vec![], vec![]);
        for g in games.iter().filter(|g| !g.regions.is_empty()) {
            plan.push((g.game_id.clone(), g.title(self.lang_en).to_string(), regions.len(), g.regions.len()));
            regions.extend(g.regions.iter().cloned());
        }
        if regions.is_empty() { return; }
        let cancel = Cancel::default();
        self.net.plan = plan;
        self.net.game_run = Some(Run { data: gameping::start(regions, cancel.clone()), cancel, recorded: false, label: String::new() });
    }

    pub(super) fn page_games_ping(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::GamePing, "Game Ping Test", if en { "Check your ping to the places where your games have servers." } else { "Sprawdź ping do miejsc, w których stoją serwery Twoich gier." });
        self.poll_dns(ui.ctx());
        self.net.history.get_or_insert_with(|| nettest::load_history(&nettest::history_path()));
        let (games, problem) = self.all_games();
        let game = games.iter().find(|g| g.game_id == self.net.game).unwrap_or(&games[0]).clone();
        let own = game.game_id == gameping::CUSTOM;

        // rows of the current run where it covers a game, else the last finished ones
        let run = self.net.game_run.as_ref().map(|r| r.get());
        let running = run.as_ref().is_some_and(|p| !p.done);
        let stopped = !running && self.net.game_run.as_ref().is_some_and(|r| r.cancel.is_cancelled());
        // a finished run counts until its results are stored
        let current = running || self.net.game_run.as_ref().is_some_and(|r| !r.recorded && !r.cancel.is_cancelled());
        let rows_of = |g: &Game| -> (Vec<gameping::Row>, bool) {
            if let (true, Some(p), Some((_, _, first, count))) = (current, &run, self.net.plan.iter().find(|x| x.0 == g.game_id)) { return (p.rows[*first..first + count].to_vec(), running); }
            (self.net.results.get(&g.game_id).cloned().unwrap_or_else(|| g.regions.iter().map(|r| gameping::Row { region: Some(r.clone()), ..Default::default() }).collect()), false)
        };
        let cards: Vec<(Option<f32>, bool)> = games.iter().map(|g| {
            let (rows, live) = rows_of(g);
            (rows.iter().filter(|r| r.finished).filter_map(|r| gameping::result(r, en).median_ms).reduce(f32::min), live)
        }).collect();
        let (rows, live) = rows_of(&game);
        let results: Vec<RegionResult> = rows.iter().map(|r| gameping::result(r, en)).collect();
        let busy = self.net.speed.as_ref().is_some_and(|r| r.get().phase != Phase::Finished) || self.net.stability.as_ref().is_some_and(|r| !r.get().done);

        if let Some(e) = problem { callout(ui, ORANGE, "⚠", &format!("{} {e}", if en { "Your server list has a mistake, so the built-in one is used." } else { "Twoja lista serwerów ma błąd, więc działa wbudowana." })); ui.add_space(8.0); }
        // one row of cards, or two when the window is narrow
        let (gap, wide) = (10.0, ui.available_width());
        let columns = if wide >= 120.0 * games.len() as f32 { games.len() } else { games.len().div_ceil(2) };
        let size = vec2(((wide - gap * (columns - 1) as f32) / columns as f32).floor(), 80.0);
        let mut pick = None;
        for (line, chunk) in games.chunks(columns).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (i, g) in chunk.iter().enumerate() {
                    let (best, live) = cards[line * columns + i];
                    if game_card(ui, size, g, en, best, g.game_id == game.game_id, live) { pick = Some(g.game_id.clone()); }
                }
            });
            ui.add_space(4.0);
        }
        ui.add_space(8.0);

        let (mut one, mut all, mut stop, mut add, mut remove, mut edit, mut reload, mut reset, mut chart) = (false, false, false, false, None, false, false, false, None);
        ui.horizontal(|ui| {
            if running {
                if button(ui, if en { "Cancel" } else { "Anuluj" }, Btn::Danger, true).clicked() { stop = true; }
                if let Some(p) = &run { ui.label(RichText::new(format!("{} / {}", p.rows.iter().filter(|r| r.finished).count(), p.rows.len())).color(MUTED)); }
            } else {
                if button(ui, match (own, en) { (true, true) => "Test my servers", (true, false) => "Testuj moje serwery", (_, true) => "Test this game", _ => "Testuj wybraną grę" }, Btn::Primary, !busy && !game.regions.is_empty()).clicked() { one = true; }
                if button(ui, if en { "Test everything" } else { "Przetestuj wszystko" }, Btn::Ghost, !busy).clicked() { all = true; }
                if stopped { ui.label(RichText::new(if en { "Test cancelled." } else { "Test anulowany." }).color(MUTED)); }
            }
        });
        if !running {
            let answered: Vec<&RegionResult> = gameping::order(&results).into_iter().map(|i| &results[i]).filter(|r| r.median_ms.is_some()).collect();
            if let (false, Some(best), Some(worst)) = (own || answered.len() < 2, answered.first(), answered.iter().min_by_key(|r| r.connection_score)) {
                ui.add_space(10.0);
                let same = best.id == worst.id;
                callout(ui, GREEN, "●", &format!("{}: {}, {} ms.{}", if en { "Lowest ping" } else { "Najniższy ping" }, best.name, num(best.median_ms, 0), if same { String::new() } else { format!(" {}: {}.", if en { "Weakest connection" } else { "Najsłabsze połączenie" }, worst.name) }));
            }
        }

        if own {
            section(ui, if en { "Add a server" } else { "Dodaj serwer" });
            glass(ui, Id::new("own_server"), 18.0, Margin::same(16), false, None, |ui| {
                tweaks_ui::search_box(ui, &mut self.net.own_server, if en { "Address from the game's console, e.g. 203.0.113.5:27015" } else { "Adres z konsoli gry, np. 203.0.113.5:27015" });
                if self.net.own_error { ui.label(RichText::new(if en { "This address is not valid or is already on the list." } else { "Ten adres jest nieprawidłowy albo już jest na liście." }).color(RED)); }
                ui.add_space(8.0);
                if button(ui, if en { "Add" } else { "Dodaj" }, Btn::Ghost, !running && game.regions.len() < gameping::MAX_OWN && !self.net.own_server.trim().is_empty()).clicked() { add = true; }
            });
        }
        if !rows.is_empty() {
            section(ui, if own { if en { "Your servers" } else { "Twoje serwery" } } else if en { "Servers" } else { "Serwery" });
            let (icon, color) = game_icon(&game.game_id);
            // rows keep their order while the test runs and sort once it is finished
            let order = if live { (0..rows.len()).collect() } else { gameping::order(&results) };
            group(ui, Id::new("game_regions"), |ui| {
                for (n, i) in order.iter().enumerate() {
                    let (data, r) = (&rows[*i], &results[*i]);
                    let Some(region) = &data.region else { continue };
                    let mut sub = match r.median_ms {
                        Some(_) => format!("min {} / max {} ms · jitter {} ms · {} {:.0}%{}", num(r.min_ms, 0), num(r.max_ms, 0), num(r.jitter_ms, 1), if en { "loss" } else { "straty" }, r.loss_percent, data.used.as_ref().map_or(String::new(), |u| match u.0.method { Method::Icmp => " · ICMP".to_string(), Method::Tcp => format!(" · TCP {}", u.0.port), Method::Http => " · HTTP".to_string() })),
                        None if data.finished => if en { "No answer. This doesn't mean the server is down." } else { "Brak odpowiedzi. To nie znaczy, że serwer nie działa." }.into(),
                        None => region.main.endpoint.clone(),
                    };
                    if !region.games.is_empty() { sub = format!("{}\n{sub}", region.games); }
                    let mut pin = false;
                    let resp = row_h(ui, if region.games.is_empty() { 68.0 } else { 80.0 }, RowSpec { icon, color, title: region.title(en), subtitle: &sub, sep: n + 1 < order.len(), clickable: !running && !busy }, |ui| {
                        if !running {
                            if pill_button(ui, if en { "60 s chart" } else { "Wykres 60 s" }).clicked() { pin = true; }
                            if own && pill_button(ui, if en { "Remove" } else { "Usuń" }).clicked() { remove = Some(region.id.clone()); }
                        }
                        if data.finished { if let Some(s) = r.connection_score {
                            let (t, c) = match gameping::rating(s) { Rating::Excellent => (if en { "Excellent" } else { "Świetne" }, GREEN), Rating::Good => (if en { "Good" } else { "Dobre" }, TEAL), Rating::Fair => (if en { "Fair" } else { "Średnie" }, ORANGE), Rating::Bad => (if en { "Bad" } else { "Złe" }, RED) };
                            row_badge(ui, &format!("{t} {s}"), c);
                        } }
                        if let Some(ms) = r.median_ms.map(f32::round) { ui.label(heavy(format!("{ms:.0} ms"), 18.0).color(ping_color(ms))); }
                        else if live && !data.finished { spinner(ui, 18.0, TEXT); }
                        if region.is_new { row_badge(ui, "NEW", BLUE); }
                    });
                    if (pin || resp.clicked()) && !busy { chart = Some((format!("{}: {}", game.title(en), region.title(en)), data.used.as_ref().filter(|_| r.median_ms.is_some()).map_or_else(|| gameping::ping_to(region), |u| u.1.clone()))); }
                }
            });
            ui.add_space(8.0);
        }
        let basis = match (own, game.basis) {
            (true, _) => "",
            (_, Basis::Publisher) => if en { "Measured to addresses of the game's publisher." } else { "Pomiar do adresów wydawcy gry." },
            _ => if en { "Measured to other servers in the same cities, not to the game's own." } else { "Pomiar do innych serwerów w tych samych miastach, nie do serwerów gry." },
        };
        let rest = if en { "Ping in a match can differ by a few ms. The rating is a NEXUS estimate from 5 tries." } else { "Ping w meczu może różnić się o kilka ms. Ocena to szacunek NEXUS z 5 prób." };
        ui.add(egui::Label::new(RichText::new(format!("{} {basis}{}{rest}", game.note(en), if basis.is_empty() { "" } else { " " })).size(12.5).color(MUTED)).wrap());

        if !own {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if button(ui, if en { "Edit list (JSON)" } else { "Edytuj listę (JSON)" }, Btn::Ghost, !running).clicked() { edit = true; }
                if button(ui, if en { "Reload" } else { "Wczytaj ponownie" }, Btn::Ghost, !running).clicked() { reload = true; }
                if gameping::user_file().exists() && button(ui, if en { "Built-in list" } else { "Wbudowana lista" }, Btn::Ghost, !running).clicked() { reset = true; }
            });
        }
        self.test_history(ui, en);

        if running { ui.ctx().request_repaint(); }
        if let Some(id) = pick { self.net.game = id; self.net.own_error = false; }
        if one { self.begin_games(std::slice::from_ref(&game)); }
        if all { self.begin_games(&games); }
        if stop { if let Some(r) = &self.net.game_run { r.cancel.cancel(); } }
        if add {
            let list = self.net.own.get_or_insert_default();
            match gameping::clean_address(&self.net.own_server).filter(|a| !list.contains(a)) {
                Some(a) => { list.push(a); self.net.own_server.clear(); self.net.own_error = false; self.save_own_servers(); }
                None => self.net.own_error = true,
            }
        }
        if let Some(a) = remove { self.net.own.get_or_insert_default().retain(|x| *x != a); self.save_own_servers(); }
        if edit {
            let path = gameping::user_file();
            match gameping::create_user_file(&path) { Ok(()) => { let _ = hidden_command("notepad.exe").arg(&path).spawn(); } Err(e) => self.notify(Level::Err, "Game Ping Test", &e) }
        }
        if reset {
            // the edited list is kept next to it, not deleted
            let path = gameping::user_file();
            if let Err(e) = std::fs::rename(&path, path.with_extension("old.json")) { self.notify(Level::Err, "Game Ping Test", &e.to_string()); }
        }
        if reload || reset { self.net.games = None; self.net.results.clear(); self.net.game_run = None; }
        if let Some((label, ping)) = chart { self.begin_region_chart(label, ping); }
    }

    fn save_own_servers(&mut self) {
        self.net.results.remove(gameping::CUSTOM);
        let list = self.net.own.clone().unwrap_or_default();
        if let Err(e) = gameping::save_own(&gameping::own_file(), &list) { self.notify(Level::Err, "Game Ping Test", &e); }
    }

    /// The 60-second chart, measured the same way as the region was.
    fn begin_region_chart(&mut self, label: String, ping: nettest::Ping) {
        let cancel = Cancel::default();
        let router = self.current_link().router;
        self.net.stability = Some(Run { data: nettest::start_stability_with(ping, router, cancel.clone()), cancel, recorded: false, label });
        self.tw.net_tab = 1;
        self.tab = Page::Network;
        self.net.show_chart = true;
    }

    /// Test hook: `all`, `chart` (the first CS2 region) or the id of a game to open and test.
    pub(super) fn start_test_games(&mut self, what: &str) {
        let games = self.all_games().0;
        match what {
            "" => {}
            "all" => self.begin_games(&games),
            "chart" => { let g = &games[1]; self.begin_region_chart(format!("{}: {}", g.title(self.lang_en), g.regions[0].title(self.lang_en)), gameping::ping_to(&g.regions[0])); }
            id => { self.net.game = id.into(); if let Some(g) = games.iter().find(|g| g.game_id == id) { self.begin_games(std::slice::from_ref(g)); } }
        }
    }
}
