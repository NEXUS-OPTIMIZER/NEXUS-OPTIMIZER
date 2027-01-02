//! The page that looks for hidden miners: the test with Task Manager and the watch in the background.
use super::*;
use crate::load::{self, Failed, Live, Log, Odd, Outcome, Program, Rating, Seen, Step, Test, Use, Verdict, Watch, Who, UNSEEN};

#[derive(Default)]
pub struct LoadUi {
    test: Option<Test>,
    end: Option<Result<Outcome, Failed>>,
    /// The step that was on the screen, so the window comes forward once when the user has something to do.
    called: Option<Step>,
    asking: bool,
    watch: Option<Watch>,
    log: Option<Log>,
    refreshed: Option<std::time::Instant>,
}

fn step_text(s: Step, en: bool) -> &'static str {
    match (s, en) {
        (Step::CloseFirst, false) => "Zamknij Menedżera zadań, żeby zacząć.", (Step::CloseFirst, true) => "Close Task Manager to begin.",
        (Step::Before, false) => "Mierzę zwykłe obciążenie. Nie ruszaj myszką.", (Step::Before, true) => "Measuring the usual load. Leave the mouse alone.",
        (Step::Open, false) => "Otwieram Menedżera zadań. Nie widać go? Naciśnij Ctrl+Shift+Esc.", (Step::Open, true) => "Opening Task Manager. Can't see it? Press Ctrl+Shift+Esc.",
        (Step::With, false) => "Mierzę przy otwartym Menedżerze zadań. Nie zamykaj go.", (Step::With, true) => "Measuring with Task Manager open. Don't close it.",
        (Step::Close, false) => "Zamknij teraz Menedżera zadań.", (Step::Close, true) => "Close Task Manager now.",
        (Step::After, false) => "Sprawdzam, czy obciążenie wróci.", (Step::After, true) => "Checking whether the load comes back.",
    }
}
fn failed_text(f: Failed, en: bool) -> &'static str {
    match (f, en) {
        (Failed::NotOpened, false) => "Menedżer zadań się nie otworzył. Zacznij test jeszcze raz i otwórz go skrótem Ctrl+Shift+Esc.", (Failed::NotOpened, true) => "Task Manager didn't open. Start the test again and open it with Ctrl+Shift+Esc.",
        (Failed::ClosedTooSoon, false) => "Menedżer zadań został zamknięty za wcześnie. Zrób test jeszcze raz.", (Failed::ClosedTooSoon, true) => "Task Manager was closed too soon. Run the test again.",
        (Failed::NotClosed, false) => "Menedżer zadań był cały czas otwarty, więc test się zatrzymał. Zamknij go i zacznij jeszcze raz.", (Failed::NotClosed, true) => "Task Manager stayed open, so the test stopped. Close it and start again.",
        (Failed::NoData, false) => "Windows nie podał obciążenia. Spróbuj jeszcze raz.", (Failed::NoData, true) => "Windows didn't report the load. Try again.",
    }
}
/// Colour, sign, headline and what it means.
fn verdict_text(o: &Outcome, en: bool) -> (Color32, &'static str, &'static str, &'static str) {
    match (o.verdict, en) {
        (Verdict::Hides, false) => (ORANGE, "⚠", "Coś cichnie, gdy patrzysz", "Obciążenie spadło po otwarciu Menedżera zadań i wróciło po jego zamknięciu. Tak zachowują się koparki, ale zdarza się to też przypadkiem. Powtórz test. Wyjdzie to samo? Zrób w Zabezpieczeniach Windows skanowanie offline."),
        (Verdict::Hides, true) => (ORANGE, "⚠", "Something goes quiet when you look", "The load fell when Task Manager opened and came back after it was closed. Miners behave like this, but it can also be chance. Run the test again. Same result? Run an offline scan in Windows Security."),
        (Verdict::Gone, false) => (BLUE, "ℹ", "Obciążenie spadło i nie wróciło", "Program mógł po prostu skończyć pracę. Powtórz test, gdy komputer znów zacznie głośno pracować."),
        (Verdict::Gone, true) => (BLUE, "ℹ", "The load fell and didn't come back", "A program may simply have finished. Run the test again when the computer gets loud."),
        (Verdict::Busy, false) => (GREEN, "✔", "W tym teście nic się nie schowało", "Coś obciąża komputer, ale robi to też przy otwartym Menedżerze zadań. Poniżej widać, co to jest."),
        (Verdict::Busy, true) => (GREEN, "✔", "Nothing hid in this test", "Something loads the computer, but it does so with Task Manager open too. See below what it is."),
        (Verdict::Quiet, false) => (BLUE, "ℹ", "Komputer jest teraz spokojny", "Nie było czego sprawdzić, więc to niczego nie wyklucza. Zrób test, gdy komputer głośno pracuje. Słychać go właśnie teraz? Wtedy to raczej sprawa krzywej wentylatorów albo temperatury."),
        (Verdict::Quiet, true) => (BLUE, "ℹ", "The computer is calm right now", "There was nothing to check, so this rules nothing out. Run the test when the computer is loud. Is it loud right now? Then it's more likely the fan curve or the temperature."),
    }
}

