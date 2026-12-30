#![cfg_attr(windows, windows_subsystem = "windows")]
mod device;
mod discovery;
mod engine;
mod join;
mod link;
mod power;
mod profile;
mod real;
mod recommend;
mod settings;
mod stream_menu;
mod stream_panel;
#[cfg(windows)]
mod stream_windows;
mod theme;
mod updates;
mod wake;

use device::Device;
use egui::{pos2, vec2, Align2, Color32, Key, RichText, Sense, Stroke, StrokeKind};
use recommend::{recommend, same_ratio_options, Decoder, ScreenSpec};

fn recommended_quality(screen: ScreenSpec, codec: &str) -> String {
    let decoder = match codec {
        "AV1" => Decoder::Av1,
        "HEVC" => Decoder::Hevc,
        "H.264" => Decoder::H264,
        _ => Decoder::Unknown,
    };
    let profile = recommend(screen, None, None, decoder);
    format!(
        "Estimation (40 Mb/s, latence inconnue) : {} × {} · {} i/s · {} Mb/s · {} — {}",
        profile.width,
        profile.height,
        profile.fps,
        profile.bitrate_mbps,
        profile.codec,
        profile.explanation
    )
}
use settings::Settings;

/// Raccourcis clavier de Moonlight Qt 6.2 pendant un flux.
const STREAM_SHORTCUTS: [(&str, &str); 6] = [
    ("Ctrl + Alt + Maj + Q", "Quitter le flux"),
    (
        "Ctrl + Alt + Maj + Z",
        "Libérer / capturer la souris et le clavier",
    ),
    ("Ctrl + Alt + Maj + X", "Plein écran / fenêtré"),
    ("Ctrl + Alt + Maj + S", "Afficher les statistiques"),
    ("Ctrl + Alt + Maj + D", "Réduire la fenêtre"),
    ("Ctrl + Alt + Maj + V", "Coller le texte du presse-papiers"),
];
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use theme as t;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Screen {
    Search,
    Pair,
    Members,
    Pin,
    Home,
    Stream,
    Settings,
    Profile,
    Waiting,
    Lock,
}
impl Screen {
    fn from_number(n: u8) -> Option<Self> {
        Some(match n {
            1 => Self::Search,
            2 => Self::Pair,
            3 => Self::Members,
            4 => Self::Pin,
            5 => Self::Home,
            6 => Self::Stream,
            7..=9 => Self::Settings,
            10 => Self::Profile,
            11 => Self::Waiting,
            12 => Self::Lock,
            _ => return None,
        })
    }
    fn previous(self) -> Self {
        match self {
            Self::Search => Self::Search,
            Self::Pair => Self::Search,
            Self::Members => Self::Pair,
            Self::Pin => Self::Members,
            Self::Home => Self::Members,
            Self::Stream => Self::Home,
            Self::Settings => Self::Home,
            Self::Profile => Self::Profile,
            Self::Waiting => Self::Search,
            Self::Lock => Self::Lock,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Session {
    Available,
    Paused,
    Busy,
}
const MEMBERS: [&str; 3] = ["Yanis", "Lina", "Adam"];
const CATEGORIES: [&str; 8] = [
    "Vidéo",
    "Affichage",
    "Audio",
    "Entrées",
    "Raccourcis",
    "Session",
    "Appareil",
    "Compte & PC",
];
struct Client {
    updates: updates::Panel,
    screen: Screen,
    return_to: Screen,
    category: usize,
    settings: Settings,
    device: Device,
    screenshot: Option<PathBuf>,
    frames: u8,
    requested: bool,
    started: Instant,
    discovered: bool,
    code: String,
    error: bool,
    member: usize,
    game: usize,
    attempts: u8,
    session: Session,
    menu: bool,
    connect_started: Option<Instant>,
    fullscreen: bool,
    notice: Option<String>,
    demo: bool,
    /// Adresses annoncées sur le réseau local.
    addresses: Vec<String>,
    found: std::sync::mpsc::Receiver<String>,
    link: link::Watcher,
    wake: wake::Wake,
    power: power::Power,
    /// Réglages modifiés, pas encore écrits sur le disque.
    unsaved_since: Option<Instant>,
    /// Dernière recherche de Moonlight : instant, chemin saisi, programme trouvé.
    engine_seen: Option<(Instant, String, Option<PathBuf>)>,
    events_tx: std::sync::mpsc::Sender<engine::Event>,
    events_rx: std::sync::mpsc::Receiver<engine::Event>,
    selected: Option<discovery::Place>,
    address: String,
    join: join::JoinUi,
    form: profile::Form,
    after_lock: Screen,
    playing: bool,
    launching: bool,
    stop_tx: Option<std::sync::mpsc::Sender<()>>,
    panel: stream_menu::Panel,
    panel_tx: std::sync::mpsc::Sender<stream_menu::Action>,
    panel_rx: std::sync::mpsc::Receiver<stream_menu::Action>,
    moonlight_pid: Option<u32>,
    stream_started: Option<Instant>,
    latency_rx: Option<std::sync::mpsc::Receiver<Option<u32>>>,
    latency_samples: std::collections::VecDeque<u32>,
    probe_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(windows)]
    hook: Option<stream_windows::ShortcutHook>,
    #[cfg(windows)]
    shortcut_rx: Option<std::sync::mpsc::Receiver<()>>,
    manual_entry: bool,
    manual_modal: t::AnimatedModal,
    selected_host_addr: Option<String>,
}
fn text(ui: &mut egui::Ui, label: impl Into<String>, size: f32, color: Color32) {
    ui.label(RichText::new(label.into()).size(size).color(color));
}
fn title(ui: &mut egui::Ui, s: &str) {
    ui.label(
        RichText::new(s)
            .size(30.0)
            .color(t::PRIMARY)
            .family(t::title_family()),
    );
}
fn section(ui: &mut egui::Ui, s: &str) {
    ui.label(
        RichText::new(s)
            .size(19.0)
            .color(t::PRIMARY)
            .family(t::title_family()),
    );
}
fn space(ui: &mut egui::Ui, n: f32) {
    ui.add_space(n);
}
fn card(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(t::SURFACE)
        .stroke(Stroke::new(1.0_f32, t::BORDER))
        .corner_radius(12)
        .inner_margin(24)
        .show(ui, |ui| {
            ui.vertical(f);
        });
}
fn action(ui: &mut egui::Ui, s: &str, primary: bool) -> bool {
    let color = if primary { t::ON_ACCENT } else { t::PRIMARY };
    ui.add_sized(
        [190.0, 42.0],
        egui::Button::new(RichText::new(s).size(14.5).color(color))
            .fill(if primary { t::ACCENT } else { t::HOVER })
            .corner_radius(8),
    )
    .clicked()
}
pub(crate) fn split_stage(
    ui: &mut egui::Ui,
    fraction: f32,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    let width = ui.available_width();
    if width < 900.0 {
        ui.vertical(|ui| {
            ui.set_width(width);
            panel_card(ui, left);
            ui.add_space(12.0);
            panel_card(ui, right);
        });
    } else {
        let gap = 16.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let left_w = ((width - gap) * fraction).floor();
            let right_w = (width - gap - left_w).floor();
            ui.vertical(|ui| {
                ui.set_width(left_w);
                panel_card(ui, |ui| {
                    ui.set_min_width(left_w - 42.0);
                    left(ui);
                });
            });
            ui.vertical(|ui| {
                ui.set_width(right_w);
                panel_card(ui, |ui| {
                    ui.set_min_width(right_w - 42.0);
                    right(ui);
                });
            });
        });
    }
}

pub(crate) fn profile_row(
    ui: &mut egui::Ui,
    name: &str,
    detail: &str,
    selected: bool,
    locked: bool,
) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 76.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 10, if selected { t::SURFACE } else { t::PANEL });
    p.rect_stroke(
        rect,
        10,
        Stroke::new(1.0_f32, if selected { t::ACCENT } else { t::BORDER }),
        StrokeKind::Inside,
    );
    t::avatar(
        p,
        pos2(rect.left() + 32.0, rect.center().y),
        21.0,
        name,
        t::AvatarState::Idle,
    );
    p.text(
        pos2(rect.left() + 64.0, rect.top() + 26.0),
        Align2::LEFT_CENTER,
        name,
        t::title_font(17.0),
        t::PRIMARY,
    );
    p.text(
        pos2(rect.left() + 64.0, rect.top() + 53.0),
        Align2::LEFT_CENTER,
        detail,
        egui::FontId::monospace(12.0),
        t::FAINT,
    );
    if locked {
        t::icon(
            p,
            egui::Rect::from_center_size(
                pos2(rect.right() - 25.0, rect.center().y),
                vec2(22.0, 22.0),
            ),
            t::Icon::Lock,
            t::SECONDARY,
        );
    }
    response.clicked()
}

pub(crate) fn pin_boxes(ui: &mut egui::Ui, code: &str, count: usize, error: bool) {
    ui.horizontal(|ui| {
        for i in 0..count {
            let (r, _) = ui.allocate_exact_size(vec2(48.0, 56.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 8, t::SURFACE);
            p.rect_stroke(
                r,
                8,
                Stroke::new(
                    1.0_f32,
                    if error {
                        t::ERR
                    } else if i < code.len() {
                        t::ACCENT
                    } else {
                        t::BORDER
                    },
                ),
                StrokeKind::Inside,
            );
            if i < code.len() {
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "●",
                    egui::FontId::monospace(20.0),
                    t::PRIMARY,
                );
            }
        }
    });
}

