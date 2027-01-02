//! Screens for reversible tweaks, the history of changes and the DNS Switcher.
use super::*;
use crate::{
    cache::{self, Size},
    games::{self, Watcher},
    dns::{self, Adapter, Bench, WindowsDns},
    tweaks::{
        defs::{self, RegValue, Tweak},
        elevate::{current_sid, Uac},
        engine::{live, Engine, Live},
        state::{self, Action, CustomDns, DnsServers, Game, State},
        system::{os_build, System as _, Windows},
    },
};

#[derive(Default)]
pub(super) struct Link { pub name: String, pub dns: String, pub router: Option<std::net::Ipv4Addr>, /// Internet shared by a phone.
    pub phone: bool }

enum Confirm { Apply(String), Revert(String), RevertAll, Dns { name: String, filter: String, servers: DnsServers }, DnsRevert(String), Cache(Vec<usize>) }

/// before / now / target of one value, shown when a tweak is expanded
struct Detail { place: String, before: Option<String>, now: String, target: String }

#[derive(Default)]
struct DnsUi {
    adapters: Vec<Adapter>,
    selected: usize,
    loading: Option<Receiver<Result<Vec<Adapter>, String>>>,
    loaded: bool,
    error: String,
    start: bool,
    bench: Option<Receiver<Bench>>,
    results: Vec<Bench>,
    form: [String; 5],
    form_error: String,
}

#[derive(Default)]
pub struct TweaksUi {
    fresh: bool,
    build: u32,
    state: State,
    error: String,
    live: Vec<Live>,
    category: usize,
    applied_only: bool,
    search: String,
    open: Option<String>,
    detail: Vec<Detail>,
    confirm: Option<Confirm>,
    history: bool,
    history_search: String,
    history_applied: bool,
    pub(super) net_tab: usize,
    dns: DnsUi,
    watcher: Option<Watcher>,
    picking: Option<Receiver<Option<std::path::PathBuf>>>,
    sizes: Vec<Size>,
    sizing: Option<Receiver<Vec<Size>>>,
    picked: Vec<bool>,
    /// Test hook: what to do with a configuration file in the first frame.
    pub(super) test: u8,
    /// Tweak whose script was asked for.
    script: Option<String>,
}

impl TweaksUi {
    /// Re-reads `state.json` and the live system before the next frame that needs them.
    pub fn refresh(&mut self) { self.fresh = false; self.dns.loaded = false; self.sizes.clear(); }

    fn load(&mut self) {
        if self.fresh { return; }
        self.fresh = true;
        self.build = os_build();
        match state::load(&state::default_path()) { Ok(s) => { self.state = s; self.error.clear(); } Err(e) => self.error = e }
        let sys = Windows::default();
        self.live = defs::all().iter().map(|t| live(&sys, self.build, t, &self.state)).collect();
        self.load_detail();
    }

    fn load_detail(&mut self) {
        self.detail.clear();
        let Some(t) = self.open.as_deref().and_then(defs::find) else { return };
        let sys = Windows::default();
        let now = |at| sys.read(at).map_or_else(|_| "?".into(), |v: RegValue| v.show());
        self.detail = match self.state.tweaks.get(&t.id) {
            Some(e) => e.changes.iter().map(|c| Detail { place: c.at.show(), before: Some(c.before.show()), now: now(&c.at), target: c.after.show() }).collect(),
            None => t.ops(self.build).map(|o| Detail { place: o.at.show(), before: None, now: now(&o.at), target: o.target.show() }).collect(),
        };
    }
}

fn status_badge(ui: &mut Ui, l: &Live, en: bool) {
    let (text, color) = match l {
        Live::AppliedByNexus => (if en { "Active (NEXUS)" } else { "Aktywne (NEXUS)" }, GREEN),
        Live::Drifted => (if en { "Changed outside NEXUS" } else { "Rozbieżne" }, ORANGE),
        Live::External => (if en { "Already active" } else { "Już aktywne" }, BLUE),
        Live::Inactive => (if en { "Inactive" } else { "Nieaktywne" }, GRAY),
        Live::Unsupported => (if en { "Not on this Windows" } else { "Nie na tym Windows" }, GRAY),
        Live::Unknown(_) => (if en { "Can't read" } else { "Brak odczytu" }, RED),
    };
    row_badge(ui, text, color);
}

fn tag_badges(ui: &mut Ui, t: &Tweak, build: u32, en: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        badge(ui, if en { "Reversible" } else { "Odwracalne" }, GREEN);
        if t.needs_admin(build) { badge(ui, "Admin", BLUE); }
        if t.supported_versions == ["win11"] { badge(ui, "Win 11", INDIGO); }
        for tag in &t.tags {
            let (text, color) = match (tag.as_str(), en) {
                ("test", false) => ("Przetestuj", ORANGE), ("test", true) => ("Test it", ORANGE),
                ("restart", false) => ("Wymaga restartu", PURPLE), ("restart", true) => ("Needs restart", PURPLE),
                ("signout", false) => ("Wymaga wylogowania", PURPLE), ("signout", true) => ("Needs sign-out", PURPLE),
                ("power", false) => ("Więcej prądu", YELLOW), _ => ("More power", YELLOW),
            };
            badge(ui, text, color);
        }
    });
}

fn category_look(c: &str) -> Color32 { match c { "ai" => PURPLE, "privacy" => INDIGO, "gaming" => PINK, "comfort" => TEAL, _ => BLUE } }

/// Sets the servers of an adapter, but only ones that answer.
pub(super) fn switch_dns(e: &Engine, a: &Adapter, name: &str, mut servers: DnsServers) -> Result<String, String> {
    let reset = servers == DnsServers::default();
    if !reset && !dns::answers_any(&servers.ipv4) { return Err(format!("{name} nie odpowiada. DNS nie został zmieniony.")); }
    // IPv6 servers that don't answer here would only slow lookups down: leave that part alone
    if !reset && !servers.ipv6.is_empty() && !(a.ipv6 && dns::answers_any(&servers.ipv6)) { servers.ipv6 = e.dns.read_dns(&a.guid)?.ipv6; }
    e.apply_dns(&a.guid, &a.name, name, &servers)
}

fn title_of(id: &str, en: bool) -> String {
    if let Some(p) = id.strip_prefix("gpu:") { return format!("{} {}", if en { "High-performance GPU:" } else { "Wydajna karta graficzna:" }, p.rsplit('\\').next().unwrap_or(p)); }
    if id == games::SESSION { return if en { "Quiet mode during a game" } else { "Cisza podczas gry" }.into(); }
    if let Some(s) = id.strip_prefix("script:") { return crate::scripts::find(s).map_or(s, |s| s.title()).into(); }
    if let Some(c) = id.strip_prefix("cache:") { return format!("{} {}", if en { "Cleaned:" } else { "Wyczyszczono:" }, cache::all().iter().find(|x| x.id == c).map_or(c, |x| x.title(en))); }
    match id.strip_prefix("dns:") { Some(a) => format!("DNS: {a}"), None => defs::find(id).map_or(id, |t| t.title(en)).to_string() }
}

/// `2026-12-20T09:30:00Z` → local `20.12.2026 10:30`.
pub(super) fn local_time(iso: &str) -> String {
    let Some(ts) = state::parse_utc(iso) else { return iso.into() };
    let l = state::iso_utc(ts + TZ_OFFSET_MIN.load(Ordering::Relaxed) as i64 * 60);
    format!("{}.{}.{} {}", &l[8..10], &l[5..7], &l[..4], &l[11..16])
}

pub(super) fn search_box(ui: &mut Ui, text: &mut String, hint: &str) {
    Frame::new().fill(Color32::from_black_alpha(70)).stroke(Stroke::new(1.0_f32, white(0.07))).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.add(egui::TextEdit::singleline(text).frame(false).hint_text(tx(hint)).desired_width(f32::INFINITY));
    });
}

