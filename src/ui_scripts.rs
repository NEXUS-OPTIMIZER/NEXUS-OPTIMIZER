//! The script window: what an item does, its whole script, Run and Undo, and the result.
use super::*;
use crate::scripts::{self, Fix, Kind as ScriptKind, Line, Outcome, Problem, Script, Target, Verdict};
use std::sync::atomic::AtomicUsize;

#[derive(Clone, Copy)]
enum Runs {
    Script(&'static Script),
    /// A tweak runs through the engine, after its own confirmation.
    Tweak(&'static str),
    /// Only shows the result of a batch.
    Nothing,
}

struct View { title: String, about: String, warning: Option<String>, code: String, undo_code: Option<String>, admin: bool, file: String, runs: Runs }

/// An automatic check-up under way.
struct Checkup { done: Arc<AtomicUsize>, total: usize, stop: Arc<AtomicBool>, secs: f32, started: std::time::Instant, quiet: bool }

#[derive(Default)]
pub struct ScriptsUi {
    checkup: Option<Checkup>,
    /// Checks to repeat once the running repair is finished.
    recheck: Vec<&'static Script>,
    fix_all: bool,
    view: Option<View>,
    show_undo: bool,
    /// Whether the running or last run was an undo.
    undoing: bool,
    result: Option<Result<String, String>>,
    /// Last run of each script; `None` until read and after every run.
    pub(super) runs: Option<scripts::Runs>,
    /// The one restart for all changes that need it.
    pub(super) restart: super::restart_ui::RestartUi,
    /// Start and expected length of the running task.
    started: Option<(std::time::Instant, f32)>,
    /// The running check-up is the weekly one.
    weekly: bool,
    /// App time (s) from which the weekly check-up may start; `None` until set, infinity once decided.
    weekly_from: Option<f64>,
}

/// The weekly check-up waits this long after NEXUS starts, so it never slows the start down.
const WEEKLY_DELAY: f64 = 180.0;
const WEEK: i64 = 7 * 86_400;
/// When the weekly check-up is due: never ran, or the newest check result is a week old.
fn weekly_due(newest: Option<&str>, now: i64) -> bool { newest.is_none_or(|at| at < crate::tweaks::state::iso_utc(now - WEEK).as_str()) }

pub(super) fn kind_look(k: ScriptKind, en: bool) -> (&'static str, Color32, &'static str) {
    match k {
        ScriptKind::Check => ("🔍", PURPLE, if en { "Checks, changes nothing" } else { "Sprawdza, niczego nie zmienia" }),
        ScriptKind::Change => ("⚡", GREEN, if en { "Makes a change" } else { "Wykonuje zmianę" }),
        ScriptKind::Open => ("↗", BLUE, if en { "Opens the right window" } else { "Otwiera właściwe okno" }),
        ScriptKind::Restart => ("♻", ORANGE, if en { "Needs a restart" } else { "Wymaga restartu" }),
    }
}

/// Kind of a library item, for its icon and the filter.
pub(super) fn kind_of(t: Target) -> ScriptKind { match t { Target::Script(s) => s.kind, Target::Tweak(_) | Target::UndoLast => ScriptKind::Change } }

fn fix_title(f: Fix, en: bool) -> &'static str { match f { Fix::Script(s) => s.title(), Fix::Tweak(id) => crate::tweaks::defs::find(id).map_or(id, |t| t.title(en)) } }

/// A result the way people read it: what it means on top, then every finding on its own line, a problem with its
/// repair. The text as the script printed it stays under "Technical details". Returns the repair that was clicked.
fn friendly_result(ui: &mut Ui, id: &str, text: &str, ok: bool, check: bool, en: bool) -> Option<(Fix, String)> {
    let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
    let items = scripts::lines(text);
    let bad = items.iter().filter(|l| matches!(l, Line::Bad(..))).count();
    let good = items.iter().any(|l| matches!(l, Line::Good(_)));
    let (icon, color, title, sub): (&str, Color32, String, &str) = if !ok {
        ("✖", RED, tr("Nie udało się", "It didn't work").into(), tr("Niżej jest powód. Możesz spróbować jeszcze raz.", "The reason is below. You can try again."))
    } else if bad > 0 {
        ("🔧", ORANGE, if en { format!("To improve: {bad}") } else { format!("Do poprawy: {bad}") }, tr("Przy każdym punkcie jest Napraw. NEXUS najpierw pokaże, co dokładnie zrobi.", "Every point has a Fix button. NEXUS first shows exactly what it will do."))
    } else if check && good {
        ("✔", GREEN, tr("Wszystko w porządku", "Everything is fine").into(), tr("Nic nie trzeba robić.", "Nothing needs doing."))
    } else if check {
        ("ℹ", BLUE, tr("Sprawdzone", "Checked").into(), tr("Oto, co NEXUS znalazł. Nic tu nie wymaga naprawy.", "Here is what NEXUS found. Nothing here needs a repair."))
    } else {
        ("✔", GREEN, tr("Gotowe", "Done").into(), tr("Zrobione. Szczegóły niżej.", "Done. Details below."))
    };
    let mut clicked = None;
    Frame::new().fill(alpha(color, 0.10)).stroke(Stroke::new(1.0_f32, alpha(color, 0.30))).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            squircle(ui, icon, color, 42.0);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(heavy(title, 19.0).color(TEXT));
                ui.add(egui::Label::new(RichText::new(sub).size(13.0).color(MUTED)).wrap());
            });
        });
        if items.is_empty() { return; }
        ui.add_space(10.0);
        for (i, item) in items.iter().enumerate() {
            if i > 0 { ui.add_space(6.0); }
            let (mark, mark_color, t, fix, strong) = match item {
                Line::Good(t) => ("✔", GREEN, t, None, true),
                Line::Bad(t, f) => ("⚠", ORANGE, t, *f, true),
                Line::Note(t) => ("•", DIM, t, None, false),
            };
            ui.horizontal_top(|ui| {
                ui.add_sized(vec2(18.0, 18.0), egui::Label::new(RichText::new(mark).color(mark_color).size(14.0)));
                let room = ui.available_width() - if fix.is_some() { 104.0 } else { 0.0 };
                ui.allocate_ui_with_layout(vec2(room, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_min_width(room);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.add(egui::Label::new(RichText::new(tx(t)).size(if strong { 14.5 } else { 13.5 }).color(if strong { TEXT } else { MUTED })).wrap());
                    if let Some(f) = fix { ui.label(RichText::new(format!("{} {}", tr("Naprawa:", "Repair:"), tx(fix_title(f, en)))).size(12.0).color(DIM)); }
                });
                if let Some(f) = fix { if button(ui, tr("Napraw", "Fix"), Btn::Primary, true).clicked() { clicked = Some((f, t.clone())); } }
            });
        }
    });
    ui.add_space(6.0);
    egui::CollapsingHeader::new(RichText::new(tr("Szczegóły techniczne", "Technical details")).size(13.0).color(MUTED)).id_salt((id, "raw")).default_open(false).show(ui, |ui| {
        code_block(ui, id, &scripts::pretty(text), 260.0);
    });
    clicked
}