fn name(p: &Program, en: bool) -> &str { if p.path == UNSEEN { if en { "Programs not on the list" } else { "Programy spoza listy" } } else { p.name() } }
/// Whose program it is, and what it does if it's a part of Windows.
fn whose(p: &Program, en: bool) -> String {
    if p.path == UNSEEN { return if en { "They ran very briefly or were hidden" } else { "Działały bardzo krótko albo były ukryte" }.into(); }
    if let Some((pl, e)) = p.job() { return if en { e } else { pl }.into(); }
    match (&p.who, en) {
        (Who::Windows, false) => "Część Windows".into(), (Who::Windows, true) => "Part of Windows".into(),
        (Who::Signed(s), false) => format!("Podpis: {s}"), (Who::Signed(s), true) => format!("Signature: {s}"),
        (Who::Unsigned, false) => "Bez podpisu".into(), (Who::Unsigned, true) => "No signature".into(),
        (Who::Unknown, false) => "Nie ma już tego pliku".into(), (Who::Unknown, true) => "This file is gone".into(),
    }
}
fn odd_text(o: Odd, en: bool) -> &'static str {
    match (o, en) {
        (Odd::Name, false) => "Nazywa się jak część Windows, ale leży w innym folderze.", (Odd::Name, true) => "Named like a part of Windows, but lies in another folder.",
        (Odd::Job, false) => "Ta część Windows zwykle nie obciąża komputera.", (Odd::Job, true) => "This part of Windows usually doesn't load the computer.",
        (Odd::Place, false) => "Nie ma podpisu i leży w folderze, w którym często ukrywają się niechciane programy.", (Odd::Place, true) => "Has no signature and lies in a folder where unwanted programs often hide.",
    }
}
fn times(n: u32, en: bool) -> String { match (n, en) { (1, false) => "1 raz".into(), (n, false) => format!("{n} razy"), (1, true) => "once".into(), (n, true) => format!("{n} times") } }
fn long(minutes: u32, en: bool) -> String { if minutes < 120 { format!("{minutes} min") } else if en { format!("{} h", minutes / 60) } else { format!("{} godz.", minutes / 60) } }
fn percent(u: Use) -> String { format!("CPU {:.0}%  ·  GPU {:.0}%", u.cpu, u.gpu) }

enum Click { Ask, Stop, Close, Security, Folder(String), Clear }

impl App {
    /// What the running test wants, for the status at the top.
    pub(super) fn load_status(&self) -> Option<(String, Option<f32>)> {
        let l = self.ld.test.as_ref()?.live();
        l.end.is_none().then(|| (step_text(l.step, self.lang_en).into(), Some(l.part)))
    }
    pub(super) fn load_busy(&self) -> bool { self.ld.test.is_some() }

