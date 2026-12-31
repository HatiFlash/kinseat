//! Réglages : catégories à gauche, tuiles à droite, et leurs contrôles.
use crate::*;
use egui::text::{LayoutJob, TextWrapping};
use egui::Galley;
use std::sync::Arc;

/// Pictogrammes au trait, dessinés dans une pastille de couleur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Sliders,
    Screen,
    Power,
    Windows,
    Download,
    Shield,
    Help,
    Sound,
    Keyboard,
    Gamepad,
    Mouse,
    Person,
    Chip,
    Eye,
    Bolt,
    Clock,
    Grid,
    Globe,
    Document,
    Wrench,
    Plus,
    Check,
    Lock,
    Clipboard,
    Expand,
    Minimize,
    Exit,
    Stats,
    Folder,
    Leaf,
    Sun,
    Moon,
}

pub fn glyph(painter: &Painter, rect: Rect, kind: Glyph, color: Color32) {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let stroke = Stroke::new((s * 0.085).max(1.4), color);
    let at = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    let circle = |x: f32, y: f32, r: f32| {
        painter.circle_stroke(at(x, y), r * s, stroke);
    };
    let dot = |x: f32, y: f32, r: f32| {
        painter.circle_filled(at(x, y), r * s, color);
    };
    let frame = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        painter.rect_stroke(
            Rect::from_min_max(at(x0, y0), at(x1, y1)),
            CornerRadius::same((r * s).round() as u8),
            stroke,
            StrokeKind::Middle,
        );
    };
    let arc = |x: f32, y: f32, r: f32, from: f32, to: f32| {
        let points = (0..=18)
            .map(|i| {
                let a = from + (to - from) * i as f32 / 18.0;
                at(x + r * a.cos(), y + r * a.sin())
            })
            .collect();
        painter.add(Shape::line(points, stroke));
    };
    match kind {
        Glyph::Sliders => {
            line(&[(-0.40, -0.18), (0.02, -0.18)]);
            line(&[(0.28, -0.18), (0.40, -0.18)]);
            circle(0.15, -0.18, 0.12);
            line(&[(-0.40, 0.18), (-0.28, 0.18)]);
            line(&[(-0.02, 0.18), (0.40, 0.18)]);
            circle(-0.15, 0.18, 0.12);
        }
        Glyph::Screen => {
            frame(-0.42, -0.34, 0.42, 0.20, 0.08);
            line(&[(0.0, 0.20), (0.0, 0.38)]);
            line(&[(-0.20, 0.38), (0.20, 0.38)]);
        }
        Glyph::Power => {
            arc(0.0, 0.05, 0.34, -FRAC_PI_2 + 0.65, 1.5 * PI - 0.65);
            line(&[(0.0, -0.42), (0.0, 0.02)]);
        }
        Glyph::Windows => {
            frame(-0.18, -0.38, 0.42, 0.14, 0.07);
            line(&[
                (-0.18, -0.16),
                (-0.40, -0.16),
                (-0.40, 0.38),
                (0.20, 0.38),
                (0.20, 0.14),
            ]);
        }
        Glyph::Download => {
            line(&[(0.0, -0.40), (0.0, 0.14)]);
            line(&[(-0.20, -0.06), (0.0, 0.14), (0.20, -0.06)]);
            line(&[(-0.34, 0.38), (0.34, 0.38)]);
        }
        Glyph::Shield => {
            line(&[
                (0.0, -0.42),
                (0.34, -0.28),
                (0.34, 0.02),
                (0.22, 0.26),
                (0.0, 0.42),
                (-0.22, 0.26),
                (-0.34, 0.02),
                (-0.34, -0.28),
                (0.0, -0.42),
            ]);
            line(&[(-0.14, 0.0), (-0.03, 0.12), (0.16, -0.10)]);
        }
        Glyph::Help => {
            circle(0.0, 0.0, 0.40);
            circle(0.0, 0.0, 0.16);
            for i in 0..4 {
                let a = PI * 0.25 + i as f32 * FRAC_PI_2;
                line(&[
                    (0.16 * a.cos(), 0.16 * a.sin()),
                    (0.40 * a.cos(), 0.40 * a.sin()),
                ]);
            }
        }
        Glyph::Sound => {
            line(&[
                (-0.40, -0.12),
                (-0.22, -0.12),
                (0.0, -0.32),
                (0.0, 0.32),
                (-0.22, 0.12),
                (-0.40, 0.12),
                (-0.40, -0.12),
            ]);
            arc(0.02, 0.0, 0.20, -0.8, 0.8);
            arc(0.02, 0.0, 0.38, -0.8, 0.8);
        }
        Glyph::Keyboard => {
            frame(-0.44, -0.28, 0.44, 0.28, 0.08);
            for x in [-0.26, -0.09, 0.09, 0.26] {
                dot(x, -0.09, 0.05);
            }
            line(&[(-0.20, 0.12), (0.20, 0.12)]);
        }
        Glyph::Gamepad => {
            frame(-0.44, -0.24, 0.44, 0.26, 0.24);
            line(&[(-0.30, 0.01), (-0.10, 0.01)]);
            line(&[(-0.20, -0.09), (-0.20, 0.11)]);
            dot(0.14, 0.07, 0.055);
            dot(0.27, -0.05, 0.055);
        }
        Glyph::Mouse => {
            frame(-0.25, -0.42, 0.25, 0.42, 0.25);
            line(&[(0.0, -0.24), (0.0, -0.08)]);
        }
        Glyph::Person => {
            circle(0.0, -0.18, 0.19);
            arc(0.0, 0.46, 0.36, PI + 0.25, TAU - 0.25);
        }
        Glyph::Chip => {
            frame(-0.26, -0.26, 0.26, 0.26, 0.06);
            for v in [-0.13, 0.13] {
                line(&[(v, -0.42), (v, -0.26)]);
                line(&[(v, 0.26), (v, 0.42)]);
                line(&[(-0.42, v), (-0.26, v)]);
                line(&[(0.26, v), (0.42, v)]);
            }
        }
        Glyph::Eye => {
            arc(0.0, 0.26, 0.50, PI + 0.55, TAU - 0.55);
            arc(0.0, -0.26, 0.50, 0.55, PI - 0.55);
            circle(0.0, 0.0, 0.12);
        }
        Glyph::Bolt => line(&[
            (0.08, -0.42),
            (-0.24, 0.06),
            (0.0, 0.06),
            (-0.08, 0.42),
            (0.24, -0.08),
            (0.0, -0.08),
            (0.08, -0.42),
        ]),
        Glyph::Clock => {
            circle(0.0, 0.0, 0.40);
            line(&[(0.0, -0.22), (0.0, 0.02), (0.16, 0.12)]);
        }
        Glyph::Grid => {
            for (x, y) in [(-0.21, -0.21), (0.21, -0.21), (-0.21, 0.21), (0.21, 0.21)] {
                frame(x - 0.15, y - 0.15, x + 0.15, y + 0.15, 0.07);
            }
        }
        Glyph::Globe => {
            circle(0.0, 0.0, 0.40);
            line(&[(-0.40, 0.0), (0.40, 0.0)]);
            let bow = |side: f32| -> Vec<(f32, f32)> {
                (0..=16)
                    .map(|i| {
                        let a = -FRAC_PI_2 + PI * i as f32 / 16.0;
                        (side * 0.18 * a.cos(), 0.40 * a.sin())
                    })
                    .collect()
            };
            line(&bow(1.0));
            line(&bow(-1.0));
        }
        Glyph::Document => {
            line(&[
                (0.10, -0.42),
                (-0.30, -0.42),
                (-0.30, 0.42),
                (0.30, 0.42),
                (0.30, -0.22),
                (0.10, -0.42),
            ]);
            line(&[(-0.14, 0.0), (0.14, 0.0)]);
            line(&[(-0.14, 0.18), (0.14, 0.18)]);
        }
        Glyph::Wrench => {
            arc(0.18, -0.18, 0.21, -0.25, 1.5 * PI + 0.25);
            line(&[(0.04, -0.02), (-0.34, 0.36)]);
        }
        Glyph::Plus => {
            line(&[(-0.32, 0.0), (0.32, 0.0)]);
            line(&[(0.0, -0.32), (0.0, 0.32)]);
        }
        Glyph::Check => line(&[(-0.30, 0.02), (-0.08, 0.24), (0.32, -0.22)]),
        Glyph::Lock => {
            frame(-0.30, -0.04, 0.30, 0.40, 0.08);
            arc(0.0, -0.16, 0.19, PI, TAU);
            line(&[(-0.19, -0.16), (-0.19, -0.04)]);
            line(&[(0.19, -0.16), (0.19, -0.04)]);
        }
        Glyph::Clipboard => {
            frame(-0.30, -0.32, 0.30, 0.42, 0.07);
            frame(-0.13, -0.42, 0.13, -0.24, 0.05);
        }
        Glyph::Expand => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                line(&[
                    (0.36 * x, 0.14 * y),
                    (0.36 * x, 0.36 * y),
                    (0.14 * x, 0.36 * y),
                ]);
            }
        }
        Glyph::Minimize => line(&[(-0.32, 0.26), (0.32, 0.26)]),
        Glyph::Exit => {
            line(&[(0.06, -0.38), (-0.34, -0.38), (-0.34, 0.38), (0.06, 0.38)]);
            line(&[(-0.10, 0.0), (0.42, 0.0)]);
            line(&[(0.24, -0.18), (0.42, 0.0), (0.24, 0.18)]);
        }
        Glyph::Stats => {
            line(&[(-0.38, 0.38), (0.38, 0.38)]);
            line(&[(-0.24, 0.20), (-0.24, 0.0)]);
            line(&[(0.0, 0.20), (0.0, -0.36)]);
            line(&[(0.24, 0.20), (0.24, -0.16)]);
        }
        Glyph::Folder => line(&[
            (-0.42, 0.32),
            (-0.42, -0.32),
            (-0.14, -0.32),
            (-0.02, -0.18),
            (0.42, -0.18),
            (0.42, 0.32),
            (-0.42, 0.32),
        ]),
        Glyph::Leaf => {
            arc(0.0, 0.10, 0.36, PI, 1.5 * PI);
            line(&[(0.0, -0.26), (0.34, -0.34)]);
            arc(-0.02, -0.02, 0.36, -0.95, FRAC_PI_2);
            line(&[(-0.36, 0.10), (-0.22, 0.30), (-0.02, 0.34)]);
            line(&[(-0.40, 0.42), (0.08, -0.02)]);
        }
        Glyph::Sun => {
            circle(0.0, 0.0, 0.17);
            for i in 0..8 {
                let (x, y) = (i as f32 * TAU / 8.0).sin_cos();
                line(&[(x * 0.29, y * 0.29), (x * 0.40, y * 0.40)]);
            }
        }
        Glyph::Moon => {
            // Deux arcs qui se rejoignent aux pointes du croissant.
            let along = |x: f32, y: f32, r: f32, from: f32, to: f32| {
                (0..=24).map(move |i| {
                    let a = (from + (to - from) * i as f32 / 24.0).to_radians();
                    (x + r * a.cos(), y + r * a.sin())
                })
            };
            let points: Vec<_> = along(0.0, 0.0, 0.38, 6.7, 263.3)
                .chain(along(0.19, -0.19, 0.30, 218.7, 51.3))
                .collect();
            line(&points);
        }
    }
}

