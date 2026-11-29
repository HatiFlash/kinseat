use std::hash::{Hash, Hasher};

use egui::{
    Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, RichText, Stroke, Style, Visuals,
};

// Palette unifiée « Dock & Split-Stage » (obsidienne / cyan)
#[allow(dead_code)]
pub const TITLEBAR: Color32 = Color32::from_rgb(0x08, 0x09, 0x0c);
pub const CANVAS: Color32 = Color32::from_rgb(0x0c, 0x0d, 0x11);
pub const PANEL: Color32 = Color32::from_rgb(0x14, 0x16, 0x1c);
/// Alias de compatibilité (remplacé par `PANEL`).
#[allow(dead_code)]
pub const RAIL: Color32 = PANEL;
pub const SURFACE: Color32 = Color32::from_rgb(0x1b, 0x1e, 0x27);
pub const HOVER: Color32 = Color32::from_rgb(0x22, 0x26, 0x33);
pub const BORDER: Color32 = Color32::from_rgb(0x25, 0x29, 0x35);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x36, 0x3c, 0x4e);
pub const PRIMARY: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf6);
pub const SECONDARY: Color32 = Color32::from_rgb(0x9c, 0xa3, 0xaf);
pub const FAINT: Color32 = Color32::from_rgb(0x6b, 0x72, 0x80);
pub const ACCENT: Color32 = Color32::from_rgb(0x38, 0xbd, 0xf8);
/// #38bdf8 @ alpha 36 (14 %)
pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(8, 27, 35, 36);
/// #38bdf8 @ alpha 115 (45 %)
pub const ACCENT_BORDER: Color32 = Color32::from_rgba_premultiplied(25, 85, 112, 115);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x05, 0x19, 0x23);
pub const OK: Color32 = Color32::from_rgb(0x10, 0xb9, 0x81);
/// #10b981 @ alpha 36 (14 %)
#[allow(dead_code)]
pub const OK_SOFT: Color32 = Color32::from_rgba_premultiplied(2, 26, 18, 36);
pub const WARN: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
/// #f59e0b @ alpha 33 (13 %)
#[allow(dead_code)]
pub const WARN_SOFT: Color32 = Color32::from_rgba_premultiplied(32, 20, 1, 33);
/// #f59e0b @ alpha 102 (40 %)
#[allow(dead_code)]
pub const WARN_BORDER: Color32 = Color32::from_rgba_premultiplied(98, 63, 4, 102);
pub const ERR: Color32 = Color32::from_rgb(0xf4, 0x3f, 0x5e);
/// #f43f5e @ alpha 36 (14 %)
#[allow(dead_code)]
pub const ERR_SOFT: Color32 = Color32::from_rgba_premultiplied(34, 9, 13, 36);
#[allow(dead_code)]
pub const INFO: Color32 = Color32::from_rgb(0x81, 0x8c, 0xf8);
pub const MEMBERS: [Color32; 6] = [
    Color32::from_rgb(0x7f, 0xa7, 0xc9),
    Color32::from_rgb(0xc9, 0x9a, 0x7f),
    Color32::from_rgb(0x9a, 0xc9, 0x7f),
    Color32::from_rgb(0xc9, 0x7f, 0xa4),
    Color32::from_rgb(0x7f, 0xc9, 0xbe),
    Color32::from_rgb(0xb7, 0xa6, 0xd9),
];

pub fn member_color(name: &str) -> Color32 {
    let hash = name.bytes().fold(2166136261_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    MEMBERS[hash as usize % MEMBERS.len()]
}

pub fn text(value: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(value).size(size).color(color)
}

#[allow(dead_code)]
pub fn mono(value: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(value)
        .size(size)
        .color(color)
        .family(FontFamily::Monospace)
}

/// Police des titres : Segoe UI Semibold sous Windows (si chargée), sinon la police proportionnelle.
pub fn title_family() -> FontFamily {
    if cfg!(windows) && crate::fonts::has_titles() {
        FontFamily::Name("Titres".into())
    } else {
        FontFamily::Proportional
    }
}

pub fn title_font(size: f32) -> FontId {
    FontId::new(size, title_family())
}

pub fn title(value: impl Into<String>, size: f32) -> RichText {
    text(value, size, PRIMARY).family(title_family())
}

// ---------------------------------------------------------------------------
// Animations & micro-interactions
// ---------------------------------------------------------------------------

#[allow(dead_code)]
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[allow(dead_code)]
pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 + 2.70158 * (t - 1.0).powi(3) + 1.70158 * (t - 1.0).powi(2)
}