impl App {
    /// Runs a change off the UI thread. Only one runs at a time (`locked`).
    fn run_engine(&mut self, label: String, f: impl FnOnce(&Engine) -> Result<String, String> + Send + 'static) {
        self.spawn_task(label, BgKind::Engine, vec![], move || {
            let sid = current_sid().ok_or("Nie można ustalić konta użytkownika.")?;
            let path = state::default_path();
            f(&Engine { sys: &Windows::default(), dns: &WindowsDns, admin: &Uac, path: &path, build: os_build(), sid })
        });
    }

    /// Quiet check at startup: is everything NEXUS set still in place?
    pub fn verify_tweaks_at_startup(&mut self) {
        let path = state::default_path();
        // quiet mode left over from a crash or a power cut during a game
        if state::load(&path).is_ok_and(|s| s.tweaks.contains_key(games::SESSION)) {
            match with_engine(games::end_session) { Ok(_) => self.log(Level::Ok, self.tr("Przywrócono powiadomienia po przerwanej sesji gry", "Restored notifications after an interrupted game session")), Err(e) => self.notify(Level::Err, "Gaming", &e) }
        }
        if let Ok(s) = state::load(&path) { games::configure(&s); }
        self.tw.watcher = Some(Watcher::start(|f| with_engine(f)));
        let r = Engine { sys: &Windows::default(), dns: &WindowsDns, admin: &Uac, path: &path, build: os_build(), sid: String::new() }.verify();
        let en = self.lang_en;
        match r {
            Ok(v) if v.is_empty() => {}
            Ok(v) => {
                let names: Vec<String> = v.iter().map(|id| title_of(id, en)).collect();
                self.notify(Level::Warn, self.tr("Zmieniono poza NEXUS", "Changed outside NEXUS"), &names.join(", "));
            }
            Err(e) => self.notify(Level::Err, "state.json", &e),
        }
    }

    /// Reports quiet mode starting or ending (the watcher runs on its own thread, also in the tray).
    pub(super) fn poll_games(&mut self) {
        while let Some(e) = self.tw.watcher.as_ref().and_then(|w| w.events.try_recv().ok()) {
            let (r, pl, en) = match e { games::Event::Started(r) => (r, "Gra działa: powiadomienia wyciszone", "Game running: notifications silenced"), games::Event::Ended(r) => (r, "Gra zakończona: powiadomienia przywrócone", "Game closed: notifications restored") };
            match r { Ok(_) => self.log(Level::Ok, self.tr(pl, en)), Err(e) => self.notify(Level::Err, "Gaming", &e) }
            self.tw.fresh = false;
        }
    }

    /// NEXUS is closing: don't leave the notifications off.
    pub(super) fn stop_games(&mut self) {
        if let Some(w) = self.tw.watcher.take() { w.stop(); }
        if state::load(&state::default_path()).is_ok_and(|s| s.tweaks.contains_key(games::SESSION)) { let _ = with_engine(games::end_session); }
    }

    pub(super) fn change_state(&mut self, f: impl FnOnce(&mut State)) -> Result<(), String> {
        let _l = state::lock();
        let path = state::default_path();
        let mut s = state::load(&path)?;
        f(&mut s);
        state::save(&path, &s)?;
        games::configure(&s);
        self.tw.fresh = false;
        Ok(())
    }

