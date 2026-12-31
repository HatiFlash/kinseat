//! Écran « Places » : une carte par place à gauche, l'état du PC à droite.
use crate::{notice, notice::TimedNotice, theme as t, views, LoadHistory};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Rect, Sense,
    Stroke,
};
use kinseat_ipc::{Health, Seat};
use std::collections::{HashMap, VecDeque};

pub enum Intent {
    Open(String),
    Preview(String),
    Start(String),
    AddSeat,
}

pub struct Props<'a> {
    pub health: &'a Health,
    pub seats: &'a [Seat],
    pub notices: &'a [TimedNotice],
    pub actions_pending: &'a HashMap<String, &'static str>,
    pub load_history: &'a LoadHistory,
    pub machine: &'a str,
    /// Place tout juste créée, mise en évidence quelques secondes.
    pub highlight: Option<&'a str>,
    pub reduced: bool,
}

const GAP: f32 = 20.0;

pub fn paint_truncated(
    p: &egui::Painter,
    pos: egui::Pos2,
    value: &str,
    font: FontId,
    color: Color32,
    width: f32,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(value.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(12.0));
    p.galley(pos, p.layout_job(job), color);
}

pub fn active_notice_for<'a>(notices: &'a [TimedNotice], seat_id: &str) -> Option<&'a TimedNotice> {
    notices
        .iter()
        .find(|n| n.active() && n.notice.seat_id == seat_id)
}

pub fn seat_activity(seat: &Seat) -> String {
    match seat.status.as_str() {
        "Streaming" => seat
            .launch_app
            .clone()
            .filter(|a| !a.trim().is_empty())
            .unwrap_or_else(|| "Sur le bureau".into()),
        "Ready" => "Personne n’est connecté".into(),
        "Idle" => "Place arrêtée".into(),
        _ => views::activity(seat),
    }
}

/// « 6,2 » : mébioctets → gigaoctets, avec la virgule française.
pub fn go(mb: u64) -> String {
    format!("{:.1}", mb as f64 / 1024.0).replace('.', ",")
}

fn rate(bytes: u64) -> String {
    let bits = bytes as f64 * 8.0;
    if bits >= 1_000_000.0 {
        format!("{:.0} Mb/s", bits / 1_000_000.0)
    } else {
        format!("{:.0} kb/s", bits / 1_000.0)
    }
}

/// Parts de la mémoire vidéo : une par joueur, puis Windows et le reste.
fn vram_parts(seats: &[Seat], total_mb: u64, used_mb: u64) -> Vec<(String, u64, Color32)> {
    let mut parts: Vec<(String, u64, Color32)> = seats
        .iter()
        .filter_map(|s| {
            let used = s.vram_used_mb.filter(|v| *v > 0)?;
            Some((
                s.account_name.clone(),
                used,
                t::member_color(&s.account_name),
            ))
        })
        .collect();
    let players: u64 = parts.iter().map(|(_, used, _)| used).sum();
    let rest = used_mb.min(total_mb).saturating_sub(players);
    if rest > 0 {
        parts.push(("Windows".into(), rest, t::OTHER));
    }
    parts
}

/// Pastille d'état d'une place : texte blanc sur couleur pleine. Rend sa largeur.
pub fn state_pill(
    p: &egui::Painter,
    right_center: egui::Pos2,
    seat: &Seat,
    notice: Option<&TimedNotice>,
) -> f32 {
    let (label, color) = match notice {
        Some(n) => (
            format!("Fin dans {}", notice::clock(n.remaining())),
            t::NOTICE,
        ),
        None => {
            let (label, color) = views::status(&seat.status);
            let color = match color {
                t::FAINT => t::SECONDARY,
                t::WARN => t::NOTICE,
                other => other,
            };
            (label.to_owned(), color)
        }
    };
    let galley = p.layout_no_wrap(label, t::title_font(13.0), Color32::WHITE);
    let width = galley.size().x + 24.0;
    let rect = Rect::from_min_size(
        pos2(right_center.x - width, right_center.y - 13.0),
        vec2(width, 26.0),
    );
    t::paint_color(p, rect, 13.0, color);
    p.galley(rect.center() - galley.size() * 0.5, galley, Color32::WHITE);
    width
}

