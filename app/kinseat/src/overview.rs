//! Vue d'ensemble Split-Stage : liste des places et charge hôte à gauche, inspecteur live à droite.
use std::collections::HashMap;

use crate::{notice, notice::TimedNotice, theme as t, views, LoadHistory};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Layout,
    Margin, Rect, Sense, Stroke, StrokeKind,
};
use kinseat_ipc::{Health, NoticePhase, Seat};

pub enum Intent {
    SelectSeat(String),
    Preview(String),
    Message(String),
    Notice5Min(String),
    CancelNotice(String),
    ConfirmClose(String),
    Start(String),
    AddSeat,
}

pub struct Props<'a> {
    pub health: &'a Health,
    pub seats: &'a [Seat],
    pub notices: &'a [TimedNotice],
    pub clients: &'a HashMap<String, Vec<String>>,
    pub selected_seat: Option<&'a str>,
    pub actions_pending: &'a HashMap<String, &'static str>,
    pub load_history: &'a LoadHistory,
    pub reduced: bool,
}

fn paint_truncated(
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

fn avatar_state_for(seat: &Seat, active_notice: Option<&TimedNotice>) -> t::AvatarState {
    if active_notice.is_some() {
        t::AvatarState::Notice
    } else if seat.status == "Streaming" {
        t::AvatarState::Playing
    } else {
        t::AvatarState::Idle
    }
}

fn active_notice_for<'a>(notices: &'a [TimedNotice], seat_id: &str) -> Option<&'a TimedNotice> {
    notices
        .iter()
        .find(|n| n.active() && n.notice.seat_id == seat_id)
}

fn seat_activity(seat: &Seat) -> String {
    if seat.status == "Streaming" {
        seat.launch_app
            .clone()
            .filter(|a| !a.trim().is_empty())
            .unwrap_or_else(|| "Sur le bureau".into())
    } else if seat.status == "Ready" {
        "En attente de connexion".into()
    } else {
        views::status(&seat.status).0.into()
    }
}

fn inspector_activity(seat: &Seat) -> String {
    if seat.status == "Streaming" {
        seat.launch_app
            .clone()
            .filter(|a| !a.trim().is_empty())
            .unwrap_or_else(|| "Sur le bureau".into())
    } else {
        seat_activity(seat)
    }
}

fn seat_device_label(clients: &HashMap<String, Vec<String>>, seat_id: &str) -> String {
    match clients.get(seat_id) {
        Some(list) if !list.is_empty() => list.join(", "),
        _ => "Aucun appareil".into(),
    }
}

fn host_load_summary(health: &Health) -> String {
    let mut parts = Vec::new();
    if let Some(cpu) = &health.cpu {
        parts.push(format!("CPU {}%", cpu.utilization_percent));
    }
    if let Some(gpu) = &health.gpu {
        parts.push(format!("GPU {}%", gpu.utilization_percent));
        if gpu.vram_total_mb > 0 {
            let used = gpu.vram_used_mb as f64 / 1024.0;
            let total = gpu.vram_total_mb as f64 / 1024.0;
            let vram = format!("VRAM {used:.1}/{total:.0} Go").replace('.', ",");
            parts.push(vram);
        }
    }
    if parts.is_empty() {
        "Indisponible".into()
    } else {
        parts.join(" · ")
    }
}

fn vram_tile_text(seat: &Seat) -> (String, Color32) {
    match (seat.vram_used_mb, seat.vram_budget_mb) {
        (Some(used), budget) if budget > 0 => {
            let u = used as f64 / 1024.0;
            let b = budget as f64 / 1024.0;
            let text = format!("{u:.1} / {b:.1} Go").replace('.', ",");
            let color = if seat.vram_over_budget {
                t::WARN
            } else {
                t::PRIMARY
            };
            (text, color)
        }
        (None, budget) if budget > 0 => {
            let b = budget as f64 / 1024.0;
            (format!("Budget {b:.1} Go").replace('.', ","), t::PRIMARY)
        }
        (Some(used), _) => {
            let u = used as f64 / 1024.0;
            (format!("{u:.1} Go").replace('.', ","), t::PRIMARY)
        }
        (None, _) => ("Indisponible".into(), t::FAINT),
    }
}