/// Read-only script text: comments dimmed, scrolls on its own.
pub(super) fn code_block(ui: &mut Ui, id: &str, code: &str, height: f32) {
    Frame::new().fill(Color32::from_black_alpha(130)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::both().id_salt(id).max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            let mut job = LayoutJob::default();
            job.wrap.max_width = f32::INFINITY;
            // results may come from a run in another language
            let shown = if id.starts_with("script_r") || id == "script_last" { tx(code) } else { code.to_string() };
            for l in shown.lines() {
                let color = if l.trim_start().starts_with('#') { DIM } else { TEXT };
                job.append(&format!("{l}\n"), 0.0, egui::TextFormat::simple(FontId::monospace(12.5), color));
            }
            ui.add(egui::Label::new(job).selectable(true).extend());
        });
    });
}

/// "Show script" line that unfolds the code, for confirmation windows.
pub(super) fn code_toggle(ui: &mut Ui, id: &str, code: &str, en: bool) {
    let key = Id::new(("code_open", id));
    let open = ui.ctx().data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    ui.add_space(8.0);
    if pill_button(ui, match (open, en) { (false, false) => "Pokaż skrypt", (false, true) => "Show script", (true, false) => "Ukryj skrypt", (true, true) => "Hide script" }).clicked() { ui.ctx().data_mut(|d| d.insert_temp(key, !open)); }
    if open { ui.add_space(6.0); code_block(ui, id, code, 220.0); }
}

fn report(list: &[Outcome]) -> String {
    list.iter().map(|o| format!("{} {}\n{}", if o.result.is_ok() { "✔" } else { "✖" }, scripts::find(o.id).map_or(o.id, |s| s.title()), scripts::pretty(match &o.result { Ok(t) | Err(t) => t }))).collect::<Vec<_>>().join("\n\n")
}

/// Changes go to the saved history; checks don't change anything worth keeping there.
pub(super) fn remember(list: &[Outcome], undo: bool) -> Result<(), String> {
    // an undo is not a run of the script itself
    let saved = if undo { Ok(()) } else { scripts::save_runs(&scripts::runs_file(), list) };
    use crate::tweaks::state::Action;
    for o in list {
        if scripts::find(o.id).is_none_or(|s| s.kind != ScriptKind::Change) { continue; }
        let (action, text) = match &o.result { Ok(t) => (if undo { Action::Reverted } else { Action::Applied }, t), Err(t) => (Action::Failed, t) };
        let _ = with_engine(|e| e.log(action, &format!("script:{}", o.id), &truncate(&text.replace('\n', "; "), 300)).map(|_| String::new()));
    }
    saved
}

impl ScriptsUi {
    /// The open script is in the old language: close it.
    pub(super) fn forget_view(&mut self) { self.view = None; self.result = None; }
    /// The saved runs changed: read them again.
    pub(super) fn forget_runs(&mut self) { self.runs = None; }
}

