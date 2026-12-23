//! Saving what is switched on in NEXUS to a file, and loading such a file with a preview and an undo.
use super::*;
use crate::{agent::{self, Ask}, config::{self, Config, Gpu, Program, Undo}, dns::{self, Preset}, games, gputune, nvidia, scripts::{self, Script}, tweaks::{defs::{self, Tweak}, engine::Live, state}};
use std::path::PathBuf;

/// The parts a file consists of; each can be left out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part { Look, Program, Tweaks, Library, Dns, Shaders, Fans, Gpu }
const PARTS: [Part; 8] = [Part::Look, Part::Program, Part::Tweaks, Part::Library, Part::Dns, Part::Shaders, Part::Fans, Part::Gpu];
impl Part {
    fn look(self, en: bool) -> (&'static str, Color32, &'static str) {
        match (self, en) {
            (Part::Look, false) => ("🎨", PURPLE, "Wygląd"), (Part::Look, true) => ("🎨", PURPLE, "Appearance"),
            (Part::Program, false) => ("⚙", GRAY, "Ustawienia programu"), (Part::Program, true) => ("⚙", GRAY, "Program settings"),
            (Part::Tweaks, false) => ("🎚", GREEN, "Tweaki"), (Part::Tweaks, true) => ("🎚", GREEN, "Tweaks"),
            (Part::Library, false) => ("📚", BLUE, "Biblioteka"), (Part::Library, true) => ("📚", BLUE, "Tweak library"),
            (Part::Dns, _) => ("🌐", TEAL, "DNS"),
            (Part::Shaders, false) => ("🖥", MINT, "Pamięć shaderów bez limitu"), (Part::Shaders, true) => ("🖥", MINT, "Unlimited shader cache"),
            (Part::Fans, false) => ("🌀", INDIGO, "Krzywa wentylatorów"), (Part::Fans, true) => ("🌀", INDIGO, "Fan curve"),
            (Part::Gpu, false) => ("⚡", PINK, "Podkręcanie karty"), (Part::Gpu, true) => ("⚡", PINK, "GPU overclocking"),
        }
    }
}