fn draw_dashed_rect(p: &egui::Painter, r: Rect, color: Color32) {
    let stroke = Stroke::new(1.0_f32, color);
    let mut x = r.left() + 6.0;
    while x < r.right() - 6.0 {
        let end = (x + 6.0).min(r.right() - 6.0);
        p.line_segment([pos2(x, r.top()), pos2(end, r.top())], stroke);
        p.line_segment([pos2(x, r.bottom()), pos2(end, r.bottom())], stroke);
        x += 12.0;
    }
    let mut y = r.top() + 6.0;
    while y < r.bottom() - 6.0 {
        let end = (y + 6.0).min(r.bottom() - 6.0);
        p.line_segment([pos2(r.left(), y), pos2(r.left(), end)], stroke);
        p.line_segment([pos2(r.right(), y), pos2(r.right(), end)], stroke);
        y += 12.0;
    }
}

fn draw_seat_row(
    ui: &mut egui::Ui,
    seat: &Seat,
    number: usize,
    selected: bool,
    active_notice: Option<&TimedNotice>,
    reduced: bool,
) -> Option<Intent> {
    let width = ui.available_width().max(220.0);
    let height = 74.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

    let id = ui.make_persistent_id(("overview-seat-row", &seat.id));
    let r = t::card_hover(ui, id.with("hover"), resp.hovered(), reduced, rect);
    let p = ui.painter();
    if selected {
        p.rect_filled(r, CornerRadius::same(14), t::SURFACE);
        p.rect_stroke(
            r,
            CornerRadius::same(14),
            Stroke::new(1.25_f32, t::ACCENT),
            StrokeKind::Inside,
        );
    }

    // Avatar monogramme 36 px à gauche
    let avatar_center = pos2(r.left() + 14.0 + 18.0, r.center().y);
    t::avatar(
        p,
        avatar_center,
        18.0,
        &seat.account_name,
        avatar_state_for(seat, active_notice),
    );

    // Pastille d'état à droite
    let (pill_label, pill_bg, pill_fg, pill_dot, pill_mono) = if let Some(n) = active_notice {
        (
            notice::clock(n.remaining()),
            t::WARN_SOFT,
            t::WARN,
            t::WARN,
            true,
        )
    } else if seat.status == "Streaming" {
        (
            "Joue".to_owned(),
            t::OK_SOFT,
            t::OK,
            t::pulse(ui.ctx(), &seat.status, reduced, t::OK),
            false,
        )
    } else if seat.status == "Ready" {
        ("Prêt".to_owned(), t::CANVAS, t::FAINT, t::FAINT, false)
    } else {
        let (label, color) = views::status(&seat.status);
        let bg = if color == t::ERR {
            t::ERR_SOFT
        } else if color == t::WARN {
            t::WARN_SOFT
        } else {
            t::CANVAS
        };
        (
            label.to_owned(),
            bg,
            color,
            t::pulse(ui.ctx(), &seat.status, reduced, color),
            false,
        )
    };

    let pill_font = if pill_mono {
        FontId::monospace(11.5)
    } else {
        FontId::proportional(11.5)
    };
    let pill_galley = p.layout_no_wrap(pill_label, pill_font, pill_fg);
    let pill_w = pill_galley.size().x + 26.0;
    let pill_h = 24.0;
    let pill_rect = Rect::from_min_size(
        pos2(r.right() - 14.0 - pill_w, r.center().y - pill_h * 0.5),
        vec2(pill_w, pill_h),
    );
    p.rect_filled(pill_rect, CornerRadius::same(99), pill_bg);
    p.circle_filled(
        pos2(pill_rect.left() + 10.0, pill_rect.center().y),
        3.5,
        pill_dot,
    );
    p.galley(
        pos2(
            pill_rect.left() + 18.0,
            pill_rect.center().y - pill_galley.size().y * 0.5,
        ),
        pill_galley,
        pill_fg,
    );

    // Résolution monospace discrète à gauche de la pastille (si la largeur le permet)
    let res_text = format!("{}×{}", seat.width, seat.height);
    let res_galley = p.layout_no_wrap(res_text, FontId::monospace(11.5), t::FAINT);
    let res_w = res_galley.size().x;
    let show_res = width >= 380.0;
    let right_reserved = if show_res {
        let res_x = pill_rect.left() - 12.0 - res_w;
        p.galley(
            pos2(res_x, r.center().y - res_galley.size().y * 0.5),
            res_galley,
            t::FAINT,
        );
        pill_w + 14.0 + 12.0 + res_w + 12.0
    } else {
        pill_w + 24.0
    };

    // Colonne texte centrale : nom + puce PLACE N, activité dessous
    let text_x = r.left() + 62.0;
    let text_w = (r.width() - 62.0 - right_reserved).max(60.0);

    let chip_galley = p.layout_no_wrap(
        format!("PLACE {number}"),
        FontId::monospace(10.0),
        t::SECONDARY,
    );
    let chip_w = chip_galley.size().x + 12.0;
    let chip_h = 18.0;
    let name_max_w = (text_w - chip_w - 8.0).max(40.0);
    let mut name_job = egui::text::LayoutJob::simple_singleline(
        seat.account_name.clone(),
        t::title_font(15.0),
        t::PRIMARY,
    );
    name_job.wrap = egui::text::TextWrapping::truncate_at_width(name_max_w);
    let name_galley = p.layout_job(name_job);
    let name_w = name_galley.size().x;
    let top_y = r.top() + 16.0;
    p.galley(pos2(text_x, top_y), name_galley, t::PRIMARY);

    let chip_rect = Rect::from_min_size(
        pos2(text_x + name_w + 8.0, top_y + 1.0),
        vec2(chip_w, chip_h),
    );
    p.rect_filled(chip_rect, CornerRadius::same(4), t::CANVAS);
    p.galley(
        pos2(
            chip_rect.left() + 6.0,
            chip_rect.center().y - chip_galley.size().y * 0.5,
        ),
        chip_galley,
        t::SECONDARY,
    );

    let activity = seat_activity(seat);
    paint_truncated(
        p,
        pos2(text_x, r.top() + 41.0),
        &activity,
        FontId::proportional(12.5),
        t::SECONDARY,
        text_w,
    );

    if resp.clicked() {
        Some(Intent::SelectSeat(seat.id.clone()))
    } else {
        None
    }
}

