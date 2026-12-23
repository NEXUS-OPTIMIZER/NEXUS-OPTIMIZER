//! The look of NEXUS: the choice at the first start and the same choice later in the menu.
use super::*;
use crate::theme::{ACCENTS, THEMES};

/// A small picture of the window in this theme; true when clicked.
fn theme_tile(ui: &mut Ui, size: egui::Vec2, look: Look, name: &str, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, name));
    let hov = smooth(ui.ctx(), resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 14.0);
    let sel = smooth(ui.ctx(), resp.id.with("s"), if selected { 1.0 } else { 0.0 }, 14.0);
    let (p, t) = (ui.painter(), look.theme());
    let blobs = scene_blobs(rect, 0.0, t);
    p.add(aurora_mesh(rect, 14.0, &blobs, t.base, 24, 16));
    // the menu on the left and a card with a button
    let pane = |r: Rect| { let b = bg_rgb(&blobs, t.base, r.center()); p.rect_filled(r, cr(6.0), rgb(std::array::from_fn(|j| b[j] * 0.52 + t.pane[j] * 0.48 + 9.0))); p.rect_stroke(r, cr(6.0), Stroke::new(1.0_f32, white(0.12)), StrokeKind::Inside); };
    let menu = Rect::from_min_max(rect.min + vec2(9.0, 9.0), pos2(rect.left() + rect.width() * 0.30, rect.bottom() - 34.0));
    let main = Rect::from_min_max(pos2(menu.right() + 7.0, rect.top() + 9.0), pos2(rect.right() - 9.0, rect.bottom() - 34.0));
    pane(menu);
    pane(main);
    p.rect_filled(Rect::from_min_size(menu.min + vec2(5.0, 6.0), vec2(menu.width() - 10.0, 7.0)), cr(3.0), look.color());
    for i in 1..3 { p.rect_filled(Rect::from_min_size(menu.min + vec2(5.0, 6.0 + i as f32 * 12.0), vec2(menu.width() * (0.72 - 0.12 * i as f32), 4.0)), cr(2.0), white(0.28)); }
    p.rect_filled(Rect::from_min_size(main.min + vec2(8.0, 8.0), vec2(main.width() * 0.45, 5.0)), cr(2.0), white(0.75));
    p.rect_filled(Rect::from_min_size(main.min + vec2(8.0, 18.0), vec2(main.width() * 0.65, 4.0)), cr(2.0), white(0.28));
    p.rect_filled(Rect::from_min_size(pos2(main.left() + 8.0, main.bottom() - 17.0), vec2(main.width() * 0.34, 10.0)), cr(5.0), look.color());
    p.text(pos2(rect.left() + 12.0, rect.bottom() - 17.0), Align2::LEFT_CENTER, tx(name), FontId::new(13.5, bf()), TEXT);
    if sel > 0.01 { p.text(pos2(rect.right() - 13.0, rect.bottom() - 17.0), Align2::RIGHT_CENTER, "✔", FontId::proportional(13.5), white(sel)); }
    p.rect_stroke(rect, cr(14.0), Stroke::new(1.0 + sel, lerp_color(white(0.12 + 0.18 * hov), Color32::WHITE, sel * 0.9)), StrokeKind::Inside);
    focus_ring(ui, &resp, rect, 14.0);
    resp.clicked()
}

/// A round sample of a button colour. The first one, with two halves, means "as in the theme".
fn color_dot(ui: &mut Ui, color: Color32, name: &str, auto: bool, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tx(name));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, name));
    let sel = smooth(ui.ctx(), resp.id.with("s"), if selected { 1.0 } else { 0.0 }, 14.0);
    let p = ui.painter();
    p.circle_filled(rect.center(), 12.0, color);
    if auto { p.text(rect.center(), Align2::CENTER_CENTER, "A", FontId::new(12.0, bf()), Color32::WHITE); }
    p.circle_stroke(rect.center(), 15.5, Stroke::new(2.0_f32, white(sel * 0.95)));
    focus_ring(ui, &resp, rect, 17.0);
    resp.clicked()
}

impl App {
    /// Changes the look at once and remembers it.
    pub(super) fn set_look(&mut self, ctx: &egui::Context, look: Look) {
        self.settings.look = look;
        put_on(ctx, look);
        if let Err(e) = self.settings.save() { self.notify(Level::Err, "settings.txt", &e.to_string()); }
    }