pub(crate) fn numeric_pad(ui: &mut egui::Ui) -> Option<&'static str> {
    let mut pressed = None;
    for row in [
        ["1", "2", "3"],
        ["4", "5", "6"],
        ["7", "8", "9"],
        ["←", "0", "OK"],
    ] {
        ui.horizontal(|ui| {
            for digit in row {
                if ui
                    .add_sized(
                        [76.0, 38.0],
                        egui::Button::new(t::mono(
                            digit,
                            17.0,
                            if digit == "OK" {
                                t::ON_ACCENT
                            } else {
                                t::PRIMARY
                            },
                        ))
                        .fill(if digit == "OK" { t::ACCENT } else { t::HOVER })
                        .corner_radius(8),
                    )
                    .clicked()
                {
                    pressed = Some(digit);
                }
            }
        });
    }
    pressed
}

pub(crate) fn game_tile(
    ui: &mut egui::Ui,
    name: &str,
    source: Option<&str>,
    selected: bool,
    reduced: bool,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 164.0), Sense::click());
    let r = t::card_hover(
        ui,
        response.id,
        response.hovered() || selected,
        reduced,
        rect,
    );
    let color = t::member_color(name);
    let banner = egui::Rect::from_min_size(r.min, vec2(r.width(), 86.0));
    // Bandeau : haut arrondi comme la carte, puis dégradé continu (quatre sommets colorés).
    let (from, to) = (
        t::SURFACE.lerp_to_gamma(color, 0.5),
        t::SURFACE.lerp_to_gamma(color, 0.18),
    );
    let split = banner.top() + 14.0;
    ui.painter().rect_filled(
        // Deux fois le rayon : un rectangle plus bas verrait ses arrondis réduits de moitié.
        egui::Rect::from_min_max(banner.min, pos2(banner.right(), split + 14.0)),
        egui::CornerRadius {
            nw: 14,
            ne: 14,
            sw: 0,
            se: 0,
        },
        from,
    );
    let mut fade = egui::Mesh::default();
    fade.colored_vertex(pos2(banner.left(), split), from);
    fade.colored_vertex(pos2(banner.right(), split), from);
    fade.colored_vertex(pos2(banner.right(), banner.bottom()), to);
    fade.colored_vertex(pos2(banner.left(), banner.bottom()), to);
    fade.add_triangle(0, 1, 2);
    fade.add_triangle(0, 2, 3);
    ui.painter().add(fade);
    if let Some(source) = source {
        ui.painter().text(
            pos2(r.left() + 14.0, r.top() + 16.0),
            Align2::LEFT_TOP,
            source,
            egui::FontId::monospace(12.0),
            t::PRIMARY,
        );
    }
    ui.painter().text(
        pos2(r.left() + 14.0, r.top() + 105.0),
        Align2::LEFT_TOP,
        name,
        t::title_font(17.0),
        t::PRIMARY,
    );
    ui.painter().text(
        pos2(r.left() + 14.0, r.top() + 135.0),
        Align2::LEFT_TOP,
        "Bibliothèque joueur",
        egui::FontId::proportional(12.0),
        t::FAINT,
    );
    if selected {
        ui.painter()
            .rect_stroke(r, 14, Stroke::new(1.0_f32, t::ACCENT), StrokeKind::Inside);
    }
    response.clicked()
}

pub(crate) fn inspector_value(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(t::text(label, 13.0, t::SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(t::mono(value, 13.0, t::PRIMARY));
        });
    });
    ui.separator();
}

pub(crate) fn wide_button(ui: &mut egui::Ui, label: &str, primary: bool) -> bool {
    let color = if primary { t::ON_ACCENT } else { t::PRIMARY };
    let width = ui.available_width();
    ui.add_sized(
        [width, 42.0],
        egui::Button::new(t::text(label, 15.0, color))
            .fill(if primary { t::ACCENT } else { t::SURFACE })
            .corner_radius(8),
    )
    .clicked()
}

fn dots(ui: &mut egui::Ui, code: &str, count: usize, error: bool) {
    ui.horizontal(|ui| {
        for i in 0..count {
            let (r, _) = ui.allocate_exact_size(vec2(48.0, 56.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 6, t::HOVER);
            p.rect_stroke(
                r,
                6,
                Stroke::new(
                    1.0_f32,
                    if error {
                        t::ERR
                    } else if i == code.len() {
                        t::ACCENT
                    } else {
                        t::BORDER
                    },
                ),
                StrokeKind::Inside,
            );
            if i < code.len() {
                p.circle_filled(r.center(), 5.0, t::PRIMARY);
            }
        }
    });
}
pub(crate) struct RadarHost<'a> {
    pub name: &'a str,
    pub address: &'a str,
    pub latency_ms: Option<u32>,
}

pub(crate) struct RadarOutcome {
    pub clicked_host: Option<usize>,
    pub open_manual: bool,
}

pub(crate) struct HostListOutcome {
    pub selected: Option<usize>,
    pub request_idx: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepState {
    Done,
    Active,
    Pending,
    Error,
}

pub(crate) struct StepItem<'a> {
    pub title: &'a str,
    pub detail: &'a str,
    pub state: StepState,
}

pub(crate) fn pill_badge(ui: &mut egui::Ui, label: &str, fill: Color32, color: Color32) {
    // Taille calculée sur le texte : dans une barre centrée, un `Frame` prendrait toute la hauteur.
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), egui::FontId::proportional(11.5), color);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(18.0, 6.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(99), fill);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
}

pub(crate) fn status_pill(
    ui: &mut egui::Ui,
    label: &str,
    dot: Color32,
    fill: Color32,
    text_color: Color32,
) {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(99))
        .inner_margin(egui::Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (r, _) = ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, dot);
                ui.label(RichText::new(label).size(11.5).color(text_color).strong());
            });
        });
}

pub(crate) fn panel_card(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(t::PANEL)
        .stroke(Stroke::new(1.0_f32, t::BORDER))
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(20)
        .show(ui, |ui| {
            ui.vertical(f);
        });
}

/// Carte radar de découverte réseau local (démonstration et mode réel).
pub(crate) fn radar_panel(
    ui: &mut egui::Ui,
    hosts: &[RadarHost<'_>],
    selected: Option<usize>,
    reduced: bool,
) -> RadarOutcome {
    let mut outcome = RadarOutcome {
        clicked_host: None,
        open_manual: false,
    };
    panel_card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(t::mono("01 / DÉCOUVERTE RÉSEAU LOCAL", 11.5, t::ACCENT));
        space(ui, 12.0);
        let avail_w = ui.available_width().max(240.0);
        let (rect, _) = ui.allocate_exact_size(vec2(avail_w, 290.0), Sense::hover());
        let center = rect.center();
        let max_r = (rect.width().min(rect.height()) * 0.44).clamp(72.0, 126.0);
        let now = ui.ctx().input(|i| i.time);
        let angle = if reduced || !hosts.is_empty() {
            -0.65_f32
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
            ((now / 3.6) * std::f64::consts::TAU) as f32
        };
        {
            let p = ui.painter();
            let cross =
                Color32::from_rgba_unmultiplied(t::BORDER.r(), t::BORDER.g(), t::BORDER.b(), 90);
            p.line_segment(
                [center - vec2(max_r, 0.0), center + vec2(max_r, 0.0)],
                Stroke::new(1.0_f32, cross),
            );
            p.line_segment(
                [center - vec2(0.0, max_r), center + vec2(0.0, max_r)],
                Stroke::new(1.0_f32, cross),
            );
            for scale in [0.36_f32, 0.68, 1.0] {
                p.circle_stroke(center, max_r * scale, Stroke::new(1.0_f32, t::BORDER));
            }
            let sweep_span = 0.95_f32;
            let slices: usize = 24;
            let mut mesh = egui::epaint::Mesh::default();
            let tip_color =
                Color32::from_rgba_unmultiplied(t::ACCENT.r(), t::ACCENT.g(), t::ACCENT.b(), 14);
            for i in 0..slices {
                let f0 = i as f32 / slices as f32;
                let f1 = (i + 1) as f32 / slices as f32;
                let a0 = angle - sweep_span * (1.0 - f0);
                let a1 = angle - sweep_span * (1.0 - f1);
                let p0 = center + vec2(max_r * a0.cos(), max_r * a0.sin());
                let p1 = center + vec2(max_r * a1.cos(), max_r * a1.sin());
                let alpha0 = (f0 * f0 * 68.0) as u8;
                let alpha1 = (f1 * f1 * 68.0) as u8;
                let c0 = Color32::from_rgba_unmultiplied(
                    t::ACCENT.r(),
                    t::ACCENT.g(),
                    t::ACCENT.b(),
                    alpha0,
                );
                let c1 = Color32::from_rgba_unmultiplied(
                    t::ACCENT.r(),
                    t::ACCENT.g(),
                    t::ACCENT.b(),
                    alpha1,
                );
                let base = mesh.vertices.len() as u32;
                mesh.colored_vertex(center, tip_color);
                mesh.colored_vertex(p0, c0);
                mesh.colored_vertex(p1, c1);
                mesh.add_triangle(base, base + 1, base + 2);
            }
            p.add(egui::Shape::mesh(mesh));
            let ray_end = center + vec2(max_r * angle.cos(), max_r * angle.sin());
            p.line_segment([center, ray_end], Stroke::new(1.5_f32, t::ACCENT));

            let center_box = egui::Rect::from_center_size(center, vec2(44.0, 44.0));
            p.rect_filled(center_box, egui::CornerRadius::same(12), t::SURFACE);
            p.rect_stroke(
                center_box,
                egui::CornerRadius::same(12),
                Stroke::new(1.5_f32, t::ACCENT),
                StrokeKind::Inside,
            );
            t::icon(
                p,
                egui::Rect::from_center_size(center, vec2(22.0, 22.0)),
                t::Icon::Seats,
                t::ACCENT,
            );
        }
        for (idx, host) in hosts.iter().enumerate() {
            let host_angle = -0.45_f32 + (idx as f32) * 2.15_f32;
            let host_r = max_r * if idx % 2 == 0 { 0.62 } else { 0.84 };
            let dot_pos = center + vec2(host_r * host_angle.cos(), host_r * host_angle.sin());
            let is_sel = selected == Some(idx);
            let hit = egui::Rect::from_center_size(dot_pos, vec2(28.0, 28.0));
            let resp = ui
                .interact(hit, ui.id().with(("radar_host", idx)), Sense::click())
                .on_hover_text(format!("{} ({})", host.name, host.address))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                outcome.clicked_host = Some(idx);
            }
            let p = ui.painter();
            if is_sel {
                if reduced {
                    let ring_col = Color32::from_rgba_unmultiplied(
                        t::ACCENT.r(),
                        t::ACCENT.g(),
                        t::ACCENT.b(),
                        110,
                    );
                    p.circle_stroke(dot_pos, 13.0, Stroke::new(1.5_f32, ring_col));
                } else {
                    let phase = ((now * 0.65) % 1.0) as f32;
                    let ring_r = 6.0 + phase * 18.0;
                    let ring_a = ((1.0 - phase) * 180.0).clamp(0.0, 255.0) as u8;
                    let ring_col = Color32::from_rgba_unmultiplied(
                        t::ACCENT.r(),
                        t::ACCENT.g(),
                        t::ACCENT.b(),
                        ring_a,
                    );
                    p.circle_stroke(dot_pos, ring_r, Stroke::new(1.5_f32, ring_col));
                }
            }
            let dot_r = if is_sel || resp.hovered() { 6.5 } else { 5.0 };
            if is_sel {
                p.circle_filled(dot_pos, dot_r + 3.0, t::ACCENT_SOFT);
                p.circle_stroke(dot_pos, dot_r + 3.0, Stroke::new(1.5_f32, t::ACCENT));
            }
            p.circle_filled(dot_pos, dot_r, t::OK);
            p.text(
                dot_pos + vec2(0.0, 16.0),
                Align2::CENTER_TOP,
                host.name,
                egui::FontId::proportional(11.0),
                if is_sel { t::PRIMARY } else { t::SECONDARY },
            );
        }
        space(ui, 12.0);
        let count_label = match hosts.len() {
            0 => "0 PC détecté".to_owned(),
            1 => "1 PC détecté".to_owned(),
            n => format!("{n} PC détectés"),
        };
        ui.horizontal(|ui| {
            ui.label(t::mono(count_label, 12.5, t::SECONDARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Saisir une adresse IP")
                                .size(12.5)
                                .color(t::ACCENT),
                        )
                        .frame(false),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    outcome.open_manual = true;
                }
            });
        });
    });
    outcome
}