fn draw_add_free_seat_card(ui: &mut egui::Ui) -> bool {
    let width = ui.available_width().max(220.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 48.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(14), t::SURFACE);
    }
    draw_dashed_rect(
        p,
        rect.shrink(1.0),
        if resp.hovered() {
            t::ACCENT_BORDER
        } else {
            t::BORDER_STRONG
        },
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "+ Ajouter une place libre",
        FontId::proportional(13.0),
        if resp.hovered() {
            t::PRIMARY
        } else {
            t::SECONDARY
        },
    );
    resp.clicked()
}

fn draw_sparkline_tile(
    ui: &mut egui::Ui,
    label: &str,
    current: Option<u32>,
    samples: &[f32],
    color: Color32,
) {
    egui::Frame::new()
        .fill(t::SURFACE)
        .stroke(Stroke::new(1.0_f32, t::BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(t::text(label, 11.5, t::SECONDARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let value = current
                        .map(|v| format!("{v} %"))
                        .unwrap_or_else(|| "—".into());
                    let val_color = if current.is_some() {
                        t::PRIMARY
                    } else {
                        t::FAINT
                    };
                    ui.label(t::mono(value, 12.0, val_color));
                });
            });
            ui.add_space(6.0);
            let w = ui.available_width().max(40.0);
            let (rect, _) = ui.allocate_exact_size(vec2(w, 36.0), Sense::hover());
            if samples.is_empty() {
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Indisponible",
                    FontId::proportional(11.0),
                    t::FAINT,
                );
            } else {
                t::sparkline(ui.painter(), rect, samples, color);
            }
        });
}