/// Pictogramme blanc dans un carré arrondi de couleur.
pub fn glyph_badge(painter: &Painter, rect: Rect, kind: Glyph, color: Color32) {
    paint_color(painter, rect, rect.height() * 0.28, color);
    glyph(
        painter,
        rect.shrink(rect.height() * 0.24),
        kind,
        Color32::WHITE,
    );
}

/// Police des titres si l'application l'a chargée.
pub fn bold(ui: &Ui, size: f32) -> FontId {
    let family = FontFamily::Name("Titres".into());
    if ui.fonts(|f| f.families().contains(&family)) {
        FontId::new(size, family)
    } else {
        FontId::proportional(size)
    }
}

fn fitted(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(8.0));
    ui.painter().layout_job(job)
}

fn focus_ring(ui: &Ui, rect: Rect, radius: f32) {
    ui.painter().rect_stroke(
        rect.expand(2.0),
        radius + 2.0,
        Stroke::new(2.0_f32, accent_border()),
        StrokeKind::Outside,
    );
}

// ---------------------------------------------------------------------------
// Mise en page
// ---------------------------------------------------------------------------

/// Catégories à gauche, contenu à droite ; en pastilles au-dessus si la fenêtre est étroite.
pub fn settings_layout(
    ui: &mut Ui,
    items: &[(Glyph, Color32, &str)],
    selected: &mut usize,
    body: impl FnOnce(&mut Ui),
) {
    const MENU: f32 = 236.0;
    let area = ui.available_rect_before_wrap();
    if area.width() < 880.0 {
        let labels: Vec<&str> = items.iter().map(|item| item.2).collect();
        if let Some(index) = chips(ui, &labels, |i| i == *selected) {
            *selected = index;
        }
        ui.add_space(8.0);
        body(ui);
        return;
    }
    let mut menu = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("menu-reglages")
            .max_rect(Rect::from_min_size(area.min, vec2(MENU, area.height()))),
    );
    bubble().inner_margin(8).show(&mut menu, |ui| {
        const ROW: f32 = 48.0;
        const SPACE: f32 = 4.0;
        ui.spacing_mut().item_spacing.y = SPACE;
        // La pastille active glisse d'une catégorie à l'autre.
        let at = glide(ui.ctx(), ui.id().with("actif"), *selected as f32, MOVE);
        let marker = Rect::from_min_size(
            ui.cursor().min + vec2(0.0, at * (ROW + SPACE)),
            vec2(ui.available_width(), ROW),
        );
        paint_raised(ui.painter(), marker, 15.0);
        for (index, (kind, color, label)) in items.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            let active = index == *selected;
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, *label)
            });
            let hover = fade(
                ui.ctx(),
                response.id.with("survol"),
                response.hovered() && !active,
            );
            if hover > 0.0 {
                ui.painter()
                    .rect_filled(rect, 15.0, hover_fill().gamma_multiply(hover));
            }
            if response.has_focus() {
                focus_ring(ui, rect.shrink(2.0), 14.0);
            }
            let badge = Rect::from_center_size(
                pos2(rect.left() + 27.0, rect.center().y),
                Vec2::splat(30.0),
            );
            glyph_badge(ui.painter(), badge, *kind, *color);
            let font = if active {
                bold(ui, 14.5)
            } else {
                FontId::proportional(14.5)
            };
            let galley = fitted(
                ui,
                label,
                font,
                primary(),
                rect.right() - badge.right() - 20.0,
            );
            ui.painter().galley(
                pos2(
                    badge.right() + 11.0,
                    rect.center().y - galley.size().y * 0.5,
                ),
                galley,
                primary(),
            );
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *selected = index;
            }
        }
    });
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("contenu-reglages", *selected))
            .max_rect(Rect::from_min_max(
                area.min + vec2(MENU + 24.0, 0.0),
                area.max,
            )),
    );
    body(&mut content);
    let used = menu.min_rect().union(content.min_rect());
    ui.allocate_rect(used, Sense::hover());
}

