//! Apparence commune à Kinseat Hôte et Kinseat Client : couleurs, fond, bulles en relief,
//! boutons et jauges. Tout est peint avec egui, sans flou d'arrière-plan.
mod code;
mod form;
mod motion;
pub use code::*;
pub use form::*;
pub use motion::*;

use egui::{
    epaint::{Mesh, PathShape, Shadow},
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Painter, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};
use std::sync::Mutex;

pub const TITLEBAR: Color32 = Color32::from_rgb(0xee, 0xf2, 0xfb);
pub const CANVAS: Color32 = Color32::from_rgb(0xec, 0xf0, 0xf8);
pub const PANEL: Color32 = Color32::from_rgb(0xfb, 0xfc, 0xfe);
pub const SURFACE: Color32 = Color32::from_rgb(0xf0, 0xf3, 0xf9);
pub const HOVER: Color32 = Color32::from_rgb(0xe4, 0xe9, 0xf4);
pub const BORDER: Color32 = Color32::from_rgb(0xdd, 0xe2, 0xec);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0xbc, 0xc4, 0xd6);
pub const TRACK: Color32 = Color32::from_rgb(0xe3, 0xe7, 0xf0);
pub const PRIMARY: Color32 = Color32::from_rgb(0x16, 0x18, 0x1d);
pub const SECONDARY: Color32 = Color32::from_rgb(0x55, 0x5a, 0x67);
pub const FAINT: Color32 = Color32::from_rgb(0x62, 0x68, 0x76);
pub const ACCENT: Color32 = Color32::from_rgb(0x0a, 0x62, 0xdb);
/// ACCENT à 10 %
pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(1, 10, 22, 26);
/// ACCENT à 45 %
pub const ACCENT_BORDER: Color32 = Color32::from_rgba_premultiplied(5, 44, 99, 115);
pub const ON_ACCENT: Color32 = Color32::WHITE;
pub const OK: Color32 = Color32::from_rgb(0x1a, 0x78, 0x46);
/// OK à 12 %
pub const OK_SOFT: Color32 = Color32::from_rgba_premultiplied(3, 14, 9, 31);
pub const WARN: Color32 = Color32::from_rgb(0x9c, 0x54, 0x00);
/// #ee8a45 à 16 %
pub const WARN_SOFT: Color32 = Color32::from_rgba_premultiplied(38, 22, 11, 41);
/// #ee8a45 à 50 %
pub const WARN_BORDER: Color32 = Color32::from_rgba_premultiplied(119, 69, 35, 128);
/// Pastille d'avertissement portant un texte blanc.
pub const NOTICE: Color32 = Color32::from_rgb(0xbc, 0x55, 0x10);
pub const ERR: Color32 = Color32::from_rgb(0xc2, 0x28, 0x3a);
/// ERR à 10 %
pub const ERR_SOFT: Color32 = Color32::from_rgba_premultiplied(20, 4, 6, 26);
pub const INFO: Color32 = Color32::from_rgb(0x5f, 0x3f, 0xdb);

/// Couleurs des jauges : processeur, carte graphique, encodage, mémoire.
pub const CPU: Color32 = Color32::from_rgb(0x1f, 0x74, 0xe8);
pub const GPU: Color32 = Color32::from_rgb(0xcf, 0x45, 0x96);
pub const ENCODER: Color32 = Color32::from_rgb(0x25, 0xa3, 0x62);
pub const MEMORY: Color32 = Color32::from_rgb(0xdb, 0x74, 0x22);
/// Part d'une jauge qui n'appartient à aucun joueur.
pub const OTHER: Color32 = Color32::from_rgb(0x9a, 0xa2, 0xb4);

/// Assez foncées pour porter une initiale blanche.
pub const MEMBERS: [Color32; 6] = [
    Color32::from_rgb(0x6b, 0x4b, 0xe4),
    Color32::from_rgb(0xc6, 0x58, 0x12),
    Color32::from_rgb(0x0c, 0x80, 0x7d),
    Color32::from_rgb(0xc4, 0x35, 0x7f),
    Color32::from_rgb(0x1c, 0x68, 0xd6),
    Color32::from_rgb(0x3b, 0x7d, 0x2f),
];

static SLOTS: Mutex<Vec<(String, usize)>> = Mutex::new(Vec::new());

/// Couleur déduite du nom ; deux noms ne partagent la même que si toutes sont prises.
fn member_slot(name: &str) -> usize {
    let hash = name.bytes().fold(2166136261_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    let wanted = hash as usize % MEMBERS.len();
    let mut slots = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, slot)) = slots.iter().find(|(n, _)| n == name) {
        return *slot;
    }
    let slot = (0..MEMBERS.len())
        .map(|i| (wanted + i) % MEMBERS.len())
        .find(|s| slots.iter().all(|(_, used)| used != s))
        .unwrap_or(wanted);
    slots.push((name.to_owned(), slot));
    slot
}