impl App {
    /// Opens the script window for a library item or a Smart Scan hint.
    pub(super) fn open_script(&mut self, name: &str) {
        let Some(t) = scripts::target(name) else { return };
        match t {
            // restarting is planned in one place, so several changes share one restart
            Target::Script(s) if scripts::timed_restart(s) => self.plan_restart(s.id == "bios_restart"),
            Target::Script(s) => self.show_script(View {
                title: if name == s.id { s.title().into() } else { name.into() }, about: s.about.into(), warning: s.warning.map(Into::into),
                code: s.code(false), undo_code: s.has_undo().then(|| s.code(true)), admin: s.admin, file: s.id.into(), runs: Runs::Script(s),
            }),
            Target::Tweak(id) => self.open_tweak_script(id),
            Target::UndoLast => self.undo_last_tweak(),
        }
    }
    /// A list of scripts by id, each with its description, last run and a button.
    pub(super) fn script_rows(&mut self, ui: &mut Ui, id: &str, list: &[(&'static str, &'static str, Color32)]) {
        let en = self.lang_en;
        let rows: Vec<_> = list.iter().filter_map(|(icon, s, color)| scripts::find(s).map(|s| (*icon, s, *color))).map(|(i, s, c)| (i, s, c, self.last_done(Target::Script(s)))).collect();
        let mut open = None;
        group(ui, Id::new(id), |ui| for (i, (icon, s, color, last)) in rows.iter().enumerate() {
            let when = last.as_ref().map(|(at, _)| format!("{at} · ")).unwrap_or_default();
            row(ui, RowSpec { icon, color: *color, title: s.title(), subtitle: &format!("{when}{}", tx(s.about)), sep: i + 1 < rows.len(), clickable: false }, |ui| {
                if button(ui, if s.kind == ScriptKind::Check { if en { "Check" } else { "Sprawdź" } } else if en { "Open" } else { "Otwórz" }, if s.kind == ScriptKind::Check { Btn::Primary } else { Btn::Ghost }, true).clicked() { open = Some(s.id); }
            });
        });
        if let Some(id) = open { self.open_script(id); }
    }
    pub(super) fn runs(&mut self) -> &scripts::Runs { self.sc.runs.get_or_insert_with(|| scripts::load_runs(&scripts::runs_file())) }
    /// When a library item was last done: date and whether it worked.
    pub(super) fn last_done(&mut self, t: Target) -> Option<(String, bool)> {
        match t {
            Target::Script(s) => self.runs().get(s.id).map(|r| (tweaks_ui::local_time(&r.at), r.ok)),
            Target::Tweak(id) => self.tweak_applied_at(id).map(|at| (at, true)),
            Target::UndoLast => None,
        }
    }
    /// Expected running time of a library item in seconds, and whether the user has to choose something on the way.
    pub(super) fn time_of(&mut self, t: Target) -> (f32, bool) {
        match t { Target::Script(s) => (scripts::estimate(s, self.runs()), s.pick), Target::Tweak(_) | Target::UndoLast => (2.0, false) }
    }
    /// Time of several items; one script may stand behind more than one of them.
    pub(super) fn total_time(&mut self, names: &[&str]) -> f32 {
        let mut seen = std::collections::HashSet::new();
        names.iter().filter_map(|n| scripts::target(n)).filter(|t| seen.insert(match t { Target::Script(s) => s.id, Target::Tweak(id) => id, Target::UndoLast => "" })).map(|t| self.time_of(t).0).sum()
    }
    fn show_script(&mut self, v: View) {
        self.sc.view = Some(v);
        self.sc.result = None;
        self.sc.show_undo = false;
    }
    pub(super) fn show_tweak_script(&mut self, id: &'static str, about: String, code: String, undo_code: Option<String>, admin: bool) {
        let en = self.lang_en;
        let Some(t) = crate::tweaks::defs::find(id) else { return };
        self.show_script(View { title: t.title(en).into(), about, warning: t.warning(en).map(Into::into), code, undo_code, admin, file: format!("tweak-{id}"), runs: Runs::Tweak(id) });
    }
    pub(super) fn script_open(&self) -> bool { self.sc.view.is_some() }