fn seat_card(ui: &mut egui::Ui, props: &Props<'_>, seat: &Seat, width: f32) -> Option<Intent> {
    let picture_h = ((width - 20.0) * 0.555).round();
    let (rect, response) = ui.allocate_exact_size(vec2(width, picture_h + 82.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let name = seat.account_name.as_str();
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Place de {name}"))
    });
    if !ui.is_rect_visible(rect.expand(30.0)) {
        return None;
    }
    let lift = t::anim(
        ui.ctx(),
        response.id,
        response.hovered(),
        160.0,
        props.reduced,
    );
    let r = rect.translate(vec2(0.0, -2.0 * lift));
    t::paint_bubble(ui.painter(), r, t::RADIUS, lift);
    if response.has_focus() || props.highlight == Some(seat.id.as_str()) {
        ui.painter().rect_stroke(
            r,
            CornerRadius::same(t::RADIUS),
            Stroke::new(2.5_f32, t::ACCENT),
            egui::StrokeKind::Outside,
        );
    }

    let running = views::seat_running(&seat.status);
    let playing = seat.status == "Streaming";
    let picture = Rect::from_min_size(r.min + vec2(10.0, 10.0), vec2(width - 20.0, picture_h));
    let landscape = t::landscape(ui.ctx(), name);
    let tint = if playing {
        Color32::WHITE
    } else {
        Color32::from_rgb(0xb4, 0xba, 0xc6)
    };
    t::cover(ui, picture, &landscape, 14, tint);
    if !playing {
        ui.painter()
            .rect_filled(picture, CornerRadius::same(14), t::alpha(t::SURFACE, 96));
    }

    let mut intent = None;
    let busy = props.actions_pending.contains_key(&seat.id);
    let action = if running {
        Some(("Voir l’écran", t::Look::Plain, false))
    } else if views::seat_startable(&seat.status) {
        Some((
            if busy { "Démarrage…" } else { "Démarrer" },
            t::Look::Primary,
            true,
        ))
    } else {
        None
    };
    if let Some((label, look, start)) = action {
        let button = Rect::from_min_size(
            pos2(picture.right() - 142.0, picture.bottom() - 46.0),
            vec2(130.0, 34.0),
        );
        let resp = ui.interact(button, response.id.with("action"), Sense::click());
        // L'aperçu n'encombre pas l'image d'un joueur : il apparaît au survol ou au clavier.
        let near = response.hovered() || response.has_focus() || resp.hovered() || resp.has_focus();
        if start || near {
            let resp = ui
                .add_enabled_ui(!busy, |ui| {
                    t::button_in(ui, resp, label, look, t::title_font(13.5))
                })
                .inner;
            if resp.clicked() && !busy {
                intent = Some(if start {
                    Intent::Start(seat.id.clone())
                } else {
                    Intent::Preview(seat.id.clone())
                });
            }
        }
    }

    let p = ui.painter();
    let middle = picture.bottom() + 36.0;
    t::avatar(
        p,
        pos2(r.left() + 39.0, middle),
        21.0,
        name,
        t::AvatarState::Idle,
    );
    let notice = active_notice_for(props.notices, &seat.id);
    let pill = state_pill(p, pos2(r.right() - 18.0, middle), seat, notice);
    let text_x = r.left() + 72.0;
    let text_w = r.right() - 18.0 - pill - 10.0 - text_x;
    paint_truncated(
        p,
        pos2(text_x, middle - 24.0),
        name,
        t::title_font(17.5),
        t::PRIMARY,
        text_w,
    );
    paint_truncated(
        p,
        pos2(text_x, middle + 1.0),
        &seat_activity(seat),
        FontId::proportional(14.0),
        t::SECONDARY,
        text_w,
    );
    if response.clicked() && intent.is_none() {
        intent = Some(Intent::Open(seat.id.clone()));
    }
    intent
}

