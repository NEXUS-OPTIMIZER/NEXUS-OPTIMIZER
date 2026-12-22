//! The card that compacts RAM and shows how much came free.
use super::*;
use crate::memory::{self, Done};

#[derive(Default)]
pub struct MemoryUi {
    running: Option<Receiver<Result<Done, String>>>,
    last: Option<Done>,
}

const GB: f32 = 1_073_741_824.0;
fn gb(bytes: u64, en: bool) -> String { let t = format!("{:.1} GB", bytes as f32 / GB); if en { t } else { t.replace('.', ",") } }

impl App {
    pub(super) fn compact_ram(&mut self) {
        if self.mem.running.is_some() { return; }
        self.log(Level::Info, self.tr("Kompaktowanie RAM…", "Compacting RAM…"));
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || { let _ = tx.send(memory::compact()); });
        self.mem.running = Some(rx);
    }

    pub(super) fn ram_card(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        let tr = |pl: &'static str, e: &'static str| if en { e } else { pl };
        if let Some(r) = self.mem.running.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.mem.running = None;
            match r {
                Ok(d) => { self.mem.last = Some(d); self.notify(Level::Ok, "RAM", &format!("{} {}", tr("Zwolniono", "Freed"), gb(d.freed(), en))); }
                Err(e) => self.notify(Level::Err, "RAM", &e),
            }
        }
        let running = self.mem.running.is_some();
        if running { ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)); }
        let (used, total) = (self.overlay_metrics.ram_used_gb * GB, self.overlay_metrics.ram_total_gb * GB);
        let last = self.mem.last.filter(|_| !running);
        let mut go = false;
        card(ui, Id::new("ram_card"), |ui| {
            ui.horizontal(|ui| {
                squircle(ui, "💾", PURPLE, 40.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.set_width((ui.available_width() - 200.0).max(200.0));
                    ui.label(bold(tr("Kompaktowanie RAM", "Compact RAM"), 16.5).color(TEXT));
                    ui.add(egui::Label::new(RichText::new(tr("Programy oddają pamięć, której teraz nie używają. Nic się nie zamyka, a gry ze Steam, Epic i innych sklepów są pomijane.", "Programs give back the memory they aren't using right now. Nothing is closed, and games from Steam, Epic and other shops are left alone.")).color(MUTED).size(13.5)).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if running { spinner(ui, 24.0, TEXT); } else if button(ui, tr("Kompaktuj RAM", "Compact RAM"), Btn::Primary, true).clicked() { go = true; }
                });
            });
            ui.add_space(12.0);
            let bar = |ui: &mut Ui, id: &str, name: &str, bytes: f32| {
                ui.horizontal(|ui| {
                    ui.label(bold(name, 13.0).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.label(bold(format!("{} / {}", gb(bytes as u64, en), gb(total as u64, en)), 13.0).color(TEXT)); });
                });
                progress_bar(ui, Id::new(("ram", id)), if total > 0.0 { bytes / total } else { 0.0 }, 8.0, false);
            };
            match last {
                Some(d) => {
                    bar(ui, "before", tr("Przed", "Before"), d.before as f32);
                    ui.add_space(4.0);
                    bar(ui, "after", tr("Po", "After"), d.after as f32);
                    ui.add_space(8.0);
                    ui.label(heavy(format!("{} {}", tr("Zwolniono", "Freed"), gb(d.freed(), en)), 18.0).color(GREEN));
                    ui.add(egui::Label::new(RichText::new(tr("Programy z czasem wezmą część pamięci z powrotem i to normalne. Przez chwilę mogą reagować wolniej.", "Programs take some of the memory back over time, and that's normal. For a moment they may respond more slowly.")).color(MUTED).size(13.0)).wrap());
                }
                None => {
                    bar(ui, "now", if running { tr("Zwalnianie…", "Freeing…") } else { tr("Teraz zajęte", "In use now") }, used);
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new(tr("Pomaga, gdy RAM jest prawie pełny. Przy wolnym RAM-ie nie doda FPS.", "Helps when RAM is almost full. With RAM to spare it won't add FPS.")).color(MUTED).size(13.0)).wrap());
                }
            }
        });
        ui.add_space(8.0);
        if go { self.compact_ram(); }
    }
}
