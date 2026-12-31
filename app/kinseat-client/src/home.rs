//! Accueil du joueur : son paysage en plein écran, son jeu, et l'état du PC dans des bulles.
use crate::theme as t;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind};

pub struct Props<'a> {
    pub player: &'a str,
    pub computer: &'a str,
    pub game: &'a str,
    pub state: &'a str,
    pub state_color: Color32,
    /// Une opération est en cours : pas de bouton, un indicateur d'attente.
    pub waiting: bool,
    pub quality: &'a str,
    pub latency_ms: Option<u32>,
    pub messages: &'a [(Color32, String)],
    pub action: Option<String>,
    pub stop: bool,
    /// Autres jeux au choix (vide : un seul jeu configuré).
    pub others: &'a [&'a str],
}

#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    Main,
    Settings,
    Game(usize),
}

/// Paysage du joueur sur toute la fenêtre, assombri en bas pour porter le texte.
pub fn background(ctx: &egui::Context, player: &str) {
    let screen = ctx.screen_rect();
    let texture = t::landscape(ctx, player);
    let size = texture.size_vec2();
    let (want, have) = (screen.width() / screen.height().max(1.0), size.x / size.y);
    let part = if want > have {
        vec2(1.0, have / want)
    } else {
        vec2(want / have, 1.0)
    };
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.image(
        texture.id(),
        screen,
        Rect::from_center_size(pos2(0.5, 0.5), part),
        Color32::WHITE,
    );
    let shade = Rect::from_min_max(
        pos2(screen.left(), screen.bottom() - screen.height() * 0.62),
        screen.max,
    );
    t::gradient(
        &painter,
        shade,
        0.0,
        Color32::TRANSPARENT,
        t::alpha(Color32::from_rgb(8, 14, 24), 205),
    );
}

/// « Réponse / 4 ms » : une valeur dans la bulle d'état.
fn figure(ui: &egui::Ui, rect: Rect, label: &str, value: &str) {
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(14), t::surface());
    p.text(
        rect.left_top() + vec2(14.0, 20.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.5),
        t::secondary(),
    );
    let mut job = egui::text::LayoutJob::simple_singleline(
        value.to_owned(),
        t::title_font(17.0),
        t::primary(),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 28.0);
    let galley = p.layout_job(job);
    p.galley(rect.left_top() + vec2(14.0, 34.0), galley, t::primary());
}

/// « 1920×1080 · 60 i/s · … » → image d'un côté, le reste de l'autre.
fn split_quality(quality: &str) -> (&str, &str) {
    quality
        .split_once(" · ")
        .map_or((quality, ""), |(a, b)| (a.trim(), b.trim()))
}

fn status_bubble(ui: &mut egui::Ui, props: &Props<'_>) -> Option<Choice> {
    let mut choice = None;
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        let p = ui.painter();
        t::avatar(
            p,
            pos2(rect.left() + 22.0, rect.center().y),
            21.0,
            props.player,
            t::AvatarState::Idle,
        );
        let pill = p.layout_no_wrap(props.state.to_owned(), t::title_font(13.0), Color32::WHITE);
        let pill_rect = Rect::from_min_size(
            pos2(rect.right() - pill.size().x - 24.0, rect.center().y - 13.0),
            vec2(pill.size().x + 24.0, 26.0),
        );
        t::paint_color(p, pill_rect, 13.0, props.state_color);
        p.galley(pill_rect.center() - pill.size() * 0.5, pill, Color32::WHITE);
        let room = pill_rect.left() - rect.left() - 66.0;
        for (text, font, color, y) in [
            (props.player, t::title_font(17.0), t::primary(), 0.0),
            (
                props.computer,
                FontId::proportional(14.0),
                t::secondary(),
                24.0,
            ),
        ] {
            let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(40.0));
            p.galley(rect.left_top() + vec2(56.0, y), p.layout_job(job), color);
        }
        ui.add_space(8.0);

        let (image, rest) = split_quality(props.quality);
        let latency = props
            .latency_ms
            .map_or_else(|| "Inconnue".to_owned(), |ms| format!("{ms} ms"));
        let width = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(width, 66.0), Sense::hover());
        let cell = (width - 10.0) * 0.5;
        figure(
            ui,
            Rect::from_min_size(row.min, vec2(cell, 66.0)),
            "Réponse",
            &latency,
        );
        figure(
            ui,
            Rect::from_min_size(row.min + vec2(cell + 10.0, 0.0), vec2(cell, 66.0)),
            "Image",
            image,
        );
        if !rest.is_empty() {
            ui.label(t::text(rest, 13.5, t::secondary()));
        }
        for (color, message) in props.messages {
            ui.label(t::text(message, 14.0, *color));
        }
        ui.add_space(4.0);
        let width = ui.available_width();
        if t::button(
            ui,
            "Qualité et son",
            t::Look::Plain,
            width,
            40.0,
            t::title_font(14.5),
        )
        .clicked()
        {
            choice = Some(Choice::Settings);
        }
    });
    choice
}