fn add_card(ui: &mut egui::Ui, props: &Props<'_>, width: f32) -> bool {
    let height = ((width - 20.0) * 0.555).round() + 82.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Ajouter une place")
    });
    let lift = t::anim(
        ui.ctx(),
        response.id,
        response.hovered(),
        160.0,
        props.reduced,
    );
    let r = rect.translate(vec2(0.0, -2.0 * lift));
    let p = ui.painter();
    t::paint_bubble(p, r, t::RADIUS, lift);
    p.rect_filled(
        r.shrink(10.0),
        CornerRadius::same(14),
        t::SURFACE.lerp_to_gamma(t::HOVER, lift),
    );
    if response.has_focus() {
        p.rect_stroke(
            r,
            CornerRadius::same(t::RADIUS),
            Stroke::new(2.5_f32, t::ACCENT),
            egui::StrokeKind::Outside,
        );
    }
    let c = r.center() - vec2(0.0, 32.0);
    t::paint_raised(p, Rect::from_center_size(c, vec2(56.0, 56.0)), 28.0);
    let stroke = Stroke::new(2.2_f32, t::ACCENT);
    p.line_segment([c - vec2(9.0, 0.0), c + vec2(9.0, 0.0)], stroke);
    p.line_segment([c - vec2(0.0, 9.0), c + vec2(0.0, 9.0)], stroke);
    p.text(
        r.center() + vec2(0.0, 22.0),
        Align2::CENTER_CENTER,
        "Ajouter une place",
        t::title_font(17.0),
        t::PRIMARY,
    );
    if let Some(gpu) = props.health.gpu.as_ref().filter(|g| g.vram_total_mb > 0) {
        p.text(
            r.center() + vec2(0.0, 48.0),
            Align2::CENTER_CENTER,
            format!(
                "Il reste {} Go de mémoire vidéo",
                go(gpu.vram_total_mb.saturating_sub(gpu.vram_used_mb))
            ),
            FontId::proportional(14.0),
            t::SECONDARY,
        );
    }
    response.clicked()
}

/// Libellé, valeur et jauge. Rend la réponse, pour y accrocher un détail au survol.
pub fn stat(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    value_color: Color32,
    parts: &[(f32, Color32)],
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
    let p = ui.painter();
    p.text(
        rect.left_top() + vec2(0.0, 12.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.5),
        t::PRIMARY,
    );
    p.text(
        rect.right_top() + vec2(0.0, 12.0),
        Align2::RIGHT_CENTER,
        value,
        t::title_font(16.0),
        value_color,
    );
    t::live_gauge(
        ui,
        ui.id().with(("jauge", label)),
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - 12.0), rect.max),
        parts,
    );
    response
}

fn percent(
    ui: &mut egui::Ui,
    label: &str,
    value: Option<u32>,
    high: u32,
    color: Color32,
    history: &VecDeque<f32>,
) {
    let (text, text_color, parts) = match value {
        Some(v) => (
            format!("{v} %"),
            if v >= high { t::WARN } else { t::PRIMARY },
            vec![(v as f32 / 100.0, color)],
        ),
        None => ("Indisponible".into(), t::FAINT, Vec::new()),
    };
    let response = stat(ui, label, &text, text_color, &parts);
    if history.len() > 1 {
        response.on_hover_ui(|ui| {
            ui.label(t::text("Dernières mesures", 12.5, t::SECONDARY));
            let (rect, _) = ui.allocate_exact_size(vec2(210.0, 44.0), Sense::hover());
            let samples: Vec<f32> = history.iter().copied().collect();
            t::sparkline(ui.painter(), rect, &samples, color);
        });
    }
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(t::title(text, 18.0));
}