/// Colonne droite du Split-Stage Découverte : liste des PC + carte Inspecteur CTA.
pub(crate) fn host_list_panel(
    ui: &mut egui::Ui,
    hosts: &[RadarHost<'_>],
    selected: Option<usize>,
    reduced: bool,
) -> HostListOutcome {
    let mut outcome = HostListOutcome {
        selected: None,
        request_idx: None,
    };
    section(ui, "PC disponibles");
    space(ui, 12.0);
    if hosts.is_empty() {
        panel_card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if !reduced {
                    ui.add(egui::Spinner::new().size(18.0).color(t::ACCENT));
                    ui.add_space(6.0);
                }
                section(ui, "Recherche en cours…");
            });
            space(ui, 6.0);
            text(
                ui,
                "Recherche des PC Kinseat sur le réseau local.",
                14.0,
                t::SECONDARY,
            );
            space(ui, 6.0);
            text(
                ui,
                "Le PC hôte doit être allumé, avec Kinseat Hôte démarré.",
                13.0,
                t::FAINT,
            );
        });
        return outcome;
    }
    let active_idx = selected.filter(|&i| i < hosts.len()).unwrap_or(0);
    for (idx, host) in hosts.iter().enumerate() {
        let is_sel = idx == active_idx;
        let (fill, stroke) = if is_sel {
            (t::SURFACE, Stroke::new(1.5_f32, t::ACCENT))
        } else {
            (t::PANEL, Stroke::new(1.0_f32, t::BORDER))
        };
        let inner = egui::Frame::new()
            .fill(fill)
            .stroke(stroke)
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(host.name)
                                .size(16.0)
                                .color(t::PRIMARY)
                                .strong(),
                        );
                        let meta = match host.latency_ms {
                            Some(ms) => format!("{}  ·  {} ms", host.address, ms),
                            None => host.address.to_owned(),
                        };
                        ui.label(t::mono(meta, 12.5, t::SECONDARY));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let dot = t::pulse(ui.ctx(), "Connecting", reduced, t::OK);
                        status_pill(ui, "En ligne", dot, t::OK_SOFT, t::OK);
                    });
                });
            });
        let resp = ui
            .interact(
                inner.response.rect,
                ui.id().with(("host_card", idx)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            outcome.selected = Some(idx);
        }
        space(ui, 10.0);
    }
    let sel_host = &hosts[active_idx];
    space(ui, 4.0);
    t::inspector_slide(ui, sel_host.address, reduced, |ui| {
        panel_card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(t::mono("PC SÉLECTIONNÉ", 11.0, t::FAINT));
            space(ui, 6.0);
            ui.label(
                RichText::new(sel_host.name)
                    .size(18.0)
                    .color(t::PRIMARY)
                    .strong(),
            );
            let meta = match sel_host.latency_ms {
                Some(ms) => format!("{}  ·  {} ms  ·  Réseau local", sel_host.address, ms),
                None => format!("{}  ·  Réseau local", sel_host.address),
            };
            ui.label(t::mono(meta, 12.5, t::SECONDARY));
            space(ui, 8.0);
            text(ui, "Accepte les demandes d'accès", 13.5, t::OK);
            space(ui, 16.0);
            let cta = format!("Demander l'accès à {} →", sel_host.name);
            if ui
                .add_sized(
                    [ui.available_width(), 44.0],
                    egui::Button::new(RichText::new(cta).size(14.5).color(t::ON_ACCENT).strong())
                        .fill(t::ACCENT)
                        .corner_radius(egui::CornerRadius::same(10)),
                )
                .clicked()
            {
                outcome.request_idx = Some(active_idx);
            }
        });
    });
    outcome
}

/// Stepper vertical 3 étapes pour l'écran Demande d'accès / Appairage.
pub(crate) fn pairing_stepper(ui: &mut egui::Ui, steps: &[StepItem<'_>; 3], reduced: bool) {
    for (idx, step) in steps.iter().enumerate() {
        let (fill, stroke) = match step.state {
            StepState::Active => (t::SURFACE, Stroke::new(1.0_f32, t::ACCENT_BORDER)),
            StepState::Error => (t::ERR_SOFT, Stroke::new(1.0_f32, t::ERR)),
            StepState::Done | StepState::Pending => (t::CANVAS, Stroke::new(1.0_f32, t::BORDER)),
        };
        egui::Frame::new()
            .fill(fill)
            .stroke(stroke)
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (badge_rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                    let c = badge_rect.center();
                    let p = ui.painter();
                    match step.state {
                        StepState::Done => {
                            p.circle_filled(c, 12.0, t::OK_SOFT);
                            p.circle_stroke(c, 12.0, Stroke::new(1.2_f32, t::OK));
                            p.line(
                                vec![
                                    c + vec2(-5.0, 0.5),
                                    c + vec2(-1.5, 4.0),
                                    c + vec2(5.0, -4.0),
                                ],
                                Stroke::new(1.8_f32, t::OK),
                            );
                        }
                        StepState::Active => {
                            let pulse_col = t::pulse(ui.ctx(), "Connecting", reduced, t::ACCENT);
                            p.circle_filled(c, 12.0, t::ACCENT_SOFT);
                            p.circle_stroke(c, 12.0, Stroke::new(1.2_f32, t::ACCENT_BORDER));
                            p.circle_filled(c, 4.5, pulse_col);
                        }
                        StepState::Pending => {
                            p.circle_filled(c, 12.0, t::SURFACE);
                            p.circle_stroke(c, 12.0, Stroke::new(1.0_f32, t::BORDER));
                            p.text(
                                c,
                                Align2::CENTER_CENTER,
                                format!("{}", idx + 1),
                                egui::FontId::monospace(12.0),
                                t::FAINT,
                            );
                        }
                        StepState::Error => {
                            p.circle_filled(c, 12.0, t::ERR_SOFT);
                            p.circle_stroke(c, 12.0, Stroke::new(1.2_f32, t::ERR));
                            p.text(
                                c,
                                Align2::CENTER_CENTER,
                                "!",
                                egui::FontId::proportional(14.0),
                                t::ERR,
                            );
                        }
                    }
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        let title_col = match step.state {
                            StepState::Active | StepState::Done => t::PRIMARY,
                            StepState::Pending => t::SECONDARY,
                            StepState::Error => t::ERR,
                        };
                        ui.label(
                            RichText::new(step.title)
                                .size(14.5)
                                .color(title_col)
                                .strong(),
                        );
                        let detail_col = match step.state {
                            StepState::Active => t::ACCENT,
                            StepState::Error => t::ERR,
                            _ => t::SECONDARY,
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(step.detail).size(13.0).color(detail_col),
                            )
                            .wrap(),
                        );
                    });
                });
            });
        if idx + 1 < steps.len() {
            let (conn_rect, _) = ui.allocate_exact_size(vec2(56.0, 12.0), Sense::hover());
            let line_x = conn_rect.left() + 28.0;
            let line_col = if step.state == StepState::Done {
                t::OK
            } else {
                t::BORDER
            };
            ui.painter().line_segment(
                [
                    pos2(line_x, conn_rect.top()),
                    pos2(line_x, conn_rect.bottom()),
                ],
                Stroke::new(2.0_f32, line_col),
            );
        }
    }
}
const SETTINGS_COMBO_HEIGHT: f32 = 35.0;

