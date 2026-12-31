//! Pages « Membres » et « Appareils » : une carte par personne.
use crate::overview::paint_truncated;
use crate::theme as t;
use crate::views;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, Sense, Stroke};
use kinseat_ipc::{Account, Seat};
use std::collections::HashMap;

const GAP: f32 = 20.0;
const CARD: f32 = 272.0;

pub enum MemberIntent {
    Refresh,
    Create,
    AddSeat(String),
    /// Ouvre la page de sa place.
    Open(String),
    /// Ouvre l'écran de ses jeux.
    Games(String),
    Delete(String),
}

pub enum DeviceIntent {
    Associate(String),
    Remove(String, String),
}

fn columns(width: f32) -> usize {
    ((width + GAP) / (300.0 + GAP)).floor().clamp(1.0, 4.0) as usize
}

/// Titre de page et boutons à droite, sur la même ligne.
fn header(ui: &mut egui::Ui, title: &str, right: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(46.0);
        ui.label(t::title(title, 28.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
    ui.add_space(14.0);
}

/// Membres : les comptes Windows locaux donnés par le service (`accounts.list`).
pub fn members(
    ui: &mut egui::Ui,
    accounts: Option<&[Account]>,
    seats: &[Seat],
    clients: &HashMap<String, Vec<String>>,
    error: Option<&str>,
) -> Option<MemberIntent> {
    let mut intent = None;
    header(ui, "Membres", |ui| {
        if t::small_button(ui, "Actualiser", t::Look::Plain).clicked() {
            intent = Some(MemberIntent::Refresh);
        }
    });
    if let Some(error) = error {
        t::note(ui, error, t::err());
        ui.add_space(10.0);
    }
    let Some(accounts) = accounts else {
        ui.horizontal(|ui| {
            t::loader(ui, 22.0, t::accent());
            t::note(ui, "Lecture des membres", t::secondary());
        });
        return intent;
    };
    let width = ui.available_width();
    let columns = columns(width);
    let card = ((width - GAP * (columns - 1) as f32) / columns as f32).floor();
    let count = accounts.len() + 1;
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    for row in 0..count.div_ceil(columns) {
        ui.horizontal_top(|ui| {
            for index in row * columns..((row + 1) * columns).min(count) {
                if let Some(account) = accounts.get(index) {
                    let seat = seats.iter().find(|s| s.account_name == account.username);
                    let devices = seat
                        .and_then(|seat| clients.get(&seat.id))
                        .map(Vec::as_slice);
                    if let Some(action) = member_card(ui, account, seat, devices, card) {
                        intent = Some(action);
                    }
                } else if add_card(ui, card) {
                    intent = Some(MemberIntent::Create);
                }
            }
        });
    }
    intent
}

fn device_line(seat: Option<&Seat>, devices: Option<&[String]>) -> String {
    match (seat, devices) {
        (None, _) => "Crée sa place pour qu'il puisse jouer".into(),
        (Some(_), Some([one])) => one.clone(),
        (Some(_), Some(many)) if many.len() > 1 => format!("{} appareils", many.len()),
        (Some(seat), _) => format!("{} × {}, {} images/s", seat.width, seat.height, seat.fps),
    }
}

fn member_card(
    ui: &mut egui::Ui,
    account: &Account,
    seat: Option<&Seat>,
    devices: Option<&[String]>,
    width: f32,
) -> Option<MemberIntent> {
    let mut intent = None;
    let name = account.username.as_str();
    let (rect, response) = ui.allocate_exact_size(vec2(width, CARD), Sense::hover());
    if !ui.is_rect_visible(rect.expand(30.0)) {
        return None;
    }
    t::paint_bubble(ui.painter(), rect, t::RADIUS, 0.0);
    let banner = Rect::from_min_size(rect.min + vec2(10.0, 10.0), vec2(width - 20.0, 88.0));
    let landscape = t::landscape(ui.ctx(), name);
    let tint = if seat.is_some() {
        Color32::WHITE
    } else {
        t::idle()
    };
    t::cover(ui, banner, &landscape, 14, tint);
    if seat.is_none() {
        ui.painter()
            .rect_filled(banner, CornerRadius::same(14), t::alpha(t::surface(), 96));
    }

    let middle = rect.center().x;
    let p = ui.painter();
    let face = pos2(middle, banner.bottom());
    p.circle_filled(face, 35.0, t::panel());
    t::avatar(p, face, 31.0, name, t::AvatarState::Idle);

    let room = width - 40.0;
    let centered = |y: f32, text: &str, font: FontId, color: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let galley = p.layout_job(job);
        let at = pos2(middle - galley.size().x * 0.5, y - galley.size().y * 0.5);
        p.galley(at, galley, color);
    };
    let base = banner.bottom();
    centered(base + 54.0, name, t::title_font(18.0), t::primary());
    let (state, color) = match seat {
        Some(seat) if seat.status == "Streaming" => (
            format!("Joue, {}", crate::overview::seat_activity(seat)),
            t::ok(),
        ),
        Some(seat) => (crate::overview::seat_activity(seat), t::secondary()),
        None => ("Pas encore de place".to_owned(), t::secondary()),
    };
    centered(base + 78.0, &state, FontId::proportional(14.0), color);
    centered(
        base + 99.0,
        &device_line(seat, devices),
        FontId::proportional(13.5),
        t::faint(),
    );

    // Deux boutons en bas ; un compte étranger à Kinseat n'a pas d'écran de jeux.
    let games = account.is_managed;
    let bar = Rect::from_min_max(
        pos2(rect.left() + 18.0, rect.bottom() - 54.0),
        pos2(rect.right() - 18.0, rect.bottom() - 16.0),
    );
    let half = if games {
        (bar.width() - 10.0) * 0.5
    } else {
        bar.width()
    };
    let first = Rect::from_min_size(bar.min, vec2(half, bar.height()));
    let (label, look) = if seat.is_some() || account.has_seat {
        ("Sa place", t::Look::Plain)
    } else {
        ("Créer sa place", t::Look::Primary)
    };
    let button = ui.interact(first, response.id.with("place"), Sense::click());
    if t::button_in(ui, button, label, look, t::title_font(14.0)).clicked() {
        intent = match seat {
            Some(seat) => Some(MemberIntent::Open(seat.id.clone())),
            None if account.has_seat => Some(MemberIntent::Refresh),
            None => Some(MemberIntent::AddSeat(name.to_owned())),
        };
    }
    if games {
        let second = first.translate(vec2(half + 10.0, 0.0));
        let button = ui.interact(second, response.id.with("jeux"), Sense::click());
        if t::button_in(ui, button, "Ses jeux", t::Look::Plain, t::title_font(14.0)).clicked() {
            intent = Some(MemberIntent::Games(name.to_owned()));
        }
    }

    let dots = Rect::from_center_size(
        pos2(banner.right() - 24.0, banner.top() + 24.0),
        vec2(32.0, 32.0),
    );
    let more = ui.interact(dots, response.id.with("plus"), Sense::click());
    more.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            format!("Autres actions pour {name}"),
        )
    });
    let start = t::press_start(ui);
    t::paint_raised(ui.painter(), dots, 16.0);
    for x in [-6.0, 0.0, 6.0] {
        ui.painter()
            .circle_filled(dots.center() + vec2(x, 0.0), 1.9, t::secondary());
    }
    t::press_end(ui, start, &more);
    let more = more.on_hover_cursor(CursorIcon::PointingHand);
    egui::Popup::menu(&more)
        .gap(6.0)
        .frame(t::menu_frame())
        .show(|ui| {
            ui.set_max_width(250.0);
            if account.deletable {
                t::menu_style(ui);
            }
            if account.deletable {
                if ui
                    .button(t::text("Supprimer ce membre…", 14.0, t::err()))
                    .clicked()
                {
                    intent = Some(MemberIntent::Delete(name.to_owned()));
                    ui.close();
                }
            } else {
                t::note(
                    ui,
                    views::member_not_deletable(account.not_deletable_reason.as_deref()),
                    t::secondary(),
                );
            }
        });
    intent
}