    pub(super) fn games_section(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        self.tw.load();
        if let Some(r) = self.tw.picking.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.tw.picking = None;
            if let Some(p) = r {
                let path = p.display().to_string();
                let name = p.file_stem().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
                let r = self.change_state(|s| if !s.games.iter().any(|g| g.path.eq_ignore_ascii_case(&path)) { s.games.push(Game { name, path, plan: None, eco: false }); });
                if let Err(e) = r { self.notify(Level::Err, "state.json", &e); }
                self.tw.load();
            }
        }
        section(ui, if en { "Your games" } else { "Twoje gry" });
        let locked = self.locked() || !self.tw.error.is_empty();
        let mut quiet = self.tw.state.quiet_games;
        let (mut add, mut remove, mut gpu) = (false, None, None);
        let list = self.tw.state.games.clone();
        let (mut open, mut edited) = (None, None);
        let eco_apps = self.tw.state.eco_apps.clone();
        let applied: Vec<bool> = list.iter().map(|g| self.tw.state.tweaks.contains_key(&games::gpu_id(&g.path))).collect();
        let picking = self.tw.picking.is_some();
        group(ui, Id::new("games"), |ui| {
            row(ui, RowSpec { icon: "🔕", color: INDIGO, title: if en { "Silence notifications while playing" } else { "Wycisz powiadomienia podczas gry" }, subtitle: if en { "Works while a game from this list is running and NEXUS is open, also next to the clock. Everything returns when the game closes." } else { "Działa, gdy włączona jest gra z tej listy i NEXUS, także schowany przy zegarze. Po zamknięciu gry wszystko wraca." }, sep: true, clickable: false }, |ui| { toggle(ui, &mut quiet, !locked); });
            for (i, g) in list.iter().enumerate() {
                let mut on = applied[i];
                let shown = self.gm.open.as_deref() == Some(&g.path);
                row(ui, RowSpec { icon: "🎮", color: PINK, title: &g.name, subtitle: &g.path, sep: true, clickable: false }, |ui| {
                    if button(ui, if en { "Remove" } else { "Usuń" }, Btn::Ghost, !locked).clicked() { remove = Some(i); }
                    if button(ui, if shown { if en { "Close" } else { "Zwiń" } } else if en { "Profile" } else { "Profil" }, if shown { Btn::Ghost } else { Btn::Primary }, true).clicked() { open = Some(if shown { None } else { Some(g.path.clone()) }); }
                    if toggle(ui, &mut on, !locked).clicked() { gpu = Some((i, on)); }
                    ui.label(RichText::new(if en { "High-performance GPU" } else { "Wydajna karta" }).size(12.5).color(MUTED));
                });
                if shown {
                    let (game, apps) = Frame::new().inner_margin(Margin { left: 18, right: 14, top: 4, bottom: 8 }).show(ui, |ui| { ui.set_width(ui.available_width()); self.game_profile(ui, g, &eco_apps, locked) }).inner;
                    if game.is_some() || apps.is_some() { edited = Some((i, game, apps)); }
                }
            }
            row(ui, RowSpec { icon: "➕", color: BLUE, title: if en { "Add a game" } else { "Dodaj grę" }, subtitle: if en { "Choose the game's EXE file. The high-performance GPU matters on PCs with two graphics cards." } else { "Wskaż plik EXE gry. Wydajna karta ma znaczenie na komputerach z dwiema kartami graficznymi." }, sep: false, clickable: false }, |ui| {
                if button(ui, if en { "Choose…" } else { "Wybierz…" }, Btn::Primary, !locked && !picking).clicked() { add = true; }
            });
        });
        if let Some(o) = open { self.gm.open = o; }
        if let Some((i, game, apps)) = edited {
            if let Err(e) = self.change_state(|s| { if let (Some(g), Some(at)) = (game, s.games.get_mut(i)) { *at = g; } if let Some(a) = apps { s.eco_apps = a; } }) { self.notify(Level::Err, "state.json", &e); }
        }
        ui.add_space(8.0);
        if quiet != self.tw.state.quiet_games { if let Err(e) = self.change_state(|s| s.quiet_games = quiet) { self.notify(Level::Err, "state.json", &e); } }
        if add {
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            let title = crate::lang::tx(self.tr("Wybierz plik gry", "Choose the game file"));
            thread::spawn(move || { let _ = tx.send(games::pick_exe(&title)); ctx.request_repaint(); });
            self.tw.picking = Some(rx);
        }
        if let Some((i, on)) = gpu {
            let p = list[i].path.clone();
            self.run_engine(title_of(&games::gpu_id(&p), en), move |e| if on { e.apply_values(&games::gpu_id(&p), games::gpu_values(&p)) } else { e.revert(&[games::gpu_id(&p)]) });
        }
        if let Some(i) = remove {
            let path = list[i].path.clone();
            let id = games::gpu_id(&path);
            // undo its GPU choice first, so nothing stays behind without a row to undo it from
            let undone = if self.tw.state.tweaks.contains_key(&id) { with_engine(|e| e.revert(&[id])).map(|_| ()) } else { Ok(()) };
            if let Err(e) = undone.and_then(|_| self.change_state(|s| s.games.retain(|g| g.path != path))) { self.notify(Level::Err, "Gaming", &e); }
        }
    }

    pub(super) fn cache_section(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        self.tw.load();
        let list = cache::all();
        self.tw.picked.resize(list.len(), false);
        if self.tw.sizes.is_empty() && self.tw.sizing.is_none() {
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            thread::spawn(move || { let _ = tx.send(cache::all().iter().map(cache::size).collect()); ctx.request_repaint(); });
            self.tw.sizing = Some(rx);
        }
        if let Some(v) = self.tw.sizing.as_ref().and_then(|rx| rx.try_recv().ok()) { self.tw.sizes = v; self.tw.sizing = None; }
        let locked = self.locked() || !self.tw.error.is_empty();
        section(ui, if en { "Caches" } else { "Pamięć podręczna" });
        let tw = &mut self.tw;
        group(ui, Id::new("caches"), |ui| {
            for (i, c) in list.iter().enumerate() {
                let s = tw.sizes.get(i).copied();
                let empty = s.is_none_or(|s| s.files == 0);
                if empty { tw.picked[i] = false; }
                row(ui, RowSpec { icon: c.icon, color: GREEN, title: c.title(en), subtitle: c.note(en), sep: i + 1 < list.len(), clickable: false }, |ui| {
                    toggle(ui, &mut tw.picked[i], !locked && !empty);
                    match s { Some(s) => { ui.label(bold(cache::show(s.bytes), 14.0).color(TEXT)); } None => spinner(ui, 16.0, TEXT) }
                });
            }
        });
        ui.add_space(8.0);
        let chosen: Vec<usize> = (0..list.len()).filter(|i| tw.picked[*i]).collect();
        if button(ui, if en { "Clean selected" } else { "Wyczyść zaznaczone" }, Btn::Danger, !locked && !chosen.is_empty()).clicked() { tw.confirm = Some(Confirm::Cache(chosen)); }
    }

    /// Test hook: `NEXUS_TEST_PAGE=tweaks:<id> | confirm:<id> | history | applied | dns | games | cache | recommendations | library[:all|:changes|:checkup|:fixall|:repairloop|:<script id>[!]] | tweakscript:<id> | nettest[:ping|:speed] | gameping[:all|:chart|:<game>] | stress[:cpu|:ram|:gpu|:vram|:power|:bench]` opens a screen at startup.
    pub fn open_test_page(&mut self) {
        let Ok(v) = std::env::var("NEXUS_TEST_PAGE") else { return };
        let (page, id) = v.split_once(':').unwrap_or((&v, ""));
        match page {
            "history" | "applied" => { self.tab = Page::Activity; self.tw.history = true; self.tw.history_applied = page == "applied"; }
            "recommendations" => {
                // sample findings and messages, so the screen can be checked without scanning
                let scan = |n: &str, d: &str| (n.to_string(), d.to_string());
                self.changes = recommendations_from_scan(&[
                    scan(GAMING_HW_CHECK, "Hz=60; MaxHz=165; Modules=1; MemType=26; MemMHz=2133; Battery=0; OnAC=1"),
                    scan("Defender i Windows Update", "Defender: False; realtime: False"),
                    scan("Game Mode i Game DVR", "AutoGameModeEnabled=0; GameDVR_Enabled=1"),
                    scan("Akceleracja myszy", "MouseSpeed=1; MouseThreshold1=6; MouseThreshold2=10"),
                    scan("Opóźnienie menu Windows", "MenuShowDelay=400"),
                    scan("Wolne miejsce na dyskach", "C: 9.5 GB wolne z 930 GB"),
                ]);
                if let Some(c) = self.changes.iter_mut().find(|c| SUPPORTED_TWEAKS.contains(&c.name.as_str())) { c.selected = true; }
                self.apply_selected_status = "Niepowodzenie: Windows Defender nie potwierdził aktualizacji: Update-MpSignature : Virus and spyware definitions update was completed with errors. At line:1 char:33".into();
                self.power_status = "Aktywowano plan wysokiej wydajności. Kopia: C:\\Users\\Test\\AppData\\Roaming\\NEXUS-OPTIMIZER\\Backups\\power-1797700000000000000\\manifest.txt".into();
                self.tab = Page::Recommendations;
            }
            "games" => self.tab = Page::Gaming,
            // `load:hides | hidden | busy | quiet | watch | ask | run`
            "load" => self.load_test_page(id),
            "memory" => { self.tab = Page::Storage; if id == "run" { self.compact_ram(); } }
            "feedback" => { if id == "panic" { panic!("test"); } else if id == "error" { self.open_feedback(Some(r"Nie można zapisać pliku C:\Users\Test\x.json (os error 5)")); } else if id == "log" { self.tab = Page::Activity; self.notify(Level::Err, "Test", r"Nie można zapisać pliku C:\Users\Test\x.json (os error 5)"); } else { self.open_feedback(None); } }
            // the first start, or the preview of a configuration file
            "firstlook" => self.first_look = true,
            // `config:<file>` shows the preview, `config:<file>!` also loads it, `configundo` takes the last one back
            "config" => { self.open_config(std::path::Path::new(id.trim_end_matches('!'))); if id.ends_with('!') { self.tw.test = 1; } }
            // `configsave:<file>` writes this computer's configuration and shows how long collecting it took
            "configsave" => {
                self.tab = Page::Config;
                self.tw.load();
                let t = std::time::Instant::now();
                let c = self.my_config();
                self.notify(Level::Ok, &format!("{} ms", t.elapsed().as_millis()), &format!("{:?}", c.save(std::path::Path::new(id))));
            }
            "configundo" => { self.tab = Page::Config; self.tw.test = 2; }
            "page" => if let Some(p) = Page::ALL.into_iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(id)) { self.tab = p; },
            "library" => { self.tab = Page::Library; if !id.is_empty() { self.open_test_script(id); } }
            "tweakscript" => { self.tab = Page::Tweaks; if let Some(t) = defs::find(id) { self.open_tweak_script(&t.id); } }
            "cache" => self.tab = Page::Storage,
            "gameping" => { self.tab = Page::GamePing; self.start_test_games(id); }
            "nettest" => { self.tab = Page::Network; self.tw.net_tab = 1; if !id.is_empty() { self.start_test_run(id == "speed"); } }
            "gaming" => { self.tab = Page::Gaming; self.open_test_gaming(id); }
            "stress" => { self.tab = Page::Stability; self.start_test_stress(id); }
            "dns" => { self.tab = Page::Network; self.tw.dns.start = true; }
            _ => {
                self.tab = Page::Tweaks;
                self.tw.search = defs::find(id).map(|t| t.title(false).to_string()).unwrap_or_default();
                self.tw.open = Some(id.into());
                if page == "confirm" { self.tw.confirm = Some(Confirm::Apply(id.into())); }
            }
        }
    }

    pub(super) fn page_tweaks(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        self.tw.load();
        page_header(ui, Page::Tweaks, if en { "Tweaks" } else { "Tweaki" }, if en { "Each change saves the previous value, is checked after writing and can be undone." } else { "Każda zmiana zapisuje poprzednią wartość, jest sprawdzana po zapisie i da się ją cofnąć." });
        if !self.tw.error.is_empty() { callout(ui, RED, "✖", &self.tw.error.clone()); ui.add_space(8.0); }
        let locked = self.locked() || !self.tw.error.is_empty();
        let active = self.tw.state.tweaks.len() + self.tw.state.dns.len();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (i, name) in [if en { "All" } else { "Wszystkie" }, "AI", if en { "Privacy" } else { "Prywatność" }, "Gaming", if en { "Convenience" } else { "Wygoda" }, "System"].into_iter().enumerate() {
                if chip(ui, name, self.tw.category == i) { self.tw.category = i; }
            }
            if chip(ui, if en { "Only applied" } else { "Tylko zastosowane" }, self.tw.applied_only) { self.tw.applied_only ^= true; }
        });
        ui.add_space(4.0);
        search_box(ui, &mut self.tw.search, if en { "Search tweaks" } else { "Szukaj tweaka" });
        ui.add_space(8.0);

        let query = self.tw.search.to_lowercase();
        let mut toggle_open: Option<String> = None;
        let mut shown = 0;
        for (n, (cat, name)) in [("ai", if en { "AI and Recall" } else { "AI i Recall" }), ("privacy", if en { "Privacy" } else { "Prywatność" }), ("gaming", "Gaming"), ("comfort", if en { "Convenience" } else { "Wygoda" }), ("system", "System")].into_iter().enumerate() {
            if self.tw.category != 0 && self.tw.category != n + 1 { continue; }
            let list: Vec<(&Tweak, Live)> = defs::all().iter().zip(self.tw.live.iter().cloned())
                .filter(|(t, _)| t.category == cat && (query.is_empty() || tx(t.title(en)).to_lowercase().contains(&query) || tx(t.description(en)).to_lowercase().contains(&query)))
                .filter(|(t, _)| !self.tw.applied_only || self.tw.state.tweaks.contains_key(&t.id))
                .collect();
            if list.is_empty() { continue; }
            shown += list.len();
            section(ui, name);
            let tw = &mut self.tw;
            group(ui, Id::new(("tweaks", cat)), |ui| {
                let last = list.len() - 1;
                for (i, (t, l)) in list.iter().enumerate() {
                    let open = tw.open.as_deref() == Some(&t.id);
                    let r = row(ui, RowSpec { icon: &t.icon, color: category_look(cat), title: t.title(en), subtitle: if open { "" } else { t.description(en) }, sep: i < last && !open, clickable: true }, |ui| {
                        ui.label(RichText::new(if open { "⌄" } else { "›" }).color(MUTED).size(16.0));
                        status_badge(ui, l, en);
                    });
                    if r.clicked() { toggle_open = Some(t.id.clone()); }
                    if open { tweak_detail(ui, tw, t, l, en, locked); }
                }
            });
        }
        if shown == 0 { ui.label(RichText::new(if en { "Nothing matches." } else { "Brak pasujących tweaków." }).color(MUTED)); }
        if let Some(id) = self.tw.script.take().and_then(|id| defs::find(&id)).map(|t| t.id.as_str()) { self.open_tweak_script(id); }
        if let Some(id) = toggle_open {
            self.tw.open = if self.tw.open.as_ref() == Some(&id) { None } else { Some(id) };
            self.tw.load_detail();
        }
        if self.tw.category == 4 { ui.add_space(10.0); self.script_rows(ui, "explorer", &[("🔄", "explorer_restart", TEAL)]); }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if button(ui, if en { "Undo all NEXUS changes" } else { "Cofnij wszystkie zmiany NEXUS" }, Btn::Danger, !locked && active > 0).clicked() { self.tw.confirm = Some(Confirm::RevertAll); }
            if button(ui, if en { "History" } else { "Historia" }, Btn::Ghost, true).clicked() { self.tab = Page::Activity; self.tw.history = true; }
        });
    }

    /// Switch between the session log and the saved history. Returns true when the history is shown.
    pub(super) fn history_view(&mut self, ui: &mut Ui) -> bool {
        let en = self.lang_en;
        let opts = [if en { "This session" } else { "Ta sesja" }, if en { "Saved changes" } else { "Zapisane zmiany" }];
        if let Some(i) = segmented(ui, Id::new("act_kind"), &opts, self.tw.history as usize) { self.tw.history = i == 1; }
        ui.add_space(8.0);
        if !self.tw.history { return false; }
        self.tw.load();
        if !self.tw.error.is_empty() { callout(ui, RED, "✖", &self.tw.error.clone()); }
        let locked = self.locked() || !self.tw.error.is_empty();
        search_box(ui, &mut self.tw.history_search, if en { "Search history" } else { "Szukaj w historii" });
        ui.add_space(6.0);
        let mut export = false;
        ui.horizontal(|ui| {
            if chip(ui, if en { "Only applied" } else { "Tylko zastosowane" }, self.tw.history_applied) { self.tw.history_applied ^= true; }
            if button(ui, if en { "Export CSV" } else { "Eksportuj CSV" }, Btn::Ghost, !self.tw.state.history.is_empty()).clicked() { export = true; }
            if button(ui, if en { "Undo all" } else { "Cofnij wszystkie" }, Btn::Danger, !locked && !(self.tw.state.tweaks.is_empty() && self.tw.state.dns.is_empty())).clicked() { self.tw.confirm = Some(Confirm::RevertAll); }
        });
        ui.add_space(8.0);
        let q = self.tw.history_search.to_lowercase();
        let tw = &mut self.tw;
        let mut confirm = None;
        if tw.history_applied {
            let mut items: Vec<(String, String, String, Confirm, bool)> = tw.state.tweaks.iter().map(|(id, e)| {
                let values: Vec<String> = e.changes.iter().map(|c| format!("{}: {} → {}", c.at.flag.as_ref().unwrap_or(&c.at.name), c.before.show(), c.after.show())).collect();
                (e.applied_at.clone(), title_of(id, en), values.join(", "), Confirm::Revert(id.clone()), e.drift_detected)
            }).collect();
            items.extend(tw.state.dns.iter().map(|(g, e)| (e.applied_at.clone(), format!("DNS: {}", e.adapter_name), format!("{} → {}", e.before.show(en), e.after.show(en)), Confirm::DnsRevert(g.clone()), e.drift_detected)));
            items.retain(|i| q.is_empty() || tx(&i.1).to_lowercase().contains(&q) || i.2.to_lowercase().contains(&q));
            items.sort_by(|a, b| b.0.cmp(&a.0));
            if items.is_empty() { ui.label(RichText::new(if en { "No active NEXUS changes." } else { "Brak aktywnych zmian NEXUS." }).color(MUTED)); }
            else {
                group(ui, Id::new("hist_applied"), |ui| {
                    let last = items.len() - 1;
                    for (i, (at, title, values, c, drift)) in items.into_iter().enumerate() {
                        row(ui, RowSpec { icon: if drift { "⚠" } else { "✔" }, color: if drift { ORANGE } else { GREEN }, title: &title, subtitle: &format!("NEXUS · {} · {values}", local_time(&at)), sep: i < last, clickable: false }, |ui| {
                            if button(ui, if en { "Undo" } else { "Cofnij" }, Btn::Ghost, !locked).clicked() { confirm = Some(c); }
                            if drift { row_badge(ui, if en { "Changed outside NEXUS" } else { "Rozbieżne" }, ORANGE); }
                        });
                    }
                });
            }
        } else {
            let items: Vec<_> = tw.state.history.iter().rev().map(|e| (e, title_of(&e.id, en))).filter(|(e, t)| q.is_empty() || tx(t).to_lowercase().contains(&q) || tx(&e.detail).to_lowercase().contains(&q)).take(200).collect();
            if items.is_empty() { ui.label(RichText::new(if en { "No entries." } else { "Brak wpisów." }).color(MUTED)); }
            else {
                group(ui, Id::new("hist_all"), |ui| {
                    let last = items.len() - 1;
                    for (i, (e, title)) in items.iter().enumerate() {
                        let (icon, color, what) = action_look(e.action, en);
                        row(ui, RowSpec { icon, color, title, subtitle: &format!("{} · {}", local_time(&e.at), e.detail), sep: i < last, clickable: false }, |ui| row_badge(ui, what, color));
                    }
                });
            }
        }
        if confirm.is_some() { self.tw.confirm = confirm; }
        if export {
            match export_csv(&self.tw.state, en) {
                Ok(p) => {
                    let _ = hidden_command("explorer.exe").arg("/select,").arg(&p).spawn();
                    self.notify(Level::Ok, self.tr("Historia", "History"), &p.display().to_string());
                }
                Err(e) => self.notify(Level::Err, self.tr("Historia", "History"), &e),
            }
        }
        true
    }

    /// The tweak as a script. The undo side restores the saved values, or today's when NEXUS hasn't changed them yet.
    pub(super) fn open_tweak_script(&mut self, id: &'static str) {
        let en = self.lang_en;
        self.tw.load();
        let Some(t) = defs::find(id) else { return };
        let build = self.tw.build;
        if !t.supports(build) { let text = self.tr("Ta zmiana nie działa na tej wersji Windows.", "This change doesn't work on this version of Windows."); self.notify(Level::Warn, t.title(en), text); return; }
        let ops: Vec<_> = t.ops(build).map(|o| (o.at.clone(), o.target.clone())).collect();
        let sys = Windows::default();
        let before: Result<Vec<_>, String> = match self.tw.state.tweaks.get(id) { Some(e) => Ok(e.changes.iter().map(|c| (c.at.clone(), c.before.clone())).collect()), None => ops.iter().map(|(at, _)| sys.read(at).map(|v| (at.clone(), v))).collect() };
        let about = t.description(en).to_string();
        let code = crate::scripts::registry_code(t.title(en), &about, &ops);
        let undo = before.ok().map(|b| crate::scripts::registry_code(&format!("{} {}", self.tr("Cofnij:", "Undo:"), t.title(en)), self.tr("Przywraca wartości sprzed zmiany.", "Restores the values from before the change."), &b));
        self.show_tweak_script(id, about, code, undo, t.needs_admin(build));
    }
    /// When NEXUS made this tweak, if it is active.
    /// Tweaks turned on after `since` (UTC, ISO) that work only after a restart or signing out.
    pub(super) fn tweaks_waiting(&mut self, since: &str) -> Vec<String> {
        self.tw.load();
        let en = self.lang_en;
        self.tw.state.tweaks.iter()
            .filter(|(id, e)| e.status == state::Status::Applied && e.applied_at.as_str() > since && defs::find(id).is_some_and(|t| t.tags.iter().any(|x| x == "restart" || x == "signout")))
            .map(|(id, _)| title_of(id, en)).collect()
    }
    pub(super) fn tweak_applied_at(&mut self, id: &str) -> Option<String> {
        self.tw.load();
        self.tw.state.tweaks.get(id).map(|e| local_time(&e.applied_at))
    }
    /// Asks to apply a tweak, or says that it is already on.
    pub(super) fn confirm_tweak(&mut self, id: &'static str) {
        self.tw.load();
        let on = defs::all().iter().position(|t| t.id == id).and_then(|i| self.tw.live.get(i)).is_some_and(|l| matches!(l, Live::AppliedByNexus | Live::External));
        if on { let (a, b) = (title_of(id, self.lang_en), self.tr("To ustawienie jest już aktywne.", "This setting is already active.")); self.toast(Level::Ok, a, b); return; }
        self.tw.confirm = Some(Confirm::Apply(id.into()));
    }
    /// Every tweak with its live state.
    pub(super) fn tweak_states(&mut self) -> Vec<(&'static Tweak, Live)> { self.tw.load(); defs::all().iter().zip(self.tw.live.iter().cloned()).collect() }
    /// Asks to undo the newest tweak.
    pub(super) fn undo_last_tweak(&mut self) {
        self.tw.load();
        match self.tw.state.tweaks.iter().filter(|(id, _)| *id != games::SESSION).max_by(|a, b| a.1.applied_at.cmp(&b.1.applied_at)).map(|(id, _)| id.clone()) {
            Some(id) => self.tw.confirm = Some(Confirm::Revert(id)),
            None => { let (a, b) = (self.tr("Nie ma czego cofać", "Nothing to undo"), self.tr("NEXUS nie ma teraz aktywnych zmian.", "NEXUS has no active changes now.")); self.toast(Level::Info, a, b); }
        }
    }

    /// Confirmation for every change made through the engine.
    pub(super) fn tweak_dialogs(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.tw.confirm else { return };
        let en = self.lang_en;
        let build = self.tw.build;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        let cancel = tr("Anuluj", "Cancel");
        let uac = tr("Windows poprosi o zgodę administratora.", "Windows will ask for administrator approval.");
        let can = !self.locked();
        let spec = |title, confirm, danger| ModalSpec { id: "dlg_engine", icon: if danger { "↩" } else { "⚡" }, title, accent: if danger { ORANGE } else { BLUE }, width: 540.0, confirm, cancel, can_confirm: can, danger };
        let answer = match c {
            Confirm::Apply(id) => {
                let Some(t) = defs::find(id) else { self.tw.confirm = None; return };
                confirm_modal(ctx, spec(t.title(en), tr("Zastosuj", "Apply"), false), |ui| {
                    body_text(ui, t.description(en));
                    if let Some(w) = t.warning(en) { ui.add_space(6.0); callout(ui, ORANGE, "⚠", w); }
                    if t.needs_admin(build) { ui.add_space(6.0); body_text(ui, uac); }
                    if t.tags.iter().any(|x| x == "restart") { body_text(ui, tr("Zmiana zadziała po ponownym uruchomieniu komputera. Zrób najpierw inne zmiany: pasek na górze uruchomi komputer ponownie raz dla wszystkich.", "The change takes effect after restarting the PC. Make other changes first: the bar on top restarts once for all of them.")); }
                    if t.tags.iter().any(|x| x == "signout") { body_text(ui, tr("Zmiana zadziała po wylogowaniu i ponownym zalogowaniu.", "The change takes effect after signing out and back in.")); }
                })
            }
            Confirm::Revert(id) => {
                let admin = self.tw.state.tweaks.get(id).is_some_and(|e| e.changes.iter().any(|c| c.at.needs_admin()));
                let title = title_of(id, en);
                confirm_modal(ctx, spec(&title, tr("Cofnij", "Undo"), true), |ui| {
                    body_text(ui, tr("NEXUS przywróci wartości sprzed zmiany.", "NEXUS will restore the values from before the change."));
                    if let Some(e) = self.tw.state.tweaks.get(id) { scripts_ui::code_toggle(ui, "revert", &crate::scripts::registry_code(&title, tr("Przywraca wartości sprzed zmiany.", "Restores the values from before the change."), &e.changes.iter().map(|c| (c.at.clone(), c.before.clone())).collect::<Vec<_>>()), en); }
                    if admin { body_text(ui, uac); }
                })
            }
            Confirm::RevertAll => {
                let mut names: Vec<String> = self.tw.state.tweaks.keys().map(|id| title_of(id, en)).collect();
                names.extend(self.tw.state.dns.values().map(|e| format!("DNS: {}", e.adapter_name)));
                confirm_modal(ctx, spec(tr("Cofnąć wszystkie zmiany NEXUS?", "Undo all NEXUS changes?"), tr("Cofnij wszystkie", "Undo all"), true), |ui| {
                    for n in names.iter().take(8) { bullet(ui, BLUE, "●", n); }
                    if names.len() > 8 { body_text(ui, &format!("+{}", names.len() - 8)); }
                    ui.add_space(6.0);
                    body_text(ui, tr("Plan zasilania, autostart i sterowniki cofniesz w Kopie i przywracanie.", "Undo the power plan, startup items and drivers in Backups & restore."));
                })
            }
            Confirm::Dns { name, filter, servers } => {
                let a = self.tw.dns.adapters.get(self.tw.dns.selected);
                confirm_modal(ctx, spec(name, tr("Zastosuj", "Apply"), false), |ui| {
                    body_text(ui, &format!("{}: {}", a.map_or("", |a| &a.name), servers.show(en)));
                    if let Some(f) = filter_text(filter, en) { body_text(ui, f); }
                    if servers.ipv6.is_empty() && !servers.ipv4.is_empty() && a.is_some_and(|a| a.ipv6) { ui.add_space(6.0); callout(ui, ORANGE, "⚠", tr("Ten zestaw nie ma adresów IPv6. Zapytania przez IPv6 nadal pójdą do routera.", "This set has no IPv6 addresses. Queries over IPv6 will still go to the router.")); }
                    ui.add_space(6.0);
                    body_text(ui, tr("Sieć firmowa lub VPN może wymagać własnego DNS.", "A company network or VPN may need its own DNS."));
                    body_text(ui, uac);
                    scripts_ui::code_toggle(ui, "dns", &crate::scripts::dns_code(name, a.map_or("", |a| &a.name), servers), en);
                })
            }
            Confirm::Cache(v) => {
                let list = cache::all();
                let total: u64 = v.iter().filter_map(|i| self.tw.sizes.get(*i)).map(|s| s.bytes).sum();
                confirm_modal(ctx, spec(tr("Wyczyścić pamięć podręczną?", "Clean these caches?"), tr("Wyczyść", "Clean"), true), |ui| {
                    for i in v { bullet(ui, GREEN, "●", &format!("{}: {}", list[*i].title(en), self.tw.sizes.get(*i).map_or(String::new(), |s| cache::show(s.bytes)))); }
                    ui.add_space(6.0);
                    body_text(ui, &format!("{} {}", tr("Razem:", "Total:"), cache::show(total)));
                    callout(ui, ORANGE, "⚠", tr("Usuniętych plików nie da się przywrócić. Programy utworzą je ponownie.", "Deleted files can't be restored. The programs will recreate them."));
                    scripts_ui::code_toggle(ui, "cache", &v.iter().map(|i| list[*i].script()).collect::<Vec<_>>().join("\n"), en);
                })
            }
            Confirm::DnsRevert(guid) => {
                let e = self.tw.state.dns.get(guid);
                confirm_modal(ctx, spec(tr("Przywrócić poprzedni DNS?", "Restore the previous DNS?"), tr("Przywróć", "Restore"), true), |ui| {
                    if let Some(e) = e { body_text(ui, &format!("{}: {}", e.adapter_name, e.before.show(en))); }
                    body_text(ui, uac);
                })
            }
        };
        let Some(ok) = answer else { return };
        let Some(c) = self.tw.confirm.take() else { return };
        if !ok { return; }
        match c {
            Confirm::Apply(id) => self.run_engine(format!("{}: {}", tr("Zmiana", "Change"), title_of(&id, en)), move |e| e.apply(&[id])),
            Confirm::Revert(id) => self.run_engine(format!("{}: {}", tr("Cofanie", "Undo"), title_of(&id, en)), move |e| e.revert(&[id])),
            Confirm::RevertAll => self.run_engine(tr("Cofanie wszystkich zmian", "Undoing all changes").into(), |e| e.revert_all()),
            Confirm::Cache(v) => self.run_engine(tr("Czyszczenie pamięci podręcznej", "Cleaning caches").into(), move |e| {
                let list = cache::all();
                let (mut freed, mut skipped, mut errors) = (0, 0, vec![]);
                for i in v {
                    match cache::clean(&list[i]) {
                        Ok((s, k)) => { freed += s.bytes; skipped += k; e.note(&format!("cache:{}", list[i].id), &format!("{}, plików: {}", cache::show(s.bytes), s.files))?; }
                        Err(m) => errors.push(m),
                    }
                }
                let mut out = format!("Zwolniono {}.", cache::show(freed));
                if skipped > 0 { out += &format!(" Pominięto pliki w użyciu: {skipped}."); }
                for m in errors { out += &format!(" {m}"); }
                Ok(out)
            }),
            Confirm::DnsRevert(g) => self.run_engine(tr("Przywracanie DNS", "Restoring DNS").into(), move |e| e.revert_dns(&g)),
            Confirm::Dns { name, servers, .. } => {
                let Some(a) = self.tw.dns.adapters.get(self.tw.dns.selected).cloned() else { return };
                self.run_engine(format!("DNS: {name}"), move |e| switch_dns(e, &a, &name, servers));
            }
        }
    }

    pub(super) fn page_network(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        // game ping has its own place in the menu; the network screen keeps the other three
        if self.tab == Page::GamePing { self.tw.net_tab = 2; } else {
            if self.tw.net_tab == 2 { self.tw.net_tab = 0; }
            let opts = ["DNS", if en { "Connection test" } else { "Test łącza" }, if en { "Diagnostics" } else { "Diagnostyka" }];
            let at = [0, 1, 1, 2][self.tw.net_tab.min(3)];
            if let Some(i) = segmented(ui, Id::new("net_kind"), &opts, at) { self.tw.net_tab = [0, 1, 3][i]; }
            ui.add_space(8.0);
        }
        match self.tw.net_tab { 1 => return self.page_nettest(ui), 2 => return self.page_games_ping(ui), 3 => return self.page_simple_scan(ui, Kind::Network), _ => {} }
        page_header(ui, Page::Network, "DNS", if en { "DNS turns site names into addresses. A faster one opens pages sooner; it does not lower ping in games." } else { "DNS zamienia nazwy stron na adresy. Szybszy przyspiesza otwieranie stron, nie obniża pingu w grach." });
        self.tw.load();
        self.poll_dns(ui.ctx());
        let locked = self.locked() || !self.tw.error.is_empty();
        let tw = &mut self.tw;
        if !tw.error.is_empty() { callout(ui, RED, "✖", &tw.error); }
        if !tw.dns.error.is_empty() { callout(ui, RED, "✖", &tw.dns.error); }
        let mut flush = false;

        section(ui, if en { "Network adapter" } else { "Karta sieciowa" });
        if tw.dns.adapters.is_empty() {
            if tw.dns.loading.is_some() { spinner(ui, 22.0, TEXT); } else { ui.label(RichText::new(if en { "No connected adapter." } else { "Brak połączonej karty sieciowej." }).color(MUTED)); }
            return;
        }
        if tw.dns.adapters.len() > 1 {
            ui.horizontal_wrapped(|ui| for (i, a) in tw.dns.adapters.iter().enumerate() { if chip(ui, &a.name, i == tw.dns.selected) { tw.dns.selected = i; } });
            ui.add_space(6.0);
        }
        let a = tw.dns.adapters[tw.dns.selected.min(tw.dns.adapters.len() - 1)].clone();
        let manual = { use crate::tweaks::engine::DnsSystem; WindowsDns.read_dns(&a.guid).unwrap_or_default() };
        let ours = tw.state.dns.get(&a.guid);
        let current: Vec<String> = a.current.iter().map(|x| x.to_string()).collect();
        group(ui, Id::new("dns_now"), |ui| {
            row(ui, RowSpec { icon: "🌐", color: BLUE, title: &a.name, subtitle: &format!("{} · {}", a.description, current.join(", ")), sep: true, clickable: false }, |ui| {
                match ours { Some(e) if e.drift_detected => row_badge(ui, if en { "Changed outside NEXUS" } else { "Rozbieżne" }, ORANGE), Some(e) => row_badge(ui, &format!("{} (NEXUS)", e.preset), GREEN), None if manual == DnsServers::default() => row_badge(ui, if en { "Automatic" } else { "Automatyczne" }, GRAY), None => row_badge(ui, if en { "Set manually" } else { "Ustawione ręcznie" }, BLUE) }
            });
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                if button(ui, if en { "Restore previous" } else { "Przywróć poprzedni" }, Btn::Ghost, !locked && ours.is_some()).clicked() { tw.confirm = Some(Confirm::DnsRevert(a.guid.clone())); }
                if button(ui, if en { "Automatic (DHCP)" } else { "Automatyczny (DHCP)" }, Btn::Ghost, !locked && manual != DnsServers::default()).clicked() { tw.confirm = Some(Confirm::Dns { name: if en { "Automatic (DHCP)".into() } else { "Automatyczny (DHCP)".into() }, filter: "none".into(), servers: DnsServers::default() }); }
                if button(ui, if en { "Flush DNS cache" } else { "Wyczyść pamięć DNS" }, Btn::Ghost, !locked).clicked() { flush = true; }
            });
            ui.add_space(12.0);
        });

        // built-in presets followed by the user's own
        let mut all: Vec<(String, String, DnsServers, bool)> = dns::presets().iter().map(|p| (p.name.clone(), p.filter.clone(), p.servers.clone(), false))
            .chain(tw.state.custom_dns.iter().map(|c| (c.name.clone(), "none".into(), c.servers.clone(), true))).collect();
        // what the PC uses now, for comparison
        let in_use = DnsServers { ipv4: a.current.iter().filter_map(|x| match x { std::net::IpAddr::V4(v) => Some(*v), _ => None }).collect(), ipv6: vec![] };
        if !in_use.ipv4.is_empty() && !all.iter().any(|x| x.2.ipv4.first() == in_use.ipv4.first()) { all.push((if en { "Current DNS" } else { "Obecny DNS" }.into(), "none".into(), in_use.clone(), false)); }
        let running = tw.dns.bench.is_some();
        section(ui, if en { "DNS servers" } else { "Serwery DNS" });
        ui.horizontal(|ui| {
            if button(ui, if en { "Find the fastest" } else { "Znajdź najszybszy" }, Btn::Primary, !running && !locked).clicked() {
                tw.dns.start = true;
            }
            if std::mem::take(&mut tw.dns.start) {
                let (tx, rx) = mpsc::channel();
                let list: Vec<DnsServers> = all.iter().map(|x| x.2.clone()).collect();
                let v6 = a.ipv6;
                thread::spawn(move || dns::benchmark(list, v6, tx));
                tw.dns.results.clear();
                tw.dns.bench = Some(rx);
            }
            let best = dns::ranking(&tw.dns.results).first().copied().filter(|i| tw.dns.results.iter().any(|r| r.index == *i && r.reliable()));
            if running { spinner(ui, 20.0, TEXT); ui.label(RichText::new(format!("{} / {}", tw.dns.results.len(), all.len())).color(MUTED)); }
            else if let Some((name, filter, servers, _)) = best.and_then(|i| all.get(i)) {
                if servers.ipv4 == in_use.ipv4 { ui.label(RichText::new(if en { "Your current DNS is already the fastest." } else { "Twój obecny DNS jest już najszybszy." }).color(GREEN)); }
                else if button(ui, &format!("{} {name}", if en { "Apply fastest:" } else { "Zastosuj najszybszy:" }), Btn::Ghost, !locked).clicked() { tw.confirm = Some(Confirm::Dns { name: name.clone(), filter: filter.clone(), servers: servers.clone() }); }
            }
        });
        ui.label(RichText::new(if en { "The test sends ordinary DNS queries for four popular sites to every server on the list. The result is the median response time." } else { "Test wysyła zwykłe zapytania DNS o cztery popularne strony do każdego serwera z listy. Wynik to mediana czasu odpowiedzi." }).size(12.5).color(MUTED));
        ui.add_space(6.0);
        let mut order = dns::ranking(&tw.dns.results);
        order.extend((0..all.len()).filter(|i| !tw.dns.results.iter().any(|r| r.index == *i)));
        order.retain(|i| *i < all.len());
        let mut remove = None;
        group(ui, Id::new("dns_list"), |ui| {
            for (n, i) in order.iter().enumerate() {
                let (name, filter, servers, custom) = &all[*i];
                let r = tw.dns.results.iter().find(|r| r.index == *i);
                let mut sub = servers.ipv4.iter().map(|a| a.to_string()).collect::<Vec<_>>().join(" / ");
                if let Some(f) = filter_text(filter, en) { sub = format!("{sub} · {f}"); }
                if let Some(t) = r.and_then(|r| r.ipv6) { sub += &match t.median_ms { Some(ms) => format!(" · IPv6 {ms:.0} ms"), None => (if en { " · no IPv6 answer" } else { " · IPv6 nie odpowiada" }).into() }; }
                let active = in_use.ipv4 == servers.ipv4;
                let color = match filter.as_str() { "security" => GREEN, "ads" => ORANGE, "family" => PINK, _ => BLUE };
                row(ui, RowSpec { icon: if *custom { "✎" } else { "🌐" }, color, title: name, subtitle: &sub, sep: n + 1 < order.len(), clickable: false }, |ui| {
                    if active { row_badge(ui, if en { "In use" } else { "Używany" }, GREEN); }
                    else if button(ui, if en { "Apply" } else { "Zastosuj" }, Btn::Ghost, !locked && !running).clicked() { tw.confirm = Some(Confirm::Dns { name: name.clone(), filter: filter.clone(), servers: servers.clone() }); }
                    if *custom && button(ui, if en { "Delete" } else { "Usuń" }, Btn::Ghost, !locked && !running && !active).clicked() { remove = Some(*i - dns::presets().len()); }
                    if let Some(t) = r.and_then(|r| r.ipv4) {
                        let (text, c) = match t.median_ms { Some(ms) => (format!("{ms:.0} ms"), if t.timeouts > 1 { ORANGE } else { TEXT }), None => ((if en { "no answer" } else { "nie odpowiada" }).to_string(), RED) };
                        ui.label(bold(&text, 14.0).color(c));
                        if t.timeouts > 0 && t.median_ms.is_some() { ui.label(RichText::new(format!("{} {}/{}", if en { "lost" } else { "zgubione" }, t.timeouts, t.queries)).size(12.0).color(MUTED)); }
                    }
                });
            }
        });

        section(ui, if en { "Your own server" } else { "Własny serwer" });
        let mut add = false;
        glass(ui, Id::new("dns_custom"), 18.0, Margin::same(16), false, None, |ui| {
            let hints = [if en { "Name" } else { "Nazwa" }, "IPv4", if en { "Second IPv4 (optional)" } else { "Drugi IPv4 (opcjonalnie)" }, if en { "IPv6 (optional)" } else { "IPv6 (opcjonalnie)" }, if en { "Second IPv6 (optional)" } else { "Drugi IPv6 (opcjonalnie)" }];
            for (f, h) in tw.dns.form.iter_mut().zip(hints) { search_box(ui, f, h); ui.add_space(4.0); }
            if !tw.dns.form_error.is_empty() { ui.label(RichText::new(&tw.dns.form_error).color(RED)); }
            add = button(ui, if en { "Add" } else { "Dodaj" }, Btn::Ghost, !locked && !running).clicked();
        });
        if add || remove.is_some() { self.edit_custom_dns(remove); }
        if flush { self.run_engine(self.tr("Czyszczenie pamięci DNS", "Flushing DNS cache").into(), |_| dns::flush().map(|_| "Wyczyszczono pamięć DNS.".into())); }
    }

    fn edit_custom_dns(&mut self, remove: Option<usize>) {
        let en = self.lang_en;
        let parsed = if remove.is_none() { match parse_custom(&self.tw.dns.form, en) { Ok(c) => Some(c), Err(e) => { self.tw.dns.form_error = e; return; } } } else { None };
        let r = self.change_state(|s| {
            if let Some(i) = remove.filter(|i| *i < s.custom_dns.len()) { s.custom_dns.remove(i); }
            if let Some(c) = parsed { s.custom_dns.push(c); }
        });
        match r {
            Ok(()) => { self.tw.dns.form = Default::default(); self.tw.dns.form_error.clear(); self.tw.dns.results.clear(); }
            Err(e) => self.tw.dns.form_error = e,
        }
    }

    /// The adapter in use, for the connection tests and their history.
    pub(super) fn current_link(&mut self) -> Link {
        self.tw.load();
        let en = self.lang_en;
        let Some(a) = self.tw.dns.adapters.get(self.tw.dns.selected) else { return Link::default() };
        let manual = { use crate::tweaks::engine::DnsSystem; WindowsDns.read_dns(&a.guid).unwrap_or_default() };
        let dns = match self.tw.state.dns.get(&a.guid) { Some(e) if !e.drift_detected => e.preset.clone(), _ => dns::presets().iter().find(|p| !manual.ipv4.is_empty() && p.servers.ipv4 == manual.ipv4).map_or_else(|| manual.show(en), |p| p.name.clone()) };
        Link { name: a.name.clone(), dns, router: a.router.filter(|r| !r.is_unspecified()), phone: a.description.contains("Remote NDIS") || a.description.contains("Mobile") }
    }

    pub(super) fn dns_loading(&self) -> bool { self.tw.dns.loading.is_some() }

    pub(super) fn poll_dns(&mut self, ctx: &egui::Context) {
        let d = &mut self.tw.dns;
        if !d.loaded && d.loading.is_none() {
            d.loaded = true;
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            thread::spawn(move || { let _ = tx.send(dns::adapters()); ctx.request_repaint(); });
            d.loading = Some(rx);
        }
        if let Some(r) = d.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            d.loading = None;
            match r {
                Ok(v) => {
                    let keep = d.adapters.get(d.selected).map(|a| a.guid.clone());
                    d.selected = keep.and_then(|g| v.iter().position(|a| a.guid == g)).unwrap_or(0);
                    d.adapters = v;
                    d.error.clear();
                }
                Err(e) => d.error = e,
            }
        }
        if let Some(rx) = &d.bench {
            loop {
                match rx.try_recv() {
                    Ok(b) => d.results.push(b),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => { d.bench = None; break; }
                }
            }
        }
    }
}