/// Deux colonnes de tuiles côte à côte (0 puis 1), l'une sous l'autre si c'est étroit.
pub fn tiles(ui: &mut Ui, mut column: impl FnMut(&mut Ui, usize)) {
    const GAP: f32 = 18.0;
    let area = ui.available_rect_before_wrap();
    if area.width() < 640.0 {
        ui.spacing_mut().item_spacing.y = GAP;
        column(ui, 0);
        column(ui, 1);
        return;
    }
    let width = (area.width() - GAP) * 0.5;
    let mut used = Rect::from_min_size(area.min, Vec2::ZERO);
    for index in 0..2 {
        let left = area.left() + index as f32 * (width + GAP);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("colonne", index)).max_rect(
            Rect::from_min_size(pos2(left, area.top()), vec2(width, area.height())),
        ));
        child.spacing_mut().item_spacing.y = GAP;
        column(&mut child, index);
        used = used.union(child.min_rect());
    }
    ui.allocate_rect(used, Sense::hover());
}

/// Titre avec pictogramme ; « ? » montre l'explication au survol, ou la garde ouverte au clic.
pub fn heading(ui: &mut Ui, kind: Glyph, color: Color32, title: &str, hint: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    let badge = Rect::from_min_size(rect.min, Vec2::splat(32.0));
    glyph(ui.painter(), badge.shrink(5.0), kind, line_tone(color));
    let room = rect.width() - 44.0 - if hint.is_empty() { 0.0 } else { 34.0 };
    let galley = fitted(ui, title, bold(ui, 16.5), primary(), room);
    ui.painter().galley(
        pos2(badge.right() + 7.0, rect.center().y - galley.size().y * 0.5),
        galley,
        primary(),
    );
    if hint.is_empty() {
        return;
    }
    let id = ui.id().with(("aide", title));
    let mut open: bool = ui.data(|d| d.get_temp(id)).unwrap_or(false);
    let help = Rect::from_center_size(
        pos2(rect.right() - 13.0, rect.center().y),
        Vec2::splat(24.0),
    );
    let response = ui
        .interact(help, id, Sense::click())
        .on_hover_cursor(CursorIcon::Help);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Aide : {title}"))
    });
    let lit = open || response.hovered() || response.has_focus();
    ui.painter().circle_filled(
        help.center(),
        11.0,
        if lit { accent_soft() } else { surface() },
    );
    ui.painter().text(
        help.center(),
        Align2::CENTER_CENTER,
        "?",
        bold(ui, 13.0),
        if lit { accent() } else { secondary() },
    );
    if response.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    if open {
        note(ui, hint, secondary());
    } else {
        response.on_hover_ui(|ui| {
            ui.set_max_width(320.0);
            ui.label(egui::RichText::new(hint).size(13.5));
        });
    }
}