fn game_chip(ui: &mut egui::Ui, name: &str, selected: bool) -> bool {
    let galley = ui
        .painter()
        .layout_no_wrap(name.to_owned(), t::title_font(14.0), t::primary());
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 32.0, 36.0), Sense::click());
    let start = t::press_start(ui);
    let hover = t::fade(ui.ctx(), response.id.with("survol"), response.hovered());
    let lit = if selected { 1.0 } else { hover * 0.5 };
    let fill = t::alpha(t::glow(), (196.0 + 59.0 * lit) as u8);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(18), fill);
    if selected || response.has_focus() {
        p.rect_stroke(
            rect,
            CornerRadius::same(18),
            Stroke::new(2.0_f32, t::accent()),
            StrokeKind::Outside,
        );
    }
    p.galley(rect.center() - galley.size() * 0.5, galley, t::primary());
    t::press_end(ui, start, &response);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub fn show(ui: &mut egui::Ui, props: &Props<'_>) -> Option<Choice> {
    let mut choice = None;
    let width = ui.available_width();
    // La zone défilante n'a pas de hauteur propre : on se cale sur ce qui est visible.
    let height = (ui.ctx().screen_rect().bottom() - ui.cursor().top() - 40.0).max(300.0);
    let side = 344.0_f32.min(width * 0.42);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());

    let left = Rect::from_min_max(rect.min, pos2(rect.right() - side - 32.0, rect.bottom()));
    let mut ui_left = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left)
            .layout(egui::Layout::bottom_up(egui::Align::Min)),
    );
    if let Some(label) = &props.action {
        let look = if props.stop {
            t::Look::Danger
        } else {
            t::Look::Primary
        };
        if t::button(&mut ui_left, label, look, 0.0, 58.0, t::title_font(19.0)).clicked() {
            choice = Some(Choice::Main);
        }
    }
    if props.waiting {
        t::loader(&mut ui_left, 38.0, Color32::WHITE);
    }
    ui_left.add_space(18.0);
    if props.others.len() > 1 {
        // Hauteur donnée : dans une pile qui part du bas, la rangée déborderait sur le bouton.
        let row = vec2(ui_left.available_width(), 36.0);
        let across = egui::Layout::left_to_right(egui::Align::Center);
        ui_left.allocate_ui_with_layout(row, across, |ui| {
            for (index, name) in props.others.iter().enumerate() {
                if game_chip(ui, name, *name == props.game) {
                    choice = Some(Choice::Game(index));
                }
            }
        });
        ui_left.add_space(10.0);
    }
    let size = if left.width() < 480.0 { 38.0 } else { 54.0 };
    ui_left.add(
        egui::Label::new(
            egui::RichText::new(props.game)
                .size(size)
                .color(Color32::WHITE)
                .family(t::title_family()),
        )
        .truncate(),
    );

    // La bulle est posée en bas : sa hauteur dépend des messages, connue à l'image précédente.
    let id = ui.id().with("bulle-accueil");
    let known: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(250.0);
    let top = (rect.bottom() - known).max(rect.top());
    let right = Rect::from_min_max(
        pos2(rect.right() - side, top),
        pos2(rect.right(), top + known),
    );
    let mut ui_right = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    if let Some(found) = status_bubble(&mut ui_right, props) {
        choice = Some(found);
    }
    let real = ui_right.min_rect().height();
    if (real - known).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, real));
        ui.ctx().request_repaint();
    }
    choice
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_is_split_for_the_bubble() {
        assert_eq!(
            split_quality("1920×1080 · 60 i/s · Automatique"),
            ("1920×1080", "60 i/s · Automatique")
        );
        assert_eq!(split_quality("Automatique"), ("Automatique", ""));
    }
}