fn tweak_detail(ui: &mut Ui, tw: &mut TweaksUi, t: &Tweak, l: &Live, en: bool, locked: bool) {
    Frame::new().inner_margin(Margin { left: 58, right: 16, top: 0, bottom: 14 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        tag_badges(ui, t, tw.build, en);
        ui.add_space(6.0);
        ui.add(egui::Label::new(RichText::new(t.description(en)).size(13.5).color(TEXT)).wrap());
        if let Some(w) = t.warning(en) { ui.add_space(6.0); callout(ui, ORANGE, "⚠", w); }
        if let Live::Unknown(e) = l { ui.add_space(6.0); callout(ui, RED, "✖", e); }
        let entry = tw.state.tweaks.get(&t.id);
        if let Some(e) = entry {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{} {} · NEXUS {}", if en { "Applied" } else { "Zastosowano" }, local_time(&e.applied_at), e.nexus_version)).size(12.5).color(MUTED));
        } else if *l == Live::External {
            ui.add_space(6.0);
            ui.label(RichText::new(if en { "Set before, not through this screen. NEXUS has no earlier value to restore here." } else { "Ustawione wcześniej, nie z tego ekranu. NEXUS nie ma tu poprzedniej wartości do przywrócenia." }).size(12.5).color(MUTED));
        }
        if *l != Live::Unsupported {
            ui.add_space(8.0);
            for d in &tw.detail {
                ui.add(egui::Label::new(RichText::new(&d.place).monospace().size(11.5).color(MUTED)).wrap());
                let mut s = String::new();
                if let Some(b) = &d.before { s = format!("{} {b}   ", if en { "Before:" } else { "Przed:" }); }
                s += &format!("{} {}   {} {}", if en { "Now:" } else { "Teraz:" }, d.now, if en { "Target:" } else { "Docelowo:" }, d.target);
                ui.label(RichText::new(s).size(12.5).color(TEXT));
                ui.add_space(4.0);
            }
            ui.add_space(6.0);
        }
        ui.horizontal(|ui| {
            let drift = *l == Live::Drifted;
            let label = match (drift, en) { (false, false) => "Zastosuj", (false, true) => "Apply", (true, false) => "Zastosuj ponownie", (true, true) => "Apply again" };
            let offered = *l == Live::Inactive || (drift && t.supports(tw.build));
            if offered && button(ui, label, Btn::Primary, !locked).clicked() { tw.confirm = Some(Confirm::Apply(t.id.clone())); }
            if entry.is_some() && button(ui, if en { "Undo this tweak" } else { "Cofnij ten tweak" }, Btn::Ghost, !locked).clicked() { tw.confirm = Some(Confirm::Revert(t.id.clone())); }
            if *l != Live::Unsupported && button(ui, if en { "Show script" } else { "Pokaż skrypt" }, Btn::Ghost, true).clicked() { tw.script = Some(t.id.clone()); }
        });
    });
}

