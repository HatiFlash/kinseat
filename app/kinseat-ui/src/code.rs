//! Codes à chiffres : les cases, le champ qui reçoit la frappe, le pavé rond.
use crate::*;
use egui::Id;

const CELL: Vec2 = vec2(46.0, 54.0);
const GAP: f32 = 10.0;

/// Aspect d'une rangée de cases.
#[derive(Clone, Copy, Debug)]
pub struct Cells {
    pub count: usize,
    /// Montre des points à la place des chiffres.
    pub secret: bool,
    pub error: bool,
}

/// Décalage de la rangée juste après un refus ; nul avec les animations réduites.
fn shake(ui: &Ui, id: Id, error: bool) -> f32 {
    let now = ui.input(|i| i.time);
    if !error {
        ui.data_mut(|d| d.remove::<f64>(id));
        return 0.0;
    }
    let since = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now));
    let t = ((now - since) / 0.34) as f32;
    if t >= 1.0 || reduced(ui.ctx()) {
        return 0.0;
    }
    ui.ctx().request_repaint();
    (t * std::f32::consts::TAU * 2.5).sin() * 7.0 * (1.0 - t)
}

/// `active` : la prochaine case à remplir est entourée.
fn paint_cells(ui: &Ui, id: Id, rect: Rect, code: &str, look: Cells, active: bool) {
    let shift = shake(ui, id.with("refus"), look.error);
    let count = look.count.max(1) as f32;
    let step = (CELL.x + GAP).min((rect.width() + GAP) / count);
    let left = rect.center().x - (step * count - GAP) * 0.5 + shift;
    let filled = code.chars().count();
    let p = ui.painter();
    for index in 0..look.count {
        let cell = Rect::from_min_size(
            pos2(left + index as f32 * step, rect.top()),
            vec2(step - GAP, CELL.y),
        );
        p.rect_filled(cell, 13.0, panel());
        let (width, color) = if look.error {
            (2.0_f32, err())
        } else if active && index == filled {
            (2.0_f32, accent())
        } else {
            (1.0_f32, border_strong())
        };
        p.rect_stroke(cell, 13.0, Stroke::new(width, color), StrokeKind::Inside);
        let digit = code.chars().nth(index);
        let shown = fade(ui.ctx(), id.with(index), digit.is_some());
        match digit {
            Some(_) if look.secret => {
                p.circle_filled(cell.center(), 4.0 + 2.5 * shown, primary());
            }
            Some(digit) => {
                p.text(
                    cell.center(),
                    egui::Align2::CENTER_CENTER,
                    digit,
                    bold(ui, 24.0),
                    primary(),
                );
            }
            None => {}
        }
    }
}

/// Les cases seules, au milieu de la largeur disponible.
pub fn code_cells(ui: &mut Ui, code: &str, look: Cells) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), CELL.y), Sense::hover());
    paint_cells(ui, response.id, rect, code, look, true);
}

/// Les cases, et dessous un champ invisible qui reçoit la frappe et le collage.
pub fn code_field(ui: &mut Ui, code: &mut String, limit: usize, look: Cells) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), CELL.y), Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("champ-code").max_rect(rect));
    child.set_opacity(0.0);
    let response = child.add_sized(
        rect.size(),
        egui::TextEdit::singleline(code)
            .password(look.secret)
            .char_limit(limit)
            .frame(false),
    );
    code.retain(|c| c.is_ascii_digit());
    paint_cells(ui, response.id, rect, code, look, response.has_focus());
    response
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKey {
    Digit(char),
    Back,
    Enter,
}

/// Pavé de touches rondes, au milieu de la largeur disponible. `ready` : le code peut être validé.
pub fn keypad(ui: &mut Ui, size: f32, ready: bool) -> Option<PadKey> {
    const KEYS: [PadKey; 12] = [
        PadKey::Digit('1'),
        PadKey::Digit('2'),
        PadKey::Digit('3'),
        PadKey::Digit('4'),
        PadKey::Digit('5'),
        PadKey::Digit('6'),
        PadKey::Digit('7'),
        PadKey::Digit('8'),
        PadKey::Digit('9'),
        PadKey::Back,
        PadKey::Digit('0'),
        PadKey::Enter,
    ];
    let (across, down) = (size * 0.30, size * 0.18);
    let total = vec2(size * 3.0 + across * 2.0, size * 4.0 + down * 3.0);
    let (rect, area) = ui.allocate_exact_size(vec2(ui.available_width(), total.y), Sense::hover());
    let left = rect.center().x - total.x * 0.5;
    let mut pressed = None;
    for (index, key) in KEYS.into_iter().enumerate() {
        let (column, row) = ((index % 3) as f32, (index / 3) as f32);
        let key_rect = Rect::from_min_size(
            pos2(
                left + column * (size + across),
                rect.top() + row * (size + down),
            ),
            Vec2::splat(size),
        );
        let response = ui.interact(key_rect, area.id.with(index), Sense::click());
        let name = match key {
            PadKey::Digit(digit) => digit.to_string(),
            PadKey::Back => "Effacer".into(),
            PadKey::Enter => "Valider".into(),
        };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
        paint_key(ui, key_rect, key, &name, ready, &response);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            pressed = Some(key);
        }
    }
    pressed
}

fn paint_key(ui: &Ui, rect: Rect, key: PadKey, name: &str, ready: bool, response: &Response) {
    let start = press_start(ui);
    let radius = rect.width() * 0.5;
    let hover = fade(ui.ctx(), response.id.with("survol"), response.hovered());
    let c = rect.center();
    let p = ui.painter();
    let enter = key == PadKey::Enter;
    let lit = fade(ui.ctx(), response.id.with("pret"), enter && ready);
    paint_raised(p, rect, radius);
    p.circle_filled(c, radius, accent_soft().gamma_multiply(hover));
    if lit > 0.0 {
        p.circle_filled(c, radius, solid(accent()).gamma_multiply(lit));
    }
    if response.has_focus() {
        p.circle_stroke(c, radius + 2.0, Stroke::new(2.0_f32, accent()));
    }
    let line = Stroke::new(2.2_f32, secondary().lerp_to_gamma(ON_ACCENT, lit));
    match key {
        PadKey::Digit(_) => {
            p.text(
                c,
                egui::Align2::CENTER_CENTER,
                name,
                bold(ui, rect.width() * 0.40),
                primary(),
            );
        }
        PadKey::Back => {
            let s = rect.width() * 0.15;
            p.line_segment([c - vec2(s * 1.2, 0.0), c + vec2(s * 1.2, 0.0)], line);
            p.line(
                vec![
                    c + vec2(-s * 0.3, -s * 0.9),
                    c - vec2(s * 1.2, 0.0),
                    c + vec2(-s * 0.3, s * 0.9),
                ],
                line,
            );
        }
        PadKey::Enter => {
            let s = rect.width() * 0.15;
            p.line(
                vec![
                    c + vec2(-s * 1.2, 0.1 * s),
                    c + vec2(-s * 0.3, s),
                    c + vec2(s * 1.3, -s * 0.9),
                ],
                line,
            );
        }
    }
    press_end(ui, start, response);
}
