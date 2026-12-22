//! The window where the user writes to the authors of NEXUS, and the bar shown after a crash.
use super::*;
use crate::feedback::{self, Kind as Report};

#[derive(Default)]
pub struct FeedbackUi {
    open: bool,
    kind: Report,
    text: String,
    /// Technical details, ready to read and change before sending.
    data: String,
    with_data: bool,
    /// Why NEXUS closed last time.
    crash: Option<String>,
}

impl App {
    /// Opens the window. `error` is a message from the log that the report is about.
    pub(super) fn open_feedback(&mut self, error: Option<&str>) {
        // the last errors of this session, newest first, each once
        let mut errors: Vec<&str> = error.into_iter().collect();
        for l in self.log.iter().rev().filter(|l| l.level == Level::Err) {
            if errors.len() < 3 && !errors.contains(&l.text.as_str()) { errors.push(&l.text); }
        }
        let mut data = feedback::computer();
        for e in errors {
            let short: String = e.chars().take(300).collect();
            data += &format!("{} {}\n", feedback::code(e), short.replace(['\r', '\n'], " "));
        }
        let f = &mut self.fb;
        f.data = feedback::clean(&data);
        (f.open, f.with_data) = (true, true);
        if error.is_some() { f.kind = Report::Bug; }
    }

    /// Reads the note left by a crash. Called once, at startup.
    pub fn look_for_crash(&mut self) { self.fb.crash = feedback::take_crash(); }

    /// Bar on top of every page after NEXUS closed because of an error.
    pub(super) fn crash_bar(&mut self, ui: &mut Ui) {
        let Some(crash) = self.fb.crash.clone() else { return };
        let (mut report, mut hide) = (false, false);
        glass(ui, Id::new("crash_bar"), 18.0, Margin::symmetric(16, 12), false, None, |ui| {
            ui.horizontal(|ui| {
                squircle(ui, "⚠", RED, 34.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(heavy(self.tr("NEXUS zamknął się ostatnio przez błąd", "NEXUS closed because of an error last time"), 16.0).color(TEXT));
                    ui.add(egui::Label::new(RichText::new(self.tr("Zgłoś go, a szybciej go naprawimy.", "Report it and we'll fix it sooner.")).size(13.0).color(MUTED)).truncate());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, self.tr("Zgłoś", "Report it"), Btn::Primary, true).clicked() { report = true; }
                    if button(ui, self.tr("Ukryj", "Hide"), Btn::Ghost, true).clicked() { hide = true; }
                });
            });
        });
        ui.add_space(12.0);
        if report { self.open_feedback(Some(&crash)); }
        if report || hide { self.fb.crash = None; }
    }

    pub(super) fn feedback_dialog(&mut self, ctx: &egui::Context) {
        if !self.fb.open { return; }
        let en = self.lang_en;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        let f = &mut self.fb;
        let ready = f.text.trim().chars().count() >= 5;
        let mut copy = false;
        let r = confirm_modal(ctx, ModalSpec { id: "dlg_feedback", icon: "📋", title: tr("Napisz do nas", "Write to us"), accent: BLUE, width: 640.0, confirm: tr("Dalej na GitHubie  ↗", "Continue on GitHub  ↗"), cancel: tr("Anuluj", "Cancel"), can_confirm: ready, danger: false }, |ui| {
            let opts = [tr("Błąd", "Bug"), tr("Pomysł", "Idea"), tr("Opinia", "Opinion")];
            if let Some(i) = segmented(ui, Id::new("feedback_kind"), &opts, f.kind as usize) { f.kind = Report::ALL[i]; }
            ui.add_space(12.0);
            let hint = match f.kind {
                Report::Bug => tr("Co się stało i co było kliknięte tuż przed tym?", "What happened, and what did you click just before?"),
                Report::Idea => tr("Co dodać albo zmienić i do czego Ci się to przyda?", "What should be added or changed, and what would you use it for?"),
                Report::Opinion => tr("Co się podoba, a co przeszkadza?", "What do you like, and what gets in the way?"),
            };
            text_area(ui, &mut f.text, hint, 4, 1500, false);
            ui.add_space(10.0);
            callout(ui, BLUE, "ℹ", tr("Otworzy się GitHub z wypełnionym formularzem. Zgłoszenie wyślesz tam sam i będzie publiczne, więc nie wpisuj haseł ani danych osobowych. Potrzebne jest darmowe konto GitHub.", "GitHub opens with the form filled in. You submit it there yourself and it will be public, so don't include passwords or personal data. You need a free GitHub account."));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                toggle(ui, &mut f.with_data, true);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(bold(tr("Dołącz dane techniczne i kody błędów", "Add technical details and error codes"), 14.0).color(TEXT));
                    ui.label(RichText::new(tr("Możesz je przeczytać, zmienić lub usunąć.", "You can read, change or delete them.")).size(13.0).color(MUTED));
                });
            });
            if f.with_data { ui.add_space(8.0); text_area(ui, &mut f.data, "", 6, 3000, true); }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if pill_button(ui, tr("Kopiuj treść", "Copy the text")).clicked() { copy = true; }
                ui.label(RichText::new(tr("Nie masz konta? Skopiuj i wyślij nam inaczej.", "No account? Copy it and send it to us another way.")).size(13.0).color(MUTED));
            });
        });
        let data = if f.with_data { f.data.trim().to_string() } else { String::new() };
        let text = f.text.trim().to_string();
        let kind = f.kind;
        if copy {
            ctx.copy_text(feedback::plain(&text, &data));
            self.toast(Level::Ok, tr("Skopiowano", "Copied"), tr("Treść zgłoszenia jest w schowku.", "The report is on the clipboard."));
        }
        let Some(send) = r else { return };
        self.fb.open = false;
        if !send { return; }
        let (url, whole) = feedback::url(kind, &text, &data);
        if !whole { ctx.copy_text(feedback::plain(&text, &data)); }
        let title = tr("Zgłoszenie", "Your report");
        match open_url(&url) {
            Ok(()) => {
                self.fb.text.clear();
                self.notify(Level::Ok, title, if whole { tr("Otwarto GitHub. Sprawdź formularz i wyślij go tam.", "GitHub is open. Check the form and submit it there.") } else { tr("Otwarto GitHub. Zgłoszenie jest długie: wklej całość ze schowka (Ctrl+V) w polu danych technicznych.", "GitHub is open. The report is long: paste all of it (Ctrl+V) into the technical details field.") });
            }
            Err(e) => {
                ctx.copy_text(feedback::plain(&text, &data));
                self.notify(Level::Err, title, &format!("{} ({e})", tr("Nie udało się otworzyć przeglądarki. Treść zgłoszenia jest w schowku.", "The browser didn't open. The report is on the clipboard.")));
            }
        }
    }
}

/// A box for longer text.
fn text_area(ui: &mut Ui, text: &mut String, hint: &str, rows: usize, limit: usize, mono: bool) {
    Frame::new().fill(Color32::from_black_alpha(60)).stroke(Stroke::new(1.0_f32, white(0.08))).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let font = if mono { FontId::monospace(12.5) } else { FontId::proportional(14.5) };
        ui.add(egui::TextEdit::multiline(text).frame(false).font(font).text_color(if mono { MUTED } else { TEXT }).hint_text(RichText::new(tx(hint)).color(DIM)).desired_rows(rows).char_limit(limit).desired_width(f32::INFINITY));
    });
}