fn draw_issues_banner(ui: &mut egui::Ui, issues: &[String]) {
    if issues.is_empty() {
        return;
    }
    ui.add_space(10.0);
    egui::Frame::new()
        .fill(t::WARN_SOFT)
        .stroke(Stroke::new(1.0_f32, t::WARN_BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (idx, message) in issues.iter().enumerate() {
                if idx > 0 {
                    ui.add_space(8.0);
                }
                let (title, advice) = views::issue(message);
                ui.label(t::text(title, 12.5, t::WARN));
                ui.label(t::text(advice, 11.5, t::SECONDARY));
            }
        });
}

fn draw_host_load(ui: &mut egui::Ui, health: &Health, history: &LoadHistory) {
    egui::Frame::new()
        .fill(t::PANEL)
        .stroke(Stroke::new(1.0_f32, t::BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(t::title("Charge PC hôte", 15.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(t::mono(host_load_summary(health), 12.0, t::SECONDARY));
                });
            });
            ui.add_space(12.0);

            let cpu_samples: Vec<f32> = history.cpu.iter().copied().collect();
            let gpu_samples: Vec<f32> = history.gpu.iter().copied().collect();
            let enc_samples: Vec<f32> = history.encoder.iter().copied().collect();

            let cpu_val = health.cpu.as_ref().map(|c| c.utilization_percent);
            let gpu_val = health.gpu.as_ref().map(|g| g.utilization_percent);
            let enc_val = health.gpu.as_ref().map(|g| g.encoder_utilization_percent);

            let cpu_color = if cpu_val.is_some_and(|v| v >= 85) {
                t::WARN
            } else {
                t::INFO
            };
            let gpu_color = if gpu_val.is_some_and(|v| v >= 90) {
                t::WARN
            } else {
                t::ACCENT
            };
            let enc_color = if enc_val.is_some_and(|v| v >= 90) {
                t::WARN
            } else {
                t::OK
            };

            let gap = 10.0;
            let avail = ui.available_width();
            if avail >= 340.0 {
                let tile_w = ((avail - gap * 2.0) / 3.0).floor().max(80.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.allocate_ui_with_layout(
                        vec2(tile_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(tile_w);
                            draw_sparkline_tile(ui, "CPU", cpu_val, &cpu_samples, cpu_color);
                        },
                    );
                    ui.allocate_ui_with_layout(
                        vec2(tile_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(tile_w);
                            draw_sparkline_tile(ui, "GPU", gpu_val, &gpu_samples, gpu_color);
                        },
                    );
                    ui.allocate_ui_with_layout(
                        vec2(tile_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(tile_w);
                            draw_sparkline_tile(ui, "Encodeur", enc_val, &enc_samples, enc_color);
                        },
                    );
                });
            } else {
                draw_sparkline_tile(ui, "CPU", cpu_val, &cpu_samples, cpu_color);
                ui.add_space(8.0);
                draw_sparkline_tile(ui, "GPU", gpu_val, &gpu_samples, gpu_color);
                ui.add_space(8.0);
                draw_sparkline_tile(ui, "Encodeur", enc_val, &enc_samples, enc_color);
            }

            draw_issues_banner(ui, &health.health.issues);
        });
}