    /// Called every frame, also in the tray.
    pub(super) fn poll_load(&mut self, ctx: &egui::Context) {
        if let Some(l) = self.ld.test.as_ref().map(Test::live) {
            if let Some(end) = l.end {
                self.ld.test = None;
                self.ld.called = None;
                let (level, text) = match &end {
                    Ok(o) => (if o.verdict == Verdict::Hides { Level::Warn } else { Level::Ok }, verdict_text(o, self.lang_en).2),
                    Err(f) => (Level::Warn, failed_text(*f, self.lang_en)),
                };
                self.tell_load(level, self.tr("Ukryte koparki", "Hidden miners"), text);
                self.ld.end = Some(end);
            } else if self.ld.called != Some(l.step) {
                self.ld.called = Some(l.step);
                if matches!(l.step, Step::Close | Step::CloseFirst) { ctx.send_viewport_cmd(egui::ViewportCommand::Focus); ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational)); }
            }
        }
        let wanted = self.settings.watch_load && self.agreement_accepted;
        if wanted != self.ld.watch.is_some() { self.ld.watch = wanted.then(Watch::start); self.ld.refreshed = None; }
        while let Some(s) = self.ld.watch.as_ref().and_then(Watch::news) {
            let (title, text) = (self.tr("Czujka obciążenia", "Load watch"), format!("{}: {}", name(&s.program, self.lang_en), self.tr("sprawdź ten program", "check this program")));
            self.tell_load(Level::Warn, title, &text);
        }
    }
    /// A message in the window, or from the tray while the window is hidden.
    fn tell_load(&mut self, level: Level, title: &str, text: &str) {
        self.notify(level, title, text);
        if !self.in_tray { return; }
        // opened from the notification, NEXUS shows this page
        self.tab = Page::Miners;
        if let Some(t) = &self.tray { t.balloon(&tx(title), &format!("{}. {}", tx(text).trim_end_matches('.'), tx(self.tr("Szczegóły są w zakładce Ukryte koparki.", "See the details on the Hidden miners page.")))); }
    }

    /// Made-up results, so every state of the page can be looked at.
    pub(super) fn load_test_page(&mut self, what: &str) {
        self.tab = Page::Miners;
        let u = |cpu, gpu| Use { cpu, gpu };
        let p = |path: &str, who| Program { path: path.into(), who };
        let helper = || p("C:\\Users\\Test\\AppData\\Roaming\\WinHelper\\helper.exe", Who::Unsigned);
        let outcome = |verdict, total, programs| Some(Ok(Outcome { verdict, total, programs }));
        match what {
            "hides" => self.ld.end = outcome(Verdict::Hides, [u(64.0, 3.0), u(4.0, 2.0), u(62.0, 3.0)], vec![(helper(), [u(60.0, 0.0), u(0.0, 0.0), u(58.0, 0.0)])]),
            "hidden" => self.ld.end = outcome(Verdict::Hides, [u(3.0, 97.0), u(4.0, 2.0), u(4.0, 96.0)], vec![]),
            "busy" => self.ld.end = outcome(Verdict::Busy, [u(31.0, 88.0), u(33.0, 86.0), u(30.0, 89.0)], vec![(p("D:\\Games\\game.exe", Who::Unsigned), [u(24.0, 88.0); 3]), (p("C:\\Windows\\System32\\svchost.exe", Who::Windows), [u(5.0, 0.0); 3])]),
            "quiet" => self.ld.end = outcome(Verdict::Quiet, [u(2.0, 1.0), u(3.0, 2.0), u(2.0, 1.0)], vec![]),
            "ask" => self.ld.asking = true,
            "run" => self.ld.test = Some(Test::start(egui::Context::default())),
            "watch" => {
                let seen = |program, minutes, load, hid, calmed| Seen { program, minutes, load, hid, calmed, last: "2027-01-02T10:00:00Z".into(), told: true };
                self.ld.log = Some(Log { minutes: 340, programs: vec![
                    seen(helper(), 96, u(58.0, 0.0), 2, 3),
                    seen(p("C:\\Windows\\WinSxS\\amd64_x\\TiWorker.exe", Who::Windows), 21, u(12.0, 0.0), 0, 4),
                    seen(p("C:\\Program Files (x86)\\Steam\\steam.exe", Who::Signed("Valve Corp.".into())), 140, u(22.0, 3.0), 0, 1),
                    seen(p("D:\\Games\\server.exe", Who::Unsigned), 12, u(9.0, 0.0), 0, 0),
                    seen(p(UNSEEN, Who::Windows), 3, u(11.0, 0.0), 0, 0),
                ] });
                self.ld.refreshed = Some(std::time::Instant::now() + std::time::Duration::from_secs(600));
            }
            _ => {}
        }
    }

    pub(super) fn page_miners(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        page_header(ui, Page::Miners, tr("Ukryte koparki", "Hidden miners"), tr("Koparka kryptowalut zużywa procesor albo kartę, żeby zarabiać dla kogoś innego, i potrafi ucichnąć, gdy tylko otworzysz Menedżera zadań. NEXUS szuka właśnie tego.", "A cryptocurrency miner uses your processor or graphics card to earn money for someone else, and can go quiet the moment you open Task Manager. That is what NEXUS looks for."));
        if self.ld.refreshed.is_none_or(|t| t.elapsed().as_secs() >= 2 && self.ld.watch.is_some()) {
            self.ld.log = Some(self.ld.watch.as_ref().map_or_else(load::load, Watch::log));
            self.ld.refreshed = Some(std::time::Instant::now());
        }
        let live = self.ld.test.as_ref().map(Test::live);
        let log = self.ld.log.clone().unwrap_or_default();
        let mut watch = self.settings.watch_load;
        let mut click = None;
        card(ui, Id::new("load_card"), |ui| {
            ui.horizontal(|ui| {
                squircle(ui, "🔎", ORANGE, 40.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.set_width((ui.available_width() - 200.0).max(200.0));
                    ui.label(bold(tr("Test z Menedżerem zadań", "Test with Task Manager"), 16.5).color(TEXT));
                    ui.add(egui::Label::new(RichText::new(tr("NEXUS mierzy obciążenie przed otwarciem Menedżera zadań, przy otwartym i po zamknięciu. Zrób go, gdy komputer głośno pracuje bez powodu.", "NEXUS measures the load before Task Manager opens, while it's open and after it's closed. Run it when the computer is loud for no reason.")).color(MUTED).size(13.5)).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if live.is_some() { if button(ui, tr("Przerwij", "Stop"), Btn::Ghost, true).clicked() { click = Some(Click::Stop); } }
                    else if button(ui, if self.ld.end.is_some() { tr("Powtórz test", "Run again") } else { tr("Sprawdź", "Check") }, Btn::Primary, !self.st.busy() && !self.gaming_busy()).clicked() { click = Some(Click::Ask); }
                });
            });
            if let Some(l) = &live { running(ui, l, en); }
            else if let Some(end) = &self.ld.end { finished(ui, end, en, &mut click); }
        });
        ui.add_space(8.0);
        card(ui, Id::new("load_watch"), |ui| {
            ui.horizontal(|ui| {
                squircle(ui, "📡", TEAL, 40.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.set_width((ui.available_width() - 90.0).max(200.0));
                    ui.label(bold(tr("Czujka w tle", "Background watch"), 16.5).color(TEXT));
                    ui.add(egui::Label::new(RichText::new(tr("Zapisuje, co obciąża komputer, gdy nikt przy nim nie siedzi, i co cichnie po otwarciu Menedżera zadań. Działa, dopóki NEXUS jest włączony, także w zasobniku. Wszystko zostaje na tym komputerze.", "Writes down what loads the computer while nobody is at it, and what goes quiet when Task Manager opens. Works while NEXUS is running, also in the tray. Everything stays on this computer.")).color(MUTED).size(13.5)).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| { toggle(ui, &mut watch, true); });
            });
            if watch || log.minutes > 0 || !log.programs.is_empty() { seen_list(ui, &log, en, &mut click); }
        });
        ui.add_space(8.0);
        group(ui, Id::new("load_security"), |ui| {
            if row(ui, RowSpec { icon: "🔒", color: BLUE, title: tr("Podejrzewasz koparkę?", "Suspect a miner?"), subtitle: tr("Zrób pełne skanowanie albo skanowanie offline w Zabezpieczeniach Windows. NEXUS tylko mierzy. Nie jest antywirusem i niczego nie usuwa.", "Run a full or an offline scan in Windows Security. NEXUS only measures. It's no antivirus and deletes nothing."), sep: false, clickable: true }, chevron).clicked() { click = Some(Click::Security); }
        });
        ui.add_space(8.0);
        if watch != self.settings.watch_load {
            self.settings.watch_load = watch;
            let _ = self.settings.save();
            self.log(Level::Info, self.tr(if watch { "Czujka obciążenia włączona" } else { "Czujka obciążenia wyłączona" }, if watch { "Load watch on" } else { "Load watch off" }));
        }
        match click {
            Some(Click::Ask) => self.ld.asking = true,
            Some(Click::Stop) => { self.ld.test = None; self.ld.called = None; }
            Some(Click::Close) => self.ld.end = None,
            Some(Click::Security) => { let _ = open_url("windowsdefender://threat/"); }
            Some(Click::Folder(p)) => { let _ = hidden_command("explorer.exe").arg("/select,").arg(&p).spawn(); }
            Some(Click::Clear) => {
                // a new watch starts with an empty list; the old one writes nothing after it is dropped
                self.ld.watch = None;
                match load::forget() { Ok(()) => self.ld.log = Some(Log::default()), Err(e) => self.notify(Level::Err, self.tr("Czujka w tle", "Background watch"), &e.to_string()) }
                self.ld.refreshed = None;
            }
            None => {}
        }
        if self.ld.asking {
            let r = confirm_modal(ui.ctx(), ModalSpec { id: "dlg_load", icon: "🔎", title: tr("Sprawdzić, czy coś się ukrywa?", "Check whether something is hiding?"), accent: ORANGE, width: 520.0, confirm: tr("Zacznij", "Start"), cancel: tr("Anuluj", "Cancel"), can_confirm: true, danger: false }, |ui| {
                body_text(ui, tr("Test trwa około trzech minut. Najwięcej powie, gdy komputer głośno pracuje, a Ty nic na nim nie robisz.", "The test takes about three minutes. It tells the most when the computer is loud while you aren't doing anything on it."));
                bullet(ui, TEAL, "1.", tr("Zamknij gry, przeglądarkę i inne programy.", "Close games, the browser and other programs."));
                bullet(ui, TEAL, "2.", tr("Po minucie NEXUS otworzy Menedżera zadań. Zostaw go na ekranie.", "After a minute NEXUS opens Task Manager. Leave it on the screen."));
                bullet(ui, TEAL, "3.", tr("Zamknij go, gdy NEXUS o to poprosi.", "Close it when NEXUS asks you to."));
                ui.add_space(6.0);
                body_text(ui, tr("NEXUS tylko mierzy. Nie jest antywirusem i niczego nie usuwa.", "NEXUS only measures. It's no antivirus and deletes nothing."));
            });
            if let Some(ok) = r {
                self.ld.asking = false;
                if ok {
                    self.ld.end = None;
                    self.ld.test = Some(Test::start(ui.ctx().clone()));
                    self.log(Level::Info, self.tr("Test ukrytych koparek", "Hidden miner test"));
                }
            }
        }
    }
}