    fn run_scripts(&mut self, label: String, scripts: Vec<&'static Script>, tweaks: Vec<String>, undo: bool) {
        if self.locked() { return; }
        let batch = scripts.len() + tweaks.len() > 1;
        self.sc.result = None;
        self.sc.undoing = undo;
        let expected = scripts.iter().map(|s| if undo { 2.0 } else { scripts::estimate(s, self.runs()) }).sum::<f32>() + 2.0 * tweaks.len() as f32;
        self.sc.started = Some((std::time::Instant::now(), expected));
        self.spawn_task(label, BgKind::Script, vec![], move || {
            let out = scripts::run(&scripts, undo);
            let saved = remember(&out, undo);
            if let (Err(e), false) = (&saved, batch) { return out.into_iter().next().map_or(Err(e.clone()), |o| o.result.map(|t| format!("{t}\n\nNie zapisano daty: {e}"))); }
            if !batch { return out.into_iter().next().map_or(Err("Nie ma czego uruchomić.".into()), |o| o.result); }
            let mut text = report(&out);
            if !tweaks.is_empty() {
                let r = with_engine(|e| e.apply(&tweaks));
                text = format!("{} Tweaki\n{}\n\n{text}", if r.is_ok() { "✔" } else { "✖" }, match &r { Ok(t) | Err(t) => t });
            }
            Ok(text.trim().to_string())
        });
    }
    /// Runs the chosen library items. Results come back in one window.
    pub(super) fn run_batch(&mut self, names: &[&str]) {
        let (mut list, mut tweaks): (Vec<&'static Script>, Vec<String>) = (vec![], vec![]);
        for n in names {
            match scripts::target(n) {
                Some(Target::Script(s)) if s.batch() && !list.iter().any(|x| x.id == s.id) => list.push(s),
                Some(Target::Tweak(id)) if !tweaks.iter().any(|x| x == id) => tweaks.push(id.into()),
                _ => {}
            }
        }
        let en = self.lang_en;
        let n = list.len() + tweaks.len();
        if n == 0 { return; }
        if n == 1 { self.open_script(names[0]); }
        else { self.show_script(View { title: if en { format!("Running {n} items") } else { format!("Uruchamianie: {n} pozycji") }, about: String::new(), warning: None, code: String::new(), undo_code: None, admin: false, file: String::new(), runs: Runs::Nothing }); }
        let single = list.len() == 1 && tweaks.is_empty();
        if n > 1 || single { self.run_scripts(if en { "Running scripts…".into() } else { "Uruchamianie skryptów…".into() }, list, tweaks, false); }
    }
    /// Called when a script task ends.
    pub(super) fn script_done(&mut self, r: &Result<String, String>) {
        self.tw.refresh();
        self.sc.runs = None;
        self.sc.started = None;
        self.sc.result = Some(r.clone());
        self.recheck(r.is_ok());
        let title = self.sc.view.as_ref().map_or_else(|| self.tr("Skrypt", "Script").to_string(), |v| v.title.clone());
        self.log(if r.is_ok() { Level::Ok } else { Level::Err }, format!("{title}: {}", truncate(&match r { Ok(t) | Err(t) => t }.replace('\n', "; "), 300)));
    }

    // ───────────── automatic check-up ─────────────
    /// Runs the quick checks, or all of them, and lets NEXUS judge the results.
    pub(super) fn start_checkup(&mut self, full: bool) { self.run_checkup(scripts::checkup(full), false); }
    fn run_checkup(&mut self, list: Vec<&'static Script>, quiet: bool) {
        if self.locked() || list.is_empty() { return; }
        let (mut quick, mut rest) = (0.0, 0.0);
        for s in &list { let t = scripts::estimate(s, self.runs()); if s.slow || s.admin { rest += t } else { quick += t } }
        // quick checks run four at a time
        let secs = rest + quick / 4.0 + 3.0;
        let (done, stop) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        self.sc.checkup = Some(Checkup { done: done.clone(), total: list.len(), stop: stop.clone(), secs, started: std::time::Instant::now(), quiet });
        self.spawn_task(self.tr("Sprawdzanie komputera…", "Checking the PC…").into(), BgKind::Checkup, vec![], move || {
            let out = scripts::run_checks(&list, &done, &stop);
            remember(&out, false).map(|_| String::new())
        });
    }
    /// Once a week, a few minutes after start and never during a game, the quick checks run by themselves.
    pub(super) fn weekly_checkup(&mut self, time: f64) {
        let from = *self.sc.weekly_from.get_or_insert(time + WEEKLY_DELAY);
        if time < from || !self.settings.auto_checkup || !self.agreement_accepted || self.locked() || self.load_busy() || self.sc.checkup.is_some() { return; }
        if crate::tweaks::state::load(&crate::tweaks::state::default_path()).is_ok_and(|s| s.tweaks.contains_key(crate::games::SESSION)) { self.sc.weekly_from = Some(time + 600.0); return; }
        self.sc.weekly_from = Some(f64::INFINITY);
        let newest = self.runs().iter().filter(|(k, r)| r.ok && scripts::find(k).is_some_and(|s| s.kind == ScriptKind::Check)).map(|(_, r)| r.at.clone()).max();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        if !weekly_due(newest.as_deref(), now) { return; }
        self.log(Level::Info, self.tr("Cotygodniowa kontrola komputera", "Weekly PC check-up"));
        self.sc.weekly = true;
        self.run_checkup(scripts::checkup(false), true);
    }
    pub(super) fn checkup_done(&mut self) {
        self.sc.runs = None;
        let weekly = std::mem::take(&mut self.sc.weekly);
        let quiet = self.sc.checkup.take().is_none_or(|c| c.quiet);
        let problems = self.problems();
        // a hint that says the same as a found problem would only repeat it
        self.changes.retain(|c| !matches!(scripts::target(&c.name), Some(Target::Script(s)) if problems.iter().any(|p| p.check == s.id || p.fix.id() == s.id)));
        let en = self.lang_en;
        let text = match (problems.len(), en) { (0, false) => "Wszystko w porządku.".to_string(), (0, true) => "Everything is fine.".into(), (n, false) => format!("Do naprawy: {n}"), (n, true) => format!("To repair: {n}") };
        if !quiet { self.notify(if problems.is_empty() { Level::Ok } else { Level::Warn }, self.tr("Kontrola komputera", "PC check-up"), &text); }
        else if weekly && !problems.is_empty() {
            let (title, more) = (self.tr("Cotygodniowa kontrola", "Weekly check-up"), self.tr("Szczegóły i naprawa w Zaleceniach NEXUS.", "Details and repair in NEXUS Recommendations."));
            self.notify(Level::Warn, title, &text);
            // opened from the notification, NEXUS shows the problems first
            if self.in_tray { self.tab = Page::Recommendations; }
            if self.in_tray { if let Some(t) = &self.tray { t.balloon(&tx(title), &format!("{}. {}", tx(&text), tx(more))); } }
        } else { self.log(Level::Info, text); }
    }
    /// After a repair: look again, so the problem disappears only if it is really gone.
    pub(super) fn recheck(&mut self, repaired: bool) {
        let list = std::mem::take(&mut self.sc.recheck);
        if repaired { self.run_checkup(list, true); }
    }
    /// Problems from the latest result of every check, one entry per repair.
    fn problems(&mut self) -> Vec<Problem> {
        let runs = self.runs();
        let mut out: Vec<Problem> = vec![];
        for s in scripts::all().iter().filter(|s| s.kind == ScriptKind::Check) {
            let Some(Verdict::Bad(list)) = runs.get(s.id).filter(|r| r.ok).map(|r| scripts::verdict(s.id, &r.text)) else { continue };
            for p in list { match out.iter_mut().find(|o| o.fix == p.fix) { Some(o) => { if !o.text.contains(&p.text) { o.text = format!("{} {}", o.text, p.text); } } None => out.push(p) } }
        }
        out
    }
    /// What a check concluded last time: `Some(true)` fine, `Some(false)` needs repair.
    pub(super) fn judged(&mut self, t: Target) -> Option<bool> {
        let Target::Script(s) = t else { return None };
        if s.kind != ScriptKind::Check { return None; }
        match self.runs().get(s.id).filter(|r| r.ok).map(|r| scripts::verdict(s.id, &r.text))? { Verdict::Good => Some(true), Verdict::Bad(_) => Some(false), Verdict::Info => None }
    }
    pub(super) fn checkup_known(&mut self) -> bool { self.sc.checkup.is_some() || self.runs().keys().any(|k| scripts::find(k).is_some_and(|s| s.kind == ScriptKind::Check)) }
    pub(super) fn fix_all_open(&self) -> bool { self.sc.fix_all }
    fn fix_name(f: &Fix, en: bool) -> &'static str { match f { Fix::Script(s) => s.title(), Fix::Tweak(id) => crate::tweaks::defs::find(id).map_or(id, |t| t.title(en)) } }
    /// Checks that reported something this repair is for.
    fn checks_behind(&mut self, fixes: &[&'static str]) -> Vec<&'static Script> {
        let runs = self.runs();
        scripts::all().iter().filter(|s| s.kind == ScriptKind::Check && runs.get(s.id).is_some_and(|r| matches!(scripts::verdict(s.id, &r.text), Verdict::Bad(l) if l.iter().any(|p| fixes.contains(&p.fix.id()))))).collect()
    }
    fn open_fix(&mut self, f: Fix, why: &str) {
        self.sc.recheck = self.checks_behind(&[f.id()]);
        match f {
            Fix::Script(s) if scripts::timed_restart(s) => { self.sc.recheck.clear(); self.plan_restart(s.id == "bios_restart"); }
            Fix::Tweak(id) => self.open_tweak_script(id),
            Fix::Script(s) => self.show_script(View { title: s.title().into(), about: format!("{why} {}", s.about), warning: s.warning.map(Into::into), code: s.code(false), undo_code: s.has_undo().then(|| s.code(true)), admin: s.admin, file: s.id.into(), runs: Runs::Script(s) }),
        }
    }

    /// The check-up: one button, then only what needs attention, each with its repair.
    pub(super) fn checkup_card(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        let problems = self.problems();
        let locked = self.locked();
        let all = scripts::checkup(true);
        let (mut good, mut seen, mut last) = (0, 0, String::new());
        for s in &all { if let Some(r) = self.runs().get(s.id).filter(|r| r.ok) { seen += 1; if r.at > last { last = r.at.clone(); } if !matches!(scripts::verdict(s.id, &r.text), Verdict::Bad(_)) { good += 1; } } }
        let time = |full: bool, app: &mut Self| { let (mut a, mut b) = (0.0, 0.0); for s in scripts::checkup(full) { let t = scripts::estimate(s, app.runs()); if s.slow || s.admin { b += t } else { a += t } } scripts::show_time(b + a / 4.0 + 3.0, en) };
        let (quick_time, full_time) = (time(false, self), time(true, self));
        let (mut quick, mut full, mut fix_all, mut open) = (false, false, false, None);
        let sc = &self.sc;
        glass(ui, Id::new("checkup"), 20.0, Margin::same(20), false, None, |ui| {
            ui.horizontal(|ui| {
                let (icon, color) = if sc.checkup.is_some() { ("🔍", BLUE) } else if seen == 0 { ("🔍", BLUE) } else if problems.is_empty() { ("✔", GREEN) } else { ("🔧", ORANGE) };
                squircle(ui, icon, color, 46.0);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let title = if sc.checkup.is_some() { tr("Sprawdzam komputer za Ciebie", "Checking your PC").to_string() } else if seen == 0 { tr("NEXUS sprawdzi wszystko za Ciebie", "NEXUS checks everything for you").into() } else if problems.is_empty() { tr("Wszystko w porządku", "Everything is fine").into() } else if en { format!("To repair: {}", problems.len()) } else { format!("Do naprawy: {}", problems.len()) };
                    ui.label(heavy(title, 20.0).color(TEXT));
                    let sub = match &sc.checkup {
                        Some(c) => format!("{} / {} · {} {} s, {}", c.done.load(Ordering::Relaxed), c.total, tr("minęło", "elapsed"), c.started.elapsed().as_secs(), scripts::show_time(c.secs, en)),
                        None if seen == 0 => tr("Sam oceni wyniki i pokaże tylko to, co trzeba naprawić.", "It judges the results itself and shows only what needs repair.").into(),
                        None => format!("{}: {good} {} {seen} · {}", tr("W porządku", "Fine"), tr("z", "of"), tweaks_ui::local_time(&last)),
                    };
                    ui.label(RichText::new(sub).size(13.0).color(MUTED));
                });
            });
            ui.add_space(12.0);
            if let Some(c) = &sc.checkup {
                progress_bar(ui, Id::new("checkup_bar"), c.done.load(Ordering::Relaxed) as f32 / c.total.max(1) as f32, 8.0, true);
                ui.add_space(10.0);
                if button(ui, tr("Zatrzymaj", "Stop"), Btn::Danger, !c.stop.load(Ordering::Relaxed)).clicked() { c.stop.store(true, Ordering::Relaxed); }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            } else {
                ui.horizontal_wrapped(|ui| {
                    let many = problems.iter().filter(|p| p.fix.batch()).count();
                    if many > 0 && button(ui, &format!("{} ({many})", tr("Napraw wszystko", "Repair all")), Btn::Primary, !locked).clicked() { fix_all = true; }
                    if button(ui, &format!("{} · {quick_time}", if seen == 0 { tr("Sprawdź wszystko", "Check everything") } else { tr("Sprawdź ponownie", "Check again") }), if many > 0 { Btn::Ghost } else { Btn::Primary }, !locked).clicked() { quick = true; }
                    if button(ui, &format!("{} · {full_time}", tr("Dokładna kontrola", "Thorough check")), Btn::Ghost, !locked).clicked() { full = true; }
                });
            }
        });
        if !problems.is_empty() {
            ui.add_space(8.0);
            group(ui, Id::new("problems"), |ui| {
                for (i, p) in problems.iter().enumerate() {
                    let r = row_h(ui, 72.0, RowSpec { icon: "🔧", color: ORANGE, title: Self::fix_name(&p.fix, en), subtitle: &p.text, sep: i + 1 < problems.len(), clickable: !locked }, |ui| {
                        if pill_button(ui, tr("Napraw  ›", "Repair  ›")).clicked() { open = Some(i); }
                    });
                    if r.clicked() { open = Some(i); }
                }
            });
        }
        ui.add_space(14.0);
        if quick { self.start_checkup(false); }
        if full { self.start_checkup(true); }
        if fix_all { self.sc.fix_all = true; }
        if let Some(p) = open.filter(|_| !locked).map(|i| problems[i].clone()) { self.open_fix(p.fix, &p.text); }
    }

    /// Asks once, then repairs everything that needs no choice and no restart.
    pub(super) fn fix_all_dialog(&mut self, ctx: &egui::Context) {
        if !self.sc.fix_all { return; }
        let en = self.lang_en;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        let (now, later): (Vec<Problem>, Vec<Problem>) = self.problems().into_iter().partition(|p| p.fix.batch());
        let secs: f32 = now.iter().map(|p| match p.fix { Fix::Script(s) => s.secs, Fix::Tweak(_) => 2.0 }).sum();
        let admin = now.iter().any(|p| match p.fix { Fix::Script(s) => s.admin, Fix::Tweak(id) => crate::tweaks::defs::find(id).is_some_and(|t| t.needs_admin(crate::tweaks::system::os_build())) });
        let r = confirm_modal(ctx, ModalSpec { id: "dlg_fix_all", icon: "🔧", title: tr("Naprawić wszystko?", "Repair everything?"), accent: ORANGE, width: 620.0, confirm: tr("Napraw", "Repair"), cancel: tr("Anuluj", "Cancel"), can_confirm: !now.is_empty() && !self.locked(), danger: false }, |ui| {
            egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() * 0.5).show(ui, |ui| {
                for p in &now {
                    bullet(ui, GREEN, "⚡", Self::fix_name(&p.fix, en));
                    let w = match p.fix { Fix::Script(s) => s.warning, Fix::Tweak(id) => crate::tweaks::defs::find(id).and_then(|t| t.warning(en)) };
                    if let Some(w) = w { callout(ui, ORANGE, "⚠", w); ui.add_space(4.0); }
                }
            });
            ui.add_space(6.0);
            body_text(ui, &format!("{} {}.", tr("Potrwa", "Takes"), scripts::show_time(secs, en)));
            if admin { body_text(ui, tr("Windows zapyta o zgodę administratora.", "Windows will ask for administrator approval.")); }
            if !later.is_empty() { body_text(ui, &format!("{} {}", tr("Osobno, bo wymagają Twojego wyboru lub restartu:", "Separately, because they need your choice or a restart:"), later.iter().map(|p| Self::fix_name(&p.fix, en)).collect::<Vec<_>>().join(", "))); }
        });
        let Some(ok) = r else { return };
        self.sc.fix_all = false;
        if ok { self.repair(now); }
    }
    fn repair(&mut self, now: Vec<Problem>) {
        let en = self.lang_en;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        let ids: Vec<&'static str> = now.iter().map(|p| p.fix.id()).collect();
        let checks = self.checks_behind(&ids);
        let list: Vec<&'static Script> = now.iter().filter_map(|p| if let Fix::Script(s) = p.fix { Some(s) } else { None }).collect();
        let tweaks: Vec<String> = now.iter().filter_map(|p| if let Fix::Tweak(id) = p.fix { Some(id.to_string()) } else { None }).collect();
        self.show_script(View { title: tr("Naprawianie", "Repairing").into(), about: String::new(), warning: None, code: String::new(), undo_code: None, admin: false, file: String::new(), runs: Runs::Nothing });
        self.sc.recheck = checks;
        self.run_scripts(tr("Naprawianie…", "Repairing…").into(), list, tweaks, false);
    }