/// Tuile de réglages : une bulle, un pictogramme, un titre, ses contrôles.
pub fn tile<R>(
    ui: &mut Ui,
    kind: Glyph,
    color: Color32,
    title: &str,
    hint: &str,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    bubble()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            heading(ui, kind, color, title, hint);
            ui.add_space(2.0);
            add(ui)
        })
        .inner
}

/// Petit texte d'information.
pub fn note(ui: &mut Ui, text: impl Into<String>, color: Color32) {
    ui.label(egui::RichText::new(text).size(13.5).color(color));
}

/// Nom d'un réglage, au-dessus de son contrôle.
pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(14.0).color(primary()));
}

/// « Nom … valeur » sur une ligne ; la valeur complète est dans l'infobulle.
pub fn fact(ui: &mut Ui, label: &str, value: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let name = fitted(
        ui,
        label,
        FontId::proportional(14.0),
        secondary(),
        rect.width() * 0.5,
    );
    let room = rect.width() - name.size().x - 16.0;
    let value_text = fitted(ui, value, bold(ui, 14.0), primary(), room);
    let y = |g: &Galley| rect.center().y - g.size().y * 0.5;
    let (name_y, value_y) = (y(&name), y(&value_text));
    let cut = value_text.elided;
    ui.painter()
        .galley(pos2(rect.left(), name_y), name, secondary());
    ui.painter().galley(
        pos2(rect.right() - value_text.size().x, value_y),
        value_text,
        primary(),
    );
    if cut {
        response.on_hover_text(value);
    }
}