fn running(ui: &mut Ui, l: &Live, en: bool) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let wait = matches!(l.step, Step::Close | Step::CloseFirst);
        ui.label(bold(step_text(l.step, en), 15.0).color(if wait { ORANGE } else { TEXT }));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.label(bold(percent(l.now), 13.0).color(MUTED)); });
    });
    ui.add_space(4.0);
    progress_bar(ui, Id::new("load_step"), l.part, 8.0, true);
}

fn finished(ui: &mut Ui, end: &Result<Outcome, Failed>, en: bool, click: &mut Option<Click>) {
    let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
    ui.add_space(12.0);
    let o = match end { Ok(o) => o, Err(f) => { callout(ui, ORANGE, "⚠", failed_text(*f, en)); return; } };
    let (color, sign, title, text) = verdict_text(o, en);
    ui.horizontal(|ui| { ui.label(RichText::new(sign).color(color).size(17.0)); ui.label(heavy(title, 18.0).color(TEXT)); });
    ui.add(egui::Label::new(RichText::new(text).color(MUTED).size(13.5)).wrap());
    ui.add_space(8.0);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 28.0;
        ui.columns(3, |c| {
            for (n, name) in [tr("Przed", "Before"), tr("Z Menedżerem zadań", "With Task Manager"), tr("Po zamknięciu", "After closing it")].into_iter().enumerate() {
                let ui = &mut c[n];
                ui.label(bold(name, 13.0).color(MUTED));
                for (id, label, v) in [("cpu", "CPU", o.total[n].cpu), ("gpu", "GPU", o.total[n].gpu)] {
                    ui.horizontal(|ui| { ui.label(RichText::new(label).color(MUTED).size(12.5)); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.label(bold(format!("{v:.0}%"), 13.0).color(TEXT)); }); });
                    progress_bar(ui, Id::new(("load", id, n)), v / 100.0, 8.0, false);
                }
            }
        });
    });
    if o.verdict == Verdict::Hides && o.programs.is_empty() {
        ui.add_space(8.0);
        bullet(ui, ORANGE, "•", tr("Na liście programów nie widać, co to było.", "The list of programs doesn't show what it was."));
    }
    for (p, t) in &o.programs { ui.add_space(8.0); program(ui, p, percent(t[0]), if o.verdict == Verdict::Hides { Rating::Check } else { Rating::Known }, None, en, click); }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if o.verdict == Verdict::Hides && button(ui, tr("Otwórz Zabezpieczenia Windows", "Open Windows Security"), Btn::Ghost, true).clicked() { *click = Some(Click::Security); }
        if button(ui, tr("Zamknij wynik", "Close the result"), Btn::Ghost, true).clicked() { *click = Some(Click::Close); }
    });
}

