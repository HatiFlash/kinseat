//! Détail d'une place : son joueur, ses actions, sa mémoire vidéo et ses informations.
use crate::{
    notice,
    notice::TimedNotice,
    overview::{active_notice_for, go, seat_activity, stat, state_pill},
    session::{self, Command},
    theme as t,
    views::{self, SeatIntent},
};
use egui::{pos2, vec2, Align, Color32, CornerRadius, Layout, Rect, Sense, Stroke};
use kinseat_ipc::{NoticePhase, Seat};

pub enum Intent {
    Back,
    Seat(SeatIntent),
}

pub struct Props<'a> {
    pub seat: &'a Seat,
    pub notices: &'a [TimedNotice],
    pub devices: Option<&'a [String]>,
    pub hidden_notices: &'a std::collections::HashSet<String>,
    pub busy: bool,
}

const GAP: f32 = 20.0;

fn action(ui: &mut egui::Ui, label: &str, look: t::Look, width: f32) -> egui::Response {
    t::button(ui, label, look, width, 40.0, t::title_font(14.5))
}

fn hero(ui: &mut egui::Ui, props: &Props<'_>, notice: Option<&TimedNotice>) -> Option<SeatIntent> {
    let seat = props.seat;
    let mut intent = None;
    let running = views::seat_running(&seat.status);
    t::bubble().inner_margin(10).show(ui, |ui| {
        let width = ui.available_width();
        let height = (width * 0.5).min(380.0);
        let (picture, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let texture = t::landscape(ui.ctx(), &seat.account_name);
        t::cover(ui, picture, &texture, 14, Color32::WHITE);
        if seat.status != "Streaming" {
            ui.painter()
                .rect_filled(picture, CornerRadius::same(14), t::alpha(t::surface(), 110));
        }
        if running {
            let rect = Rect::from_center_size(picture.center(), vec2(190.0, 46.0));
            let response = ui.interact(rect, ui.id().with("voir"), Sense::click());
            if t::button_in(
                ui,
                response,
                "Voir l’écran",
                t::Look::Plain,
                t::title_font(15.5),
            )
            .on_hover_text("Ouvre l’image en direct du joueur")
            .clicked()
            {
                intent = Some(SeatIntent::Preview(seat.id.clone()));
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.set_min_height(64.0);
            let (av, _) = ui.allocate_exact_size(vec2(66.0, 60.0), Sense::hover());
            t::avatar(
                ui.painter(),
                av.center(),
                27.0,
                &seat.account_name,
                t::AvatarState::Idle,
            );
            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(t::title(&seat.account_name, 24.0));
                ui.label(t::text(seat_activity(seat), 15.0, t::secondary()));
            });
            let rect = ui.available_rect_before_wrap();
            state_pill(
                ui.painter(),
                pos2(rect.right() - 8.0, rect.center().y),
                seat,
                notice,
            );
        });
        if let Some(raw) = &seat.error_message {
            ui.add_space(6.0);
            views::seat_problem_banner(ui, raw);
        }
    });
    intent
}