// ---------------------------------------------------------------------------
// Contrôles
// ---------------------------------------------------------------------------

/// Interrupteur seul ; le bouton s'étire tant qu'on appuie, puis glisse.
pub fn paint_switch(ui: &Ui, rect: Rect, on: bool, response: &Response) {
    let ctx = ui.ctx();
    let t = glide(ctx, response.id, if on { 1.0 } else { 0.0 }, MOVE);
    let held = response.is_pointer_button_down_on();
    let stretch = glide(
        ctx,
        response.id.with("tenu"),
        if held { 1.0 } else { 0.0 },
        PRESS,
    ) * 5.0;
    let color = switch_off().lerp_to_gamma(ENCODER, t);
    let r = rect.height() * 0.5;
    gradient(
        ui.painter(),
        rect,
        r,
        shade(color, -0.06),
        shade(color, 0.06),
    );
    let size = vec2(rect.height() - 5.0 + stretch, rect.height() - 5.0);
    let left = rect.left() + 2.5 + size.x * 0.5;
    let right = rect.right() - 2.5 - size.x * 0.5;
    let center = pos2(left + (right - left) * t, rect.center().y);
    paint_knob(ui.painter(), Rect::from_center_size(center, size), r);
}

/// Interrupteur seul, sans libellé.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, 26.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    paint_switch(ui, rect, *on, &response);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Ligne « libellé … interrupteur » ; toute la ligne est cliquable.
pub fn switch(ui: &mut Ui, label: &str, hint: &str, value: &mut bool) -> Response {
    let width = ui.available_width();
    let galley = ui.painter().layout(
        label.to_owned(),
        FontId::proportional(14.5),
        primary(),
        (width - 58.0).max(40.0),
    );
    let height = (galley.size().y + 10.0).max(32.0);
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    let on = *value;
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, on, label));
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
        galley,
        primary(),
    );
    let knob = Rect::from_center_size(pos2(rect.right() - 21.0, rect.center().y), vec2(42.0, 25.0));
    paint_switch(ui, knob, on, &response);
    if response.has_focus() {
        focus_ring(ui, knob, 12.5);
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if hint.is_empty() {
        response
    } else {
        response.on_hover_ui(|ui| {
            ui.set_max_width(320.0);
            ui.label(egui::RichText::new(hint).size(13.5));
        })
    }
}

