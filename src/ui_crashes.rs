//! Hardware tests page: explained blue screens, and the guide for the processor and memory.
use super::*;
use crate::{crashes::{self, Crash, Suspect}, power::{self, Why}, stress::Test};

#[derive(Default)]
pub struct CrashUi { list: Option<Result<Vec<Crash>, String>>, rx: Option<Receiver<Result<Vec<Crash>, String>>> }

fn suspect_look(s: Suspect, en: bool) -> (&'static str, Color32, &'static str) {
    match s {
        Suspect::Memory => ("📏", GREEN, if en { "Test the memory" } else { "Przetestuj RAM" }),
        Suspect::Processor => ("🔥", ORANGE, if en { "Test the processor" } else { "Przetestuj procesor" }),
        Suspect::Graphics => ("🎮", PURPLE, if en { "Test the card" } else { "Przetestuj kartę" }),
        Suspect::Drivers => ("🔧", BLUE, if en { "Check the drivers" } else { "Sprawdź sterowniki" }),
        Suspect::Disk => ("💾", TEAL, if en { "Check the drive" } else { "Sprawdź dysk" }),
        Suspect::Power => ("⚡", YELLOW, if en { "Test the power supply" } else { "Przetestuj zasilacz" }),
        Suspect::Windows => ("🖥", INDIGO, if en { "Repair Windows" } else { "Napraw Windows" }),
    }
}

impl App {
    fn check_suspect(&mut self, s: Suspect) {
        let script = |id: &str| crate::scripts::find(id).map(|s| s.title().to_string()).unwrap_or_default();
        match s {
            Suspect::Memory => self.choose_test(Test::Ram),
            Suspect::Processor => self.choose_test(Test::Cpu),
            Suspect::Graphics => self.choose_test(Test::Gpu),
            Suspect::Power => self.choose_test(Test::Power),
            Suspect::Drivers => self.tab = Page::Drivers,
            Suspect::Disk => { self.catalog_search = script("sprawdz_stan_zdrowia_dyskow_windows"); self.tab = Page::Library; }
            Suspect::Windows => { self.catalog_search = script("sfc_repair"); self.tab = Page::Library; }
        }
    }

