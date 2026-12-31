//! Mouvements : courts, départ rapide, toujours repris depuis la position affichée.
use crate::*;
use egui::{emath::TSTransform, layers::ShapeIdx, Context, Id};

/// Appui sur un bouton.
pub const PRESS: f32 = 0.10;
/// Déplacement d'une pastille, d'un curseur, d'un interrupteur.
pub const MOVE: f32 = 0.20;
/// Jauge dont la mesure vient de changer.
pub const LIVE: f32 = 0.35;

#[derive(Clone, Copy)]
struct Glide {
    from: f32,
    to: f32,
    since: f64,
}

/// Courbe de sortie marquée : l'essentiel du trajet se fait tout de suite.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

fn reduced_id() -> Id {
    Id::new("kinseat-animations-reduites")
}

/// « Réduire les animations » : à appeler à chaque image, avant l'interface.
pub fn set_reduced(ctx: &Context, reduced: bool) {
    ctx.data_mut(|d| d.insert_temp(reduced_id(), reduced));
}

pub fn reduced(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(reduced_id())).unwrap_or(false)
}

/// Valeur qui rejoint `target` ; un nouveau but repart de la valeur affichée. Au premier
/// affichage, la valeur est déjà en place.
pub fn glide(ctx: &Context, id: Id, target: f32, seconds: f32) -> f32 {
    if reduced(ctx) {
        settle(ctx, id, target);
        return target;
    }
    let now = ctx.input(|i| i.time);
    let mut state = ctx.data(|d| d.get_temp::<Glide>(id)).unwrap_or(Glide {
        from: target,
        to: target,
        since: now,
    });
    let at =
        |s: &Glide| s.from + (s.to - s.from) * ease((now - s.since) as f32 / seconds.max(0.001));
    if (state.to - target).abs() > f32::EPSILON {
        state = Glide {
            from: at(&state),
            to: target,
            since: now,
        };
    }
    ctx.data_mut(|d| d.insert_temp(id, state));
    if ((now - state.since) as f32) < seconds && (state.from - state.to).abs() > f32::EPSILON {
        ctx.request_repaint();
        at(&state)
    } else {
        target
    }
}

/// Place la valeur sans mouvement : curseur tenu à la souris, action au clavier.
pub fn settle(ctx: &Context, id: Id, value: f32) {
    ctx.data_mut(|d| {
        d.insert_temp(
            id,
            Glide {
                from: value,
                to: value,
                since: f64::NEG_INFINITY,
            },
        );
    });
}

/// 0 → 1 en fondu, gardé même quand les animations sont réduites.
pub fn fade(ctx: &Context, id: Id, on: bool) -> f32 {
    ctx.animate_bool_with_time(id, on, 0.12)
}

/// Rectangle entre deux autres.
pub fn between(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::from_min_max(a.min + (b.min - a.min) * t, a.max + (b.max - a.max) * t)
}

/// Rectangle à la position `at` (0, 1, 1,5…) d'une suite de cases.
pub fn along(rects: &[Rect], at: f32) -> Rect {
    let last = rects.len().saturating_sub(1);
    let low = (at.max(0.0).floor() as usize).min(last);
    let high = (low + 1).min(last);
    between(rects[low], rects[high], (at - low as f32).clamp(0.0, 1.0))
}

/// Début d'un élément qui s'enfonce sous le doigt ; à passer à [`press_end`].
pub fn press_start(ui: &Ui) -> ShapeIdx {
    ui.painter().add(Shape::Noop)
}

/// Réduit légèrement tout ce qui a été peint depuis `start` pendant l'appui.
pub fn press_end(ui: &Ui, start: ShapeIdx, response: &Response) {
    let down = response.is_pointer_button_down_on();
    let t = glide(
        ui.ctx(),
        response.id.with("appui"),
        if down { 1.0 } else { 0.0 },
        PRESS,
    );
    if t <= 0.001 {
        return;
    }
    // Un grand panneau bouge moins qu'un petit bouton, sinon le mouvement saute aux yeux.
    let width = response.rect.width().max(1.0);
    let scale = 1.0 - t * (6.0 / width).clamp(0.012, 0.04);
    let center = response.rect.center().to_vec2();
    let end = ui.painter().add(Shape::Noop);
    let shift = TSTransform::new(center * (1.0 - scale), scale);
    ui.ctx().graphics_mut(|g| {
        g.entry(ui.layer_id()).transform_range(start, end, shift);
    });
}