/// Choix en une ligne ; devient des pastilles si les libellés ne tiennent pas.
pub fn segments(ui: &mut Ui, labels: &[&str], selected: Option<usize>) -> Option<usize> {
    let width = ui.available_width();
    let cell = (width - 8.0) / labels.len().max(1) as f32;
    let font = bold(ui, 14.0);
    let widest = labels
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), primary())
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    if widest + 14.0 > cell {
        return chips(ui, labels, |i| Some(i) == selected);
    }
    let (rect, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
    gradient(ui.painter(), rect, 14.0, shade(track(), -0.02), track_low());
    let base = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let mut chosen = None;
    let case = |at: f32| {
        Rect::from_min_size(
            pos2(rect.left() + 4.0 + cell * at, rect.top() + 4.0),
            vec2(cell, 32.0),
        )
    };
    if let Some(index) = selected {
        let at = glide(ui.ctx(), base.with("actif"), index as f32, MOVE);
        paint_raised(ui.painter(), case(at), 11.0);
    }
    for (index, label) in labels.iter().enumerate() {
        let r = case(index as f32);
        let active = selected == Some(index);
        let response = ui
            .interact(r, base.with(index), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, enabled, active, *label)
        });
        let hover = fade(
            ui.ctx(),
            response.id.with("survol"),
            response.hovered() && !active,
        );
        if hover > 0.0 {
            let lit = alpha(glow(), (130.0 * hover) as u8);
            ui.painter().rect_filled(r, 11.0, lit);
        }
        if response.has_focus() {
            focus_ring(ui, r.shrink(2.0), 10.0);
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            if active {
                font.clone()
            } else {
                FontId::proportional(14.0)
            },
            if active { primary() } else { secondary() },
        );
        if response.clicked() && !active {
            chosen = Some(index);
        }
    }
    chosen
}

/// Pastilles qui passent à la ligne.
pub fn chips(ui: &mut Ui, labels: &[&str], active: impl Fn(usize) -> bool) -> Option<usize> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (index, label) in labels.iter().enumerate() {
            if chip(ui, label, active(index)).clicked() {
                chosen = Some(index);
            }
        }
    });
    chosen
}