pub fn member_color(name: &str) -> Color32 {
    MEMBERS[member_slot(name)]
}

/// Plus clair (`amount` > 0) ou plus foncé (`amount` < 0).
pub fn shade(color: Color32, amount: f32) -> Color32 {
    let to = if amount >= 0.0 {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    color.lerp_to_gamma(to, amount.abs())
}

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

// ---------------------------------------------------------------------------
// Fond
// ---------------------------------------------------------------------------

/// Halos de couleur : (x, y, rayon, couleur, force), pour une fenêtre de 1280 × 800.
const HALOS: [(f32, f32, f32, [f32; 3], f32); 4] = [
    (140.0, 80.0, 330.0, [185.0, 214.0, 255.0], 0.95),
    (1180.0, 120.0, 300.0, [217.0, 203.0, 255.0], 0.90),
    (980.0, 760.0, 340.0, [255.0, 217.0, 198.0], 0.95),
    (180.0, 780.0, 320.0, [200.0, 237.0, 230.0], 0.80),
];

/// Couleur du fond à la position relative (0..1, 0..1) de la fenêtre.
pub fn backdrop_color(u: f32, v: f32) -> Color32 {
    let (x, y) = (u * 1280.0, v * 800.0);
    let mut c = [232.0_f32, 237.0, 248.0];
    for (hx, hy, r, color, strength) in HALOS {
        let d2 = (x - hx).powi(2) + (y - hy).powi(2);
        let w = strength * (-d2 / (2.0 * r * r)).exp();
        for i in 0..3 {
            c[i] = c[i] * (1.0 - w) + color[i] * w;
        }
    }
    Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8)
}

/// Peint le fond de la fenêtre ; à appeler avant les panneaux, qui doivent être transparents.
pub fn backdrop(ctx: &egui::Context) {
    const COLS: u32 = 28;
    const ROWS: u32 = 18;
    let screen = ctx.screen_rect();
    let mut mesh = Mesh::default();
    for row in 0..=ROWS {
        for col in 0..=COLS {
            let (u, v) = (col as f32 / COLS as f32, row as f32 / ROWS as f32);
            mesh.colored_vertex(
                screen.min + vec2(u * screen.width(), v * screen.height()),
                backdrop_color(u, v),
            );
        }
    }
    for row in 0..ROWS {
        for col in 0..COLS {
            let i = row * (COLS + 1) + col;
            mesh.add_triangle(i, i + 1, i + COLS + 1);
            mesh.add_triangle(i + 1, i + COLS + 2, i + COLS + 1);
        }
    }
    ctx.layer_painter(egui::LayerId::background()).add(mesh);
}

/// Paysage plein écran ou en vignette ; toujours le même pour un nom donné.
pub fn landscape(ctx: &egui::Context, name: &str) -> egui::TextureHandle {
    let index = member_slot(name) % 3;
    let id = egui::Id::new(("kinseat-paysage", index));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let bytes: &[u8] = match index {
        0 => include_bytes!("../assets/orbite.jpg"),
        1 => include_bytes!("../assets/vallee.jpg"),
        _ => include_bytes!("../assets/lac.jpg"),
    };
    let image = decode(bytes);
    let texture = ctx.load_texture(
        format!("paysage-{index}"),
        image,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

fn decode(jpeg: &[u8]) -> egui::ColorImage {
    let image = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
        .expect("paysage embarqué illisible")
        .to_rgba8();
    egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    )
}

/// Image recadrée pour remplir `rect`, coins arrondis.
pub fn cover(ui: &Ui, rect: Rect, texture: &egui::TextureHandle, radius: u8, tint: Color32) {
    let size = texture.size_vec2();
    let (want, have) = (rect.width() / rect.height().max(1.0), size.x / size.y);
    let part = if want > have {
        vec2(1.0, have / want)
    } else {
        vec2(want / have, 1.0)
    };
    egui::Image::from_texture(texture)
        .uv(Rect::from_center_size(pos2(0.5, 0.5), part))
        .corner_radius(CornerRadius::same(radius))
        .tint(tint)
        .paint_at(ui, rect);
}

// ---------------------------------------------------------------------------
// Relief
// ---------------------------------------------------------------------------

/// Points du contour d'un rectangle arrondi, avec leur normale vers l'extérieur.
fn outline(rect: Rect, radius: f32) -> Vec<(Pos2, Vec2)> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let r = radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let steps = ((r * 0.6).ceil() as usize).clamp(3, 18);
    let corners = [
        (pos2(rect.left() + r, rect.top() + r), PI),
        (pos2(rect.right() - r, rect.top() + r), PI + FRAC_PI_2),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), FRAC_PI_2),
    ];
    let mut points = Vec::with_capacity(4 * (steps + 1));
    for (center, start) in corners {
        for i in 0..=steps {
            let a = start + FRAC_PI_2 * i as f32 / steps as f32;
            let normal = vec2(a.cos(), a.sin());
            points.push((center + normal * r, normal));
        }
    }
    points
}

