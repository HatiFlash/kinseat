//! Contrôles communs aux fenêtres : ceux de `kinseat-ui`, et le choix d'un joueur.
use crate::theme as t;
use egui::{pos2, vec2, Color32, CornerRadius, FontId, Response, Sense, Stroke};
pub use kinseat_ui::{actions, close, dismiss, error, field};

/// Code à quatre chiffres.
pub fn code(ui: &mut egui::Ui, value: &mut String, secret: bool) -> Response {
    let look = t::Cells {
        count: 4,
        secret,
        error: false,
    };
    t::code_field(ui, value, 4, look)
}

/// Pastille d'un joueur : avatar et nom, à sa couleur quand il est choisi.
pub fn person_chip(ui: &mut egui::Ui, name: &str, active: bool) -> Response {
    let galley =
        ui.painter()
            .layout_no_wrap(name.to_owned(), t::title_font(15.0), Color32::PLACEHOLDER);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 66.0, 46.0), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, enabled, active, name)
    });
    let color = t::member_color(name);
    let on = t::fade(ui.ctx(), response.id.with("choisi"), active);
    let hover = t::fade(ui.ctx(), response.id.with("survol"), response.hovered());
    let start = t::press_start(ui);
    t::paint_raised(ui.painter(), rect, 23.0);
    ui.painter()
        .rect_filled(rect, 23.0, color.gamma_multiply(on.max(hover * 0.12)));
    let center = pos2(rect.left() + 24.0, rect.center().y);
    if on > 0.5 {
        ui.painter().circle_filled(center, 17.0, Color32::WHITE);
    }
    t::avatar(ui.painter(), center, 15.0, name, t::AvatarState::Idle);
    ui.painter().galley(
        pos2(rect.left() + 47.0, rect.center().y - galley.size().y * 0.5),
        galley,
        t::primary().lerp_to_gamma(Color32::WHITE, on),
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(25),
            Stroke::new(2.0_f32, t::accent()),
            egui::StrokeKind::Inside,
        );
    }
    t::press_end(ui, start, &response);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Choix d'une personne parmi `names`. Rend l'indice qui vient d'être choisi.
pub fn people(ui: &mut egui::Ui, names: &[&str], selected: &str) -> Option<usize> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (index, name) in names.iter().enumerate() {
            let active = *name == selected;
            if person_chip(ui, name, active).clicked() && !active {
                chosen = Some(index);
            }
        }
    });
    chosen
}

/// Qui demande quoi : avatar, phrase, et une ligne de détail.
pub fn person_line(ui: &mut egui::Ui, name: &str, sentence: &str, detail: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
    let p = ui.painter();
    t::avatar(
        p,
        pos2(rect.left() + 22.0, rect.center().y),
        21.0,
        name,
        t::AvatarState::Idle,
    );
    let left = rect.left() + 56.0;
    let room = rect.right() - left;
    let top = if detail.is_empty() { 11.0 } else { 1.0 };
    crate::overview::paint_truncated(
        p,
        pos2(left, rect.top() + top),
        sentence,
        t::title_font(15.5),
        t::primary(),
        room,
    );
    crate::overview::paint_truncated(
        p,
        pos2(left, rect.top() + 25.0),
        detail,
        FontId::proportional(13.5),
        t::secondary(),
        room,
    );
}