fn action_look(a: Action, en: bool) -> (&'static str, Color32, &'static str) {
    match a {
        Action::Applied => ("✔", GREEN, if en { "Applied" } else { "Zastosowano" }),
        Action::Reverted => ("↩", BLUE, if en { "Undone" } else { "Cofnięto" }),
        Action::Drift => ("⚠", ORANGE, if en { "Changed outside" } else { "Zmieniono poza NEXUS" }),
        Action::Cleaned => ("🗑", TEAL, if en { "Cleaned" } else { "Wyczyszczono" }),
        Action::Failed => ("✖", RED, if en { "Failed" } else { "Nie udało się" }),
    }
}

fn filter_text(f: &str, en: bool) -> Option<&'static str> {
    match (f, en) {
        ("security", false) => Some("Blokuje złośliwe strony"), ("security", true) => Some("Blocks malicious sites"),
        ("family", false) => Some("Blokuje też treści dla dorosłych"), ("family", true) => Some("Also blocks adult content"),
        ("ads", false) => Some("Blokuje reklamy i śledzenie"), ("ads", true) => Some("Blocks ads and trackers"),
        _ => None,
    }
}

fn parse_custom(f: &[String; 5], en: bool) -> Result<CustomDns, String> {
    let name = f[0].trim();
    if name.is_empty() || name.chars().count() > 40 { return Err(if en { "Enter a name (up to 40 characters)." } else { "Podaj nazwę (do 40 znaków)." }.into()); }
    fn list<T: std::str::FromStr>(v: &[String], en: bool) -> Result<Vec<T>, String> {
        v.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).map(|s| s.parse().map_err(|_| format!("{} {s}", if en { "Not a valid address:" } else { "Nieprawidłowy adres:" }))).collect()
    }
    let ipv4: Vec<std::net::Ipv4Addr> = list(&f[1..3], en)?;
    let ipv6: Vec<std::net::Ipv6Addr> = list(&f[3..5], en)?;
    if ipv4.is_empty() { return Err(if en { "Enter at least one IPv4 address." } else { "Podaj co najmniej jeden adres IPv4." }.into()); }
    if ipv4.iter().any(|a| a.is_unspecified() || a.is_multicast() || a.is_broadcast()) || ipv6.iter().any(|a| a.is_unspecified() || a.is_multicast()) { return Err(if en { "This address can't be a DNS server." } else { "Ten adres nie może być serwerem DNS." }.into()); }
    Ok(CustomDns { name: name.into(), servers: DnsServers { ipv4, ipv6 } })
}

