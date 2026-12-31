use std::hash::{Hash, Hasher};
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};

use egui::{
    Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, RichText, Stroke, Style, Visuals,
};

#[cfg(windows)]
static HAS_TITLES: AtomicBool = AtomicBool::new(false);

pub use kinseat_ui::*;

#[allow(dead_code)]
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
#[allow(dead_code)]
pub fn title_family() -> FontFamily {
    #[cfg(windows)]
    {
        if HAS_TITLES.load(Ordering::Relaxed) {
            return FontFamily::Name("Titres".into());
        }
    }
    FontFamily::Proportional
}

#[allow(dead_code)]
pub fn title_font(size: f32) -> FontId {
    FontId::new(size, title_family())
}

#[allow(dead_code)]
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
            (alpha, alpha, (1.0 - ease(p)) * 16.0)
        };

        let screen = ctx.screen_rect();
        let backdrop_resp = egui::Area::new(id.with("backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                let veil_a = (0.30 * backdrop_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
                ui.painter().rect_filled(
                    screen,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(20, 28, 56, veil_a),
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
                bubble()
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
            bubble()
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| ui.add_enabled_ui(visible, add_contents).inner)
                .inner
        })
        .inner;
    Some(inner)
}

#[allow(dead_code)]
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

#[allow(dead_code)]
pub fn card_hover(ui: &egui::Ui, id: egui::Id, hovered: bool, reduced: bool, rect: Rect) -> Rect {
    let amount = anim(ui.ctx(), id, hovered, 180.0, reduced);
    let raised = rect.translate(egui::vec2(0.0, -2.0 * amount));
    paint_bubble(ui.painter(), raised, 18, amount);
    raised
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
        first.chars().take(1).collect::<String>().to_uppercase()
    } else {
        "?".into()
    }
}

fn avatar_with_color(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    label: &str,
    base: Color32,
    state: AvatarState,
) {
    paint_avatar(painter, center, radius, label, base, title_family());
    if state == AvatarState::Notice {
        painter.circle_stroke(center, radius + 2.0, Stroke::new(2.0_f32, WARN));
    }
}

#[allow(dead_code)]
pub fn avatar(painter: &egui::Painter, center: Pos2, radius: f32, name: &str, state: AvatarState) {
    avatar_with_color(
        painter,
        center,
        radius,
        &initials(name),
        member_color(name),
        state,
    );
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

#[allow(dead_code)]
pub fn frame() -> egui::Frame {
    bubble()
}

pub fn install(ctx: &egui::Context) {
    #[cfg(windows)]
    {
        use egui::{FontData, FontDefinitions};
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        let regular_path = format!(r"{windir}\Fonts\segoeui.ttf");
        let semibold_path = format!(r"{windir}\Fonts\seguisb.ttf");
        if let (Ok(regular), Ok(semibold)) =
            (std::fs::read(regular_path), std::fs::read(semibold_path))
        {
            let mut fonts = FontDefinitions::default();
            fonts.font_data.insert(
                "segoe".into(),
                std::sync::Arc::new(FontData::from_owned(regular)),
            );
            fonts.font_data.insert(
                "segoe-semibold".into(),
                std::sync::Arc::new(FontData::from_owned(semibold)),
            );
            if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
                prop.insert(0, "segoe".into());
            }
            fonts.families.insert(
                FontFamily::Name("Titres".into()),
                vec!["segoe-semibold".into(), "segoe".into()],
            );
            ctx.set_fonts(fonts);
            HAS_TITLES.store(true, Ordering::Relaxed);
        }
    }
    ctx.set_theme(egui::ThemePreference::Light);
    let mut visuals = Visuals::light();
    visuals.panel_fill = CANVAS;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = CANVAS;
    visuals.faint_bg_color = SURFACE;
    visuals.override_text_color = None;

    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(12);

    visuals.widgets.inactive.weak_bg_fill = SURFACE;
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.hyperlink_color = ACCENT;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(12);

    visuals.widgets.hovered.weak_bg_fill = HOVER;
    visuals.widgets.hovered.bg_fill = HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(12);

    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ON_ACCENT);
    visuals.widgets.active.corner_radius = CornerRadius::same(12);

    visuals.widgets.open.bg_fill = SURFACE;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT_BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(12);

    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ON_ACCENT);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.text_edit_bg_color = Some(SURFACE);
    ctx.set_visuals_of(egui::Theme::Light, visuals);

    let mut style: Style = (*ctx.style_of(egui::Theme::Light)).clone();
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
    ctx.set_style_of(egui::Theme::Light, style);
}