fn add_card(ui: &mut egui::Ui, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, CARD), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Ajouter un membre")
    });
    let hover = t::fade(ui.ctx(), response.id.with("survol"), response.hovered());
    let start = t::press_start(ui);
    let p = ui.painter();
    t::paint_bubble(p, rect, t::RADIUS, hover);
    p.rect_filled(
        rect.shrink(10.0),
        CornerRadius::same(14),
        t::surface().lerp_to_gamma(t::hover_fill(), hover),
    );
    if response.has_focus() {
        p.rect_stroke(
            rect,
            CornerRadius::same(t::RADIUS),
            Stroke::new(2.5_f32, t::accent()),
            egui::StrokeKind::Outside,
        );
    }
    let c = rect.center() - vec2(0.0, 38.0);
    t::paint_raised(p, Rect::from_center_size(c, vec2(56.0, 56.0)), 28.0);
    let stroke = Stroke::new(2.2_f32, t::accent());
    p.line_segment([c - vec2(9.0, 0.0), c + vec2(9.0, 0.0)], stroke);
    p.line_segment([c - vec2(0.0, 9.0), c + vec2(0.0, 9.0)], stroke);
    p.text(
        c + vec2(0.0, 54.0),
        Align2::CENTER_CENTER,
        "Ajouter un membre",
        t::title_font(17.0),
        t::primary(),
    );
    let hint = p.layout(
        "Il aura son propre compte Windows : ses fichiers et ses sauvegardes à lui.".into(),
        FontId::proportional(13.5),
        t::secondary(),
        width - 70.0,
    );
    let mut job = (*hint.job).clone();
    job.halign = egui::Align::Center;
    p.galley(c + vec2(0.0, 74.0), p.layout_job(job), t::secondary());
    t::press_end(ui, start, &response);
    response.clicked()
}