/// A program with its owner, place and load.
fn program(ui: &mut Ui, p: &Program, load: String, r: Rating, more: Option<String>, en: bool, click: &mut Option<Click>) {
    let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.set_width((ui.available_width() - 130.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(bold(name(p, en), 14.5).color(TEXT));
                match r { Rating::Check => badge(ui, tr("Do sprawdzenia", "Worth checking"), ORANGE), Rating::Unknown => badge(ui, tr("Nieznany", "Unknown"), GRAY), Rating::Known => {} }
            });
            ui.label(RichText::new(format!("{}  ·  {load}", tx(whose(p, en)))).color(MUTED).size(13.0));
            if let Some(m) = more { ui.label(RichText::new(m).color(MUTED).size(13.0)); }
            if let Some(o) = p.odd().filter(|_| r == Rating::Check) { ui.add(egui::Label::new(RichText::new(odd_text(o, en)).color(ORANGE).size(13.0)).wrap()); }
            if r != Rating::Known && p.path.contains('\\') { ui.add(egui::Label::new(RichText::new(&p.path).color(DIM).size(12.0)).truncate()); }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if r != Rating::Known && p.path.contains('\\') && p.who != Who::Unknown && pill_button(ui, tr("Pokaż plik", "Show file")).clicked() { *click = Some(Click::Folder(p.path.clone())); } });
    });
}