pub fn anim(ctx: &egui::Context, id: egui::Id, target: bool, ms: f32, reduced: bool) -> f32 {
    if reduced {
        return if target { 1.0 } else { 0.0 };
    }
    let v = ctx.animate_bool_with_time(id, target, (ms / 1000.0).max(0.001));
    let goal = if target { 1.0 } else { 0.0 };
    if (v - goal).abs() > 0.001 {
        ctx.request_repaint();
    }
    v
}

#[allow(dead_code)]
fn hash_key(key: &impl Hash) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

#[allow(dead_code)]
fn keyed_progress(
    ctx: &egui::Context,
    slot_id: egui::Id,
    key_hash: u64,
    duration_secs: f32,
    reduced: bool,
) -> f32 {
    if reduced {
        return 1.0;
    }
    let now = ctx.input(|i| i.time);
    let started = ctx.data_mut(|d| {
        let entry = d.get_temp_mut_or_insert_with(slot_id, || (key_hash, now));
        if entry.0 != key_hash {
            *entry = (key_hash, now);
        }
        entry.1
    });
    let raw = ((now - started) as f32 / duration_secs.max(0.001)).clamp(0.0, 1.0);
    if raw < 1.0 {
        ctx.request_repaint();
    }
    ease_out_cubic(raw)
}

#[allow(dead_code)]
pub fn page_transition<R>(
    ui: &mut egui::Ui,
    id_key: impl Hash,
    reduced: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let t = keyed_progress(
        ui.ctx(),
        egui::Id::new("kinseat_page_transition"),
        hash_key(&id_key),
        0.240,
        reduced,
    );
    if t >= 0.999 {
        return add_contents(ui);
    }
    let dy = (1.0 - t) * 10.0;
    let rect = ui
        .available_rect_before_wrap()
        .translate(egui::vec2(0.0, dy));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.multiply_opacity(t);
        add_contents(ui)
    })
    .inner
}

#[allow(dead_code)]
pub fn inspector_slide<R>(
    ui: &mut egui::Ui,
    id_key: impl Hash,
    reduced: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let t = keyed_progress(
        ui.ctx(),
        egui::Id::new("kinseat_inspector_slide"),
        hash_key(&id_key),
        0.220,
        reduced,
    );
    if t >= 0.999 {
        return add_contents(ui);
    }
    let dx = (1.0 - t) * 14.0;
    let rect = ui
        .available_rect_before_wrap()
        .translate(egui::vec2(dx, 0.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.multiply_opacity(t);
        add_contents(ui)
    })
    .inner
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalAction {
    Open,
    Closing,
    Closed,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct AnimatedModal {
    closing: bool,
    started_at: Option<f64>,
    closed_at: Option<f64>,
}

#[allow(dead_code)]
impl AnimatedModal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request_close(&mut self) {
        self.closing = true;
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        width: f32,
        reduced: bool,
        add_contents: impl FnOnce(&mut egui::Ui, &mut bool),
    ) -> ModalAction {
        let now = ctx.input(|i| i.time);
        let start = *self.started_at.get_or_insert(now);

        if !self.closing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.closing = true;
            self.closed_at = Some(now);
        }

        let (backdrop_alpha, frame_alpha, dy) = if reduced {
            if self.closing {
                return ModalAction::Closed;
            }
            (1.0_f32, 1.0_f32, 0.0_f32)
        } else if self.closing {
            let close_start = *self.closed_at.get_or_insert(now);
            let p = ((now - close_start) as f32 / 0.170).clamp(0.0, 1.0);
            if p >= 1.0 {
                return ModalAction::Closed;
            }
            ctx.request_repaint();
            let inv = 1.0 - ease_out_cubic(p);
            (inv, inv, (1.0 - inv) * 16.0)
        } else {
            let p = ((now - start) as f32 / 0.260).clamp(0.0, 1.0);
            if p < 1.0 {
                ctx.request_repaint();
            }
            let alpha = ease_out_cubic(p);
            let spring = ease_out_back(p);
            (alpha, alpha, (1.0 - spring) * 16.0)
        };

        let screen = ctx.screen_rect();
        let backdrop_resp = egui::Area::new(id.with("backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                let veil_a = (0.58 * backdrop_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
                ui.painter().rect_filled(
                    screen,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, veil_a),
                );
                resp
            })
            .inner;

        if backdrop_resp.clicked() && !self.closing {
            self.closing = true;
            self.closed_at = Some(now);
            if reduced {
                return ModalAction::Closed;
            }
            ctx.request_repaint();
        }

        let mut close_req = false;
        egui::Area::new(id.with("card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, dy))
            .show(ctx, |ui| {
                ui.multiply_opacity(frame_alpha);
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::same(24))
                    .show(ui, |ui| {
                        if width > 0.0 {
                            ui.set_width(width);
                        }
                        ui.add_enabled_ui(!self.closing, |ui| {
                            add_contents(ui, &mut close_req);
                        });
                    });
            });

        if close_req && !self.closing {
            self.closing = true;
            self.closed_at = Some(now);
            if reduced {
                return ModalAction::Closed;
            }
            ctx.request_repaint();
        }

        if self.closing {
            ModalAction::Closing
        } else {
            ModalAction::Open
        }
    }
}