fn draw_master(ui: &mut egui::Ui, props: &Props<'_>, selected_id: Option<&str>) -> Option<Intent> {
    let mut intent = None;

    // En-tête : titre + sous-titre + bouton primaire "+ Place"
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(t::title("Console de contrôle", 24.0));
            ui.add_space(2.0);
            ui.label(t::text(
                "Cliquez sur une place pour voir son détail et agir dessus",
                13.0,
                t::SECONDARY,
            ));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let btn = egui::Button::new(
                egui::RichText::new("+ Place")
                    .size(13.5)
                    .color(t::ON_ACCENT)
                    .family(t::title_family()),
            )
            .fill(t::ACCENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(92.0, 34.0));
            if ui.add(btn).clicked() {
                intent = Some(Intent::AddSeat);
            }
        });
    });
    ui.add_space(16.0);

    let total = (props.health.max_seats as usize).max(props.seats.len());
    if props.seats.is_empty() && total == 0 {
        views::empty(
            ui,
            "Aucune place configurée",
            "Aucune place n’est disponible. Vérifiez la configuration du service ; les places apparaîtront ici dès leur création.",
        );
    } else {
        for (i, seat) in props.seats.iter().enumerate() {
            let notice = active_notice_for(props.notices, &seat.id);
            let is_selected = selected_id == Some(seat.id.as_str());
            if let Some(action) = draw_seat_row(ui, seat, i + 1, is_selected, notice, props.reduced)
            {
                intent = Some(action);
            }
            ui.add_space(10.0);
        }
        if props.seats.len() < total {
            if draw_add_free_seat_card(ui) {
                intent = Some(Intent::AddSeat);
            }
            ui.add_space(10.0);
        }
    }

    ui.add_space(6.0);
    draw_host_load(ui, props.health, props.load_history);

    intent
}

fn draw_preview_thumbnail(ui: &mut egui::Ui, seat: &Seat) -> bool {
    let width = ui.available_width().max(180.0);
    let height = 145.0;
    let running = views::seat_running(&seat.status);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(width, height),
        if running {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let resp = if running {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
    let p = ui.painter();

    let tint = if running {
        t::member_color(&seat.account_name)
    } else {
        t::FAINT
    };
    let base_fill = t::CANVAS.lerp_to_gamma(tint, if resp.hovered() { 0.16 } else { 0.11 });
    p.rect_filled(rect, CornerRadius::same(12), base_fill);

    // Dégradé subtil en haut de la vignette (teinte member_color)
    let top_band = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + height * 0.55));
    p.rect_filled(
        top_band,
        CornerRadius {
            nw: 12,
            ne: 12,
            sw: 0,
            se: 0,
        },
        Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 28),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(
            1.0_f32,
            if resp.hovered() {
                t::ACCENT_BORDER
            } else {
                t::BORDER
            },
        ),
        StrokeKind::Inside,
    );

    let activity = inspector_activity(seat);
    let specs = format!("{}×{} · {} i/s", seat.width, seat.height, seat.fps);
    p.text(
        pos2(rect.center().x, rect.top() + 36.0),
        Align2::CENTER_CENTER,
        activity,
        t::title_font(16.0),
        t::PRIMARY,
    );
    p.text(
        pos2(rect.center().x, rect.top() + 62.0),
        Align2::CENTER_CENTER,
        specs,
        FontId::monospace(12.0),
        t::SECONDARY,
    );

    // Sans session ouverte il n'y a rien à montrer : ne pas proposer un aperçu voué à échouer.
    if !running {
        p.text(
            pos2(rect.center().x, rect.bottom() - 30.0),
            Align2::CENTER_CENTER,
            "Aperçu disponible quand la place est démarrée",
            FontId::proportional(12.0),
            t::FAINT,
        );
        return false;
    }

    let badge_text = "Cliquer pour ouvrir l'aperçu complet";
    let badge_galley = p.layout_no_wrap(
        badge_text.to_owned(),
        FontId::proportional(11.5),
        if resp.hovered() {
            t::ACCENT
        } else {
            t::PRIMARY
        },
    );
    let badge_w = (badge_galley.size().x + 24.0).min(rect.width() - 24.0);
    let badge_h = 28.0;
    let badge_rect = Rect::from_center_size(
        pos2(rect.center().x, rect.bottom() - 30.0),
        vec2(badge_w, badge_h),
    );
    p.rect_filled(badge_rect, CornerRadius::same(99), t::PANEL);
    p.rect_stroke(
        badge_rect,
        CornerRadius::same(99),
        Stroke::new(
            1.0_f32,
            if resp.hovered() {
                t::ACCENT_BORDER
            } else {
                t::BORDER_STRONG
            },
        ),
        StrokeKind::Inside,
    );
    p.galley(
        pos2(
            badge_rect.center().x - badge_galley.size().x * 0.5,
            badge_rect.center().y - badge_galley.size().y * 0.5,
        ),
        badge_galley,
        t::PRIMARY,
    );

    resp.clicked()
}

