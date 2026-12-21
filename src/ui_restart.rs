//! One restart for many changes. NEXUS collects what works only after a restart, and the user picks the moment.
use super::*;
use crate::scripts::{self, Script};

/// Moments to choose from, in seconds after confirming.
const WHEN: [u32; 6] = [15, 300, 900, 1800, 3600, 7200];

#[derive(Default)]
pub struct RestartUi {
    /// The window is open.
    open: bool,
    /// Restart straight into the BIOS.
    bios: bool,
    /// Index into [`WHEN`].
    when: usize,
    /// A countdown NEXUS started: when the PC restarts and which script started it.
    planned: Option<(std::time::Instant, &'static str)>,
    /// The running task: `Some(secs)` plans a restart, `None` cancels it.
    asked: Option<(&'static Script, Option<u32>)>,
}

fn script(bios: bool) -> Option<&'static Script> { scripts::find(if bios { "bios_restart" } else { "restart_pc" }) }

/// `12:34` or `1:02:03`.
fn clock(secs: u64) -> String { if secs >= 3600 { format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60) } else { format!("{}:{:02}", secs / 60, secs % 60) } }

impl App {
    /// Opens the window where the user picks when the PC restarts.
    pub(super) fn plan_restart(&mut self, bios: bool) {
        let r = &mut self.sc.restart;
        r.open = true;
        r.bios = bios;
    }

    /// What waits for a restart: changes made since Windows started that work only after one.
    pub(super) fn restart_waiting(&mut self) -> Vec<String> {
        let boot = crate::tweaks::state::iso_utc(sysinfo::System::boot_time() as i64);
        let mut out = self.tweaks_waiting(&boot);
        let en = self.lang_en;
        for (id, r) in self.runs().iter().filter(|(_, r)| r.ok && r.at > boot) {
            let Some(s) = scripts::find(id) else { continue };
            let waits = (s.kind == ScriptKind::Restart && !scripts::timed_restart(s))
                || (id == "wu_install" && r.text.contains("Uruchom komputer ponownie"))
                || (id == "sprawdz_oczekujacy_restart_windows" && r.text.contains("Windows czeka na restart"));
            if !waits { continue; }
            out.push(match s.id {
                "memtest" => if en { "Memory test" } else { "Test pamięci" }.to_string(),
                "wu_install" | "sprawdz_oczekujacy_restart_windows" => if en { "Windows update" } else { "Aktualizacja Windows" }.to_string(),
                _ => tx(s.title()),
            });
        }
        out.sort();
        out.dedup();
        out
    }