fn actions(
    ui: &mut egui::Ui,
    props: &Props<'_>,
    notice: Option<&TimedNotice>,
) -> Option<SeatIntent> {
    let seat = props.seat;
    let id = || seat.id.clone();
    let running = views::seat_running(&seat.status);
    let mut intent = None;
    t::bubble().inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
            if !running {
                if views::seat_startable(&seat.status) {
                    ui.add_enabled_ui(!props.busy, |ui| {
                        let label = if props.busy {
                            "Démarrage en cours…"
                        } else {
                            "Démarrer la place"
                        };
                        if action(ui, label, t::Look::Primary, 210.0)
                            .on_hover_text("Rouvre la session Windows : les appareils déjà associés se reconnectent sans nouveau code.")
                            .clicked()
                        {
                            intent = Some(SeatIntent::Command(Command::Action {
                                seat: id(),
                                action: "start",
                            }));
                        }
                    });
                } else {
                    t::loader(ui, 20.0, t::accent());
                    ui.label(t::text(views::activity(seat), 14.5, t::secondary()));
                }
                return;
            }
            if notice.is_none() {
                if action(ui, "Fin dans 5 minutes", t::Look::Primary, 0.0)
                    .on_hover_text("Le joueur voit un compte à rebours, puis sa session se ferme.")
                    .clicked()
                {
                    intent = Some(SeatIntent::Command(Command::Schedule {
                        seat: id(),
                        minutes: 5,
                        message: session::DEFAULT_MESSAGE.into(),
                    }));
                }
                if action(ui, "Choisir la durée et le message…", t::Look::Plain, 0.0).clicked() {
                    intent = Some(SeatIntent::Schedule(id()));
                }
            }
            ui.add_enabled_ui(!props.busy, |ui| {
                if action(ui, "Fermer la session", t::Look::Danger, 0.0)
                    .on_hover_text("Ferme tout de suite les jeux et la session Windows du joueur.")
                    .clicked()
                {
                    intent = Some(SeatIntent::ConfirmClose(id()));
                }
            });
        });
    });
    intent
}

fn countdown(ui: &mut egui::Ui, seat: &Seat, n: &TimedNotice) -> Option<SeatIntent> {
    let mut intent = None;
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(92.0, 92.0), Sense::hover());
            let total = (u64::from(n.notice.minutes) * 60).max(1);
            t::ring(
                ui.painter(),
                rect.center(),
                39.0,
                11.0,
                n.remaining() as f32 / total as f32,
                t::member_color(&seat.account_name),
            );
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(t::text("Temps restant", 14.0, t::secondary()));
                ui.label(t::title(notice::clock(n.remaining()), 28.0));
                if n.notice.phase == NoticePhase::Closing {
                    ui.label(t::text("Fermeture en cours", 14.0, t::secondary()));
                } else if t::button(
                    ui,
                    "Annuler",
                    t::Look::Plain,
                    0.0,
                    32.0,
                    t::title_font(13.5),
                )
                .clicked()
                {
                    intent = Some(SeatIntent::Command(Command::Cancel(seat.id.clone())));
                }
            });
        });
    });
    intent
}

fn memory(ui: &mut egui::Ui, seat: &Seat) {
    let budget = seat.vram_budget_mb;
    let used = seat.vram_used_mb;
    if budget == 0 && used.is_none() {
        return;
    }
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let (value, part) = vram_figures(used, budget);
        let color = if seat.vram_over_budget {
            t::warn()
        } else {
            t::member_color(&seat.account_name)
        };
        stat(
            ui,
            "Mémoire vidéo",
            &value,
            if seat.vram_over_budget {
                t::warn()
            } else {
                t::primary()
            },
            &part.map(|p| (p, color)).into_iter().collect::<Vec<_>>(),
        );
        if seat.vram_over_budget {
            ui.label(t::text(
                "Cette place dépasse la mémoire qui lui est réservée.",
                13.5,
                t::warn(),
            ));
        }
    });
}

/// Texte et remplissage de la jauge de mémoire vidéo d'une place.
fn vram_figures(used: Option<u64>, budget: u64) -> (String, Option<f32>) {
    match (used, budget) {
        (Some(used), 0) => (format!("{} Go", go(used)), None),
        (Some(used), budget) => (
            format!("{} sur {} Go", go(used), go(budget)),
            Some(used as f32 / budget as f32),
        ),
        (None, budget) => (format!("{} Go réservés", go(budget)), None),
    }
}