#[allow(dead_code)]
pub fn toast<R>(
    ctx: &egui::Context,
    id: egui::Id,
    visible: bool,
    reduced: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let raw = anim(ctx, id.with("slide"), visible, 280.0, reduced);
    if raw <= 0.001 {
        return None;
    }
    let t = ease_out_cubic(raw);
    let dx = (1.0 - t) * 36.0;
    let inner = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0 + dx, -16.0))
        .show(ctx, |ui| {
            ui.multiply_opacity(t);
            egui::Frame::new()
                .fill(PANEL)
                .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| ui.add_enabled_ui(visible, add_contents).inner)
                .inner
        })
        .inner;
    Some(inner)
}

pub fn pulse(ctx: &egui::Context, status: &str, reduced: bool, color: Color32) -> Color32 {
    if reduced
        || !matches!(
            status,
            "Streaming" | "Provisioning" | "Configuring" | "Connecting"
        )
    {
        return color;
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(33));
    let phase = (ctx.input(|i| i.time) * std::f64::consts::TAU / 1.6).sin() as f32;
    let opacity = (0.75 + 0.25 * phase) * 255.0;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), opacity as u8)
}

pub fn card_hover(ui: &egui::Ui, id: egui::Id, hovered: bool, reduced: bool, rect: Rect) -> Rect {
    let amount = anim(ui.ctx(), id, hovered, 180.0, reduced);
    let raised = rect.translate(egui::vec2(0.0, -2.5 * amount));
    ui.painter().rect_filled(
        raised,
        CornerRadius::same(14),
        PANEL.lerp_to_gamma(SURFACE, amount * 0.75),
    );
    ui.painter().rect_stroke(
        raised,
        CornerRadius::same(14),
        Stroke::new(1.0_f32, BORDER.lerp_to_gamma(BORDER_STRONG, amount)),
        egui::StrokeKind::Inside,
    );
    raised
}

#[allow(dead_code)]
pub fn toggle(ui: &mut egui::Ui, on: &mut bool, reduced: bool) -> egui::Response {
    let desired_size = egui::vec2(38.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let raw = anim(ui.ctx(), response.id, *on, 180.0, reduced);
        let t = ease_out_cubic(raw);
        let bg = SURFACE.lerp_to_gamma(OK, t);
        let border = BORDER_STRONG.lerp_to_gamma(OK, t);
        let r = (rect.height() * 0.5).round() as u8;
        ui.painter().rect_filled(rect, CornerRadius::same(r), bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(r),
            Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
        let half_h = rect.height() * 0.5;
        let cx = egui::lerp((rect.left() + half_h)..=(rect.right() - half_h), t);
        ui.painter()
            .circle_filled(Pos2::new(cx, rect.center().y), half_h - 3.0, PRIMARY);
    }
    response
}

// ---------------------------------------------------------------------------
// Primitives Painter (emblème, avatars monogrammes, icônes, sparklines)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
pub fn emblem(painter: &egui::Painter, rect: Rect) {
    let w = rect.width();
    let h = rect.height();
    let pill_w = (w * 0.34).max(3.0);
    let gap = (w * 0.16).max(2.0);
    let total_w = pill_w * 2.0 + gap;
    let x0 = rect.center().x - total_w * 0.5;
    let radius = CornerRadius::same((pill_w * 0.5).round().max(1.0) as u8);

    let left_h = h * 0.70;
    let left_rect = Rect::from_min_size(
        Pos2::new(x0, rect.bottom() - left_h),
        egui::vec2(pill_w, left_h),
    );
    let left_color = Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 166);
    painter.rect_filled(left_rect, radius, left_color);

    let right_rect = Rect::from_min_size(
        Pos2::new(x0 + pill_w + gap, rect.top()),
        egui::vec2(pill_w, h),
    );
    painter.rect_filled(right_rect, radius, ACCENT);
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvatarState {
    Playing,
    Notice,
    Idle,
}

#[allow(dead_code)]
fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    if words.len() >= 2 {
        let a = words[0].chars().next().unwrap_or('?');
        let b = words[1].chars().next().unwrap_or('?');
        format!("{a}{b}").to_uppercase()
    } else if let Some(first) = words.first() {
        first.chars().take(2).collect::<String>().to_uppercase()
    } else {
        "?".into()
    }
}