fn picker(ui: &mut egui::Ui, caption: &str, value: &mut String, options: &[&str]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = SETTINGS_COMBO_HEIGHT;
        ui.allocate_ui_with_layout(
            vec2(210.0, SETTINGS_COMBO_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(vec2(210.0, SETTINGS_COMBO_HEIGHT));
                ui.label(caption);
            },
        );
        ui.vertical(|ui| {
            egui::ComboBox::from_id_salt(caption)
                .selected_text(value.as_str())
                .width(250.0)
                .show_ui(ui, |ui| {
                    for option in options {
                        ui.selectable_value(value, (*option).to_owned(), *option);
                    }
                });
        });
    });
}
fn settings_grid(id: &str) -> egui::Grid {
    egui::Grid::new(id)
        .num_columns(2)
        .min_col_width(180.0)
        .min_row_height(SETTINGS_COMBO_HEIGHT)
        .spacing(vec2(16.0, 8.0))
}
fn picker_row(ui: &mut egui::Ui, caption: &str, value: &mut String, options: &[&str]) {
    ui.allocate_ui_with_layout(
        vec2(180.0, SETTINGS_COMBO_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(vec2(180.0, SETTINGS_COMBO_HEIGHT));
            ui.label(caption);
        },
    );
    ui.vertical(|ui| {
        egui::ComboBox::from_id_salt(caption)
            .selected_text(value.as_str())
            .width(238.0)
            .show_ui(ui, |ui| {
                for option in options {
                    ui.selectable_value(value, (*option).to_owned(), *option);
                }
            });
    });
    ui.end_row();
}
fn toggle(ui: &mut egui::Ui, caption: &str, value: &mut bool) {
    ui.checkbox(value, caption);
}
impl Client {
    fn new(
        screen: Screen,
        category: usize,
        screenshot: Option<PathBuf>,
        session: Session,
        demo: bool,
        ctx: &egui::Context,
    ) -> Self {
        // Démonstrations et captures : aucune recherche de version sur Internet.
        let offline = demo || screenshot.is_some();
        t::install(ctx);
        let (found_tx, found) = std::sync::mpsc::channel();
        if !demo {
            discovery::browse(found_tx);
        }
        let (events_tx, events_rx) = std::sync::mpsc::channel();
        let (panel_tx, panel_rx) = std::sync::mpsc::channel();
        let (settings, settings_warning) = Settings::load();
        let selected = if demo {
            None
        } else {
            settings.linked_place.clone()
        };
        let mut screen = if selected.is_some() {
            Screen::Home
        } else {
            screen
        };
        let after_lock = screen;
        if !demo {
            if settings.pseudo.is_empty() {
                screen = Screen::Profile;
            } else if profile::has_pin(&settings) {
                screen = Screen::Lock;
            }
        }
        let mut join = join::JoinUi::default();
        let mut form = profile::Form {
            pseudo: settings.pseudo.clone(),
            ..Default::default()
        };
        if demo {
            match screen {
                Screen::Profile => form.pseudo = "Yanis".into(),
                Screen::Waiting => {
                    join.phase = Some(join::Phase::Waiting);
                    join.host = Some(join::HostInfo {
                        name: "KINSEAT-HOST".into(),
                        address: "192.168.1.20".into(),
                        version: env!("CARGO_PKG_VERSION").into(),
                        wake: None,
                    });
                }
                _ => {}
            }
        }
        Self {
            demo,
            found,
            events_tx,
            events_rx,
            selected,
            addresses: Vec::new(),
            link: link::Watcher::default(),
            wake: wake::Wake::default(),
            power: power::Power::default(),
            unsaved_since: None,
            updates: updates::Panel::new(ctx, offline),
            engine_seen: None,
            manual_entry: false,
            manual_modal: t::AnimatedModal::new(),
            selected_host_addr: None,
            address: String::new(),
            join,
            form,
            after_lock,
            playing: false,
            launching: false,
            stop_tx: None,
            panel: stream_menu::Panel::default(),
            panel_tx,
            panel_rx,
            moonlight_pid: None,
            stream_started: None,
            latency_rx: None,
            latency_samples: std::collections::VecDeque::new(),
            probe_stop: None,
            #[cfg(windows)]
            hook: None,
            #[cfg(windows)]
            shortcut_rx: None,
            screen,
            return_to: Screen::Home,
            category,
            settings,
            device: Device::detect(ctx),
            discovered: screenshot.is_some(),
            screenshot,
            frames: 0,
            requested: false,
            started: Instant::now(),
            code: String::new(),
            error: false,
            member: 0,
            game: 0,
            attempts: 3,
            session,
            menu: false,
            connect_started: None,
            fullscreen: false,
            notice: settings_warning.filter(|_| !demo),
        }
    }
    fn navigate(&mut self, screen: Screen) {
        self.screen = screen;
        self.code.clear();
        self.error = false;
        self.notice = None;
    }
    fn digit(&mut self, d: char) {
        if self.attempts > 0 && d.is_ascii_digit() && self.code.len() < 6 {
            self.code.push(d);
            self.error = false;
        }
    }
    fn submit(&mut self) {
        match self.screen {
            Screen::Pair if self.code.len() == 6 => {
                if self.code == "482731" {
                    self.navigate(Screen::Members)
                } else {
                    self.code.clear();
                    self.error = true;
                }
            }
            Screen::Pin if (4..=6).contains(&self.code.len()) && self.attempts > 0 => {
                if self.code == "1234" {
                    self.navigate(Screen::Home)
                } else {
                    self.attempts -= 1;
                    self.code.clear();
                    self.error = true;
                }
            }
            Screen::Search if self.discovered => self.navigate(Screen::Pair),
            Screen::Members => self.navigate(Screen::Pin),
            Screen::Home if self.session != Session::Busy => {
                self.navigate(Screen::Stream);
                self.connect_started = Some(Instant::now());
            }
            Screen::Stream => self.menu = !self.menu,
            _ => {}
        }
    }
    fn keyboard(&mut self, ctx: &egui::Context) {
        if !self.demo {
            if self.manual_entry {
                return;
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                if self.screen == Screen::Settings {
                    self.screen = self.return_to;
                } else if self.screen == Screen::Waiting {
                    self.join.cancel();
                    self.screen = Screen::Search;
                }
            }
            if ctx.input(|i| i.key_pressed(Key::F11)) {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
            return;
        }
        if self.manual_entry {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            match event {
                egui::Event::Text(s)
                    if s.len() == 1 && matches!(self.screen, Screen::Pin | Screen::Pair) =>
                {
                    if let Some(c) = s.chars().next() {
                        self.digit(c);
                    }
                }
                egui::Event::Key {
                    key: Key::Backspace,
                    pressed: true,
                    ..
                } if matches!(self.screen, Screen::Pin | Screen::Pair) => {
                    self.code.pop();
                }
                egui::Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    ..
                } => self.submit(),
                egui::Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => {
                    if self.demo && self.screen == Screen::Stream && self.panel.open {
                        self.panel.close();
                    } else if self.menu {
                        self.menu = false
                    } else if self.screen == Screen::Settings {
                        self.screen = self.return_to
                    } else {
                        self.navigate(self.screen.previous())
                    }
                }
                egui::Event::Key {
                    key: Key::ArrowLeft,
                    pressed: true,
                    ..
                } if self.screen == Screen::Members => self.member = (self.member + 2) % 3,
                egui::Event::Key {
                    key: Key::ArrowRight,
                    pressed: true,
                    ..
                } if self.screen == Screen::Members => self.member = (self.member + 1) % 3,
                egui::Event::Key {
                    key: Key::ArrowLeft | Key::ArrowUp,
                    pressed: true,
                    ..
                } if self.screen == Screen::Home => self.game = self.game.saturating_sub(1),
                egui::Event::Key {
                    key: Key::ArrowRight | Key::ArrowDown,
                    pressed: true,
                    ..
                } if self.screen == Screen::Home => self.game = (self.game + 1).min(1),
                egui::Event::Key {
                    key: Key::F11,
                    pressed: true,
                    ..
                } => {
                    self.fullscreen = !self.fullscreen;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                }
                egui::Event::Key {
                    key: Key::K,
                    pressed: true,
                    modifiers,
                    ..
                } if self.screen == Screen::Stream
                    && modifiers.alt
                    && !modifiers.ctrl
                    && !modifiers.shift =>
                {
                    if self.stream_started.is_some() {
                        self.panel.toggle();
                    } else {
                        self.menu = !self.menu;
                    }
                }
                egui::Event::Key {
                    key: Key::M,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.ctrl
                    && modifiers.alt
                    && modifiers.shift
                    && self.screen == Screen::Stream =>
                {
                    self.menu = !self.menu
                }
                _ => {}
            }
        }
    }
    pub(crate) fn dock(&mut self, ctx: &egui::Context) {
        struct DockItem<'a> {
            icon: t::Icon,
            tooltip: &'a str,
            active: bool,
            enabled: bool,
        }
        fn dock_button(ui: &mut egui::Ui, item: DockItem<'_>) -> bool {
            let sense = if item.enabled {
                Sense::click()
            } else {
                Sense::hover()
            };
            let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 40.0), sense);
            if item.enabled {
                resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            let resp = resp.on_hover_text(item.tooltip);
            let p = ui.painter();
            let radius = egui::CornerRadius::same(12);
            if item.active {
                p.rect_filled(rect, radius, t::ACCENT_SOFT);
                p.rect_stroke(
                    rect,
                    radius,
                    Stroke::new(1.0_f32, t::ACCENT_BORDER),
                    StrokeKind::Inside,
                );
            } else if item.enabled && resp.hovered() {
                p.rect_filled(rect, radius, t::SURFACE);
            }
            let icon_rect = egui::Rect::from_center_size(rect.center(), vec2(20.0, 20.0));
            let icon_color = if item.active {
                t::ACCENT
            } else if !item.enabled {
                Color32::from_rgba_unmultiplied(t::FAINT.r(), t::FAINT.g(), t::FAINT.b(), 85)
            } else if resp.hovered() {
                t::SECONDARY
            } else {
                t::FAINT
            };
            t::icon(p, icon_rect, item.icon, icon_color);
            ui.add_space(6.0);
            item.enabled && resp.clicked()
        }