    /// Writes all scripts to a folder and shows it.
    pub(super) fn export_scripts(&mut self) {
        let dir = crate::install::app_data_dir().join("scripts");
        match scripts::export(&dir, crate::tweaks::system::os_build()) {
            Ok(n) => { let _ = hidden_command("explorer.exe").arg(&dir).spawn(); self.toast(Level::Ok, self.tr("Zapisano skrypty", "Scripts saved"), n.to_string()); }
            Err(e) => self.notify(Level::Err, self.tr("Skrypty", "Scripts"), &e),
        }
    }

    pub(super) fn script_dialog(&mut self, ctx: &egui::Context) {
        let en = self.lang_en;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        let running = self.bg_task.as_ref().is_some_and(|t| t.kind == BgKind::Script);
        let locked = self.locked();
        self.runs();
        let Some(v) = &self.sc.view else { return };
        let time = match v.runs { Runs::Script(s) => self.sc.runs.as_ref().map(|r| scripts::show_time(scripts::estimate(s, r), en) + if s.pick { tr(" + Twój wybór", " + your choice") } else { "" }), Runs::Tweak(_) => Some(scripts::show_time(2.0, en)), Runs::Nothing => None };
        let started = self.sc.started;
        let last = match v.runs { Runs::Script(s) => self.sc.runs.as_ref().and_then(|r| r.get(s.id)), _ => None };
        let (icon, color, kind) = match v.runs { Runs::Script(s) => kind_look(s.kind, en), Runs::Tweak(_) => kind_look(ScriptKind::Change, en), Runs::Nothing => ("📚", BLUE, "") };
        let can_undo = match v.runs { Runs::Script(s) => s.can_undo(), _ => false };
        let height = ctx.screen_rect().height();
        let (result, mut show_undo) = (&self.sc.result, self.sc.show_undo);
        let (mut copy, mut save, mut undo, mut fix) = (false, false, false, None);
        let check = matches!(v.runs, Runs::Script(s) if s.kind == ScriptKind::Check);
        let confirm = match v.runs { Runs::Nothing => "", Runs::Tweak(_) => tr("Dalej", "Continue"), Runs::Script(_) if result.is_some() || last.is_some() => tr("Uruchom ponownie", "Run again"), Runs::Script(_) => tr("Uruchom", "Run") };
        let r = confirm_modal(ctx, ModalSpec { id: "dlg_script", icon, title: &v.title, accent: color, width: 860.0, confirm, cancel: tr("Zamknij", "Close"), can_confirm: !locked, danger: matches!(v.runs, Runs::Script(s) if s.kind == ScriptKind::Restart) }, |ui| {
            if !v.about.is_empty() { body_text(ui, &v.about); }
            if !kind.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    badge(ui, kind, color);
                    if let Some(t) = &time { badge(ui, &format!("{} {t}", tr("Trwa", "Takes")), GRAY); }
                    if v.admin { badge(ui, tr("Zapyta o zgodę administratora", "Asks for administrator approval"), BLUE); }
                    if v.undo_code.is_some() { badge(ui, tr("Odwracalne", "Reversible"), GREEN); }
                });
            }
            if let Some(w) = &v.warning { ui.add_space(8.0); callout(ui, ORANGE, "⚠", w); }
            if let (Some(l), false, None) = (last, running, result) {
                ui.add_space(10.0);
                ui.label(RichText::new(format!("{} {}", tr("Ostatnio sprawdzone:", "Last run:"), tweaks_ui::local_time(&l.at))).size(12.5).color(MUTED));
                ui.add_space(4.0);
                fix = friendly_result(ui, "script_last", &l.text, l.ok, check, en);
            }
            if running {
                ui.add_space(10.0);
                ui.horizontal(|ui| { spinner(ui, 18.0, TEXT); 
                    let text = started.map_or(String::new(), |(at, secs)| format!(" {}: {} s, {}: {}", tr("Minęło", "Elapsed"), at.elapsed().as_secs(), tr("zwykle trwa", "usually takes"), scripts::show_time(secs, en)));
                    ui.label(RichText::new(format!("{}{text}", tr("Skrypt działa…", "The script is running…"))).color(TEXT));
                });
            }
            if let Some(r) = result {
                ui.add_space(10.0);
                let (ok, text) = match r { Ok(t) => (true, t), Err(t) => (false, t) };
                fix = friendly_result(ui, "script_result", text, ok, check, en);
            }
            // once there is a result, the script itself is for the curious
            let tucked = result.is_some() || last.is_some();
            if !v.code.is_empty() && tucked {
                ui.add_space(2.0);
                let open = egui::CollapsingHeader::new(RichText::new(tr("Pokaż skrypt", "Show the script")).size(13.0).color(MUTED)).id_salt("script_tucked").default_open(false).show(ui, |_| {}).openness > 0.0;
                if !open {
                    if can_undo && !locked { ui.add_space(4.0); if pill_button(ui, tr("Cofnij zmianę", "Undo the change")).clicked() { undo = true; } }
                    return;
                }
            }
            if !v.code.is_empty() {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if v.undo_code.is_some() {
                        let opts = [tr("Skrypt", "Script"), tr("Cofanie", "Undo")];
                        if let Some(i) = segmented(ui, Id::new("script_side"), &opts, show_undo as usize) { show_undo = i == 1; }
                    } else { ui.label(bold(tr("Skrypt", "Script"), 14.0).color(TEXT)); }
                });
                ui.add_space(6.0);
                let code = if show_undo { v.undo_code.as_deref().unwrap_or_default() } else { &v.code };
                code_block(ui, if show_undo { "script_undo" } else { "script_code" }, code, height * if result.is_some() || last.is_some() { 0.24 } else { 0.40 });
                if matches!(v.runs, Runs::Tweak(_)) { ui.add_space(6.0); body_text(ui, tr("NEXUS zapisuje te same wartości własnym silnikiem: robi kopię, sprawdza wynik i umożliwia cofnięcie.", "NEXUS writes the same values through its engine: it backs up, checks the result and allows undo.")); }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if pill_button(ui, tr("Kopiuj", "Copy")).clicked() { copy = true; }
                    if pill_button(ui, tr("Zapisz jako .ps1", "Save as .ps1")).clicked() { save = true; }
                    if can_undo && !locked && pill_button(ui, tr("Cofnij zmianę", "Undo the change")).clicked() { undo = true; }
                });
            }
        });
        let (code, file, admin, runs, title) = (if show_undo { v.undo_code.clone().unwrap_or_default() } else { v.code.clone() }, format!("{}{}", v.file, if show_undo { "-cofnij" } else { "" }), v.admin, v.runs, v.title.clone());
        self.sc.show_undo = show_undo;
        if copy { ctx.copy_text(code.clone()); self.toast(Level::Ok, self.tr("Skopiowano", "Copied"), self.tr("Skrypt jest w schowku.", "The script is on the clipboard.")); }
        if save {
            let path = crate::install::app_data_dir().join("scripts").join(format!("{file}.ps1"));
            match scripts::write_ps1(&path, admin, &code) { Ok(()) => { let _ = hidden_command("explorer.exe").arg("/select,").arg(&path).spawn(); } Err(e) => self.notify(Level::Err, self.tr("Skrypty", "Scripts"), &e) }
        }
        if let Some((f, why)) = fix { self.sc.view = None; self.sc.result = None; self.open_fix(f, &why); return; }
        if undo { if let Runs::Script(s) = runs { self.run_scripts(format!("{}: {title}", tr("Cofanie", "Undo")), vec![s], vec![], true); } }
        match r {
            Some(true) => match runs {
                Runs::Script(s) => self.run_scripts(title, vec![s], vec![], false),
                Runs::Tweak(id) => { self.sc.view = None; self.confirm_tweak(id); }
                Runs::Nothing => {}
            },
            Some(false) => { self.sc.view = None; self.sc.result = None; if !running { self.sc.recheck.clear(); } }
            None => {}
        }
    }

    /// Test hook: opens the script of a library item by script id; `run` also starts it when it only reads.
    pub(super) fn open_test_script(&mut self, what: &str) {
        if what == "checkup" { self.start_checkup(false); return; }
        // a repair that only saves files, to see the whole repair and check-again loop
        if what == "repairloop" { let p: Vec<Problem> = self.problems().into_iter().filter(|p| p.fix.id() == "config_save").collect(); self.repair(p); return; }
        if what == "fixall" { self.sc.fix_all = true; return; }
        if what == "all" || what == "changes" {
            let kind = if what == "all" { ScriptKind::Check } else { ScriptKind::Change };
            self.catalog_selected = optimization_catalog::catalog().iter().map(|i| matches!(scripts::target(i.title), Some(Target::Script(s)) if s.kind == kind)).collect();
            self.catalog_apply_dialog = std::env::var_os("NEXUS_TEST_DIALOG").is_some();
            return;
        }
        let (id, run) = what.strip_suffix("!").map_or((what, false), |w| (w, true));
        let name = scripts::find(id).map_or(id, |s| s.title());
        self.open_script(id);
        if let (true, Some(s)) = (run, scripts::find(id).filter(|s| s.kind == ScriptKind::Check)) { self.run_scripts(name.into(), vec![s], vec![], false); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weekly_checkup_comes_once_a_week() {
        let now = 1_766_400_000; // 2025-12-22
        let at = |days: i64| crate::tweaks::state::iso_utc(now - days * 86_400);
        assert!(weekly_due(None, now));
        assert!(!weekly_due(Some(&at(1)), now));
        assert!(!weekly_due(Some(&at(6)), now));
        assert!(weekly_due(Some(&at(8)), now));
    }
}