#[allow(dead_code)]
pub fn avatar(painter: &egui::Painter, center: Pos2, radius: f32, name: &str, state: AvatarState) {
    let base = member_color(name);
    let bg = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 51);
    let ring = match state {
        AvatarState::Playing => OK,
        AvatarState::Notice => WARN,
        AvatarState::Idle => BORDER,
    };
    // Espace de 2 px couleur PANEL entre le disque interne et l'anneau externe 1.5 px
    let outer_r = (radius - 0.75).max(1.0);
    let gap_r = (radius - 1.5).max(1.0);
    let inner_r = (radius - 3.5).max(1.0);
    painter.circle_filled(center, gap_r, PANEL);
    painter.circle_filled(center, inner_r, bg);
    painter.circle_stroke(center, outer_r, Stroke::new(1.5_f32, ring));
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        initials(name),
        FontId::new((inner_r * 0.82).max(10.0), title_family()),
        base,
    );
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Overview,
    Seats,
    Members,
    Devices,
    Library,
    Settings,
    Radar,
    Pair,
    Profile,
    Stream,
    Eye,
    Lock,
}

#[allow(dead_code)]
pub fn icon(painter: &egui::Painter, rect: Rect, kind: Icon, color: Color32) {
    use std::f32::consts::{PI, TAU};
    let stroke = Stroke::new(1.8_f32, color);
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let p = |nx: f32, ny: f32| Pos2::new(c.x + nx * s, c.y + ny * s);
    let arc = |center: Pos2, r: f32, a0: f32, a1: f32, steps: usize| -> Vec<Pos2> {
        (0..=steps)
            .map(|i| {
                let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
                Pos2::new(center.x + r * a.cos(), center.y + r * a.sin())
            })
            .collect()
    };

    match kind {
        Icon::Overview => {
            let gap = 0.08 * s;
            let cell = 0.34 * s;
            let cr = CornerRadius::same((s * 0.08).round().max(1.0) as u8);
            for (ox, oy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let cx = c.x + ox * (cell * 0.5 + gap * 0.5);
                let cy = c.y + oy * (cell * 0.5 + gap * 0.5);
                let r = Rect::from_center_size(Pos2::new(cx, cy), egui::vec2(cell, cell));
                painter.rect_stroke(r, cr, stroke, egui::StrokeKind::Middle);
            }
        }
        Icon::Seats => {
            let screen = Rect::from_min_max(p(-0.42, -0.34), p(0.42, 0.18));
            painter.rect_stroke(
                screen,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(0.0, 0.18), p(0.0, 0.34)], stroke);
            painter.line_segment([p(-0.22, 0.34), p(0.22, 0.34)], stroke);
        }
        Icon::Members => {
            painter.circle_stroke(p(-0.14, -0.18), 0.14 * s, stroke);
            painter.add(egui::Shape::line(
                arc(p(-0.14, 0.36), 0.28 * s, PI * 1.15, PI * 1.85, 12),
                stroke,
            ));
            painter.circle_stroke(p(0.22, -0.14), 0.11 * s, stroke);
            painter.add(egui::Shape::line(
                arc(p(0.22, 0.32), 0.22 * s, PI * 1.25, PI * 1.85, 10),
                stroke,
            ));
        }
        Icon::Devices => {
            let pc = Rect::from_min_max(p(-0.44, -0.30), p(0.18, 0.14));
            painter.rect_stroke(pc, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(-0.26, 0.28), p(0.04, 0.28)], stroke);
            let phone = Rect::from_min_max(p(0.14, -0.06), p(0.44, 0.36));
            painter.rect_filled(phone, CornerRadius::same(2), PANEL);
            painter.rect_stroke(
                phone,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.circle_filled(p(0.29, 0.26), 1.1, color);
        }
        Icon::Library => {
            let body = Rect::from_min_max(p(-0.44, -0.22), p(0.44, 0.24));
            painter.rect_stroke(
                body,
                CornerRadius::same((s * 0.18).round().max(2.0) as u8),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(-0.28, 0.01), p(-0.12, 0.01)], stroke);
            painter.line_segment([p(-0.20, -0.07), p(-0.20, 0.09)], stroke);
            painter.circle_filled(p(0.16, -0.04), (s * 0.05).max(1.2), color);
            painter.circle_filled(p(0.28, 0.06), (s * 0.05).max(1.2), color);
        }
        Icon::Settings => {
            painter.circle_stroke(c, 0.15 * s, stroke);
            painter.circle_stroke(c, 0.30 * s, stroke);
            for i in 0..8 {
                let a = i as f32 * TAU / 8.0;
                let p0 = Pos2::new(c.x + 0.30 * s * a.cos(), c.y + 0.30 * s * a.sin());
                let p1 = Pos2::new(c.x + 0.42 * s * a.cos(), c.y + 0.42 * s * a.sin());
                painter.line_segment([p0, p1], stroke);
            }
        }
        Icon::Radar => {
            painter.circle_stroke(c, 0.40 * s, stroke);
            painter.circle_stroke(c, 0.22 * s, stroke);
            painter.circle_filled(c, (s * 0.06).max(1.5), color);
            painter.line_segment([c, p(0.28, -0.28)], stroke);
        }
        Icon::Pair => {
            painter.circle_stroke(p(-0.18, 0.02), 0.18 * s, stroke);
            painter.line_segment([p(0.0, 0.02), p(0.40, 0.02)], stroke);
            painter.line_segment([p(0.24, 0.02), p(0.24, 0.16)], stroke);
            painter.line_segment([p(0.38, 0.02), p(0.38, 0.14)], stroke);
        }
        Icon::Profile => {
            painter.circle_stroke(p(0.0, -0.18), 0.16 * s, stroke);
            painter.add(egui::Shape::line(
                arc(p(0.0, 0.38), 0.32 * s, PI * 1.15, PI * 1.85, 14),
                stroke,
            ));
        }
        Icon::Stream => {
            let tri = vec![
                p(-0.18, -0.26),
                p(0.28, 0.0),
                p(-0.18, 0.26),
                p(-0.18, -0.26),
            ];
            painter.add(egui::Shape::line(tri, stroke));
        }
        Icon::Eye => {
            let top = arc(p(0.0, 0.24), 0.46 * s, PI * 1.22, PI * 1.78, 12);
            let bot = arc(p(0.0, -0.24), 0.46 * s, PI * 0.22, PI * 0.78, 12);
            painter.add(egui::Shape::line(top, stroke));
            painter.add(egui::Shape::line(bot, stroke));
            painter.circle_stroke(c, 0.13 * s, stroke);
        }
        Icon::Lock => {
            let body = Rect::from_min_max(p(-0.30, -0.02), p(0.30, 0.38));
            painter.rect_stroke(
                body,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.add(egui::Shape::line(
                arc(p(0.0, -0.16), 0.18 * s, PI, TAU, 12),
                stroke,
            ));
            painter.line_segment([p(-0.18, -0.16), p(-0.18, -0.02)], stroke);
            painter.line_segment([p(0.18, -0.16), p(0.18, -0.02)], stroke);
        }
    }
}