        let locked = !self.demo && matches!(self.screen, Screen::Profile | Screen::Lock);
        let ref_screen = if self.screen == Screen::Settings {
            self.return_to
        } else {
            self.screen
        };

        let (search_active, search_enabled, search_tip) = if !self.demo && locked {
            (
                false,
                false,
                "Découverte — terminez d'abord l'ouverture du profil",
            )
        } else if !self.demo && (self.playing || self.launching) {
            (
                false,
                false,
                "Découverte — arrêtez d'abord le flux en cours",
            )
        } else {
            (
                self.screen == Screen::Search,
                true,
                "Découverte réseau local",
            )
        };

        let (pair_active, pair_enabled, pair_tip) = if self.demo {
            let active = matches!(self.screen, Screen::Pair | Screen::Waiting);
            let ok = self.discovered
                || matches!(
                    ref_screen,
                    Screen::Pair
                        | Screen::Waiting
                        | Screen::Members
                        | Screen::Pin
                        | Screen::Home
                        | Screen::Stream
                );
            (
                active,
                ok,
                if ok {
                    "Appairage"
                } else {
                    "Appairage — en attente d'un PC détecté"
                },
            )
        } else {
            let active = self.screen == Screen::Waiting;
            let ok = !locked && self.join.host.is_some() && self.join.phase.is_some();
            (
                active,
                ok,
                if ok {
                    "Appairage en cours"
                } else {
                    "Appairage — sélectionnez d'abord un PC"
                },
            )
        };

        let (profile_active, profile_enabled, profile_tip) = if self.demo {
            let active = matches!(
                self.screen,
                Screen::Members | Screen::Pin | Screen::Profile | Screen::Lock
            );
            let ok = matches!(
                ref_screen,
                Screen::Members | Screen::Pin | Screen::Home | Screen::Stream
            );
            (
                active,
                ok,
                if ok {
                    "Profil joueur"
                } else {
                    "Profil joueur — liez d'abord cet appareil"
                },
            )
        } else {
            let active = matches!(self.screen, Screen::Profile | Screen::Lock);
            (
                active,
                false,
                if active {
                    "Profil joueur"
                } else {
                    "Profil joueur — géré dans Paramètres"
                },
            )
        };

        let (games_active, games_enabled, games_tip) = if self.demo {
            let active = self.screen == Screen::Home;
            let ok = matches!(ref_screen, Screen::Home | Screen::Stream);
            (
                active,
                ok,
                if ok {
                    "Mes jeux"
                } else {
                    "Mes jeux — ouvrez d'abord un profil joueur"
                },
            )
        } else {
            let active = self.screen == Screen::Home;
            let ok = !locked && self.selected.is_some();
            (
                active,
                ok,
                if ok {
                    "Mes jeux"
                } else {
                    "Mes jeux — associez d'abord un PC"
                },
            )
        };

        let (stream_active, stream_enabled, stream_tip) = if self.demo {
            let active = self.screen == Screen::Stream;
            let ok = ref_screen == Screen::Stream
                || (ref_screen == Screen::Home && self.session != Session::Busy);
            (
                active,
                ok,
                if ok {
                    "Flux"
                } else {
                    "Flux — ouvrez Mes jeux pour lancer une session"
                },
            )
        } else {
            let active = self.playing || self.launching;
            (
                active,
                false,
                if active {
                    "Flux en cours"
                } else {
                    "Flux — lancez un jeu depuis Mes jeux"
                },
            )
        };