/// Appareils associés à chaque place.
pub fn devices(
    ui: &mut egui::Ui,
    seats: &[Seat],
    clients: &HashMap<String, Vec<String>>,
    error: Option<&str>,
) -> Option<DeviceIntent> {
    let mut intent = None;
    header(ui, "Appareils", |_| {});
    if let Some(error) = error {
        t::note(ui, error, t::err());
        ui.add_space(10.0);
    }
    if seats.is_empty() {
        views::empty(
            ui,
            "Aucune place pour l'instant",
            "Crée d'abord une place : un appareil s'associe toujours à la place d'un joueur.",
        );
        ui.add_space(GAP);
        how_to_add(ui);
        return None;
    }
    let area = ui.available_rect_before_wrap();
    let columns = columns(area.width()).min(3);
    let width = ((area.width() - GAP * (columns - 1) as f32) / columns as f32).floor();
    let mut bottoms = vec![area.top(); columns];
    for (index, seat) in seats.iter().enumerate() {
        // Chaque carte va dans la colonne la moins remplie.
        let column = (0..columns)
            .min_by(|a, b| bottoms[*a].total_cmp(&bottoms[*b]))
            .unwrap_or(0);
        let min = pos2(area.left() + column as f32 * (width + GAP), bottoms[column]);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("appareils", index))
                .max_rect(Rect::from_min_size(min, vec2(width, 2000.0))),
        );
        if let Some(action) = device_card(&mut child, seat, clients.get(&seat.id)) {
            intent = Some(action);
        }
        bottoms[column] = child.min_rect().bottom() + GAP;
    }
    let bottom = bottoms.iter().copied().fold(area.top(), f32::max);
    ui.allocate_rect(
        Rect::from_min_max(area.min, pos2(area.right(), bottom)),
        Sense::hover(),
    );
    how_to_add(ui);
    intent
}

