//! Thème clair et thème sombre : chaque couleur existe dans les deux, et le passage de l'un à
//! l'autre est un fondu.
use crate::{glide, MOVE, NOTICE};
use egui::{Color32, Context, CornerRadius, Id, Stroke, Visuals};
use std::sync::atomic::{AtomicU32, Ordering};

/// Part du thème sombre dans les couleurs (0 = clair, 1 = sombre), rangée en bits de `f32`.
static DARK: AtomicU32 = AtomicU32::new(0);

pub fn darkness() -> f32 {
    f32::from_bits(DARK.load(Ordering::Relaxed))
}

fn set_darkness(value: f32) {
    DARK.store(value.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn mix(light: Color32, dark: Color32) -> Color32 {
    let t = darkness();
    if t <= 0.0 {
        light
    } else if t >= 1.0 {
        dark
    } else {
        light.lerp_to_gamma(dark, t)
    }
}

macro_rules! tones {
    ($($(#[$doc:meta])* $name:ident: $light:expr, $dark:expr;)*) => {
        $($(#[$doc])* pub fn $name() -> Color32 { mix($light, $dark) })*
    };
}

const ACCENT: Color32 = rgb(0x0a62db);
const OK: Color32 = rgb(0x1a7846);
const ERR: Color32 = rgb(0xc2283a);
const INFO: Color32 = rgb(0x5f3fdb);
const SECONDARY: Color32 = rgb(0x555a67);

tones! {
    canvas: rgb(0xecf0f8), rgb(0x161a25);
    panel: rgb(0xfbfcfe), rgb(0x1e222e);
    surface: rgb(0xf0f3f9), rgb(0x272c3a);
    hover_fill: rgb(0xe4e9f4), rgb(0x31374a);
    border: rgb(0xdde2ec), rgb(0x333949);
    border_strong: rgb(0xbcc4d6), rgb(0x4b536a);
    track: rgb(0xe3e7f0), rgb(0x323848);
    primary: rgb(0x16181d), rgb(0xf0f2f8);
    secondary: SECONDARY, rgb(0xb3bacb);
    faint: rgb(0x626876), rgb(0x9ba3b7);
    accent: ACCENT, rgb(0x6fabff);
    ok: OK, rgb(0x5ccb8b);
    warn: rgb(0x9c5400), rgb(0xf0aa5c);
    err: ERR, rgb(0xff808b);
    info: INFO, rgb(0xb09dff);
    /// Accent à 10 % (18 % en sombre).
    accent_soft: Color32::from_rgba_premultiplied(1, 10, 22, 26), Color32::from_rgba_premultiplied(20, 31, 46, 46);
    /// Accent à 45 %.
    accent_border: Color32::from_rgba_premultiplied(5, 44, 99, 115), Color32::from_rgba_premultiplied(50, 77, 115, 115);
    ok_soft: Color32::from_rgba_premultiplied(3, 14, 9, 31), Color32::from_rgba_premultiplied(14, 32, 22, 40);
    warn_soft: Color32::from_rgba_premultiplied(38, 22, 11, 41), Color32::from_rgba_premultiplied(38, 27, 14, 41);
    err_soft: Color32::from_rgba_premultiplied(20, 4, 6, 26), Color32::from_rgba_premultiplied(40, 20, 22, 40);
    /// Bas d'une rainure.
    track_low: rgb(0xe9ecf3), rgb(0x2c3140);
    /// Liseré des bulles.
    edge: Color32::WHITE, rgb(0x31374a);
    /// Interrupteur éteint.
    switch_off: rgb(0xaeb4c2), rgb(0x4d556b);
    /// Joueur ou place au repos, sous une initiale blanche.
    idle: rgb(0xb4bac6), rgb(0x596177);
    /// Ce qui s'éclaire sous la souris.
    glow: Color32::WHITE, rgb(0x3c4359);
}

/// Haut et bas d'un élément en relief.
pub(crate) fn raised() -> (Color32, Color32) {
    (
        mix(Color32::WHITE, rgb(0x3f465c)),
        mix(rgb(0xf5f7fb), rgb(0x353b4f)),
    )
}

/// Ombre portée : opacité en clair et en sombre.
pub(crate) fn shadow(light: u8, dark: u8) -> Color32 {
    mix(
        Color32::from_rgba_unmultiplied(30, 45, 95, light),
        Color32::from_black_alpha(dark),
    )
}

/// Voile derrière une fenêtre ouverte ; `strength` : opacité en clair.
pub fn veil(strength: u8) -> Color32 {
    mix(
        Color32::from_rgba_unmultiplied(20, 28, 56, strength),
        Color32::from_black_alpha((f32::from(strength) * 1.9).min(255.0) as u8),
    )
}

/// Couleur d'un pictogramme au trait, posé sur une bulle.
pub(crate) fn line_tone(color: Color32) -> Color32 {
    mix(crate::shade(color, -0.12), crate::shade(color, 0.28))
}

/// Version assez foncée d'une couleur de texte pour porter elle-même un texte blanc.
pub fn solid(color: Color32) -> Color32 {
    for (tone, fill) in [
        (accent(), ACCENT),
        (ok(), OK),
        (err(), ERR),
        (warn(), NOTICE),
        (info(), INFO),
        (secondary(), SECONDARY),
        (faint(), SECONDARY),
    ] {
        if color == tone {
            return fill;
        }
    }
    color
}

/// Applique le thème choisi, en fondu ; à appeler à chaque image, avant l'interface.
pub fn set_dark(ctx: &Context, dark: bool) {
    let target = if dark { 1.0 } else { 0.0 };
    set_darkness(glide(ctx, Id::new("kinseat-theme"), target, MOVE));
    let id = Id::new("kinseat-theme-applique");
    let now = (darkness().to_bits(), dark);
    if ctx.data(|d| d.get_temp::<(u32, bool)>(id)) == Some(now) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, now));
    apply(ctx);
    // La barre de titre appartient à Windows : elle suit le thème choisi ici, pas le sien.
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if dark {
        egui::SystemTheme::Dark
    } else {
        egui::SystemTheme::Light
    }));
}

/// Couleurs des éléments d'egui (champs, menus, infobulles, barres de défilement).
pub fn apply(ctx: &Context) {
    // Un seul emplacement, réécrit à chaque changement : sinon egui suit le thème de Windows.
    ctx.set_theme(egui::ThemePreference::Light);
    let mut visuals = if darkness() > 0.5 {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.panel_fill = canvas();
    visuals.window_fill = panel();
    visuals.extreme_bg_color = canvas();
    visuals.faint_bg_color = surface();
    visuals.text_edit_bg_color = Some(surface());
    visuals.override_text_color = None;
    visuals.hyperlink_color = accent();
    visuals.selection.bg_fill = solid(accent());
    visuals.selection.stroke = Stroke::new(1.0_f32, crate::ON_ACCENT);
    visuals.window_stroke = Stroke::new(1.0_f32, border_strong());
    visuals.window_corner_radius = CornerRadius::same(16);

    let widgets = &mut visuals.widgets;
    for (state, fill, stroke, text) in [
        (&mut widgets.noninteractive, panel(), border(), primary()),
        (&mut widgets.inactive, surface(), border_strong(), primary()),
        (
            &mut widgets.hovered,
            hover_fill(),
            border_strong(),
            primary(),
        ),
        (
            &mut widgets.active,
            solid(accent()),
            accent(),
            crate::ON_ACCENT,
        ),
        (&mut widgets.open, surface(), accent_border(), primary()),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0_f32, stroke);
        state.fg_stroke = Stroke::new(1.0_f32, text);
        state.corner_radius = CornerRadius::same(12);
    }
    ctx.set_visuals_of(egui::Theme::Light, visuals);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{backdrop_color, MEMBERS};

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

    /// Un seul test pour les deux thèmes : l'état est commun à tout le programme.
    #[test]
    fn both_themes_stay_readable() {
        for dark in [0.0, 1.0] {
            set_darkness(dark);
            let texts = [
                primary(),
                secondary(),
                faint(),
                accent(),
                ok(),
                warn(),
                err(),
                info(),
            ];
            for text in texts {
                for background in [panel(), surface()] {
                    assert!(
                        contrast(text, background) >= 4.5,
                        "{text:?} sur {background:?}"
                    );
                }
                assert!(contrast(Color32::WHITE, solid(text)) >= 4.3 || text == primary());
            }
            for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.5, 0.5)] {
                assert!(contrast(secondary(), backdrop_color(u, v)) >= 4.5);
            }
            let (top, bottom) = raised();
            for text in [primary(), secondary(), err()] {
                assert!(contrast(text, top) >= 3.5 && contrast(text, bottom) >= 3.5);
            }
        }
        for color in MEMBERS.into_iter().chain([NOTICE]) {
            assert!(contrast(Color32::WHITE, color) >= 4.3, "{color:?}");
        }
        set_darkness(0.0);
    }
}