/// Jauge dont chaque part rejoint sa nouvelle mesure en douceur.
pub fn live_gauge(ui: &Ui, id: Id, rect: Rect, parts: &[(f32, Color32)]) {
    let parts: Vec<(f32, Color32)> = parts
        .iter()
        .enumerate()
        .map(|(index, (value, color))| (glide(ui.ctx(), id.with(index), *value, LIVE), *color))
        .collect();
    gauge(ui.painter(), rect, &parts);
}

// ---------------------------------------------------------------------------
// Les barres : une par joueur
// ---------------------------------------------------------------------------

/// Barres du logo, posées sur la même ligne ; hauteur 0..1 et couleur de chacune.
pub fn bars(ui: &Ui, rect: Rect, id: Id, bars: &[(f32, Color32)]) {
    let n = bars.len().max(1) as f32;
    let gap = (rect.width() * 0.16).min(rect.width() / n * 0.42);
    let width = ((rect.width() - gap * (n - 1.0)) / n).min(rect.height() * 0.36);
    let total = width * n + gap * (n - 1.0);
    let mut x = rect.center().x - total * 0.5;
    for (index, (height, color)) in bars.iter().enumerate() {
        let h = glide(ui.ctx(), id.with(index), *height, LIVE) * rect.height();
        let bar = Rect::from_min_max(
            pos2(x, rect.bottom() - h.max(width)),
            pos2(x + width, rect.bottom()),
        );
        ui.painter().rect_filled(bar, width * 0.5, *color);
        x += width + gap;
    }
}

/// Attente : les deux barres du logo montent tour à tour.
pub fn loader(ui: &mut Ui, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size * 0.8, size), Sense::hover());
    paint_loader(ui, rect, color);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::ProgressIndicator, true, "En cours")
    });
    response
}

/// Les mêmes barres, dans un rectangle déjà placé.
pub fn paint_loader(ui: &Ui, rect: Rect, color: Color32) {
    let still = reduced(ui.ctx());
    let time = ui.input(|i| i.time) as f32;
    let width = rect.height() * 0.28;
    for (index, x) in [rect.left(), rect.right() - width].into_iter().enumerate() {
        let wave = if still {
            [0.70, 1.0][index]
        } else {
            0.65 + 0.35 * (time * 5.2 + index as f32 * std::f32::consts::PI).sin()
        };
        let bar = Rect::from_min_max(
            pos2(x, rect.bottom() - wave * rect.height()),
            pos2(x + width, rect.bottom()),
        );
        ui.painter().rect_filled(
            bar,
            width * 0.5,
            if index == 0 { alpha(color, 166) } else { color },
        );
    }
    if !still {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_target_starts_from_what_is_on_screen() {
        let ctx = Context::default();
        let id = Id::new("essai");
        let frame = |time: f64, target: f32| {
            let mut shown = 0.0;
            let input = egui::RawInput {
                time: Some(time),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| shown = glide(ctx, id, target, 0.2));
            shown
        };
        assert_eq!(frame(0.0, 0.0), 0.0);
        assert!(frame(0.01, 1.0) < 0.01);
        let halfway = frame(0.06, 1.0);
        assert!(halfway > 0.3 && halfway < 1.0);
        // Retour en arrière en plein mouvement : aucun saut.
        assert!((frame(0.06, 0.0) - halfway).abs() < 0.01);
        assert_eq!(frame(0.60, 0.0), 0.0);
    }

    #[test]
    fn reduced_motion_goes_straight_to_the_target() {
        let ctx = Context::default();
        set_reduced(&ctx, true);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            assert_eq!(glide(ctx, Id::new("x"), 0.0, 0.2), 0.0);
            assert_eq!(glide(ctx, Id::new("x"), 1.0, 0.2), 1.0);
        });
    }

    #[test]
    fn the_marker_moves_between_cells_of_different_widths() {
        let cell = |x: f32, w: f32| Rect::from_min_size(pos2(x, 0.0), vec2(w, 10.0));
        let cells = [cell(0.0, 40.0), cell(40.0, 80.0)];
        assert_eq!(along(&cells, 0.0), cells[0]);
        assert_eq!(along(&cells, 1.0), cells[1]);
        assert_eq!(along(&cells, 0.5).width(), 60.0);
        assert_eq!(along(&cells, 7.0), cells[1]);
    }
}