/// Rectangle arrondi rempli d'un dégradé vertical, bords lissés.
pub fn gradient(painter: &Painter, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let feather = 0.5 / painter.ctx().pixels_per_point();
    let at = |y: f32| top.lerp_to_gamma(bottom, ((y - rect.top()) / rect.height()).clamp(0.0, 1.0));
    let points = outline(rect, radius);
    let n = points.len() as u32;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), at(rect.center().y));
    for (p, normal) in &points {
        mesh.colored_vertex(*p - *normal * feather, at(p.y));
        mesh.colored_vertex(*p + *normal * feather, Color32::TRANSPARENT);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (1 + 2 * i, 1 + 2 * j);
        mesh.add_triangle(0, a, b);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    painter.add(mesh);
}

pub const RADIUS: u8 = 22;

fn soft_shadow() -> Shadow {
    Shadow {
        offset: [0, 8],
        blur: 26,
        spread: 0,
        color: Color32::from_rgba_premultiplied(4, 6, 12, 26),
    }
}

fn small_shadow() -> Shadow {
    Shadow {
        offset: [0, 2],
        blur: 7,
        spread: 0,
        color: Color32::from_rgba_premultiplied(3, 5, 11, 40),
    }
}

/// Bulle : panneau arrondi en relief, posé sur le fond.
pub fn bubble() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, Color32::WHITE))
        .corner_radius(CornerRadius::same(RADIUS))
        .shadow(soft_shadow())
        .inner_margin(egui::Margin::same(18))
}

/// Même bulle, peinte à un endroit précis.
pub fn paint_bubble(painter: &Painter, rect: Rect, radius: u8, lift: f32) {
    let mut shadow = soft_shadow();
    shadow.offset[1] += (4.0 * lift) as i8;
    shadow.blur += (10.0 * lift) as u8;
    painter.add(shadow.as_shape(rect, CornerRadius::same(radius)));
    painter.rect(
        rect,
        CornerRadius::same(radius),
        PANEL,
        Stroke::new(1.0_f32, Color32::WHITE),
        StrokeKind::Inside,
    );
}

/// Élément posé dans une bulle : onglet actif, bouton secondaire.
pub fn paint_raised(painter: &Painter, rect: Rect, radius: f32) {
    painter.add(small_shadow().as_shape(rect, CornerRadius::same(radius as u8)));
    gradient(painter, rect, radius, Color32::WHITE, shade(SURFACE, 0.35));
}

/// Pastille ou bouton de couleur, avec un léger reflet en haut.
pub fn paint_color(painter: &Painter, rect: Rect, radius: f32, color: Color32) {
    painter.add(
        Shadow {
            offset: [0, 1],
            blur: 4,
            spread: 0,
            color: Color32::from_rgba_premultiplied(3, 5, 11, 50),
        }
        .as_shape(rect, CornerRadius::same(radius as u8)),
    );
    gradient(
        painter,
        rect,
        radius,
        shade(color, 0.16),
        shade(color, -0.04),
    );
}

/// Pastille avec l'initiale du joueur.
pub fn paint_avatar(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    label: &str,
    color: Color32,
    font: FontFamily,
) {
    let rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
    paint_color(painter, rect, radius, color);
    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        FontId::new((radius * 0.86).max(10.0), font),
        Color32::WHITE,
    );
}

// ---------------------------------------------------------------------------
// Jauges
// ---------------------------------------------------------------------------

/// Jauge horizontale ; chaque part est une fraction de la largeur (0..1) et sa couleur.
pub fn gauge(painter: &Painter, rect: Rect, parts: &[(f32, Color32)]) {
    let r = rect.height() * 0.5;
    gradient(painter, rect, r, shade(TRACK, -0.05), TRACK);
    let mut x = rect.left();
    for (index, (part, color)) in parts.iter().enumerate() {
        let width = (part.clamp(0.0, 1.0) * rect.width()).min(rect.right() - x);
        if width < 0.5 {
            continue;
        }
        let gap = if index + 1 < parts.len() { 2.0 } else { 0.0 };
        let full = Rect::from_min_size(pos2(x, rect.top()), vec2(width, rect.height()));
        // La première part épouse l'arrondi de la jauge, même très courte.
        let bar = if x <= rect.left() {
            Rect::from_min_size(full.min, vec2(width.max(rect.height()), rect.height()))
        } else {
            full
        };
        let bar = Rect::from_min_max(
            bar.min,
            pos2((bar.right() - gap).max(bar.left() + 1.0), bar.bottom()),
        );
        let radius = if parts.len() == 1 || x <= rect.left() {
            r
        } else {
            2.0
        };
        gradient(painter, bar, radius, shade(*color, 0.24), *color);
        x += width;
    }
}