#[allow(dead_code)]
pub fn sparkline(painter: &egui::Painter, rect: Rect, samples: &[f32], color: Color32) {
    if samples.is_empty() || rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    let points: Vec<Pos2> = if samples.len() == 1 {
        let y = rect.bottom() - (samples[0].clamp(0.0, 100.0) / 100.0) * rect.height();
        vec![Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)]
    } else {
        let denom = (samples.len() - 1) as f32;
        samples
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let x = rect.left() + (i as f32 / denom) * rect.width();
                let y = rect.bottom() - (v.clamp(0.0, 100.0) / 100.0) * rect.height();
                Pos2::new(x, y)
            })
            .collect()
    };

    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 41);
    let mut mesh = egui::epaint::Mesh::default();
    for pair in points.windows(2) {
        let p0 = pair[0];
        let p1 = pair[1];
        let b0 = Pos2::new(p0.x, rect.bottom());
        let b1 = Pos2::new(p1.x, rect.bottom());
        let base = mesh.vertices.len() as u32;
        for pos in [p0, p1, b1, b0] {
            mesh.colored_vertex(pos, fill);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.add(egui::Shape::line(points, Stroke::new(1.6_f32, color)));
}

pub fn frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(16)
}

pub fn install(ctx: &egui::Context) {
    // Kinseat est toujours sombre, quel que soit le thème de Windows : sinon egui suit le
    // thème système et applique ses visuels clairs aux fenêtres, boutons et champs.
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut visuals = Visuals::dark();
    visuals.panel_fill = CANVAS;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = CANVAS;
    visuals.faint_bg_color = SURFACE;
    visuals.override_text_color = None;

    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.weak_bg_fill = SURFACE;
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.weak_bg_fill = HOVER;
    visuals.widgets.hovered.bg_fill = HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ON_ACCENT);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.widgets.open.bg_fill = SURFACE;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT_BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);

    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ON_ACCENT);
    visuals.window_shadow = egui::epaint::Shadow::NONE;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.text_edit_bg_color = Some(SURFACE);
    visuals.popup_shadow = egui::epaint::Shadow::NONE;
    ctx.set_visuals_of(egui::Theme::Dark, visuals);

    let mut style: Style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.window_margin = egui::Margin::same(24);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 8.0);
    for (kind, size) in [
        (egui::TextStyle::Body, 14.0),
        (egui::TextStyle::Button, 14.0),
        (egui::TextStyle::Small, 12.0),
        (egui::TextStyle::Heading, 21.0),
    ] {
        style
            .text_styles
            .insert(kind, FontId::new(size, FontFamily::Proportional));
    }
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// Pastille de choix : sélectionnée = texte sombre sur ACCENT plein (contraste élevé).
pub fn choice_button(selected: bool, label: impl Into<String>) -> egui::Button<'static> {
    let label: String = label.into();
    if selected {
        egui::Button::new(egui::RichText::new(label).color(ON_ACCENT)).fill(ACCENT)
    } else {
        egui::Button::new(label)
    }
}