        egui::SidePanel::left("client_dock")
            .exact_width(64.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(t::PANEL).inner_margin(0))
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        pos2(panel_rect.right() - 0.5, panel_rect.top()),
                        pos2(panel_rect.right() - 0.5, panel_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, t::BORDER),
                );
                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                    ui.add_space(16.0);
                    let (emblem_rect, emblem_resp) =
                        ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    t::emblem(ui.painter(), emblem_rect);
                    emblem_resp.on_hover_text("Kinseat Client");
                    ui.add_space(22.0);

                    if dock_button(
                        ui,
                        DockItem {
                            icon: t::Icon::Radar,
                            tooltip: search_tip,
                            active: search_active,
                            enabled: search_enabled,
                        },
                    ) {
                        if self.demo {
                            self.navigate(Screen::Search);
                        } else {
                            if self.screen == Screen::Waiting {
                                self.join.cancel();
                            }
                            self.screen = Screen::Search;
                        }
                    }
                    if dock_button(
                        ui,
                        DockItem {
                            icon: t::Icon::Pair,
                            tooltip: pair_tip,
                            active: pair_active,
                            enabled: pair_enabled,
                        },
                    ) {
                        if self.demo {
                            if self.screen != Screen::Waiting {
                                self.navigate(Screen::Pair);
                            }
                        } else {
                            self.screen = Screen::Waiting;
                        }
                    }
                    if dock_button(
                        ui,
                        DockItem {
                            icon: t::Icon::Profile,
                            tooltip: profile_tip,
                            active: profile_active,
                            enabled: profile_enabled,
                        },
                    ) && self.demo
                    {
                        self.navigate(Screen::Members);
                    }
                    if dock_button(
                        ui,
                        DockItem {
                            icon: t::Icon::Library,
                            tooltip: games_tip,
                            active: games_active,
                            enabled: games_enabled,
                        },
                    ) {
                        if self.demo {
                            self.navigate(Screen::Home);
                        } else {
                            self.screen = Screen::Home;
                        }
                    }
                    if dock_button(
                        ui,
                        DockItem {
                            icon: t::Icon::Stream,
                            tooltip: stream_tip,
                            active: stream_active,
                            enabled: stream_enabled,
                        },
                    ) && self.demo
                        && self.screen != Screen::Stream
                    {
                        self.navigate(Screen::Stream);
                        self.connect_started = Some(Instant::now());
                    }

                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        ui.add_space(14.0);
                        let dot_color = t::OK;
                        let (dot_rect, dot_resp) =
                            ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                        let halo = Color32::from_rgba_unmultiplied(
                            dot_color.r(),
                            dot_color.g(),
                            dot_color.b(),
                            46,
                        );
                        let p = ui.painter();
                        p.circle_filled(dot_rect.center(), 8.5, halo);
                        p.circle_filled(dot_rect.center(), 4.0, dot_color);
                        dot_resp.on_hover_text(format!(
                            "Réseau local actif\nKinseat Client v{}",
                            env!("CARGO_PKG_VERSION")
                        ));
                        ui.add_space(6.0);

                        let settings_open = self.screen == Screen::Settings;
                        if dock_button(
                            ui,
                            DockItem {
                                icon: t::Icon::Settings,
                                tooltip: if settings_open {
                                    "Fermer les paramètres (Échap)"
                                } else if locked {
                                    "Paramètres — ouvrez d'abord votre profil"
                                } else {
                                    "Paramètres"
                                },
                                active: settings_open,
                                enabled: !locked,
                            },
                        ) {
                            if settings_open {
                                self.screen = self.return_to;
                            } else {
                                self.return_to = self.screen;
                                self.screen = Screen::Settings;
                            }
                        }
                    });
                });
            });
    }

    pub(crate) fn top_bar(&mut self, ctx: &egui::Context) {
        let mut open_settings = false;
        egui::TopBottomPanel::top("topbar")
            .exact_height(44.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(t::TITLEBAR).inner_margin(0))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        pos2(rect.left(), rect.bottom() - 0.5),
                        pos2(rect.right(), rect.bottom() - 0.5),
                    ],
                    Stroke::new(1.0_f32, t::BORDER),
                );
                ui.horizontal_centered(|ui| {
                    ui.add_space(20.0);
                    ui.label(
                        RichText::new("Kinseat")
                            .size(16.0)
                            .color(t::PRIMARY)
                            .strong(),
                    );
                    ui.add_space(6.0);
                    pill_badge(ui, "Client", t::ACCENT_SOFT, t::ACCENT);
                    if self.demo {
                        ui.add_space(4.0);
                        pill_badge(ui, "Démonstration", t::SURFACE, t::FAINT);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(20.0);
                        ui.label(t::mono("F11 : plein écran", 11.5, t::FAINT));
                        ui.add_space(12.0);
                        if self.updates.badge(ui) {
                            open_settings = true;
                        }
                    });
                });
            });
        if open_settings && matches!(self.screen, Screen::Home | Screen::Search) {
            self.return_to = self.screen;
            self.screen = Screen::Settings;
        }
    }

    pub(crate) fn show_manual_modal(&mut self, ctx: &egui::Context) {
        if !self.manual_entry {
            return;
        }
        let mut submit = false;
        let action_state = self.manual_modal.show(
            ctx,
            egui::Id::new("manual_ip_modal"),
            420.0,
            self.settings.reduced_motion,
            |ui, close| {
                ui.label(t::mono("CONNEXION MANUELLE", 11.0, t::ACCENT));
                space(ui, 6.0);
                section(ui, "Saisir une adresse IP");
                space(ui, 4.0);
                text(
                    ui,
                    "Indiquez l'adresse IP ou le nom du PC hôte sur le réseau local (ex. 192.168.1.20).",
                    13.5,
                    t::SECONDARY,
                );
                space(ui, 14.0);
                let edit = ui.add_sized(
                    [ui.available_width(), 38.0],
                    egui::TextEdit::singleline(&mut self.address)
                        .font(egui::TextStyle::Monospace)
                        .hint_text("192.168.1.20"),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                space(ui, 16.0);
                ui.horizontal(|ui| {
                    let label = if self.join.manual_pending {
                        "Recherche…"
                    } else {
                        "Rechercher ce PC"
                    };
                    if (action(ui, label, true) || enter) && !self.join.manual_pending {
                        submit = true;
                    }
                    if action(ui, "Annuler", false) {
                        *close = true;
                    }
                });
            },
        );
        if submit {
            if self.demo {
                self.notice = Some("Saisie indisponible en démonstration".into());
                self.manual_modal.request_close();
            } else {
                match discovery::parse_address(&self.address) {
                    Ok(p) => {
                        self.join.probe_manual(p.address);
                        self.manual_modal.request_close();
                    }
                    Err(e) => self.notice = Some(e.into()),
                }
            }
        }
        if action_state == t::ModalAction::Closed {
            self.manual_entry = false;
        }
    }

    fn persist(&mut self) {
        self.unsaved_since = None;
        if let Err(e) = self.settings.save() {
            self.notice = Some(format!("Paramètres non enregistrés : {e}"));
        }
    }
    fn pad(&mut self, ui: &mut egui::Ui) {
        for row in [
            ["1", "2", "3"],
            ["4", "5", "6"],
            ["7", "8", "9"],
            ["Effacer", "0", "OK"],
        ] {
            ui.horizontal(|ui| {
                for d in row {
                    if ui
                        .add_sized(
                            [76.0, 34.0],
                            egui::Button::new(RichText::new(d).size(15.0).color(if d == "OK" {
                                t::ON_ACCENT
                            } else {
                                t::PRIMARY
                            }))
                            .fill(if d == "OK" {
                                t::ACCENT
                            } else {
                                t::HOVER
                            }),
                        )
                        .clicked()
                    {
                        match d {
                            "Effacer" => {
                                self.code.pop();
                            }
                            "OK" => self.submit(),
                            _ => self.digit(d.chars().next().unwrap()),
                        }
                    }
                }
            });
        }
    }
    fn search(&mut self, ui: &mut egui::Ui) {
        let hosts: Vec<RadarHost<'_>> = if self.discovered {
            vec![RadarHost {
                name: "PC du salon",
                address: "192.168.1.20",
                latency_ms: Some(2),
            }]
        } else {
            Vec::new()
        };
        let selected = (!hosts.is_empty()).then_some(0);
        let stacked = ui.ctx().screen_rect().width() < 900.0 || ui.available_width() < 720.0;
        let reduced = self.settings.reduced_motion;
        let mut open_manual = false;
        let mut request = false;
        if stacked {
            let radar_out = radar_panel(ui, &hosts, selected, reduced);
            if radar_out.open_manual {
                open_manual = true;
            }
            space(ui, 16.0);
            let list_out = host_list_panel(ui, &hosts, selected, reduced);
            if list_out.request_idx.is_some() {
                request = true;
            }
        } else {
            let gap = 20.0;
            let col = ((ui.available_width() - gap) * 0.5).max(300.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.vertical(|ui| {
                    ui.set_width(col);
                    let radar_out = radar_panel(ui, &hosts, selected, reduced);
                    if radar_out.open_manual {
                        open_manual = true;
                    }
                });
                ui.add_space(gap);
                ui.vertical(|ui| {
                    ui.set_width(col);
                    let list_out = host_list_panel(ui, &hosts, selected, reduced);
                    if list_out.request_idx.is_some() {
                        request = true;
                    }
                });
            });
        }
        if open_manual {
            self.manual_entry = true;
            self.manual_modal.reset();
        }
        if request {
            self.submit();
        }
    }
    fn pair(&mut self, ui: &mut egui::Ui) {
        let card_w = ui.available_width().min(1000.0);
        let margin = ((ui.available_width() - card_w) * 0.5).max(0.0);
        let reduced = self.settings.reduced_motion;
        let mut cancel = false;
        ui.horizontal_top(|ui| {
            ui.add_space(margin);
            ui.vertical(|ui| {
                ui.set_width(card_w);
                panel_card(ui, |ui| {
                    ui.set_min_width(card_w - 42.0);
                    ui.label(t::mono("02 / DEMANDE D'ACCÈS", 11.5, t::ACCENT));
                    space(ui, 8.0);
                    title(ui, "Lier cet appareil");
                    ui.label(t::mono("PC du salon  ·  192.168.1.20", 12.5, t::SECONDARY));
                    space(ui, 14.0);
                    let steps = [
                        StepItem {
                            title: "Connexion au PC",
                            detail: "Canal chiffré établi",
                            state: StepState::Done,
                        },
                        StepItem {
                            title: "Validation sur le PC hôte",
                            detail: "Saisissez le code à 6 chiffres affiché sur le PC hôte",
                            state: StepState::Active,
                        },
                        StepItem {
                            title: "Appairage sécurisé",
                            detail: "Certificat unique",
                            state: StepState::Pending,
                        },
                    ];
                    ui.columns(2, |cols| {
                        pairing_stepper(&mut cols[0], &steps, reduced);
                        space(&mut cols[0], 12.0);
                        if action(&mut cols[0], "← Annuler (Échap)", false) {
                            cancel = true;
                        }
                        self.pair_code_card(&mut cols[1]);
                    });
                });
            });
        });
        if cancel {
            self.navigate(self.screen.previous());
        }
    }
    fn pair_code_card(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(t::SURFACE)
            .stroke(Stroke::new(1.0_f32, t::BORDER))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    section(ui, "Code de liaison");
                    space(ui, 8.0);
                    dots(ui, &self.code, 6, self.error);
                    space(ui, 6.0);
                    text(
                        ui,
                        if self.error {
                            "Code incorrect. Vérifiez le PC."
                        } else {
                            "6 chiffres affichés sur le PC du salon"
                        },
                        13.0,
                        if self.error { t::ERR } else { t::SECONDARY },
                    );
                    space(ui, 10.0);
                    self.pad(ui);
                    space(ui, 4.0);
                    ui.label(t::mono("Démo : 482731", 12.0, t::FAINT));
                });
            });
    }
    fn members(&mut self, ui: &mut egui::Ui) {
        self.demo_profiles(ui, false);
    }
    fn pin(&mut self, ui: &mut egui::Ui) {
        self.demo_profiles(ui, true);
    }
    fn demo_profiles(&mut self, ui: &mut egui::Ui, pin: bool) {
        let reduced = self.settings.reduced_motion;
        let mut chosen = None;
        let member = self.member;
        let code = self.code.clone();
        let error = self.error;
        let attempts = self.attempts;
        let mut key_pressed = None;
        let mut open = false;
        let mut back = false;
        split_stage(
            ui,
            0.5,
            |ui| {
                text(ui, "03 / PROFIL JOUEUR", 12.0, t::ACCENT);
                title(ui, "Qui joue ?");
                text(ui, "Choisissez votre place.", 14.0, t::SECONDARY);
                space(ui, 16.0);
                for (i, name) in MEMBERS.iter().enumerate() {
                    if profile_row(ui, name, "Résolution — · dernier jeu —", member == i, true)
                    {
                        chosen = Some(i);
                    }
                    space(ui, 8.0);
                }
            },
            |ui| {
                t::inspector_slide(ui, member, reduced, |ui| {
                    section(ui, &format!("Connexion · {}", MEMBERS[member]));
                    space(ui, 16.0);
                    if pin {
                        text(ui, "Saisissez votre code PIN", 14.0, t::SECONDARY);
                        pin_boxes(ui, &code, code.len().clamp(4, 6), error);
                        if error {
                            text(ui, "Code incorrect. Réessayez.", 13.0, t::ERR);
                        }
                        key_pressed = numeric_pad(ui);
                        text(
                            ui,
                            format!("{attempts} essais restants · Démo : 1234"),
                            12.0,
                            t::FAINT,
                        );
                        back = ui.link("Changer de joueur").clicked();
                    } else {
                        let color = t::pulse(ui.ctx(), "Connecting", reduced, t::OK);
                        text(ui, "● Session prête", 18.0, color);
                        text(
                            ui,
                            "Sauvegardes et manettes isolées pour chaque joueur.",
                            14.0,
                            t::SECONDARY,
                        );
                        space(ui, 24.0);
                        open = wide_button(
                            ui,
                            &format!("Ouvrir l'espace de {} →", MEMBERS[member]),
                            true,
                        );
                    }
                });
            },
        );
        if let Some(i) = chosen {
            self.member = i;
            self.attempts = 3;
            self.navigate(Screen::Pin);
        } else if back {
            self.navigate(Screen::Members);
        } else if open {
            self.submit();
        } else if let Some(key) = key_pressed {
            match key {
                "←" => {
                    self.code.pop();
                }
                "OK" => self.submit(),
                _ => self.digit(key.chars().next().unwrap_or_default()),
            }
        }
    }
    fn home(&mut self, ui: &mut egui::Ui) {
        const GAMES: [&str; 2] = ["Rocket League", "Minecraft"];
        let selected = self.game;
        let name = GAMES[selected];
        let reduced = self.settings.reduced_motion;
        let quality = self.settings.quality_label();
        let suggestion = recommended_quality(self.device.screen, &self.settings.codec);
        let mut chosen = None;
        let mut launch = false;
        let mut settings = false;
        split_stage(
            ui,
            0.58,
            |ui| {
                text(ui, "04 / BIBLIOTHÈQUE JOUEUR", 12.0, t::ACCENT);
                section(
                    ui,
                    &format!("ESPACE DE {}", MEMBERS[self.member].to_uppercase()),
                );
                text(ui, "Jeux de démonstration", 13.0, t::FAINT);
                space(ui, 16.0);
                ui.columns(2, |columns| {
                    for (i, game) in GAMES.iter().enumerate() {
                        if game_tile(&mut columns[i], game, None, selected == i, reduced) {
                            chosen = Some(i);
                        }
                    }
                });
            },
            |ui| {
                t::inspector_slide(ui, selected, reduced, |ui| {
                    section(ui, "Inspecteur de lancement");
                    space(ui, 12.0);
                    ui.label(t::title(name, 23.0));
                    ui.separator();
                    inspector_value(ui, "Sauvegardes", "—");
                    inspector_value(ui, "Contrôleur", "—");
                    inspector_value(ui, "Qualité flux", &quality);
                    text(ui, &suggestion, 12.0, t::OK);
                    space(ui, 20.0);
                    if self.session == Session::Busy {
                        text(ui, "PC occupé · aucune place libre", 14.0, t::ERR);
                    } else {
                        launch = wide_button(ui, &format!("Lancer {name}"), true);
                    }
                    settings = wide_button(ui, "Régler qualité & audio", false);
                });
            },
        );
        if let Some(i) = chosen {
            self.game = i;
        }
        if launch {
            self.submit();
        }
        if settings {
            self.return_to = Screen::Home;
            self.navigate(Screen::Settings);
        }
    }
    fn stream(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.set_min_size(vec2(
                ui.available_width() - 48.0,
                (ui.available_height() - 62.0).max(420.0),
            ));
            ui.horizontal(|ui| {
                text(ui, "PC DU SALON  /  SESSION SIMULÉE", 12.0, t::SECONDARY);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if action(ui, "Menu", false) {
                        self.menu = !self.menu;
                    }
                });
            });
            space(ui, 100.0);
            ui.vertical_centered(|ui| {
                title(ui, "Votre jeu apparaîtra ici");
                text(
                    ui,
                    "Flux vidéo simulé · aucun streaming actif",
                    15.0,
                    t::SECONDARY,
                );
            });
            if self.menu {
                space(ui, 32.0);
                ui.vertical_centered(|ui| {
                    for label in ["Reprendre", "Qualité réseau", "Mettre en pause", "Quitter"] {
                        if action(ui, label, false) {
                            match label {
                                "Reprendre" => self.menu = false,
                                "Qualité réseau" => {
                                    self.notice =
                                        Some("Qualité non mesurée en démonstration".into())
                                }
                                "Mettre en pause" => {
                                    self.session = Session::Paused;
                                    self.navigate(Screen::Home);
                                }
                                _ => {
                                    self.session = Session::Available;
                                    self.navigate(Screen::Home);
                                }
                            }
                        }
                    }
                });
            }
        });
    }
    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        text(ui, "PARAMÈTRES  /  CLIENT", 12.0, t::ACCENT);
        space(ui, 10.0);
        title(ui, "Paramètres");
        space(ui, 14.0);
        let mut modified = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(204.0);
                for (i, name) in CATEGORIES.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(194.0, 36.0), Sense::click());
                    let selected = i == self.category;
                    let p = ui.painter();
                    if selected || resp.hovered() {
                        p.rect_filled(r, 6, t::HOVER);
                    }
                    if selected {
                        p.rect_filled(
                            egui::Rect::from_min_size(
                                r.left_top() + vec2(0.0, 9.0),
                                vec2(3.0, 18.0),
                            ),
                            2,
                            t::ACCENT,
                        );
                    }
                    p.text(
                        r.left_center() + vec2(16.0, 0.0),
                        Align2::LEFT_CENTER,
                        *name,
                        egui::FontId::proportional(14.0),
                        if selected { t::PRIMARY } else { t::SECONDARY },
                    );
                    if resp.clicked() {
                        self.category = i;
                    }
                    ui.add_space(2.0);
                }
            });
            ui.add_space(16.0);
            let scroll_h = (ui.ctx().screen_rect().bottom() - ui.cursor().top() - 24.0).max(300.0);
            egui::ScrollArea::vertical()
                .id_salt("settings")
                .max_height(scroll_h)
                .min_scrolled_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    card(ui, |ui| {
                        // Garde une marge à droite : la carte occupe la place restante, 650 px au plus.
                        ui.set_width((ui.available_width() - 48.0).clamp(0.0, 650.0));
                        ui.set_min_height((scroll_h - 52.0).max(0.0));
                        section(ui, CATEGORIES[self.category]);
                        space(ui, 15.0);
                        let before = self.settings.clone();
                        match self.category {
                            0 => {
                                let native = format!(
                                    "Automatique · {} × {} (écran natif)",
                                    self.device.screen.width, self.device.screen.height
                                );
                                text(ui, native, 14.0, t::SECONDARY);
                                space(ui, 6.0);
                                let opts = same_ratio_options(self.device.screen);
                                let mut choices =
                                    vec!["Automatique".to_owned(), "Personnalisée".to_owned()];
                                choices.extend(opts.iter().map(|(w, h)| format!("{w} × {h}")));
                                let choice_refs: Vec<&str> =
                                    choices.iter().map(String::as_str).collect();
                                settings_grid("settings-video-grid").show(ui, |ui| {
                                    picker_row(
                                        ui,
                                        "Résolution",
                                        &mut self.settings.resolution,
                                        &choice_refs,
                                    );
                                    if self.settings.resolution == "Personnalisée" {
                                        ui.label("");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(&mut self.settings.custom_width)
                                                    .range(640..=7680),
                                            );
                                            ui.add(
                                                egui::DragValue::new(&mut self.settings.custom_height)
                                                    .range(360..=4320),
                                            );
                                        });
                                        ui.end_row();
                                    }
                                    picker_row(
                                        ui,
                                        "Images/s",
                                        &mut self.settings.fps,
                                        &[
                                            "Automatique",
                                            "30",
                                            "60",
                                            "90",
                                            "120",
                                            "144",
                                            "Fréquence écran",
                                        ],
                                    );
                                    picker_row(
                                        ui,
                                        "Codec",
                                        &mut self.settings.codec,
                                        &["Automatique", "H.264", "HEVC", "AV1"],
                                    );
                                    picker_row(
                                        ui,
                                        "Décodeur",
                                        &mut self.settings.decoder,
                                        &["Automatique", "Matériel", "Logiciel"],
                                    );
                                });
                                space(ui, 6.0);
                                toggle(
                                    ui,
                                    "Débit automatique",
                                    &mut self.settings.automatic_bitrate,
                                );
                                if !self.settings.automatic_bitrate {
                                    ui.add(
                                        egui::Slider::new(&mut self.settings.bitrate, 1..=150)
                                            .text("Débit Mb/s"),
                                    );
                                }
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(recommended_quality(
                                            self.device.screen,
                                            &self.settings.codec,
                                        ))
                                        .size(12.0)
                                        .color(t::OK),
                                    )
                                    .wrap(),
                                );
                                space(ui, 6.0);
                                for (name, value) in [
                                    ("HDR", &mut self.settings.hdr),
                                    ("YUV 4:4:4", &mut self.settings.yuv444),
                                    ("V-Sync", &mut self.settings.vsync),
                                    ("Régulation des images", &mut self.settings.frame_pacing),
                                ] {
                                    toggle(ui, name, value);
                                }
                            }
                            1 => {
                                settings_grid("settings-display-grid").show(ui, |ui| {
                                    picker_row(
                                        ui,
                                        "Mode",
                                        &mut self.settings.display_mode,
                                        &["Plein écran", "Fenêtré sans bordure", "Fenêtré"],
                                    );
                                });
                                space(ui, 6.0);
                                toggle(
                                    ui,
                                    "Garder l’écran allumé pendant le jeu",
                                    &mut self.settings.keep_awake,
                                );
                                toggle(
                                    ui,
                                    "Réduire les animations",
                                    &mut self.settings.reduced_motion,
                                );
                            }
                            2 => {
                                settings_grid("settings-audio-grid").show(ui, |ui| {
                                    picker_row(
                                        ui,
                                        "Canaux",
                                        &mut self.settings.audio,
                                        &["Stéréo", "5.1", "7.1"],
                                    );
                                });
                                space(ui, 6.0);
                                toggle(
                                    ui,
                                    "Lire aussi le son sur le PC hôte",
                                    &mut self.settings.play_on_host,
                                );
                                text(
                                    ui,
                                    "Désactivé : le son n’est entendu que sur cet appareil.",
                                    13.0,
                                    t::SECONDARY,
                                );
                            }
                            3 => {
                                settings_grid("settings-input-grid").show(ui, |ui| {
                                    picker_row(
                                        ui,
                                        "Immersion clavier",
                                        &mut self.settings.keyboard_capture,
                                        &["Toujours", "En plein écran seulement", "Jamais"],
                                    );
                                });
                                space(ui, 6.0);
                                for (name, value) in [
                                    (
                                        "Optimiser la souris pour le bureau à distance",
                                        &mut self.settings.remote_mouse,
                                    ),
                                    (
                                        "Inverser les boutons de souris",
                                        &mut self.settings.invert_mouse,
                                    ),
                                    ("Inverser le défilement", &mut self.settings.invert_scroll),
                                    (
                                        "Manette : inverser A/B et X/Y",
                                        &mut self.settings.swap_gamepad,
                                    ),
                                    ("Plusieurs manettes", &mut self.settings.multiple_gamepads),
                                    (
                                        "Entrées manette en arrière-plan",
                                        &mut self.settings.background_gamepad,
                                    ),
                                ] {
                                    toggle(ui, name, value);
                                }
                            }
                            4 => {
                                text(
                                    ui,
                                    "Raccourcis disponibles pendant le jeu (fixés par le moteur de streaming) :",
                                    14.0,
                                    t::SECONDARY,
                                );
                                space(ui, 6.0);
                                egui::Grid::new("settings-shortcuts-grid")
                                    .num_columns(2)
                                    .min_col_width(210.0)
                                    .min_row_height(28.0)
                                    .spacing(vec2(16.0, 6.0))
                                    .show(ui, |ui| {
                                        for (keys, name) in STREAM_SHORTCUTS {
                                            ui.label(
                                                egui::RichText::new(keys)
                                                    .size(14.0)
                                                    .color(t::PRIMARY),
                                            );
                                            ui.label(
                                                egui::RichText::new(name)
                                                    .size(14.0)
                                                    .color(t::SECONDARY),
                                            );
                                            ui.end_row();
                                        }
                                    });
                                space(ui, 6.0);
                                text(
                                    ui,
                                    "Manette : maintenir Start pour basculer en mode souris ; Select + L1 + R1 + Start pour quitter.",
                                    13.0,
                                    t::SECONDARY,
                                );
                            }
                            5 => {
                                toggle(
                                    ui,
                                    "OSD statistiques (IPS, latence, débit, pertes)",
                                    &mut self.settings.osd,
                                );
                                toggle(
                                    ui,
                                    "Optimiser les réglages du jeu pour le streaming",
                                    &mut self.settings.game_optimization,
                                );
                                toggle(
                                    ui,
                                    "Fermer le programme en quittant le jeu",
                                    &mut self.settings.quit_after,
                                );
                                text(
                                    ui,
                                    "Sinon, le programme reste ouvert sur la place et vous le retrouvez à la prochaine connexion.",
                                    13.0,
                                    t::SECONDARY,
                                );
                            }
                            6 => {
                                text(ui, self.device.screen_label(), 15.0, t::PRIMARY);
                                space(ui, 10.0);
                                let value_width = (ui.available_width() - 196.0).max(1.0);
                                settings_grid("settings-device-grid").show(ui, |ui| {
                                    for (k, v) in [
                                        ("Processeur", self.device.cpu.as_str()),
                                        ("Mémoire", self.device.ram.as_str()),
                                        ("Carte graphique", self.device.gpu.as_str()),
                                        ("Décodeurs matériels", "Bientôt détecté"),
                                        ("Réseau", self.device.network.as_str()),
                                    ] {
                                        ui.label(k);
                                        ui.add_sized(
                                            [value_width, 28.0],
                                            egui::Label::new(
                                                RichText::new(v).size(14.0).color(t::SECONDARY),
                                            )
                                            .wrap(),
                                        );
                                        ui.end_row();
                                    }
                                });
                                space(ui, 16.0);
                                ui.horizontal(|ui| {
                                    if action(ui, "Re-détecter", false) {
                                        self.device = Device::detect(ui.ctx());
                                    }
                                    if action(ui, "Tester ma connexion", false) {
                                        self.notice = Some(
                                            "Test simulé : aucune mesure réelle disponible".into(),
                                        );
                                    }
                                });
                            }
                            _ => {
                                text(
                                    ui,
                                    "PC lié : PC du salon (démonstration)",
                                    15.0,
                                    t::SECONDARY,
                                );
                                if action(ui, "Délier cet appareil", false) {
                                    self.navigate(Screen::Search);
                                }
                                space(ui, 18.0);
                                text(
                                    ui,
                                    format!(
                                        "Kinseat Client v{} · Licence GPLv3",
                                        env!("CARGO_PKG_VERSION")
                                    ),
                                    14.0,
                                    t::SECONDARY,
                                );
                            }
                        }
                        modified = self.settings != before;
                    });
                });
        });
        if modified {
            self.persist();
        }
    }
    fn capture(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.screenshot else { return };
        for event in ctx.input(|i| i.events.clone()) {
            if let egui::Event::Screenshot { image, .. } = event {
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                if let Err(e) = image::save_buffer(
                    path,
                    &bytes,
                    image.size[0] as u32,
                    image.size[1] as u32,
                    image::ColorType::Rgba8,
                ) {
                    eprintln!("Capture impossible : {e}");
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        self.frames = self.frames.saturating_add(1);
        // Laisse finir les animations d'entrée (≤ 220 ms) avant de capturer.
        if self.frames >= 3 && !self.requested {
            if ctx.input(|i| i.time) >= 1.0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                self.requested = true;
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }
    }
}
impl eframe::App for Client {
    fn on_exit(&mut self) {
        if self.unsaved_since.is_some() {
            self.persist();
        }
    }
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.keyboard(ctx);
        if !self.demo {
            if self.frames < 2 {
                self.device = Device::detect(ctx);
            }
            self.real_update(ctx);
            self.update_panel(ctx);
            self.capture(ctx);
            return;
        }
        if self.frames < 2 {
            self.device = Device::detect(ctx);
        }
        if self.screen == Screen::Search && !self.discovered {
            if self.started.elapsed() > Duration::from_secs(2) {
                self.discovered = true;
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        self.dock(ctx);
        self.top_bar(ctx);
        let screen = self.screen;
        let reduced = self.settings.reduced_motion;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(t::CANVAS))
            .show(ctx, |ui| {
                let scroll = !matches!(self.screen, Screen::Stream | Screen::Settings);
                egui::ScrollArea::vertical()
                    .id_salt("page")
                    .auto_shrink([false, false])
                    .scroll_source(if scroll {
                        egui::scroll_area::ScrollSource::ALL
                    } else {
                        egui::scroll_area::ScrollSource::NONE
                    })
                    .show(ui, |ui| {
                        let width = (ui.available_width() - 64.0).clamp(560.0, 1120.0);
                        let margin = (ui.available_width() - width).max(0.0) / 2.0;
                        ui.add_space(24.0);
                        ui.horizontal(|ui| {
                            ui.add_space(margin);
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                t::page_transition(ui, screen, reduced, |ui| {
                                    match self.screen {
                                        Screen::Search => self.search(ui),
                                        Screen::Pair => self.pair(ui),
                                        Screen::Members => self.members(ui),
                                        Screen::Pin => self.pin(ui),
                                        Screen::Home => self.home(ui),
                                        Screen::Stream => self.stream(ui),
                                        Screen::Settings => self.settings_ui(ui),
                                        Screen::Profile => self.profile_ui(ui),
                                        Screen::Waiting => self.waiting_ui(ui),
                                        Screen::Lock => self.lock_ui(ui),
                                    }
                                    if let Some(notice) = &self.notice {
                                        space(ui, 10.0);
                                        text(ui, notice, 13.0, t::ACCENT);
                                    }
                                });
                            });
                        });
                        ui.add_space(24.0);
                    });
            });
        self.show_manual_modal(ctx);
        self.update_panel(ctx);
        self.capture(ctx);
    }
}
fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let mut screen = Screen::Search;
    let mut demo = false;
    let mut demo_stream_menu = false;
    let mut category = 0;
    let mut screenshot = None;
    let mut session = Session::Available;
    let mut size = [1280.0, 720.0];
    let mut real_screen = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            // Capture d'un écran réel sans hôte (validation visuelle) : exige --screenshot.
            "--real-screen" => {
                real_screen = match args.next().as_deref() {
                    Some("pair" | "waiting") => Some(Screen::Waiting),
                    Some("profile") => Some(Screen::Profile),
                    Some("lock") => Some(Screen::Lock),
                    Some("home") => Some(Screen::Home),
                    Some("settings") => Some(Screen::Settings),
                    _ => {
                        eprintln!("--real-screen attend waiting|profile|lock|home|settings");
                        std::process::exit(2)
                    }
                };
            }
            "--demo-stream-menu" => {
                demo = true;
                demo_stream_menu = true;
                screen = Screen::Stream;
                size = [1280.0, 900.0];
            }
            "--demo-screen" => {
                demo = true;
                let n = args
                    .next()
                    .and_then(|v| v.parse::<u8>().ok())
                    .filter(|n| (1..=12).contains(n))
                    .unwrap_or_else(|| {
                        eprintln!("--demo-screen attend un nombre de 1 à 12");
                        std::process::exit(2)
                    });
                screen = Screen::from_number(n).unwrap();
                category = std::env::var("KINSEAT_DEMO_CATEGORY")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .filter(|c: &usize| *c < CATEGORIES.len())
                    .unwrap_or(match n {
                        8 => 4,
                        9 => 6,
                        _ => 0,
                    });
            }
            "--demo-state" => {
                session = match args.next().as_deref() {
                    Some("pause") => Session::Paused,
                    Some("occupe") => Session::Busy,
                    Some("libre") => Session::Available,
                    _ => {
                        eprintln!("--demo-state attend pause|occupe|libre");
                        std::process::exit(2)
                    }
                };
            }
            "--screenshot" => {
                screenshot = Some(PathBuf::from(args.next().unwrap_or_else(|| {
                    eprintln!("--screenshot attend un chemin");
                    std::process::exit(2)
                })))
            }
            "--window-size" => {
                let raw = args.next().unwrap_or_default();
                size = raw
                    .split_once('x')
                    .and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?]))
                    .filter(|s| s[0] >= 900.0 && s[1] >= 600.0)
                    .unwrap_or_else(|| {
                        eprintln!("--window-size attend WxH (min. 900x600)");
                        std::process::exit(2)
                    });
            }
            _ => {
                eprintln!("Argument inconnu : {arg}");
                std::process::exit(2)
            }
        }
    }
    if real_screen.is_some() && (demo || screenshot.is_none()) {
        eprintln!("--real-screen s'utilise avec --screenshot, sans --demo-screen");
        std::process::exit(2)
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/kinseat-64.png"))
                    .expect("icône Kinseat invalide"),
            )
            .with_inner_size(size)
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Kinseat Client",
        options,
        Box::new(move |cc| {
            let mut client = Client::new(
                screen,
                category,
                screenshot.clone(),
                session,
                demo,
                &cc.egui_ctx,
            );
            if demo_stream_menu {
                client.panel.open = true;
                client.stream_started = Some(Instant::now() - Duration::from_secs(15 * 60));
            }
            if let Some(screen) = real_screen {
                client.preview_real(screen);
            }
            Ok(Box::new(client))
        }),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation() {
        assert_eq!(Screen::Pair.previous(), Screen::Search);
        assert_eq!(Screen::Stream.previous(), Screen::Home);
        assert_eq!(Screen::from_number(9), Some(Screen::Settings));
    }
    #[test]
    fn pair_and_pin() {
        let ctx = egui::Context::default();
        let mut c = Client::new(Screen::Pair, 0, None, Session::Available, true, &ctx);
        for d in "482731".chars() {
            c.digit(d);
        }
        c.submit();
        assert_eq!(c.screen, Screen::Members);
        c.submit();
        for d in "1234".chars() {
            c.digit(d);
        }
        c.submit();
        assert_eq!(c.screen, Screen::Home);
    }
}