fn information(ui: &mut egui::Ui, props: &Props<'_>) -> Option<SeatIntent> {
    let seat = props.seat;
    let mut intent = None;
    let row = |ui: &mut egui::Ui, icon: t::Icon, color: Color32, label: &str, value: String| {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let p = ui.painter();
        let tile = Rect::from_min_size(pos2(rect.left(), rect.center().y - 15.0), vec2(30.0, 30.0));
        t::paint_color(p, tile, 9.0, color);
        t::icon(p, tile.shrink(6.5), icon, Color32::WHITE);
        let label_g = p.layout_no_wrap(
            label.to_owned(),
            egui::FontId::proportional(14.5),
            t::primary(),
        );
        let label_w = label_g.size().x;
        p.galley(
            pos2(rect.left() + 42.0, rect.center().y - label_g.size().y * 0.5),
            label_g,
            t::primary(),
        );
        let mut job = egui::text::LayoutJob::simple_singleline(
            value.clone(),
            egui::FontId::proportional(14.5),
            t::secondary(),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(
            (rect.width() - 42.0 - label_w - 14.0).max(30.0),
        );
        let g = p.layout_job(job);
        let cut = g.elided;
        p.galley(
            pos2(
                rect.right() - g.size().x,
                rect.center().y - g.size().y * 0.5,
            ),
            g,
            t::secondary(),
        );
        p.line_segment(
            [
                pos2(rect.left() + 42.0, rect.bottom()),
                pos2(rect.right(), rect.bottom()),
            ],
            Stroke::new(1.0_f32, t::border()),
        );
        if cut {
            response.on_hover_text(value);
        }
    };
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 1.0;
        row(
            ui,
            t::Icon::Seats,
            t::CPU,
            "Image",
            format!("{}×{}, {} i/s", seat.width, seat.height, seat.fps),
        );
        let devices = match props.devices {
            Some([]) => "Aucun".to_owned(),
            Some(names) => names.join(", "),
            None if views::seat_running(&seat.status) => "Chargement…".into(),
            None => "Place arrêtée".into(),
        };
        row(ui, t::Icon::Devices, t::GPU, "Appareils", devices);
        row(
            ui,
            t::Icon::Library,
            t::MEMORY,
            "Manette",
            views::controller(seat).into(),
        );
        row(
            ui,
            t::Icon::Stream,
            t::ENCODER,
            "Démarre avec le PC",
            if seat.auto_start { "Oui" } else { "Non" }.into(),
        );
        row(
            ui,
            t::Icon::Radar,
            t::info(),
            "Active depuis",
            seat.ready_at
                .as_deref()
                .or(seat.created_at.as_deref())
                .map(views::short_time)
                .unwrap_or_else(|| "Inconnu".into()),
        );
        if let Some(warning) = &seat.effective_refresh_rate_warning {
            ui.add_space(8.0);
            ui.label(t::text(warning, 13.5, t::warn()));
        }
        ui.add_space(14.0);
        let width = ui.available_width();
        if action(ui, "Réglages de la place", t::Look::Plain, width).clicked() {
            intent = Some(SeatIntent::Settings(seat.id.clone()));
        }
        ui.add_space(8.0);
        let more = action(ui, "Autres actions", t::Look::Plain, width).on_hover_text(format!(
            "Session Windows n° {}, ports à partir de {}",
            seat.session_id, seat.port_base
        ));
        egui::Popup::menu(&more).gap(6.0).frame(t::menu_frame()).show(|ui| {
            t::menu_style(ui);
            let running = !props.busy && views::seat_running(&seat.status);
            for (label, action, hint) in [
                ("Déconnecter le flux", "disconnect", "La session Windows et les jeux restent ouverts. Le joueur ne peut revenir qu’après « Relancer le flux »."),
                ("Relancer le flux", "restart_stream", "Relance le serveur de streaming ; la session Windows reste ouverte."),
            ] {
                if ui.add_enabled(running, egui::Button::new(label)).on_hover_text(hint).clicked() {
                    intent = Some(SeatIntent::Command(Command::Action { seat: seat.id.clone(), action }));
                    ui.close();
                }
            }
            if ui
                .button(t::text("Supprimer la place…", 14.0, t::err()))
                .on_hover_text("Ferme la session et retire la place ; le compte Windows et ses fichiers sont conservés.")
                .clicked()
            {
                intent = Some(SeatIntent::Delete(seat.id.clone()));
                ui.close();
            }
        });
    });
    intent
}