/// History as CSV (semicolon-separated, UTF-8 with BOM, so Excel opens it directly).
fn export_csv(s: &State, en: bool) -> Result<std::path::PathBuf, String> {
    let dir = crate::install::app_data_dir().join("exports");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cell = |v: &str| format!("\"{}\"", v.replace('"', "\"\""));
    let mut out = String::from("\u{feff}time_utc;action;id;title;detail\r\n");
    for e in &s.history { out += &format!("{};{};{};{};{}\r\n", e.at, action_look(e.action, en).2, cell(&e.id), cell(&title_of(&e.id, en)), cell(&e.detail)); }
    let p = dir.join(format!("nexus-historia-{}.csv", state::now().replace([':', '-'], "")));
    std::fs::write(&p, out).map_err(|e| e.to_string())?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_dns_is_validated() {
        let f = |a: [&str; 5]| parse_custom(&a.map(String::from), false);
        assert_eq!(f(["Dom", "192.168.1.2", "", "fd00::1", ""]).unwrap().servers.ipv6.len(), 1);
        for bad in [["", "1.1.1.1", "", "", ""], ["x", "", "", "", ""], ["x", "1.1.1", "", "", ""], ["x", "0.0.0.0", "", "", ""], ["x", "1.1.1.1; calc", "", "", ""]] { assert!(f(bad).is_err()); }
    }
    #[test]
    fn local_time_keeps_the_instant() {
        TZ_OFFSET_MIN.store(60, Ordering::Relaxed);
        assert_eq!(local_time("2026-12-31T23:30:00Z"), "01.01.2027 00:30");
        assert_eq!(local_time("zażółć gęślą jaźń"), "zażółć gęślą jaźń");
    }
}