fn draw_telemetry_tile(
    ui: &mut egui::Ui,
    title: &str,
    value: &str,
    value_color: Color32,
    mono_value: bool,
    sub: Option<&str>,
) {
    egui::Frame::new()
        .fill(t::SURFACE)
        .stroke(Stroke::new(1.0_f32, t::BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(66.0);
            ui.label(t::text(title, 11.0, t::FAINT));
            ui.add_space(4.0);
            if mono_value {
                ui.label(t::mono(value, 14.0, value_color));
            } else {
                ui.label(
                    egui::RichText::new(value)
                        .size(14.0)
                        .color(value_color)
                        .family(t::title_family()),
                );
            }
            if let Some(sub) = sub {
                ui.add_space(2.0);
                ui.label(t::mono(sub, 11.0, t::FAINT));
            }
        });
}

fn draw_inspector(
    ui: &mut egui::Ui,
    props: &Props<'_>,
    seat: Option<&Seat>,
    min_height: f32,
) -> Option<Intent> {
    let key = seat.map(|s| s.id.as_str()).unwrap_or("");
    t::inspector_slide(ui, key, props.reduced, |ui| {
        let mut intent = None;
        egui::Frame::new()
            .fill(t::PANEL)
            .stroke(Stroke::new(1.0_f32, t::BORDER))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if min_height > 0.0 {
                    ui.set_min_height((min_height - 40.0).max(200.0));
                }

                let Some(seat) = seat else {
                    ui.add_space(48.0);
                    ui.vertical_centered(|ui| {
                        ui.label(t::title("Aucune place sélectionnée", 16.0));
                        ui.add_space(6.0);
                        ui.label(t::text(
                            "Ajoutez ou sélectionnez une place à gauche pour l'inspecter en direct.",
                            13.0,
                            t::SECONDARY,
                        ));
                    });
                    return;
                };

                let active_notice = active_notice_for(props.notices, &seat.id);
                let device = seat_device_label(props.clients, &seat.id);

                // En-tête : avatar + Inspecteur · <Nom> + appareil + bouton Œil
                ui.horizontal(|ui| {
                    let (av_rect, _) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
                    t::avatar(
                        ui.painter(),
                        av_rect.center(),
                        18.0,
                        &seat.account_name,
                        avatar_state_for(seat, active_notice),
                    );
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(t::title(
                            format!("Inspecteur · {}", seat.account_name),
                            16.0,
                        ));
                        ui.label(t::text(device, 12.0, t::SECONDARY));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !views::seat_running(&seat.status) {
                            return;
                        }
                        let (btn_rect, btn_resp) =
                            ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                        let btn_resp = btn_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Ouvrir l'aperçu en direct");
                        let p = ui.painter();
                        p.rect_filled(
                            btn_rect,
                            CornerRadius::same(8),
                            if btn_resp.hovered() {
                                t::HOVER
                            } else {
                                t::SURFACE
                            },
                        );
                        p.rect_stroke(
                            btn_rect,
                            CornerRadius::same(8),
                            Stroke::new(
                                1.0_f32,
                                if btn_resp.hovered() {
                                    t::BORDER_STRONG
                                } else {
                                    t::BORDER
                                },
                            ),
                            StrokeKind::Inside,
                        );
                        t::icon(
                            p,
                            btn_rect.shrink(8.0),
                            t::Icon::Eye,
                            if btn_resp.hovered() {
                                t::ACCENT
                            } else {
                                t::PRIMARY
                            },
                        );
                        if btn_resp.clicked() {
                            intent = Some(Intent::Preview(seat.id.clone()));
                        }
                    });
                });

                ui.add_space(16.0);
                if draw_preview_thumbnail(ui, seat) {
                    intent = Some(Intent::Preview(seat.id.clone()));
                }

                ui.add_space(14.0);
                // Grille 2 tuiles SURFACE : Connexion et VRAM
                let (conn_label, conn_color) = views::status(&seat.status);
                let conn_sub = if seat.session_id > 0 && views::seat_running(&seat.status) {
                    Some(format!("Session n° {}", seat.session_id))
                } else {
                    None
                };
                let (vram_text, vram_color) = vram_tile_text(seat);
                let vram_sub = seat
                    .graphics_profile
                    .as_deref()
                    .map(crate::graphics::profile_label);

                let gap = 10.0;
                let tile_w = ((ui.available_width() - gap) * 0.5).floor().max(100.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.allocate_ui_with_layout(
                        vec2(tile_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(tile_w);
                            draw_telemetry_tile(
                                ui,
                                "Connexion",
                                conn_label,
                                conn_color,
                                false,
                                conn_sub.as_deref(),
                            );
                        },
                    );
                    ui.allocate_ui_with_layout(
                        vec2(tile_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(tile_w);
                            draw_telemetry_tile(
                                ui,
                                "VRAM",
                                &vram_text,
                                vram_color,
                                true,
                                vram_sub,
                            );
                        },
                    );
                });

                // Bandeau préavis actif (uniquement si un préavis tourne)
                if let Some(n) = active_notice {
                    ui.add_space(14.0);
                    egui::Frame::new()
                        .fill(t::WARN_SOFT)
                        .stroke(Stroke::new(1.0_f32, t::WARN_BORDER))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(t::mono(
                                    format!("Fin dans {}", notice::clock(n.remaining())),
                                    13.0,
                                    t::WARN,
                                ));
                                if n.notice.phase != NoticePhase::Closing {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let cancel_btn = egui::Button::new(
                                            t::text("Annuler", 12.0, t::PRIMARY),
                                        )
                                        .fill(t::SURFACE)
                                        .stroke(Stroke::new(1.0_f32, t::WARN_BORDER))
                                        .corner_radius(CornerRadius::same(8))
                                        .min_size(vec2(74.0, 26.0));
                                        if ui.add(cancel_btn).clicked() {
                                            intent = Some(Intent::CancelNotice(seat.id.clone()));
                                        }
                                    });
                                }
                            });
                        });
                }

                if let Some(raw) = &seat.error_message {
                    ui.add_space(14.0);
                    views::seat_problem_banner(ui, raw);
                }

                // Pied séparé par un trait BORDER : 2 colonnes d'actions
                ui.add_space(18.0);
                let (sep_rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().line_segment(
                    [sep_rect.left_center(), sep_rect.right_center()],
                    Stroke::new(1.0_f32, t::BORDER),
                );
                ui.add_space(14.0);

                // Une place arrêtée ou en panne n'a pas de joueur à prévenir : une seule action utile.
                let busy = props.actions_pending.contains_key(&seat.id);
                if !views::seat_running(&seat.status) {
                    if views::seat_startable(&seat.status) {
                        if views::start_button(ui, busy, ui.available_width()) {
                            intent = Some(Intent::Start(seat.id.clone()));
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new());
                            ui.label(t::text(views::activity(seat), 13.0, t::SECONDARY));
                        });
                    }
                    return;
                }

                let btn_w = ((ui.available_width() - gap) * 0.5).floor().max(100.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let msg_btn = egui::Button::new(
                        egui::RichText::new("Envoyer un message")
                            .size(13.0)
                            .color(t::PRIMARY)
                            .family(FontFamily::Proportional),
                    )
                    .fill(t::SURFACE)
                    .stroke(Stroke::new(1.0_f32, t::BORDER))
                    .corner_radius(CornerRadius::same(8))
                    .min_size(vec2(btn_w, 36.0));
                    if ui.add(msg_btn).clicked() {
                        intent = Some(Intent::Message(seat.id.clone()));
                    }

                    if let Some(n) = active_notice {
                        let can_cancel = n.notice.phase != NoticePhase::Closing;
                        let cancel_btn = egui::Button::new(
                            egui::RichText::new("Annuler préavis")
                                .size(13.0)
                                .color(t::WARN),
                        )
                        .fill(t::WARN_SOFT)
                        .stroke(Stroke::new(1.0_f32, t::WARN_BORDER))
                        .corner_radius(CornerRadius::same(8))
                        .min_size(vec2(btn_w, 36.0));
                        if ui.add_enabled(can_cancel, cancel_btn).clicked() {
                            intent = Some(Intent::CancelNotice(seat.id.clone()));
                        }
                    } else {
                        let notice_btn = egui::Button::new(
                            egui::RichText::new("Préavis 5 min")
                                .size(13.0)
                                .color(t::WARN),
                        )
                        .fill(t::WARN_SOFT)
                        .stroke(Stroke::new(1.0_f32, t::WARN_BORDER))
                        .corner_radius(CornerRadius::same(8))
                        .min_size(vec2(btn_w, 36.0));
                        if ui.add(notice_btn).clicked() {
                            intent = Some(Intent::Notice5Min(seat.id.clone()));
                        }
                    }
                });
                if seat.session_id > 0 {
                    ui.add_space(10.0);
                    let close_btn = egui::Button::new(
                        egui::RichText::new("Fermer la session").size(13.0).color(t::ERR),
                    )
                    .fill(t::ERR_SOFT)
                    .stroke(Stroke::new(1.0_f32, t::ERR))
                    .corner_radius(CornerRadius::same(8))
;
                    // `add_sized` centre le libellé ; `min_size` seul le colle à gauche.
                    if ui
                        .add_sized(vec2(ui.available_width(), 36.0), close_btn)
                        .clicked()
                    {
                        intent = Some(Intent::ConfirmClose(seat.id.clone()));
                    }
                }
            });
        intent
    })
}