/// One thing in a part, with what will happen to it here.
#[derive(Clone)]
struct Item { title: String, note: Option<(&'static str, Color32)>, warning: Option<String> }
/// A part ready to show. `usable`: there is something to save or to do.
#[derive(Clone)]
struct Shown { part: Part, about: String, items: Vec<Item>, usable: bool }

struct Incoming { config: Config, name: String, dropped: usize, shown: Vec<Shown>, on: [bool; 8] }

pub struct ConfigUi {
    /// This computer's configuration. Collecting it takes over 100 ms, so it is read once per visit to the page.
    mine: Option<(Config, Vec<Shown>)>,
    /// Parts to save.
    on: [bool; 8],
    raw: bool,
    open: Option<Part>,
    picking: Option<Receiver<Option<PathBuf>>>,
    /// The file to write once the user has named it.
    writing: Option<Config>,
    incoming: Option<Incoming>,
    undo: Option<Option<Undo>>,
    /// What the last loading or undo did, line by line.
    report: Vec<String>,
}
impl Default for ConfigUi { fn default() -> Self { ConfigUi { mine: None, on: [true; 8], raw: false, open: None, picking: None, writing: None, incoming: None, undo: None, report: vec![] } } }

/// Everything that needs time or administrator rights, done off the UI thread.
struct Work { tweaks: Vec<String>, scripts: Vec<&'static Script>, dns: Option<&'static Preset>, shaders: bool, gpu: Option<Gpu> }

fn line(out: &mut Vec<String>, what: &str, r: Result<String, String>) { out.push(match r { Ok(t) => format!("✔ {}: {}", tx(what), tx(t)), Err(e) => format!("✖ {}: {}", tx(what), tx(e)) }); }
fn run_scripts(list: &[&'static Script], undo: bool, out: &mut Vec<String>) {
    let done = scripts::run(list, undo);
    let _ = scripts_ui::remember(&done, undo);
    for o in &done { line(out, scripts::find(o.id).map_or(o.id, |s| s.title()), o.result.as_ref().map(|t| truncate(&t.replace('\n', " "), 200)).map_err(|e| truncate(&e.replace('\n', " "), 200))); }
}

/// What is left to do here: things that are already on stay as they are, so the undo won't switch them off.
fn work(c: Config, live: &[(&Tweak, Live)]) -> Work {
    Work {
        tweaks: c.tweaks.iter().filter(|id| live.iter().any(|(t, l)| t.id == **id && matches!(l, Live::Inactive | Live::Drifted))).cloned().collect(),
        scripts: c.scripts().into_iter().filter(|s| !s.can_undo()).collect(),
        dns: c.dns.as_deref().and_then(config::preset),
        shaders: c.shader_cache && !unlimited(),
        gpu: c.gpu,
    }
}

/// Goes through the parts one by one; a failure of one doesn't stop the others. The way back is on the disk before each.
fn load_in(w: Work, mut undo: Undo) -> Vec<String> {
    let mut out = vec![];
    if !w.tweaks.is_empty() {
        undo.tweaks = w.tweaks.clone();
        let (mut on, mut failed) = (vec![], vec![]);
        let r = undo.save().and_then(|_| with_engine(|e| { (on, failed) = e.apply_each(&w.tweaks)?; Ok(format!("Zastosowano i sprawdzono: {}.", on.len())) }));
        line(&mut out, "Tweaki", r);
        for (id, why) in failed { line(&mut out, defs::find(&id).map_or(id.as_str(), |t| t.title(crate::lang::current() != crate::lang::Lang::Pl)), Err(why)); }
    }
    // before the library: one of its changes restarts the network card
    if let Some(p) = w.dns {
        line(&mut out, "DNS", dns::adapters().and_then(|a| a.into_iter().find(|a| a.gateway).ok_or_else(|| "Brak karty sieciowej z internetem. DNS nie został zmieniony.".into())).and_then(|a| {
            let before = state::load(&state::default_path())?.dns.get(&a.guid).map(|e| (e.preset.clone(), e.after.clone()));
            undo.dns = Some((a.guid.clone(), a.name.clone(), before));
            undo.save()?;
            with_engine(|e| tweaks_ui::switch_dns(e, &a, &p.name, p.servers.clone()))
        }));
    }
    if !w.scripts.is_empty() {
        undo.library = w.scripts.iter().map(|s| s.id.to_string()).collect();
        match undo.save() { Ok(()) => run_scripts(&w.scripts, false, &mut out), Err(e) => line(&mut out, "Biblioteka", Err(e)) }
    }
    if w.shaders {
        undo.shader_cache = true;
        line(&mut out, "Pamięć shaderów bez limitu", undo.save().and_then(|_| nvidia::set_shader_cache(true)).map(|_| "Gotowe.".into()));
    }
    if let Some(g) = w.gpu { line(&mut out, "Podkręcanie karty", set_card(g, &mut undo)); }
    out
}

fn set_card(g: Gpu, undo: &mut Undo) -> Result<String, String> {
    let card = gputune::read()?;
    if card.name != g.card { return Err("Ten wynik jest dla innego modelu karty.".into()); }
    let mut m = gputune::load();
    if m.froze_at.is_some_and(|f| g.change.core.is_some_and(|c| c >= f)) { return Err("Ten komputer zawiesił się już przy niższym zegarze karty. Puść własne szukanie.".into()); }
    let mut found = g.found();
    // the same model from another maker may have a lower power limit
    found.change.power = found.change.power.and_then(|p| card.power.map(|r| p.clamp(r.min, r.max)));
    undo.gpu = Some((gputune::current()?, m.found.take()));
    undo.save()?;
    agent::ask(Ask::Gpu(found.change))?;
    m.found = Some(found);
    gputune::save(&m)?;
    Ok("Ustawione do następnego restartu. Sprawdź kartę testem stabilności.".into())
}

fn take_back(undo: Undo) -> Vec<String> {
    let mut out = vec![];
    if !undo.tweaks.is_empty() { line(&mut out, "Tweaki", with_engine(|e| e.revert(&undo.tweaks))); }
    let list: Vec<&'static Script> = undo.library.iter().filter_map(|id| scripts::find(id)).filter(|s| s.can_undo()).collect();
    if !list.is_empty() { run_scripts(&list, true, &mut out); }
    if let Some((guid, name, before)) = undo.dns {
        line(&mut out, "DNS", with_engine(|e| match &before { Some((preset, servers)) => e.apply_dns(&guid, &name, preset, servers), None => e.revert_dns(&guid) }));
    }
    if undo.shader_cache { line(&mut out, "Pamięć shaderów bez limitu", nvidia::set_shader_cache(false).map(|_| "Cofnięto.".into())); }
    if let Some((change, found)) = undo.gpu {
        line(&mut out, "Podkręcanie karty", (|| {
            let mut m = gputune::load();
            // after a restart the card is already back at its factory settings
            if m.found.as_ref().is_some_and(|f| f.imported) && gputune::read().is_ok_and(|c| m.found.as_ref().is_some_and(|f| gputune::active(&f.change, &c))) { agent::ask(Ask::Gpu(change))?; }
            if m.found.as_ref().is_none_or(|f| f.imported) { m.found = found; gputune::save(&m)?; }
            Ok("Cofnięto.".into())
        })());
    }
    if !out.iter().any(|l| l.starts_with('✖')) { Undo::forget(); }
    if out.is_empty() { out.push(format!("✔ {}", tx("Cofnięto."))); }
    out
}

fn unlimited() -> bool { nvidia::shader_cache().is_ok_and(|v| v == Some(nvidia::UNLIMITED)) }

/// Only the parts that are switched on.
fn keep(c: &Config, on: &[bool; 8]) -> Config {
    let mut c = c.clone();
    for (p, on) in PARTS.iter().zip(on) {
        if *on { continue; }
        match p { Part::Look => c.look = None, Part::Program => c.program = None, Part::Tweaks => c.tweaks.clear(), Part::Library => c.library.clear(), Part::Dns => c.dns = None, Part::Shaders => c.shader_cache = false, Part::Fans => c.fans = None, Part::Gpu => c.gpu = None }
    }
    c
}

impl App {
    /// Describes a configuration part by part. For a loaded file it also says what each thing would do on this computer.
    fn describe_config(&mut self, c: &Config, loading: bool) -> Vec<Shown> {
        let en = self.lang_en;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        let plain = |title: String| Item { title, note: None, warning: None };
        let (new, already, never) = ((tr("Zostanie włączone", "Will be turned on"), GREEN), (tr("Już aktywne", "Already active"), BLUE), (tr("Nie na tym Windows", "Not on this Windows"), GRAY));
        let card = self.card_name();
        let nvidia = card.is_some();
        let none = tr("Nic włączonego w NEXUSIE", "Nothing turned on in NEXUS");
        let counted = |items: &[Item], new: &'static str| {
            let todo = items.iter().filter(|i| i.note.is_some_and(|n| n.0 == new)).count();
            if !loading { return if items.is_empty() { none.to_string() } else { format!("{} {}", tr("Włączonych:", "Turned on:"), items.len()) }; }
            format!("{} {todo} · {} {}", tr("Do włączenia:", "To turn on:"), tr("bez zmian:", "no change:"), items.len() - todo)
        };
        PARTS.iter().filter_map(|&part| {
            let mut s = Shown { part, about: String::new(), items: vec![], usable: true };
            match part {
                Part::Look => {
                    let l = c.look?;
                    let t = l.theme();
                    s.about = format!("{}: {}", tx(tr("Motyw", "Theme")), tx(if en { t.en } else { t.pl }));
                    if !l.glow { s.about += &format!(", {}", tx(tr("bez poświaty", "no glow"))); }
                    if !l.motion { s.about += &format!(", {}", tx(tr("nieruchome tło", "still background"))); }
                }
                Part::Program => { c.program.as_ref()?; s.about = tr("Zasobnik, cotygodniowa kontrola, overlay i wyciszanie powiadomień w grach", "Tray, weekly check-up, overlay and silencing notifications in games").into(); }
                Part::Tweaks => {
                    let live = self.tweak_states();
                    s.items = c.tweaks.iter().filter_map(|id| {
                        let (t, l) = live.iter().find(|(t, _)| t.id == *id)?;
                        let note = match l { Live::Inactive | Live::Drifted => new, Live::AppliedByNexus | Live::External => already, Live::Unsupported | Live::Unknown(_) => never };
                        Some(Item { title: t.title(en).into(), note: loading.then_some(note), warning: t.warning(en).filter(|_| loading && note == new).map(Into::into) })
                    }).collect();
                }
                Part::Library => s.items = c.scripts().into_iter().map(|x| Item { title: x.title().into(), note: loading.then_some(if x.can_undo() { already } else { new }), warning: x.warning.filter(|_| loading && !x.can_undo()).map(Into::into) }).collect(),
                Part::Dns => match &c.dns { Some(n) => s.about = n.clone(), None => { s.about = tr("Nieustawiony w NEXUSIE albo własny adres. Własnego nie zapisujemy w pliku.", "Not set in NEXUS, or your own address. Your own one isn't saved in the file.").into(); s.usable = false; } },
                Part::Shaders => { if !c.shader_cache { return None; } s.usable = !loading || nvidia; s.about = if s.usable { tr("Ustawienie sterownika NVIDIA", "NVIDIA driver setting") } else { tr("Tylko dla kart NVIDIA", "NVIDIA cards only") }.into(); }
                Part::Fans => { c.fans.as_ref()?; s.usable = !loading || nvidia; s.about = if s.usable { tr("Sama krzywa. Sterowanie włączasz osobno w zakładce Wentylatory.", "Only the curve. You turn the control on separately under Fans.") } else { tr("Tylko dla kart NVIDIA", "NVIDIA cards only") }.into(); }
                Part::Gpu => {
                    let g = c.gpu.as_ref()?;
                    s.usable = !loading || card.as_ref() == Some(&g.card);
                    s.about = if s.usable { format!("{} · {}", g.card, gaming_ui::describe(&g.change, en)) } else { format!("{} {}", tr("Wynik jest dla innej karty:", "This result is for another card:"), g.card) };
                    if loading && s.usable { s.items.push(Item { warning: Some(tr("Każdy egzemplarz karty znosi co innego, nawet w tym samym modelu. Jeśli to nie Twoja karta, puść lepiej własne szukanie.", "Every card tolerates something else, even the same model. If this isn't your own card, better run your own search.").into()), ..plain(g.card.clone()) }); }
                }
            }
            if matches!(part, Part::Tweaks | Part::Library) {
                s.about = counted(&s.items, new.0);
                s.usable = if loading { s.items.iter().any(|i| i.note == Some(new)) } else { !s.items.is_empty() };
                if loading && s.items.is_empty() { return None; }
            }
            if loading && part == Part::Dns && c.dns.is_none() { return None; }
            Some(s)
        }).collect()
    }

    pub(super) fn my_config(&mut self) -> Config {
        let state = state::load(&state::default_path()).unwrap_or_default();
        let fans = self.fan_curve();
        let found = gputune::load().found;
        let tweaks = self.tweak_states().into_iter().filter(|(_, l)| matches!(l, Live::AppliedByNexus | Live::External)).map(|(t, _)| t.id.clone()).collect();
        Config::collect(&state, tweaks, |s| s.can_undo(), self.settings.look, &self.settings, &fans, found.as_ref(), unlimited())
    }

    pub(super) fn pick_config(&mut self, ctx: &egui::Context) { self.ask_file(ctx, None); }
    fn ask_file(&mut self, ctx: &egui::Context, save: Option<Config>) {
        if self.cf.picking.is_some() { return; }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let title = crate::lang::tx(if save.is_some() { self.tr("Zapisz konfigurację", "Save the configuration") } else { self.tr("Wybierz plik konfiguracji", "Choose a configuration file") });
        let name = save.is_some().then(|| format!("{}.{}", crate::lang::tx(self.tr("Moja konfiguracja", "My configuration")), config::EXTENSION));
        self.cf.writing = save;
        thread::spawn(move || { let _ = tx.send(games::pick_file(&title, config::EXTENSION, name.as_deref())); ctx.request_repaint(); });
        self.cf.picking = Some(rx);
    }

    /// Opens a file for the preview. Nothing changes until the user agrees.
    pub(super) fn open_config(&mut self, path: &std::path::Path) {
        self.tab = Page::Config;
        match Config::open(path) {
            Ok((config, dropped)) => {
                self.tw.refresh();
                let shown = self.describe_config(&config, true);
                // clocks from another card are never on by themselves
                let on = PARTS.map(|p| p != Part::Gpu && shown.iter().any(|s| s.part == p && s.usable));
                self.cf.report.clear();
                self.cf.open = None;
                self.cf.incoming = Some(Incoming { config, name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(), dropped, shown, on });
            }
            Err(e) => self.notify(Level::Err, self.tr("Plik konfiguracji", "Configuration file"), &e),
        }
    }

    /// Called every frame: an answer from the file window, or a file dropped on NEXUS.
    pub(super) fn poll_config(&mut self, ctx: &egui::Context) {
        if self.tab != Page::Config { self.cf.mine = None; }
        if let Some(r) = self.cf.picking.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.cf.picking = None;
            match (r, self.cf.writing.take()) {
                (Some(path), Some(c)) => match c.save(&path) {
                    Ok(()) => { let _ = hidden_command("explorer.exe").arg("/select,").arg(&path).spawn(); self.notify(Level::Ok, self.tr("Zapisano konfigurację", "Configuration saved"), &path.display().to_string()); }
                    Err(e) => self.notify(Level::Err, self.tr("Plik konfiguracji", "Configuration file"), &e),
                },
                (Some(path), None) => self.open_config(&path),
                _ => {}
            }
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(config::EXTENSION))));
        if let Some(p) = dropped.filter(|_| self.bg_task.is_none()) { self.open_config(&p); }
    }

    fn take_program(&mut self, p: &Program) -> Result<(), String> {
        let s = &mut self.settings;
        (s.close_to_tray, s.auto_checkup, s.overlay_tint, s.overlay_refract) = (p.close_to_tray, p.auto_checkup, p.overlay_tint, p.overlay_refract);
        (self.overlay_tint, self.overlay_refract) = (p.overlay_tint, p.overlay_refract);
        self.settings.save().map_err(|e| e.to_string())?;
        let (quiet, eco) = (p.quiet_games, p.eco_apps.clone());
        self.change_state(move |s| { s.quiet_games = quiet; s.eco_apps = eco; })
    }

    fn apply_config(&mut self, ctx: &egui::Context) {
        let Some(i) = self.cf.incoming.take() else { return };
        let c = keep(&i.config, &i.on);
        let mine = self.my_config();
        let undo = Undo { look: c.look.and(mine.look), program: c.program.as_ref().and(mine.program), fans: c.fans.as_ref().map(|_| self.fan_curve()), ..Default::default() };
        if let Err(e) = undo.save() { self.notify(Level::Err, self.tr("Plik konfiguracji", "Configuration file"), &e); self.cf.incoming = Some(i); return; }
        let mut now = vec![];
        if let Some(l) = c.look { self.set_look(ctx, l); line(&mut now, "Wygląd", Ok("Gotowe.".into())); }
        if let Some(p) = &c.program { let r = self.take_program(p); line(&mut now, "Ustawienia programu", r.map(|_| "Gotowe.".into())); }
        if let Some(f) = &c.fans { let r = self.take_curve(f.clone()); line(&mut now, "Krzywa wentylatorów", r.map(|_| "Gotowe.".into())); }
        let work = work(c, &self.tweak_states());
        self.spawn_task(self.tr("Wczytywanie konfiguracji…", "Loading the configuration…").into(), BgKind::Config, vec![], move || { now.extend(load_in(work, undo)); Ok(now.join("\n")) });
    }

    fn undo_config(&mut self, ctx: &egui::Context, u: Undo) {
        if let Some(l) = u.look { self.set_look(ctx, l); }
        let mut now = vec![];
        if let Some(p) = &u.program { if let Err(e) = self.take_program(p) { line(&mut now, "Ustawienia programu", Err(e)); } }
        if let Some(f) = &u.fans { if let Err(e) = self.take_curve(f.clone()) { line(&mut now, "Krzywa wentylatorów", Err(e)); } }
        self.spawn_task(self.tr("Cofanie wczytanej konfiguracji…", "Undoing the loaded configuration…").into(), BgKind::Config, vec![], move || { now.extend(take_back(u)); Ok(now.join("\n")) });
    }

    /// Called when loading or undoing ends.
    pub(super) fn config_done(&mut self, r: Result<String, String>) {
        let (Ok(text) | Err(text)) = r;
        self.cf.report = text.lines().map(String::from).collect();
        (self.cf.mine, self.cf.undo) = (None, None);
        self.tw.refresh();
        self.sc.forget_runs();
        self.gm.forget_card();
        let failed = self.cf.report.iter().filter(|l| l.starts_with('✖')).count();
        for l in self.cf.report.clone() { self.log(if l.starts_with('✖') { Level::Err } else { Level::Ok }, l.trim_start_matches(['✔', '✖', ' '])); }
        let title = self.tr("Plik konfiguracji", "Configuration file");
        if failed == 0 { self.toast(Level::Ok, title, self.tr("Gotowe.", "Done.")); } else { self.toast(Level::Warn, title, self.tr("Część rzeczy się nie udała. Zobacz listę.", "Some things failed. See the list.")); }
        self.recheck(failed == 0);
    }

    /// The parts with their switches; returns the one whose list was clicked.
    fn config_parts(ui: &mut Ui, id: &str, shown: &[Shown], on: &mut [bool; 8], open: Option<Part>, en: bool) -> Option<Part> {
        let mut clicked = None;
        group(ui, Id::new(id), |ui| {
            let last = shown.len().saturating_sub(1);
            for (n, s) in shown.iter().enumerate() {
                let (icon, color, title) = s.part.look(en);
                let i = PARTS.iter().position(|p| *p == s.part).unwrap_or(0);
                let (is_open, more) = (open == Some(s.part), !s.items.is_empty() && s.part != Part::Gpu);
                let r = row(ui, RowSpec { icon, color, title, subtitle: &s.about, sep: n < last && !is_open, clickable: more }, |ui| {
                    let mut off = false;
                    toggle(ui, if s.usable { &mut on[i] } else { &mut off }, s.usable);
                    if more { ui.label(RichText::new(if is_open { "⌄" } else { "›" }).color(MUTED).size(16.0)); }
                });
                if more && r.clicked() { clicked = Some(s.part); }
                let warnings = s.part == Part::Gpu && on[i];
                if !(is_open || warnings) { continue; }
                Frame::new().inner_margin(Margin { left: 58, right: 18, top: 2, bottom: 10 }).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for item in &s.items {
                        if !warnings {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&item.title).size(14.0));
                                if let Some((t, c)) = item.note { row_badge(ui, t, c); }
                            });
                        }
                        if let Some(w) = &item.warning { callout(ui, ORANGE, "⚠", w); }
                    }
                });
            }
        });
        clicked
    }

    pub(super) fn page_config(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        let ctx = ui.ctx().clone();
        match std::mem::take(&mut self.tw.test) { 1 => self.apply_config(&ctx), 2 => if let Some(u) = Undo::load() { self.undo_config(&ctx, u) }, _ => {} }
        page_header(ui, Page::Config, if en { "Configuration file" } else { "Plik konfiguracji" }, if en { "Move your settings to another PC or send them to a friend. No account and no internet needed." } else { "Przenieś swoje ustawienia na inny komputer albo wyślij je znajomemu. Bez konta i bez internetu." });
        let free = !self.locked() && !self.config_blocked() && self.cf.picking.is_none();
        if let Some(mut i) = self.cf.incoming.take() {
            section(ui, &i.name);
            if i.dropped > 0 { callout(ui, ORANGE, "⚠", &if en { format!("Skipped things this version of NEXUS doesn't know or allow: {}.", i.dropped) } else { format!("Pominięto rzeczy, których ta wersja NEXUS nie zna albo nie dopuszcza: {}.", i.dropped) }); ui.add_space(6.0); }
            if let Some(p) = Self::config_parts(ui, "cfg_in", &i.shown, &mut i.on, self.cf.open, en) { self.cf.open = (self.cf.open != Some(p)).then_some(p); }
            ui.add_space(8.0);
            callout(ui, BLUE, "ℹ", if en { "Nothing has changed yet. NEXUS saves the previous values first, so you can undo it all. Windows may ask for approval a few times." } else { "Na razie nic się nie zmieniło. NEXUS najpierw zapisze poprzednie wartości, więc wszystko da się cofnąć. Windows może kilka razy zapytać o zgodę." });
            ui.add_space(10.0);
            let (mut go, mut close) = (false, false);
            ui.horizontal(|ui| {
                go = button(ui, if en { "Apply selected" } else { "Zastosuj zaznaczone" }, Btn::Primary, free && i.shown.iter().any(|s| s.usable && i.on[PARTS.iter().position(|p| *p == s.part).unwrap_or(0)])).clicked();
                close = button(ui, if en { "Cancel" } else { "Anuluj" }, Btn::Ghost, true).clicked();
            });
            if !close { self.cf.incoming = Some(i); }
            if go { self.apply_config(&ctx); }
            return;
        }
        if !self.cf.report.is_empty() {
            section(ui, if en { "Result" } else { "Wynik" });
            card(ui, Id::new("cfg_report"), |ui| {
                ui.set_width(ui.available_width());
                for l in &self.cf.report { let (color, text) = match l.strip_prefix("✖ ") { Some(t) => (RED, t), None => (GREEN, l.trim_start_matches("✔ ")) }; bullet(ui, color, if color == RED { "✖" } else { "✔" }, text); }
            });
            ui.add_space(6.0);
        }
        if self.cf.undo.is_none() { self.cf.undo = Some(Undo::load()); }
        if let Some(Some(u)) = self.cf.undo.clone() {
            let mut back = false;
            group(ui, Id::new("cfg_undo"), |ui| { row(ui, RowSpec { icon: "↩", color: ORANGE, title: if en { "Undo the last loaded file" } else { "Cofnij ostatnio wczytany plik" }, subtitle: if en { "Brings back what was here before it." } else { "Przywraca to, co było tu przed nim." }, sep: false, clickable: false }, |ui| { back = button(ui, if en { "Undo" } else { "Cofnij" }, Btn::Ghost, free).clicked(); }); });
            if back { self.undo_config(&ctx, u); }
        }

        if self.cf.mine.is_none() && self.bg_task.is_none() {
            let c = self.my_config();
            let shown = self.describe_config(&c, false);
            self.cf.mine = Some((c, shown));
        }
        section(ui, if en { "Save to a file" } else { "Zapisz do pliku" });
        let Some((mine, shown)) = self.cf.mine.take() else { return };
        if let Some(p) = Self::config_parts(ui, "cfg_out", &shown, &mut self.cf.on, self.cf.open, en) { self.cf.open = (self.cf.open != Some(p)).then_some(p); }
        ui.add_space(8.0);
        let chosen = keep(&mine, &self.cf.on);
        self.cf.mine = Some((mine, shown));
        let text = chosen.text();
        callout(ui, GREEN, "🔒", if en { "The file is anonymous: it has no PC or account name, no folders, dates or serial numbers. Your list of games isn't saved either, because it would show your folders." } else { "Plik jest anonimowy: nie ma w nim nazwy komputera ani konta, folderów, dat i numerów seryjnych. Lista gier też się nie zapisuje, bo pokazałaby Twoje foldery." });
        ui.add_space(10.0);
        let mut save = false;
        ui.horizontal(|ui| {
            save = button(ui, if en { "Save file…" } else { "Zapisz plik…" }, Btn::Primary, free && self.cf.on.iter().any(|x| *x)).clicked();
            if button(ui, if self.cf.raw { if en { "Hide the contents" } else { "Ukryj zawartość" } } else if en { "Show the contents" } else { "Pokaż zawartość" }, Btn::Ghost, true).clicked() { self.cf.raw ^= true; }
            ui.label(RichText::new(format!("{:.1} KB", text.len() as f32 / 1024.0)).color(MUTED).size(13.0));
        });
        if self.cf.raw { ui.add_space(6.0); scripts_ui::code_block(ui, "cfg_raw", &text, 260.0); }
        if save { self.ask_file(&ctx, Some(chosen)); }

        ui.add_space(8.0);
        section(ui, if en { "Load from a file" } else { "Wczytaj z pliku" });
        let mut load = false;
        card(ui, Id::new("cfg_load"), |ui| {
            ui.set_width(ui.available_width());
            body_text(ui, if en { "Choose a file or drop it on this window. First you'll see what's inside and pick what you want. The file can only turn on things NEXUS already has, so it can't run anything foreign." } else { "Wybierz plik albo upuść go na to okno. Najpierw zobaczysz, co jest w środku, i wybierzesz, co chcesz. Plik może włączyć tylko to, co NEXUS już ma, więc nie uruchomi niczego obcego." });
            ui.add_space(4.0);
            load = button(ui, if en { "Choose a file…" } else { "Wybierz plik…" }, Btn::Primary, free).clicked();
        });
        if load { self.pick_config(&ctx); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tweaks::{engine::{self, DnsSystem}, defs::RegValue, system::{self, System, Windows}};

    fn live() -> Vec<(&'static Tweak, Live)> {
        let state = state::load(&state::default_path()).unwrap();
        defs::all().iter().map(|t| (t, engine::live(&Windows::default(), system::os_build(), t, &state))).collect()
    }
    fn values() -> Vec<(String, Result<RegValue, String>)> {
        let build = system::os_build();
        defs::all().iter().filter(|t| t.supports(build)).flat_map(|t| t.ops(build).into_iter().map(|o| (t.id.clone(), Windows::default().read(&o.at))).collect::<Vec<_>>()).collect()
    }

    /// Everything the library changes in the test below touch.
    fn library_values() -> String {
        let code = r#"[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ProgressPreference = 'SilentlyContinue'
powercfg /getactivescheme
$n = 0; powercfg /qh SCHEME_CURRENT | Select-String '0x[0-9a-f]{8}' | ForEach-Object { $n++; "power $n $($_.Matches[0].Value)" }
"pua $((Get-MpPreference).PUAProtection)"
foreach ($n in 'SMB1Protocol', 'SMB1Protocol-Client', 'SMB1Protocol-Server') { "$n $((Get-WindowsOptionalFeature -Online -FeatureName $n).State)" }
foreach ($k in 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer|SmartScreenEnabled', 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System|EnableSmartScreen', 'HKCU:\Software\Microsoft\Multimedia\Audio|UserDuckingPreference') {
    $path, $name = $k.Split('|'); "$name '$((Get-ItemProperty $path -ErrorAction SilentlyContinue).$name)'" }"#;
        String::from_utf8_lossy(&crate::powershell_command().args(["-NoProfile", "-NonInteractive", "-Command", code]).output().unwrap().stdout).replace('\r', "")
    }

    /// Loads a file into a real Windows and takes it back. It changes the system, so it runs only on GitHub's
    /// throwaway computers, before every release.
    #[test]
    #[ignore]
    fn a_file_is_loaded_and_taken_back_for_real() {
        assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"), "this test changes Windows settings");
        let adapter = dns::adapters().unwrap().into_iter().find(|a| a.gateway).unwrap();
        let (values_before, dns_before, library_before) = (values(), dns::WindowsDns.read_dns(&adapter.guid).unwrap(), library_values());
        println!("build {}\n{}", system::os_build(), library_before.lines().filter(|l| !l.starts_with("power ")).collect::<Vec<_>>().join("\n"));
        let ids: Vec<&str> = live().iter().filter(|(_, l)| *l == Live::Inactive).map(|(t, _)| t.id.as_str()).collect();
        let library = ["pcie_power", "usb_suspend_off", "power_high", "pua_on", "ducking_off", "smartscreen_on", "smb1_off"];
        println!("{} tweaks: {ids:?}", ids.len());
        assert!(ids.len() >= 30);
        let text = serde_json::json!({ "nexus_config": 1, "tweaks": ids, "library": library, "dns": "Cloudflare" }).to_string();
        let (config, dropped) = Config::parse(&text).unwrap();
        assert_eq!(dropped, 0);

        let t = std::time::Instant::now();
        let out = load_in(work(config, &live()), Undo::default());
        println!("LOADED in {:.0?}\n{}", t.elapsed(), out.join("\n"));
        let undo = Undo::load().unwrap();
        let on = live().iter().filter(|(t, l)| ids.contains(&t.id.as_str()) && *l == Live::AppliedByNexus).count();
        let dns_on = dns::WindowsDns.read_dns(&adapter.guid).unwrap();
        let library_on = library_values();
        let scripts_on: Vec<&str> = library.into_iter().filter(|id| scripts::find(id).unwrap().can_undo()).collect();

        // first bring everything back, then judge
        let back = take_back(undo);
        println!("TAKEN BACK after {:.0?}\n{}\nlibrary changes that were on: {scripts_on:?}", t.elapsed(), back.join("\n"));
        assert!(out.iter().chain(&back).all(|l| l.starts_with('✔')));
        // a change that is already in place leaves nothing to undo
        assert!(on == ids.len() && scripts_on.len() >= 4 && library_on != library_before);
        assert_eq!(dns_on.ipv4, config::preset("Cloudflare").unwrap().servers.ipv4);
        for (a, b) in values_before.iter().zip(values()) { assert_eq!(*a, b); }
        assert_eq!(dns::WindowsDns.read_dns(&adapter.guid).unwrap(), dns_before);
        assert_eq!(library_values(), library_before);
        assert!(library.iter().all(|id| !scripts::find(id).unwrap().can_undo()) && Undo::load().is_none());
    }

    /// Opens both file windows: `cargo test -- --ignored --nocapture file_windows_here`.
    #[test]
    #[ignore]
    fn file_windows_here() {
        println!("SAVED {:?}", games::pick_file("NEXUS test 1", config::EXTENSION, Some("Moja konfiguracja.nexus")));
        println!("OPENED {:?}", games::pick_file("NEXUS test 2", config::EXTENSION, None));
    }
}