    fn look_panel(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        let now = self.settings.look;
        let mut new = now;
        section(ui, if en { "Theme" } else { "Motyw" });
        let columns = if ui.available_width() > 640.0 { 4 } else { 2 };
        let gap = 12.0;
        let size = vec2((ui.available_width() - gap * (columns as f32 - 1.0)) / columns as f32 - 0.5, 106.0);
        for (r, line) in THEMES.chunks(columns).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (i, t) in line.iter().enumerate() {
                    let i = r * columns + i;
                    if theme_tile(ui, size, Look { theme: i, ..now }, if en { t.en } else { t.pl }, now.theme == i) { new.theme = i; }
                }
            });
            ui.add_space(2.0);
        }
        section(ui, if en { "Button color" } else { "Kolor przycisków" });
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.x = 6.0;
            if color_dot(ui, ACCENTS[now.theme().accent].color, if en { "As in the theme" } else { "Jak w motywie" }, true, now.accent.is_none()) { new.accent = None; }
            for (i, a) in ACCENTS.iter().enumerate() { if color_dot(ui, a.color, if en { a.en } else { a.pl }, false, now.accent == Some(i)) { new.accent = Some(i); } }
        });
        ui.add_space(6.0);
        group(ui, Id::new("look_effects"), |ui| {
            row(ui, RowSpec { icon: "🖱", color: INDIGO, title: if en { "Glow under the mouse" } else { "Poświata pod myszką" }, subtitle: if en { "A soft light follows the pointer, and buttons light up under it." } else { "Za kursorem idzie delikatne światło, a przyciski pod nim się rozświetlają." }, sep: true, clickable: false }, |ui| { toggle(ui, &mut new.glow, true); });
            row(ui, RowSpec { icon: "🌀", color: TEAL, title: if en { "Moving background" } else { "Ruchome tło" }, subtitle: if en { "The colors behind the panels drift slowly." } else { "Kolory za panelami powoli płyną." }, sep: false, clickable: false }, |ui| { toggle(ui, &mut new.motion, true); });
        });
        if new != now { self.set_look(ui.ctx(), new); }
    }

    pub(super) fn page_look(&mut self, ui: &mut Ui) {
        let en = self.lang_en;
        page_header(ui, Page::Look, if en { "Appearance" } else { "Wygląd" }, if en { "Changes are visible right away and NEXUS remembers them." } else { "Zmiany widać od razu, a NEXUS je zapamięta." });
        self.look_panel(ui);
        ui.add_space(10.0);
        if button(ui, if en { "Default look" } else { "Domyślny wygląd" }, Btn::Ghost, self.settings.look != Look::default()).clicked() { self.set_look(ui.ctx(), Look::default()); }
    }

    /// Shown once, right after the user agreement.
    pub(super) fn first_look_screen(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(Frame::new().inner_margin(Margin::same(24))).show(ctx, |ui| {
            let en = self.lang_en;
            let (w, h) = (ui.available_width().min(860.0), ui.available_height());
            ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                let (r, _) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::hover());
                paint_logo(ui.painter(), r.center(), 20.0, 1.0);
                ui.label(bold(if en { "Make NEXUS yours" } else { "Ustaw NEXUS po swojemu" }, 28.0).color(TEXT));
                ui.label(RichText::new(if en { "You can change all of this later under “Appearance”." } else { "Wszystko zmienisz później w zakładce „Wygląd”." }).color(MUTED));
                ui.add_space(8.0);
                ui.allocate_ui_with_layout(vec2(w, h - 130.0), Layout::top_down(Align::Min), |ui| {
                    glass(ui, Id::new("first_look"), 24.0, Margin::same(20), false, None, |ui| {
                        egui::ScrollArea::vertical().max_height((h - 226.0).max(200.0)).auto_shrink([false, true]).show(ui, |ui| { ui.set_width(ui.available_width() - 8.0); self.look_panel(ui); });
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if button(ui, if en { "Done" } else { "Gotowe" }, Btn::Primary, true).clicked() { self.first_look = false; }
                            if button(ui, if en { "I have a configuration file" } else { "Mam plik konfiguracji" }, Btn::Ghost, true).clicked() { self.first_look = false; self.tab = Page::Config; self.pick_config(ui.ctx()); }
                        });
                    });
                });
            });
        });
    }
}