pub fn chip(ui: &mut Ui, label: &str, active: bool) -> Response {
    let color = if active { ON_ACCENT } else { primary() };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), bold(ui, 13.5), color);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 26.0, 34.0), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, active, label)
    });
    let start = press_start(ui);
    if active {
        paint_color(ui.painter(), rect, 17.0, accent());
    } else {
        paint_raised(ui.painter(), rect, 17.0);
        let hover = fade(ui.ctx(), response.id.with("survol"), response.hovered());
        ui.painter()
            .rect_filled(rect, 17.0, accent_soft().gamma_multiply(hover));
    }
    if response.has_focus() {
        focus_ring(ui, rect, 17.0);
    }
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    press_end(ui, start, &response);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Curseur : nom et valeur au-dessus, jauge et bouton en relief dessous. Flèches au clavier.
pub fn slider(
    ui: &mut Ui,
    label: &str,
    shown: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    step: u32,
    color: Color32,
) -> Response {
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click_and_drag());
    let (min, max) = (*range.start(), *range.end());
    let step = step.max(1);
    let r = 11.0;
    let track = Rect::from_min_max(
        pos2(rect.left(), rect.bottom() - r - 5.0),
        pos2(rect.right(), rect.bottom() - r + 5.0),
    );
    let span = (max - min).max(1) as f32;
    let before = *value;
    if let Some(pointer) = response
        .interact_pointer_pos()
        .filter(|_| response.dragged() || response.clicked())
    {
        let f = ((pointer.x - track.left() - r) / (track.width() - 2.0 * r)).clamp(0.0, 1.0);
        let raw = f * span / step as f32;
        *value = (min + raw.round() as u32 * step).min(max);
    }
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        let (less, more) = ui.input(|i| {
            (
                i.num_presses(egui::Key::ArrowLeft) as u32,
                i.num_presses(egui::Key::ArrowRight) as u32,
            )
        });
        *value = value
            .saturating_sub(less * step)
            .max(min)
            .saturating_add(more * step)
            .min(max);
    }
    if *value != before {
        response.mark_changed();
    }
    // Collé à la souris pendant le glissement, immédiat au clavier, adouci après un clic.
    let moved = response.id.with("curseur");
    if response.dragged() || (response.has_focus() && !response.clicked() && *value != before) {
        settle(ui.ctx(), moved, *value as f32);
    }
    let shown_value = glide(ui.ctx(), moved, *value as f32, MOVE);
    let held = fade(
        ui.ctx(),
        response.id.with("tenu"),
        response.is_pointer_button_down_on(),
    );
    let (enabled, now) = (ui.is_enabled(), *value);
    response.widget_info(|| egui::WidgetInfo::slider(enabled, f64::from(now), label));

    let p = ui.painter();
    let shown_galley = p.layout_no_wrap(shown.to_owned(), bold(ui, 14.0), primary());
    let name = fitted(
        ui,
        label,
        FontId::proportional(14.0),
        primary(),
        rect.width() - shown_galley.size().x - 12.0,
    );
    p.galley(rect.left_top(), name, primary());
    p.galley(
        pos2(rect.right() - shown_galley.size().x, rect.top()),
        shown_galley,
        primary(),
    );
    let f = ((shown_value - min as f32) / span).clamp(0.0, 1.0);
    let x = track.left() + r + f * (track.width() - 2.0 * r);
    gauge(p, track, &[((x - track.left()) / track.width(), color)]);
    let knob = Rect::from_center_size(pos2(x, track.center().y), Vec2::splat(r * 2.0));
    if held > 0.0 {
        p.circle_filled(
            knob.center(),
            r + 6.0 * held,
            alpha(color, (44.0 * held) as u8),
        );
    }
    paint_knob(p, knob, r);
    p.circle_stroke(
        knob.center(),
        r,
        Stroke::new(1.0_f32, alpha(Color32::BLACK, 22)),
    );
    if response.has_focus() {
        focus_ring(ui, knob, r);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Champ de saisie sur toute la largeur.
pub fn input(ui: &mut Ui, value: &mut String, hint: &str, secret: bool, limit: usize) -> Response {
    ui.add_sized(
        vec2(ui.available_width(), 38.0),
        egui::TextEdit::singleline(value)
            .password(secret)
            .hint_text(hint)
            .char_limit(limit)
            .font(FontId::proportional(14.5))
            .vertical_align(egui::Align::Center)
            .margin(egui::Margin::symmetric(12, 6)),
    )
}

/// Bouton de 38 px, largeur du texte.
pub fn small_button(ui: &mut Ui, label: &str, look: Look) -> Response {
    let font = bold(ui, 14.0);
    button(ui, label, look, 0.0, 38.0, font)
}

/// Bouton rond de la barre du haut : lune en clair, soleil en sombre.
pub fn theme_button(ui: &mut Ui, dark: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    let name = if *dark {
        "Passer au thème clair"
    } else {
        "Passer au thème sombre"
    };
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    if response.clicked() {
        *dark = !*dark;
        response.mark_changed();
        ui.ctx().request_repaint();
    }
    let start = press_start(ui);
    let hover = fade(ui.ctx(), response.id.with("survol"), response.hovered());
    paint_bubble(ui.painter(), rect, 20, 0.0);
    if hover > 0.0 {
        let lit = accent_soft().gamma_multiply(hover);
        ui.painter().circle_filled(rect.center(), 19.0, lit);
    }
    // L'un grandit pendant que l'autre s'efface.
    let night = darkness();
    for (kind, shown) in [(Glyph::Moon, 1.0 - night), (Glyph::Sun, night)] {
        if shown > 0.02 {
            let place = Rect::from_center_size(rect.center(), Vec2::splat(12.0 + 9.0 * shown));
            glyph(ui.painter(), place, kind, primary().gamma_multiply(shown));
        }
    }
    if response.has_focus() {
        focus_ring(ui, rect, 20.0);
    }
    press_end(ui, start, &response);
    response
        .on_hover_text(name)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// À appeler en tête d'un menu qui s'ouvre : lignes hautes, faciles à viser, sans cadre.
pub fn menu_style(ui: &mut Ui) {
    ui.set_min_width(232.0);
    let style = ui.style_mut();
    style.spacing.button_padding = vec2(14.0, 9.0);
    style.spacing.item_spacing.y = 2.0;
    style.wrap_mode = Some(egui::TextWrapMode::Extend);
    for state in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
    ] {
        state.corner_radius = egui::CornerRadius::same(10);
        state.expansion = 0.0;
        state.bg_stroke = Stroke::NONE;
    }
    style.visuals.widgets.hovered.weak_bg_fill = canvas();
    style.visuals.widgets.active.weak_bg_fill = track();
}

/// Bulle d'un menu qui s'ouvre.
pub fn menu_frame() -> egui::Frame {
    bubble()
        .inner_margin(8)
        .corner_radius(16)
        .stroke(Stroke::new(1.0_f32, border_strong()))
}

/// Libellé puis champ de saisie.
pub fn field(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    hint: &str,
    secret: bool,
    limit: usize,
) -> Response {
    caption(ui, label);
    input(ui, value, hint, secret, limit)
}

/// Message d'erreur sous les champs, s'il y en a un.
pub fn error(ui: &mut Ui, message: Option<&str>) {
    if let Some(message) = message {
        note(ui, message, err());
    }
}

fn bottom_row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(10.0);
    let row = vec2(ui.available_width(), 40.0);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, layout, |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        add(ui)
    })
    .inner
}