fn computer_panel(ui: &mut egui::Ui, props: &Props<'_>) {
    let health = props.health;
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 14.0;
        heading(ui, props.machine);
        let gpu = health.gpu.as_ref();
        percent(
            ui,
            "Processeur",
            health.cpu.as_ref().map(|c| c.utilization_percent),
            85,
            t::CPU,
            &props.load_history.cpu,
        );
        percent(
            ui,
            "Carte graphique",
            gpu.map(|g| g.utilization_percent),
            90,
            t::GPU,
            &props.load_history.gpu,
        );
        percent(
            ui,
            "Encodage vidéo",
            gpu.map(|g| g.encoder_utilization_percent),
            90,
            t::ENCODER,
            &props.load_history.encoder,
        );
        if let Some(gpu) = gpu.filter(|g| g.vram_total_mb > 0) {
            let parts = vram_parts(props.seats, gpu.vram_total_mb, gpu.vram_used_mb);
            let bars: Vec<(f32, Color32)> = parts
                .iter()
                .map(|(_, used, color)| (*used as f32 / gpu.vram_total_mb as f32, *color))
                .collect();
            stat(
                ui,
                "Mémoire vidéo",
                &format!(
                    "{} sur {:.0} Go",
                    go(gpu.vram_used_mb),
                    gpu.vram_total_mb as f64 / 1024.0
                ),
                t::PRIMARY,
                &bars,
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
                for (name, used, color) in &parts {
                    let (dot, _) = ui.allocate_exact_size(vec2(9.0, 16.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.5, *color);
                    ui.label(t::text(name, 13.0, t::SECONDARY))
                        .on_hover_text(format!("{} Go", go(*used)));
                    ui.add_space(8.0);
                }
            });
        }
    });
}

fn issues_panel(ui: &mut egui::Ui, issues: &[String]) {
    if issues.is_empty() {
        return;
    }
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        for (index, message) in issues.iter().enumerate() {
            if index > 0 {
                ui.add_space(6.0);
            }
            let (title, advice) = views::issue(message);
            ui.label(t::text(title, 14.5, t::WARN).family(t::title_family()));
            ui.label(t::text(advice, 13.5, t::SECONDARY));
        }
    });
}

fn system_panel(ui: &mut egui::Ui, health: &Health) {
    let disk = health
        .disks
        .iter()
        .filter(|d| d.total_mb > 0)
        .max_by_key(|d| d.used_percent);
    if health.system_memory_mb == 0 && disk.is_none() && health.network.is_none() {
        return;
    }
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 14.0;
        heading(ui, "Mémoire et réseau");
        if health.system_memory_mb > 0 {
            let used = health
                .system_memory_mb
                .saturating_sub(health.available_memory_mb);
            stat(
                ui,
                "Mémoire vive",
                &format!(
                    "{} sur {:.0} Go",
                    go(used),
                    health.system_memory_mb as f64 / 1024.0
                ),
                t::PRIMARY,
                &[(used as f32 / health.system_memory_mb as f32, t::MEMORY)],
            );
        }
        if let Some(disk) = disk {
            stat(
                ui,
                &format!("Disque {}", disk.name.trim_end_matches('\\')),
                &format!("{:.0} Go libres", disk.free_mb as f64 / 1024.0),
                if disk.used_percent >= 90 {
                    t::WARN
                } else {
                    t::PRIMARY
                },
                &[(disk.used_percent as f32 / 100.0, t::INFO)],
            );
        }
        if let Some(network) = &health.network {
            ui.horizontal(|ui| {
                ui.label(t::text("Réseau", 14.5, t::PRIMARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        t::text(
                            format!("{} envoyés", rate(network.bytes_sent_per_sec)),
                            14.5,
                            t::PRIMARY,
                        )
                        .family(t::title_family()),
                    )
                    .on_hover_text(format!(
                        "{} reçus\n{}",
                        rate(network.bytes_received_per_sec),
                        network.primary_adapter
                    ));
                });
            });
        }
    });
}

/// Accueil d'un Kinseat neuf : une seule grande carte, qui mène à la première place.
fn first_seat(ui: &mut egui::Ui, props: &Props<'_>, width: f32) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 470.0), Sense::hover());
    let picture = rect.shrink(10.0);
    let landscape = t::landscape(ui.ctx(), props.machine);
    t::paint_bubble(ui.painter(), rect, t::RADIUS, 0.0);
    t::cover(ui, picture, &landscape, 14, Color32::WHITE);
    let shade = Rect::from_min_max(pos2(picture.left(), picture.center().y), picture.max);
    t::gradient(
        ui.painter(),
        shade,
        14.0,
        Color32::TRANSPARENT,
        Color32::from_black_alpha(190),
    );
    let left = picture.left() + 28.0;
    let bottom = picture.bottom() - 28.0;
    let button = Rect::from_min_size(pos2(left, bottom - 48.0), vec2(230.0, 48.0));
    let p = ui.painter();
    p.text(
        pos2(left, button.top() - 62.0),
        Align2::LEFT_CENTER,
        "Crée ta première place",
        t::title_font(30.0),
        Color32::WHITE,
    );
    p.text(
        pos2(left, button.top() - 28.0),
        Align2::LEFT_CENTER,
        "Un joueur s'y connecte depuis son PC, avec sa propre session Windows.",
        FontId::proportional(15.0),
        t::alpha(Color32::WHITE, 225),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(button));
    t::button(
        &mut child,
        "Ajouter une place",
        t::Look::Primary,
        button.width(),
        button.height(),
        t::title_font(16.0),
    )
    .clicked()
}