    /// Bar on top of every page: what waits for a restart, or when the planned one comes.
    pub(super) fn restart_bar(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        let planned = self.sc.restart.planned.map(|(at, id)| (at.saturating_duration_since(std::time::Instant::now()).as_secs(), id == "bios_restart"));
        if planned.is_some_and(|(left, _)| left == 0) { self.sc.restart.planned = None; }
        let waiting = if planned.is_some() { vec![] } else { self.restart_waiting() };
        if planned.is_none() && waiting.is_empty() { return; }
        let locked = self.locked();
        let (mut open, mut cancel) = (false, false);
        glass(ui, Id::new("restart_bar"), 18.0, Margin::symmetric(16, 12), false, None, |ui| {
            ui.horizontal(|ui| {
                squircle(ui, "♻", ORANGE, 34.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let (title, sub) = match planned {
                        Some((left, bios)) => (
                            format!("{} {}", if bios { tr("Restart do BIOS-u za", "Restart to the BIOS in") } else { tr("Restart za", "Restart in") }, clock(left)),
                            tr("Zapisz pracę. Do tego czasu możesz dalej robić zmiany.", "Save your work. Until then you can keep making changes.").to_string(),
                        ),
                        None => (
                            format!("{}: {}", tr("Czeka na restart", "Waiting for a restart"), waiting.len()),
                            format!("{} · {}", waiting.join(", "), tr("restart zrobisz raz, kiedy zechcesz", "restart once, whenever you like")),
                        ),
                    };
                    ui.label(heavy(title, 16.0).color(TEXT));
                    ui.add(egui::Label::new(RichText::new(sub).size(13.0).color(MUTED)).truncate());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if planned.is_some() {
                        if button(ui, tr("Anuluj restart", "Cancel restart"), Btn::Danger, !locked).clicked() { cancel = true; }
                        if button(ui, tr("Zmień", "Change"), Btn::Ghost, !locked).clicked() { open = true; }
                    } else if button(ui, tr("Uruchom ponownie…", "Restart…"), Btn::Primary, !locked).clicked() { open = true; }
                });
            });
        });
        ui.add_space(12.0);
        if planned.is_some() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(500)); }
        if open { let bios = planned.is_some_and(|(_, b)| b); self.plan_restart(bios); }
        if cancel { self.cancel_restart(); }
    }

    fn cancel_restart(&mut self) {
        let Some(s) = self.sc.restart.planned.and_then(|(_, id)| scripts::find(id)) else { return };
        if self.locked() { return; }
        self.sc.restart.asked = Some((s, None));
        self.spawn_task(self.tr("Anulowanie restartu…", "Cancelling the restart…").into(), BgKind::Restart, vec![], move || scripts::run(&[s], true).into_iter().next().map_or(Err(String::new()), |o| o.result));
    }

    /// The window: what waits, when to restart, and whether to go to the BIOS.
    pub(super) fn restart_dialog(&mut self, ctx: &egui::Context) {
        if !self.sc.restart.open { return; }
        let en = self.lang_en;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        let waiting = self.restart_waiting();
        let locked = self.locked();
        let (mut when, mut bios) = (self.sc.restart.when, self.sc.restart.bios);
        let replaces = self.sc.restart.planned.is_some();
        let confirm = if when == 0 { tr("Uruchom ponownie teraz", "Restart now") } else { tr("Zaplanuj restart", "Schedule restart") };
        let r = confirm_modal(ctx, ModalSpec { id: "dlg_restart", icon: "♻", title: tr("Kiedy uruchomić komputer ponownie?", "When should the PC restart?"), accent: ORANGE, width: 600.0, confirm, cancel: tr("Później", "Later"), can_confirm: !locked, danger: when == 0 }, |ui| {
            if waiting.is_empty() { body_text(ui, tr("Nic z NEXUS nie czeka teraz na restart.", "Nothing from NEXUS is waiting for a restart now.")); }
            else {
                body_text(ui, tr("Zadziała po restarcie:", "Takes effect after the restart:"));
                ui.add_space(4.0);
                for w in &waiting { bullet(ui, ORANGE, "●", w); }
            }
            ui.add_space(12.0);
            ui.label(bold(tr("Kiedy", "When"), 14.0).color(TEXT));
            ui.add_space(6.0);
            let opts = [tr("Za chwilę", "Now"), "5 min", "15 min", "30 min", tr("1 godz.", "1 h"), tr("2 godz.", "2 h")];
            if let Some(i) = segmented(ui, Id::new("restart_when"), &opts, when) { when = i; }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                toggle(ui, &mut bios, true);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(bold(tr("Uruchom do BIOS-u", "Restart into the BIOS"), 14.0).color(TEXT));
                    ui.label(RichText::new(tr("Np. żeby włączyć XMP / EXPO albo Resizable BAR. Zapyta o zgodę administratora.", "E.g. to turn on XMP / EXPO or Resizable BAR. Asks for administrator approval.")).size(13.0).color(MUTED));
                });
            });
            ui.add_space(10.0);
            callout(ui, BLUE, "ℹ", tr("Do tego czasu możesz dalej robić zmiany. Windows ostrzeże przed restartem, a na górze NEXUS zobaczysz odliczanie i przycisk „Anuluj restart”.", "Until then you can keep making changes. Windows warns before the restart, and NEXUS shows a countdown on top with a “Cancel restart” button."));
            if replaces { ui.add_space(6.0); body_text(ui, tr("Nowy plan zastąpi obecny.", "The new plan replaces the current one.")); }
        });
        let state = &mut self.sc.restart;
        (state.when, state.bios) = (when, bios);
        let Some(ok) = r else { return };
        state.open = false;
        if !ok || locked { return; }
        let Some(s) = script(bios) else { return };
        let secs = WHEN[when.min(WHEN.len() - 1)];
        let old = state.planned.and_then(|(_, id)| scripts::find(id));
        state.asked = Some((s, Some(secs)));
        self.spawn_task(self.tr("Planowanie restartu…", "Scheduling the restart…").into(), BgKind::Restart, vec![], move || {
            // a countdown already running would refuse the new one
            if let Some(o) = old { let _ = scripts::run(&[o], true); }
            let o = scripts::restart_in(s, secs);
            let _ = scripts::save_runs(&scripts::runs_file(), std::slice::from_ref(&o));
            o.result
        });
    }

    /// Called when planning or cancelling ends.
    pub(super) fn restart_done(&mut self, r: Result<String, String>) {
        self.sc.runs = None;
        let Some((s, secs)) = self.sc.restart.asked.take() else { return };
        let title = self.tr("Restart", "Restart");
        match (r, secs) {
            (Ok(t), Some(secs)) => { self.sc.restart.planned = Some((std::time::Instant::now() + std::time::Duration::from_secs(secs.into()), s.id)); self.notify(Level::Ok, title, &tx(&scripts::pretty(&t))); }
            (Ok(_), None) => { self.sc.restart.planned = None; self.notify(Level::Ok, title, self.tr("Restart anulowany.", "Restart cancelled.")); }
            (Err(e), _) => self.notify(Level::Err, title, &tx(&scripts::pretty(&e))),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn countdown_reads_well() {
        assert_eq!((super::clock(59), super::clock(905), super::clock(3725)), ("0:59".to_string(), "15:05".to_string(), "1:02:05".to_string()));
        assert!(super::WHEN.iter().all(|s| *s <= crate::scripts::MAX_DELAY));
    }
}