/// Boutons du bas d'une fenêtre, alignés à droite. Rend (annulé, validé).
pub fn actions(ui: &mut Ui, cancel: &str, ok: &str, look: Look, enabled: bool) -> (bool, bool) {
    bottom_row(ui, |ui| {
        let accepted = ui
            .add_enabled_ui(enabled, |ui| small_button(ui, ok, look).clicked())
            .inner;
        (small_button(ui, cancel, Look::Plain).clicked(), accepted)
    })
}

/// Un seul bouton en bas à droite.
pub fn dismiss(ui: &mut Ui, label: &str) -> bool {
    bottom_row(ui, |ui| small_button(ui, label, Look::Plain).clicked())
}

pub fn close(ui: &mut Ui) -> bool {
    dismiss(ui, "Fermer")
}

/// Pastille d'état colorée, texte blanc.
pub fn status(ui: &mut Ui, label: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), bold(ui, 13.0), Color32::WHITE);
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x + 24.0, 27.0), Sense::hover());
    paint_color(ui.painter(), rect, 13.5, color);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, Color32::WHITE);
}

// ---------------------------------------------------------------------------
// Onglets du haut
// ---------------------------------------------------------------------------

/// Un onglet ; `blocked` dit pourquoi il est indisponible (vide : disponible).
pub struct Tab<'a> {
    pub label: &'a str,
    pub blocked: &'a str,
}

/// Bulle d'onglets centrée en `center` ; la pastille glisse d'un onglet à l'autre.
/// Rend la bulle et l'onglet cliqué.
pub fn tabs(
    ui: &mut Ui,
    center: egui::Pos2,
    items: &[Tab<'_>],
    selected: usize,
    padding: f32,
) -> (Rect, Option<usize>) {
    const HEIGHT: f32 = 48.0;
    let font = bold(ui, 15.0);
    let galleys: Vec<_> = items
        .iter()
        .map(|item| {
            ui.painter()
                .layout_no_wrap(item.label.to_owned(), font.clone(), Color32::PLACEHOLDER)
        })
        .collect();
    let total: f32 = galleys.iter().map(|g| g.size().x + padding * 2.0).sum();
    let bar = Rect::from_center_size(center, vec2(total + 10.0, HEIGHT));
    paint_bubble(ui.painter(), bar, (HEIGHT / 2.0) as u8, 0.0);
    let mut x = bar.left() + 5.0;
    let cells: Vec<Rect> = galleys
        .iter()
        .map(|galley| {
            let width = galley.size().x + padding * 2.0;
            let cell = Rect::from_min_size(pos2(x, bar.top() + 5.0), vec2(width, HEIGHT - 10.0));
            x += width;
            cell
        })
        .collect();
    let radius = (HEIGHT - 10.0) * 0.5;
    let base = ui.id().with("onglets");
    let at = glide(ui.ctx(), base, selected as f32, MOVE);
    paint_raised(ui.painter(), along(&cells, at), radius);

    let mut chosen = None;
    for (index, ((item, galley), cell)) in items.iter().zip(galleys).zip(&cells).enumerate() {
        let enabled = item.blocked.is_empty();
        let active = index == selected;
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(*cell, base.with(index), sense);
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                enabled,
                active,
                item.label,
            )
        });
        let hover = fade(
            ui.ctx(),
            response.id.with("survol"),
            enabled && !active && response.hovered(),
        );
        if hover > 0.0 {
            ui.painter()
                .rect_filled(*cell, radius, hover_fill().gamma_multiply(hover));
        }
        if response.has_focus() {
            focus_ring(ui, *cell, radius);
        }
        // Le texte fonce à mesure que la pastille arrive dessous.
        let near = (1.0 - (at - index as f32).abs()).clamp(0.0, 1.0);
        let color = if enabled {
            secondary().lerp_to_gamma(primary(), near)
        } else {
            faint().gamma_multiply(0.65)
        };
        ui.painter()
            .galley(cell.center() - galley.size() * 0.5, galley, color);
        if !enabled {
            response.on_hover_text(item.blocked);
        } else if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            chosen = Some(index);
        }
    }
    (bar, chosen)
}