fn seen_list(ui: &mut Ui, log: &Log, en: bool, click: &mut Option<Click>) {
    let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
    ui.add_space(10.0);
    if log.minutes == 0 && log.programs.is_empty() {
        bullet(ui, TEAL, "•", tr("Pierwszy wynik pojawi się po kilku minutach bez myszki i klawiatury.", "The first result comes after a few minutes without the mouse and keyboard."));
        return;
    }
    ui.horizontal(|ui| {
        ui.label(bold(if log.minutes > 0 { format!("{} {}", tr("Sprawdzono bez Ciebie:", "Checked without you:"), long(log.minutes, en)) } else { tr("Zauważone programy", "Programs noticed").into() }, 13.5).color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if pill_button(ui, tr("Wyczyść", "Clear")).clicked() { *click = Some(Click::Clear); } });
    });
    if log.programs.is_empty() { bullet(ui, GREEN, "✔", tr("Przez ten czas nic mocno nie obciążało komputera.", "Nothing loaded the computer heavily in that time.")); return; }
    let all = Id::new("load_all");
    let open = ui.ctx().data(|d| d.get_temp::<bool>(all)).unwrap_or(false);
    let list = log.sorted();
    for s in list.iter().take(if open { usize::MAX } else { 5 }) {
        ui.add_space(8.0);
        let mut more = vec![];
        if s.hid > 0 { more.push(format!("{} {}", tr("Ucichł po otwarciu Menedżera zadań:", "Went quiet when Task Manager opened:"), tx(times(s.hid, en)))); }
        if s.calmed > 0 { more.push(format!("{} {}", tr("Cichnie, gdy wracasz:", "Goes quiet when you return:"), tx(times(s.calmed, en)))); }
        let load = if s.minutes > 0 { format!("{}  ·  {}", long(s.minutes, en), percent(s.load)) } else { percent(s.load) };
        program(ui, &s.program, load, s.rating(), (!more.is_empty()).then(|| more.iter().map(tx).collect::<Vec<_>>().join("  ·  ")), en, click);
    }
    if list.len() > 5 { ui.add_space(8.0); if pill_button(ui, if open { tr("Pokaż mniej", "Show less") } else { tr("Pokaż wszystkie", "Show all") }).clicked() { ui.ctx().data_mut(|d| d.insert_temp(all, !open)); } }
    ui.add_space(8.0);
    ui.add(egui::Label::new(RichText::new(tr("Windows sam pracuje, gdy odchodzisz: instaluje aktualizacje, skanuje i porządkuje dysk, a po Twoim powrocie przestaje. Podpis nie daje pewności, a jego brak nie oznacza wirusa.", "Windows works by itself when you leave: it installs updates, scans and tidies the disk, and stops when you return. A signature is no guarantee, and a missing one doesn't mean a virus.")).color(DIM).size(12.5)).wrap());
}