fn cards(ui: &mut egui::Ui, props: &Props<'_>, width: f32, columns: usize) -> Option<Intent> {
    let mut intent = None;
    let total = (props.health.max_seats as usize).max(props.seats.len());
    let can_add = props.seats.len() < total;
    if props.seats.is_empty() && !can_add {
        views::empty(
            ui,
            "Aucune place disponible",
            "Vérifie la configuration du service ; les places apparaîtront ici dès leur création.",
        );
        return None;
    }
    if props.seats.is_empty() {
        return first_seat(ui, props, width).then_some(Intent::AddSeat);
    }
    let card_w = ((width - GAP * (columns - 1) as f32) / columns as f32).floor();
    let count = props.seats.len() + usize::from(can_add);
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    for row in 0..count.div_ceil(columns) {
        ui.horizontal_top(|ui| {
            for index in row * columns..((row + 1) * columns).min(count) {
                if let Some(seat) = props.seats.get(index) {
                    if let Some(action) = seat_card(ui, props, seat, card_w) {
                        intent = Some(action);
                    }
                } else if add_card(ui, props, card_w) {
                    intent = Some(Intent::AddSeat);
                }
            }
        });
    }
    intent
}

pub fn show(ui: &mut egui::Ui, props: Props<'_>) -> Option<Intent> {
    let width = ui.available_width();
    let mut intent = None;
    if width >= 900.0 {
        let side = (width * 0.28).clamp(290.0, 360.0).floor();
        let main = width - side - GAP;
        let columns = if main >= 1180.0 { 3 } else { 2 };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.allocate_ui_with_layout(vec2(main, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(main);
                intent = cards(ui, &props, main, columns);
            });
            ui.allocate_ui_with_layout(vec2(side, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(side);
                ui.spacing_mut().item_spacing.y = GAP;
                computer_panel(ui, &props);
                issues_panel(ui, &props.health.health.issues);
                system_panel(ui, props.health);
            });
        });
    } else {
        ui.scope(|ui| {
            intent = cards(ui, &props, width, 2);
        });
        ui.add_space(GAP);
        ui.spacing_mut().item_spacing.y = GAP;
        computer_panel(ui, &props);
        issues_panel(ui, &props.health.health.issues);
        system_panel(ui, props.health);
    }
    intent
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vram_is_split_between_players_and_windows() {
        let (health, seats) = crate::demo::data();
        let gpu = health.gpu.unwrap();
        let parts = vram_parts(&seats, gpu.vram_total_mb, gpu.vram_used_mb);
        assert_eq!(
            parts
                .iter()
                .map(|(n, mb, _)| (n.as_str(), *mb))
                .collect::<Vec<_>>(),
            [("Camille", 2048), ("Yanis", 3200), ("Windows", 1052)]
        );
        assert_eq!(vram_parts(&[], 0, 500), []);
    }

    #[test]
    fn figures_use_french_formats() {
        assert_eq!(go(6300), "6,2");
        assert_eq!(rate(14_800_000), "118 Mb/s");
        assert_eq!(rate(1_000), "8 kb/s");
    }

    #[test]
    fn activity_is_told_in_plain_words() {
        let (_, mut seats) = crate::demo::data();
        assert_eq!(seat_activity(&seats[0]), "Rocket League");
        assert_eq!(seat_activity(&seats[2]), "Personne n’est connecté");
        seats[0].launch_app = Some("  ".into());
        assert_eq!(seat_activity(&seats[0]), "Sur le bureau");
    }
}