/// Touches clavier d'une modale : `esc` = annuler/fermer, `enter` = action principale.
#[derive(Clone, Copy, Default)]
pub struct ModalKeys {
    pub esc: bool,
    pub enter: bool,
}

/// Lit Échap/Entrée une seule fois par frame, uniquement pour la modale au premier plan
/// (fenêtre `id`). Entrée est ignorée si un bouton a le focus clavier (il gère déjà Entrée)
/// ou si `allow_enter` est faux (action destructrice, champ multi-ligne actif).
/// L'appelant doit en plus vérifier que le bouton principal est actif.
pub fn modal_keys(ctx: &egui::Context, id: egui::Id, allow_enter: bool) -> ModalKeys {
    let layer = egui::LayerId::new(egui::Order::Middle, id);
    // Un clic sur un voile (scrim) le remonte au-dessus de sa fenêtre : il ne masque pas la modale.
    let scrims = [
        "join-request-scrim",
        "preview-scrim",
        "add-seat-scrim",
        "schedule-scrim",
    ]
    .map(|name| egui::LayerId::new(egui::Order::Middle, egui::Id::new(name)));
    let blocked = ctx.memory(|m| match m.areas().top_layer_id(egui::Order::Middle) {
        Some(top) => top != layer && !scrims.contains(&top),
        None => false,
    });
    if blocked || egui::Popup::is_any_open(ctx) {
        return ModalKeys::default();
    }
    let button_focused = ctx.memory(|m| m.focused().is_some()) && !ctx.wants_keyboard_input();
    ctx.input_mut(|i| ModalKeys {
        esc: i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
        enter: allow_enter
            && !button_focused
            && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
    })
}