pub fn show(ui: &mut egui::Ui, props: Props<'_>) -> Option<Intent> {
    let width = ui.available_width().max(260.0);
    let selected_seat = props
        .selected_seat
        .and_then(|id| props.seats.iter().find(|s| s.id == id))
        .or_else(|| props.seats.first());
    let selected_id = selected_seat.map(|s| s.id.as_str());

    let mut intent = None;
    if width >= 900.0 {
        let gap = 16.0;
        let left_w = ((width - gap) * 0.58).floor();
        let right_w = (width - gap - left_w).max(260.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let left_resp =
                ui.allocate_ui_with_layout(vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_min_width(left_w);
                    ui.set_max_width(left_w);
                    draw_master(ui, &props, selected_id)
                });
            if left_resp.inner.is_some() {
                intent = left_resp.inner;
            }
            let inspector_min_h = left_resp.response.rect.height().max(460.0);
            let right_resp = ui.allocate_ui_with_layout(
                vec2(right_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(right_w);
                    ui.set_max_width(right_w);
                    draw_inspector(ui, &props, selected_seat, inspector_min_h)
                },
            );
            if right_resp.inner.is_some() {
                intent = right_resp.inner;
            }
        });
    } else {
        if let Some(action) = draw_master(ui, &props, selected_id) {
            intent = Some(action);
        }
        ui.add_space(16.0);
        if let Some(action) = draw_inspector(ui, &props, selected_seat, 0.0) {
            intent = Some(action);
        }
    }
    intent
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_load_summary_formats_demo_health() {
        let (health, _) = crate::demo::data();
        let summary = host_load_summary(&health);
        assert!(summary.contains("CPU 78%"));
        assert!(summary.contains("GPU 62%"));
        assert!(summary.contains("VRAM 6,2/10 Go"));
    }

    #[test]
    fn vram_tile_uses_real_seat_fields() {
        let (_, seats) = crate::demo::data();
        let (camille, _) = vram_tile_text(&seats[0]);
        assert_eq!(camille, "2,0 / 3,0 Go");
        let (lea, _) = vram_tile_text(&seats[2]);
        assert_eq!(lea, "Budget 2,0 Go");
    }
}