/// Anneau de progression, de midi dans le sens des aiguilles d'une montre.
pub fn ring(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    width: f32,
    fraction: f32,
    color: Color32,
) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    painter.circle_stroke(center, radius, Stroke::new(width, TRACK));
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction <= 0.0 {
        return;
    }
    let steps = ((96.0 * fraction).ceil() as usize).max(2);
    let point = |f: f32| {
        let a = f * TAU - FRAC_PI_2;
        center + vec2(a.cos(), a.sin()) * radius
    };
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| point(fraction * i as f32 / steps as f32))
        .collect();
    painter.add(Shape::Path(PathShape::line(
        points,
        Stroke::new(width, color),
    )));
    painter.circle_filled(point(0.0), width * 0.5, color);
    painter.circle_filled(point(fraction), width * 0.5, color);
}

// ---------------------------------------------------------------------------
// Boutons
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Primary,
    Plain,
    Danger,
}

/// Bouton arrondi en relief, de la taille demandée. Utilisable au clavier.
pub fn button_in(ui: &Ui, response: Response, label: &str, look: Look, font: FontId) -> Response {
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let rect = response.rect;
    let p = ui.painter();
    let r = rect.height() * 0.5;
    let start = press_start(ui);
    let hover = fade(ui.ctx(), response.id.with("survol"), response.hovered());
    let down = response.is_pointer_button_down_on();
    let text = match look {
        Look::Primary => {
            let lift = if down { -0.06 } else { 0.10 * hover };
            paint_color(p, rect, r, shade(ACCENT, lift));
            ON_ACCENT
        }
        Look::Plain | Look::Danger => {
            paint_raised(p, rect, r);
            if hover > 0.0 {
                p.rect_filled(rect, r, ACCENT_SOFT.gamma_multiply(hover));
            }
            if look == Look::Danger {
                ERR
            } else {
                PRIMARY
            }
        }
    };
    if response.has_focus() {
        p.rect_stroke(
            rect.expand(2.0),
            r + 2.0,
            Stroke::new(2.0_f32, ACCENT_BORDER),
            StrokeKind::Outside,
        );
    }
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), font, text);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 16.0).max(12.0));
    let galley = p.layout_job(job);
    p.galley(rect.center() - galley.size() * 0.5, galley, text);
    press_end(ui, start, &response);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// `width` à 0 : largeur du texte.
pub fn button(
    ui: &mut Ui,
    label: &str,
    look: Look,
    width: f32,
    height: f32,
    font: FontId,
) -> Response {
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), PRIMARY)
        .size()
        .x;
    let width = if width > 0.0 { width } else { text + height };
    let (_, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    button_in(ui, response, label, look, font)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f32 {
        let f = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn texts_stay_readable() {
        for text in [PRIMARY, SECONDARY, FAINT, ACCENT, OK, WARN, ERR, INFO] {
            for background in [PANEL, SURFACE] {
                assert!(
                    contrast(text, background) >= 4.5,
                    "{text:?} sur {background:?}"
                );
            }
        }
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.5, 0.5)] {
            assert!(contrast(SECONDARY, backdrop_color(u, v)) >= 4.5);
        }
        for color in MEMBERS.into_iter().chain([NOTICE, SECONDARY, OK, ERR]) {
            assert!(contrast(Color32::WHITE, color) >= 4.3, "{color:?}");
        }
    }

    #[test]
    fn members_keep_distinct_colors() {
        let names = ["membre-a", "membre-b", "membre-c"];
        let first: Vec<_> = names.iter().map(|n| member_color(n)).collect();
        assert_ne!(first[0], first[1]);
        assert_ne!(first[1], first[2]);
        assert_ne!(first[0], first[2]);
        assert_eq!(
            first,
            names.iter().map(|n| member_color(n)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn landscapes_decode() {
        for bytes in [
            include_bytes!("../assets/orbite.jpg").as_slice(),
            include_bytes!("../assets/vallee.jpg").as_slice(),
            include_bytes!("../assets/lac.jpg").as_slice(),
        ] {
            assert_eq!(decode(bytes).size, [1600, 900]);
        }
    }

    #[test]
    fn outline_stays_inside_even_when_radius_is_too_big() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 40.0));
        assert!(outline(rect, 99.0)
            .iter()
            .all(|(p, _)| rect.expand(0.01).contains(*p)));
    }
}