fn history(ui: &mut egui::Ui, props: &Props<'_>) -> Option<SeatIntent> {
    const SHOWN: usize = 5;
    let finished: Vec<&TimedNotice> = props
        .notices
        .iter()
        .filter(|n| {
            !n.active()
                && n.notice.seat_id == props.seat.id
                && !props.hidden_notices.contains(&n.notice.id)
        })
        .collect();
    if finished.is_empty() {
        return None;
    }
    let mut intent = None;
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(t::title("Fins de session récentes", 17.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if t::small_button(ui, "Effacer", t::Look::Plain).clicked() {
                    intent = Some(SeatIntent::ClearHistory(
                        finished.iter().map(|n| n.notice.id.clone()).collect(),
                    ));
                }
            });
        });
        for n in finished.iter().take(SHOWN) {
            ui.horizontal_wrapped(|ui| {
                views::badge(ui, &n.label(), n.color());
                ui.label(t::text(
                    format!(
                        "{}, « {} »",
                        views::short_time(&n.notice.created_at_utc),
                        n.notice.message
                    ),
                    13.5,
                    t::secondary(),
                ));
            });
        }
        if finished.len() > SHOWN {
            ui.label(t::text(
                format!("Et {} plus anciennes", finished.len() - SHOWN),
                13.0,
                t::faint(),
            ));
        }
    });
    intent
}

pub fn show(ui: &mut egui::Ui, props: Props<'_>) -> Option<Intent> {
    let mut intent = None;
    let mut back = false;
    let notice = active_notice_for(props.notices, &props.seat.id);
    let width = ui.available_width();
    let mut keep = |found: Option<SeatIntent>| {
        if found.is_some() {
            intent = found;
        }
    };
    ui.spacing_mut().item_spacing.y = 14.0;
    back |= t::button(
        ui,
        "Toutes les places",
        t::Look::Plain,
        0.0,
        36.0,
        t::title_font(14.0),
    )
    .clicked();
    let side = |ui: &mut egui::Ui, keep: &mut dyn FnMut(Option<SeatIntent>)| {
        ui.spacing_mut().item_spacing.y = GAP;
        if let Some(n) = notice {
            keep(countdown(ui, props.seat, n));
        }
        memory(ui, props.seat);
        keep(information(ui, &props));
    };
    let main = |ui: &mut egui::Ui, keep: &mut dyn FnMut(Option<SeatIntent>)| {
        ui.spacing_mut().item_spacing.y = GAP;
        keep(hero(ui, &props, notice));
        keep(actions(ui, &props, notice));
        keep(history(ui, &props));
    };
    if width >= 900.0 {
        let side_w = (width * 0.33).clamp(320.0, 420.0).floor();
        let main_w = width - side_w - GAP;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.allocate_ui_with_layout(vec2(main_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(main_w);
                main(ui, &mut keep);
            });
            ui.allocate_ui_with_layout(vec2(side_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(side_w);
                side(ui, &mut keep);
            });
        });
    } else {
        main(ui, &mut keep);
        side(ui, &mut keep);
    }
    if back {
        return Some(Intent::Back);
    }
    intent.map(Intent::Seat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vram_figures_follow_what_the_service_knows() {
        assert_eq!(
            vram_figures(Some(2048), 3072),
            ("2,0 sur 3,0 Go".into(), Some(2.0 / 3.0))
        );
        assert_eq!(vram_figures(None, 2048), ("2,0 Go réservés".into(), None));
        assert_eq!(vram_figures(Some(1024), 0), ("1,0 Go".into(), None));
    }
}