    pub(super) fn crashes_page(&mut self, ui: &mut Ui, en: bool) {
        page_header(ui, Page::Crashes, if en { "Crashes and blue screens" } else { "Awarie i niebieskie ekrany" }, if en { "Blue screens and sudden restarts from the Windows log, in plain words." } else { "Niebieskie ekrany i nagłe restarty z dziennika Windows, po ludzku." });
        if let Some(r) = self.cr.rx.as_ref().and_then(|rx| rx.try_recv().ok()) { self.cr.list = Some(r); self.cr.rx = None; }
        if self.cr.list.is_none() && self.cr.rx.is_none() {
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            thread::spawn(move || { let _ = tx.send(crashes::read()); ctx.request_repaint(); });
            self.cr.rx = Some(rx);
        }
        let mut go = None;
        match &self.cr.list {
            None => { ui.horizontal(|ui| { spinner(ui, 20.0, TEXT); ui.label(RichText::new(if en { "Reading the log…" } else { "Czytam dziennik…" })); }); }
            Some(Err(e)) => callout(ui, RED, "✖", e),
            Some(Ok(l)) if l.is_empty() => callout(ui, GREEN, "✔", if en { "The log holds no crashes." } else { "W dzienniku nie ma żadnych awarii." }),
            Some(Ok(l)) => {
                if let Some((s, n)) = crashes::pattern(l) {
                    let (icon, color, what) = suspect_look(s, en);
                    card(ui, Id::new("crash_pattern"), |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            squircle(ui, icon, color, 44.0);
                            ui.add_space(6.0);
                            ui.vertical(|ui| { ui.label(heavy(if en { "One cause keeps coming back" } else { "Jedna przyczyna się powtarza" }, 20.0)); ui.label(RichText::new(format!("{} {n}/{}", tx(if en { "Crashes of this kind:" } else { "Awarie tego rodzaju:" }), l.len())).color(MUTED)); });
                        });
                        ui.add_space(8.0);
                        if button(ui, what, Btn::Primary, true).clicked() { go = Some(s); }
                    });
                    ui.add_space(10.0);
                }
                card(ui, Id::new("crash_list"), |ui| for (i, c) in l.iter().enumerate() {
                    let (icon, color, what) = suspect_look(c.suspect(), en);
                    let title = if c.code.is_some() { c.title() } else if c.button { tx(if en { "Power button held" } else { "Przytrzymany przycisk zasilania" }) } else { tx(if en { "Sudden restart" } else { "Nagły restart" }) };
                    ui.horizontal_top(|ui| {
                        squircle(ui, icon, color, 32.0);
                        ui.add_space(4.0);
                        ui.allocate_ui_with_layout(vec2(ui.available_width() - 190.0, 0.0), Layout::top_down(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.label(bold(title, 15.0));
                            ui.add(egui::Label::new(RichText::new(c.about(en)).size(13.5).color(MUTED)).wrap());
                            ui.label(RichText::new(c.at.clone()).size(12.5).color(DIM));
                        });
                        ui.allocate_ui_with_layout(vec2(ui.available_width(), 32.0), Layout::right_to_left(Align::Center), |ui| if pill_button(ui, what).clicked() { go = Some(c.suspect()); });
                    });
                    ui.add_space(6.0);
                    if i + 1 < l.len() { let r = ui.available_rect_before_wrap(); ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, SEP)); ui.add_space(8.0); }
                });
            }
        }
        if let Some(s) = go { self.check_suspect(s); }
    }

    pub(super) fn guide_page(&mut self, ui: &mut Ui, en: bool) {
        page_header(ui, Page::Bios, if en { "CPU, RAM and GPU (BIOS)" } else { "Procesor, RAM i karta (BIOS)" }, if en { "These settings live in the BIOS. NEXUS shows the steps and checks the result." } else { "Te ustawienia są w BIOS-ie. NEXUS pokazuje kroki i sprawdza wynik." });
        let cpu: String = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0").and_then(|k| k.get_value("ProcessorNameString")).unwrap_or_default();
        let amd = cpu.contains("AMD");
        let laptop = power::here() == Why::Laptop;
        let (mut test, mut bios) = (None, false);
        let rebar = self.rebar_now();
        let steps = |ui: &mut Ui, list: &[&str]| for (i, s) in list.iter().enumerate() {
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 12.0, alpha(BLUE, 0.3));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, i + 1, FontId::new(13.0, bf()), TEXT);
                ui.add(egui::Label::new(RichText::new(*s).size(14.5)).wrap());
            });
        };
        section(ui, if en { "Processor: lower voltage" } else { "Procesor: niższe napięcie" });
        card(ui, Id::new("guide_cpu"), |ui| {
            ui.set_width(ui.available_width());
            ui.label(bold(cpu.trim(), 16.0));
            if laptop { ui.add(egui::Label::new(RichText::new(if en { "Most laptops lock these settings. Clean the fans first: it helps more." } else { "Większość laptopów blokuje te ustawienia. Najpierw wyczyść wentylatory, to daje więcej." }).color(MUTED)).wrap()); }
            ui.add_space(4.0);
            if amd {
                steps(ui, if en { &[
                    "Run the processor test for 15 minutes. It must pass before you change anything.",
                    "In the BIOS find Precision Boost Overdrive, choose Advanced, then Curve Optimizer. The name may differ a little.",
                    "Set All Cores, Negative, 10. Change nothing else.",
                    "Save, start Windows and run the test in One by one mode for at least 30 minutes.",
                    "No errors? Go to 15, then 20. Most processors stop somewhere between 10 and 30.",
                    "An error, a restart or a WHEA blue screen means too much: go back by 5 to 10.",
                ] } else { &[
                    "Zrób test procesora przez 15 minut. Musi przejść, zanim cokolwiek zmienisz.",
                    "W BIOS-ie znajdź Precision Boost Overdrive, wybierz Advanced, potem Curve Optimizer. Nazwa może się trochę różnić.",
                    "Ustaw All Cores, Negative, 10. Nic więcej nie zmieniaj.",
                    "Zapisz, uruchom Windows i zrób test w trybie Po rdzeniu, co najmniej 30 minut.",
                    "Bez błędów? Przejdź na 15, potem na 20. Większość procesorów kończy między 10 a 30.",
                    "Błąd, restart albo niebieski ekran WHEA oznacza, że to za dużo. Cofnij się o 5 do 10.",
                ] });
            } else {
                steps(ui, if en { &[
                    "Update the BIOS first. For 13th and 14th generation Core this also fixes voltages that damaged some processors.",
                    "Choose Intel Default Settings as the starting point.",
                    "Run the processor test for 15 minutes. It must pass before you change anything.",
                    "If the BIOS allows it, set Core Voltage Offset to minus 0.030 V. Many processors without the letter K have this locked.",
                    "Test for 30 minutes, then lower by another 0.010 V. After an error go back by 0.020 V.",
                ] } else { &[
                    "Najpierw zaktualizuj BIOS. W Core 13. i 14. generacji usuwa to też napięcia, które uszkadzały część procesorów.",
                    "Jako punkt wyjścia wybierz Intel Default Settings.",
                    "Zrób test procesora przez 15 minut. Musi przejść, zanim cokolwiek zmienisz.",
                    "Jeśli BIOS pozwala, ustaw Core Voltage Offset na minus 0,030 V. Wiele procesorów bez litery K ma to zablokowane.",
                    "Testuj 30 minut, potem obniż o kolejne 0,010 V. Po błędzie cofnij się o 0,020 V.",
                ] });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button(ui, if en { "Test the processor" } else { "Przetestuj procesor" }, Btn::Primary, true).clicked() { test = Some(Test::Cpu); }
                if button(ui, if en { "Restart to the BIOS…" } else { "Uruchom do BIOS-u…" }, Btn::Ghost, true).clicked() { bios = true; }
            });
        });
        ui.add_space(8.0);
        section(ui, if en { "Memory: its full speed" } else { "RAM: pełna szybkość" });
        card(ui, Id::new("guide_ram"), |ui| {
            ui.set_width(ui.available_width());
            steps(ui, if en { &[
                "In the BIOS turn on the memory profile: EXPO, DOCP or XMP. Without it memory runs slower than you paid for.",
                "The first start may take a few minutes. A black screen during this time is normal.",
                "Run the memory test for at least 30 minutes.",
                "Errors? Update the BIOS. If that doesn't help, choose the same profile and lower the speed by one step, for example from 6400 to 6000.",
                "Don't raise voltages above the profile. If the PC doesn't start, clear the BIOS settings as the motherboard manual says.",
            ] } else { &[
                "W BIOS-ie włącz profil pamięci: EXPO, DOCP albo XMP. Bez niego RAM działa wolniej, niż kupiłeś.",
                "Pierwszy start może trwać kilka minut. Czarny ekran w tym czasie jest normalny.",
                "Zrób test pamięci RAM, co najmniej 30 minut.",
                "Są błędy? Zaktualizuj BIOS. Jeśli to nie pomoże, zostaw profil i obniż szybkość o jeden krok, na przykład z 6400 na 6000.",
                "Nie podnoś napięć ponad profil. Jeśli komputer nie startuje, wyczyść ustawienia BIOS-u według instrukcji płyty.",
            ] });
            ui.add_space(8.0);
            if button(ui, if en { "Test the memory" } else { "Przetestuj RAM" }, Btn::Primary, true).clicked() { test = Some(Test::Ram); }
        });
        ui.add_space(8.0);
        section(ui, "Resizable BAR");
        card(ui, Id::new("guide_rebar"), |ui| {
            ui.set_width(ui.available_width());
            let now = rebar;
            ui.label(bold(match (now, en) { (Some(true), false) => "Teraz: włączony", (Some(true), true) => "Now: on", (Some(false), false) => "Teraz: wyłączony", (Some(false), true) => "Now: off", (None, false) => "Teraz: brak odczytu", (None, true) => "Now: can't read it" }, 16.0).color(match now { Some(true) => GREEN, Some(false) => ORANGE, None => MUTED }));
            ui.add_space(4.0);
            steps(ui, if en { &[
                "Update the BIOS. Resizable BAR needs an RTX 30 or newer card (or a Radeon RX 6000 or newer) and a processor and board from about 2020 on.",
                "In the BIOS turn on Above 4G Decoding, then Re-Size BAR Support (Gigabyte, ASUS) or Smart Access Memory (AMD boards). The names differ a little.",
                "If the BIOS has CSM, turn it off. Windows must start in UEFI mode, which is normal on new PCs.",
                "Save and start Windows. NEXUS shows here and on the card's page whether it works.",
            ] } else { &[
                "Zaktualizuj BIOS. Resizable BAR wymaga karty RTX 30 lub nowszej (albo Radeon RX 6000 lub nowszy) oraz procesora i płyty mniej więcej od 2020 roku.",
                "W BIOS-ie włącz Above 4G Decoding, a potem Re-Size BAR Support (Gigabyte, ASUS) albo Smart Access Memory (płyty AMD). Nazwy mogą się trochę różnić.",
                "Jeśli BIOS ma CSM, wyłącz go. Windows musi startować w trybie UEFI, co jest normalne w nowych komputerach.",
                "Zapisz i uruchom Windows. NEXUS pokaże tutaj i na stronie karty, czy działa.",
            ] });
            ui.add_space(8.0);
            if button(ui, if en { "Restart to the BIOS…" } else { "Uruchom do BIOS-u…" }, Btn::Ghost, true).clicked() { bios = true; }
        });
        if let Some(t) = test { self.choose_test(t); }
        if bios { if let Some(name) = crate::scripts::find("bios_restart").and_then(|s| s.titles.first().copied()) { self.open_script(name); } }
    }
}