/// Les trois gestes pour ajouter un appareil, dans l'ordre.
fn how_to_add(ui: &mut egui::Ui) {
    const STEPS: [(&str, &str); 3] = [
        (
            "Ouvre Kinseat Client sur l'autre PC",
            "Il cherche les PC de la maison et trouve celui-ci tout seul.",
        ),
        (
            "Réponds à la demande ici",
            "Elle s'affiche dans cette fenêtre : choisis la place, puis accepte.",
        ),
        (
            "C'est tout, il s'en souvient",
            "La prochaine fois, ce PC se connecte sans rien demander.",
        ),
    ];
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(t::title("Ajouter un appareil", 18.0));
        ui.add_space(10.0);
        let wide = ui.available_width() >= 760.0;
        let width = if wide {
            (ui.available_width() - 2.0 * 28.0) / 3.0
        } else {
            ui.available_width()
        };
        let step = |ui: &mut egui::Ui, index: usize| {
            let (title, text) = STEPS[index];
            ui.allocate_ui_with_layout(
                vec2(width, 0.0),
                egui::Layout::left_to_right(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (dot, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                    t::paint_raised(ui.painter(), dot, 17.0);
                    ui.painter().text(
                        dot.center(),
                        Align2::CENTER_CENTER,
                        index + 1,
                        t::title_font(16.0),
                        t::accent(),
                    );
                    ui.vertical(|ui| {
                        ui.set_width(width - 46.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.add_space(4.0);
                        ui.label(t::title(title, 15.0));
                        t::note(ui, text, t::secondary());
                    });
                },
            );
        };
        if wide {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 28.0;
                (0..3).for_each(|index| step(ui, index));
            });
        } else {
            ui.spacing_mut().item_spacing.y = 14.0;
            (0..3).for_each(|index| step(ui, index));
        }
        ui.add_space(8.0);
        t::note(
            ui,
            "Ce PC n'apparaît pas dans le Client ? « Associer avec un code » fait la même chose à la main.",
            t::faint(),
        );
    });
}

fn device_card(
    ui: &mut egui::Ui,
    seat: &Seat,
    devices: Option<&Vec<String>>,
) -> Option<DeviceIntent> {
    let mut intent = None;
    let running = views::seat_running(&seat.status);
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let p = ui.painter();
        t::avatar(
            p,
            pos2(row.left() + 21.0, row.center().y),
            20.0,
            &seat.account_name,
            t::AvatarState::Idle,
        );
        let pill = crate::overview::state_pill(p, pos2(row.right(), row.center().y), seat, None);
        paint_truncated(
            p,
            pos2(row.left() + 54.0, row.center().y - 11.0),
            &seat.account_name,
            t::title_font(17.0),
            t::primary(),
            row.width() - 64.0 - pill,
        );
        ui.add_space(4.0);
        match devices {
            Some(devices) if !devices.is_empty() => {
                for name in devices {
                    if device_row(ui, name) {
                        intent = Some(DeviceIntent::Remove(seat.id.clone(), name.clone()));
                    }
                }
            }
            Some(_) => t::note(ui, "Aucun appareil associé.", t::secondary()),
            None if running => {
                ui.horizontal(|ui| {
                    t::loader(ui, 18.0, t::accent());
                    t::note(ui, "Lecture des appareils", t::secondary());
                });
            }
            None => t::note(
                ui,
                "La place est arrêtée. Ses appareils restent associés ; démarre-la pour les voir.",
                t::secondary(),
            ),
        }
        if running {
            ui.add_space(4.0);
            let width = ui.available_width();
            if t::button(
                ui,
                "Associer avec un code",
                t::Look::Plain,
                width,
                38.0,
                t::title_font(14.0),
            )
            .clicked()
            {
                intent = Some(DeviceIntent::Associate(seat.id.clone()));
            }
        }
    });
    intent
}

/// Un appareil associé. Rend vrai si « Retirer » vient d'être choisi.
fn device_row(ui: &mut egui::Ui, name: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(12), t::surface());
    t::glyph(
        p,
        Rect::from_center_size(pos2(rect.left() + 25.0, rect.center().y), vec2(20.0, 20.0)),
        t::Glyph::Screen,
        t::secondary(),
    );
    paint_truncated(
        p,
        pos2(rect.left() + 46.0, rect.center().y - 9.0),
        name,
        FontId::proportional(14.5),
        t::primary(),
        rect.width() - 46.0 - 98.0,
    );
    let button =
        Rect::from_center_size(pos2(rect.right() - 48.0, rect.center().y), vec2(80.0, 32.0));
    let button = ui.interact(button, response.id.with("retirer"), Sense::click());
    t::button_in(ui, button, "Retirer", t::Look::Plain, t::title_font(13.0)).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_fill_the_width() {
        assert_eq!(columns(320.0), 1);
        assert_eq!(columns(700.0), 2);
        assert_eq!(columns(1190.0), 3);
        assert_eq!(columns(3000.0), 4);
    }

    #[test]
    fn a_member_without_seat_is_told_what_to_do_next() {
        assert!(device_line(None, None).starts_with("Crée sa place"));
    }
}
