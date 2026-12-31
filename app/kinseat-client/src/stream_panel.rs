use crate::{stream_menu, theme as t, Client, Screen, STREAM_SHORTCUTS};
use egui::Color32;
use std::{
    net::{TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

#[derive(Clone)]
struct Snapshot {
    name: String,
    host: String,
    elapsed: String,
    profile: Vec<(&'static str, String)>,
    latency: Option<String>,
    controllers: Option<String>,
    reduced_motion: bool,
    state: stream_menu::Panel,
}

// Le progrès vit sur le viewport racine : le viewport natif peut être détruit entre deux images.
#[derive(Clone)]
struct DrawerMotion {
    from: f32,
    progress: f32,
    target: bool,
    started: Instant,
}

fn drawer_progress(ctx: &egui::Context, open: bool, reduced: bool) -> f32 {
    let now = Instant::now();
    let progress = ctx.data_mut(|data| {
        let motion =
            data.get_temp_mut_or_insert_with(egui::Id::new("stream-drawer-motion"), || {
                DrawerMotion {
                    from: 0.0,
                    progress: 0.0,
                    target: false,
                    started: now,
                }
            });
        if reduced {
            motion.progress = if open { 1.0 } else { 0.0 };
            motion.from = motion.progress;
            motion.target = open;
        } else {
            if motion.target != open {
                motion.from = motion.progress;
                motion.started = now;
                motion.target = open;
            }
            let fraction = (now.duration_since(motion.started).as_secs_f32() / 0.260).min(1.0);
            motion.progress = motion.from
                + ((if open { 1.0 } else { 0.0 }) - motion.from) * t::ease_out_cubic(fraction);
        }
        motion.progress
    });
    if (progress - if open { 1.0 } else { 0.0 }).abs() > 0.001 {
        ctx.request_repaint();
    }
    progress
}

const DRAWER_W: f32 = 340.0;
const GAP: f32 = 12.0;

/// « Nom / valeur » dans une petite bulle avec son pictogramme.
fn figure(ui: &mut egui::Ui, kind: t::Glyph, color: Color32, label: &str, value: &str, unit: &str) {
    let width = (ui.available_width() - GAP) * 0.5;
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(width.max(150.0), 96.0), egui::Sense::hover());
    let p = ui.painter();
    t::paint_bubble(p, rect, 20, 0.0);
    let badge =
        egui::Rect::from_min_size(rect.min + egui::vec2(14.0, 14.0), egui::Vec2::splat(28.0));
    t::glyph_badge(p, badge, kind, color);
    p.text(
        egui::pos2(badge.right() + 10.0, badge.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        t::secondary(),
    );
    let number = p.text(
        rect.left_bottom() + egui::vec2(15.0, -12.0),
        egui::Align2::LEFT_BOTTOM,
        value,
        t::title_font(24.0),
        t::primary(),
    );
    p.text(
        number.right_bottom() + egui::vec2(6.0, -4.0),
        egui::Align2::LEFT_BOTTOM,
        unit,
        egui::FontId::proportional(13.5),
        t::secondary(),
    );
}

/// Bouton rond avec son nom dessous.
fn round_action(ui: &mut egui::Ui, width: f32, kind: t::Glyph, label: &str, hint: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 80.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let circle = egui::Rect::from_center_size(
        rect.center_top() + egui::vec2(0.0, 28.0),
        egui::Vec2::splat(52.0),
    );
    let p = ui.painter();
    t::paint_raised(p, circle, 26.0);
    if response.hovered() || response.has_focus() {
        p.circle_filled(circle.center(), 26.0, t::accent_soft());
    }
    t::glyph(p, circle.shrink(15.0), kind, t::primary());
    p.text(
        rect.center_bottom() - egui::vec2(0.0, 2.0),
        egui::Align2::CENTER_BOTTOM,
        label,
        egui::FontId::proportional(12.5),
        t::primary(),
    );
    response
        .on_hover_text(hint)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Menu en jeu : des bulles posées sur l'image, sans panneau derrière.
fn draw(
    ui: &mut egui::Ui,
    snapshot: &Snapshot,
    actions: &std::sync::mpsc::Sender<stream_menu::Action>,
    height: f32,
) {
    ui.set_width(DRAWER_W);
    egui::ScrollArea::vertical()
        .id_salt("stream-drawer")
        .max_height(height)
        .min_scrolled_height(height)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            // Marge intérieure : l'ombre des bulles n'est pas coupée par la zone défilante.
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(DRAWER_W - 20.0);
                    ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
                    draw_bubbles(ui, snapshot, actions);
                });
        });
}

fn draw_bubbles(
    ui: &mut egui::Ui,
    snapshot: &Snapshot,
    actions: &std::sync::mpsc::Sender<stream_menu::Action>,
) {
    let send = |action| {
        let _ = actions.send(action);
    };
    t::bubble().inner_margin(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(42.0), egui::Sense::hover());
            t::avatar(
                ui.painter(),
                rect.center(),
                21.0,
                &snapshot.name,
                t::AvatarState::Idle,
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(egui::Label::new(t::title(&snapshot.name, 17.0)).truncate());
                ui.add(egui::Label::new(t::text(&snapshot.host, 13.0, t::secondary())).truncate());
            });
        });
        ui.add_space(4.0);
        let width = ui.available_width();
        if t::button(
            ui,
            "Reprendre le jeu",
            t::Look::Primary,
            width,
            44.0,
            t::title_font(15.5),
        )
        .clicked()
        {
            send(stream_menu::Action::Resume);
        }
    });
    ui.horizontal(|ui| {
        let (value, unit) = snapshot
            .latency
            .as_deref()
            .and_then(|l| l.split_once(' '))
            .unwrap_or(("…", ""));
        figure(ui, t::Glyph::Bolt, t::ENCODER, "Réponse", value, unit);
        figure(
            ui,
            t::Glyph::Clock,
            t::MEMORY,
            "Durée",
            &snapshot.elapsed,
            "",
        );
    });
    t::bubble().inner_margin(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        for (label, value) in &snapshot.profile {
            t::fact(ui, label, value);
        }
        if let Some(controllers) = &snapshot.controllers {
            t::fact(ui, "Manettes", controllers);
        }
    });
    t::bubble().inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 10.0);
        let width = (ui.available_width() / 5.0).floor();
        ui.horizontal(|ui| {
            for (kind, label, key) in [
                (t::Glyph::Stats, "Stats", b'S'),
                (t::Glyph::Mouse, "Souris", b'Z'),
                (t::Glyph::Expand, "Écran", b'X'),
                (t::Glyph::Clipboard, "Coller", b'V'),
                (t::Glyph::Minimize, "Réduire", b'D'),
            ] {
                // Les infobulles reprennent les combinaisons injectées par send_shortcut.
                let hint = STREAM_SHORTCUTS
                    .iter()
                    .find(|(keys, _)| keys.ends_with(key as char))
                    .map_or_else(String::new, |(keys, name)| format!("{name}\n{keys}"));
                if round_action(ui, width, kind, label, &hint) {
                    send(stream_menu::Action::Key(key));
                }
            }
        });
    });
    t::bubble().inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let width = ui.available_width();
        let font = t::title_font(14.5);
        if snapshot.state.confirm_quit {
            ui.label(t::text("Quitter la partie ?", 14.5, t::primary()));
            ui.horizontal(|ui| {
                let half = (width - GAP) * 0.5;
                if t::button(ui, "Rester", t::Look::Plain, half, 42.0, font.clone()).clicked() {
                    send(stream_menu::Action::CancelQuit);
                }
                if t::button(ui, "Quitter", t::Look::Danger, half, 42.0, font).clicked() {
                    send(stream_menu::Action::Quit);
                }
            });
        } else if t::button(ui, "Quitter la partie", t::Look::Danger, width, 42.0, font).clicked() {
            send(stream_menu::Action::ConfirmQuit);
        }
    });
}

impl Client {
    pub(crate) fn start_probe(&mut self) {
        let Some(place) = self.selected.as_ref() else {
            return;
        };
        let addr = place.host();
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                let sample = addr.to_socket_addrs().ok().and_then(|mut addresses| {
                    addresses.find_map(|address| {
                        let started = Instant::now();
                        TcpStream::connect_timeout(&address, Duration::from_millis(800))
                            .ok()
                            .map(|_| started.elapsed().as_millis() as u32)
                    })
                });
                if tx.send(sample).is_err() {
                    break;
                }
                for _ in 0..20 {
                    if flag.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
        self.probe_stop = Some(stop);
        self.latency_rx = Some(rx);
        self.latency_samples.clear();
    }
    pub(crate) fn stop_panel(&mut self) {
        self.panel.close();
        self.moonlight_pid = None;
        self.stream_started = None;
        if let Some(flag) = self.probe_stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.latency_rx = None;
        self.latency_samples.clear();
        #[cfg(windows)]
        {
            self.hook = None;
            self.shortcut_rx = None;
        }
    }
    fn snapshot(&self) -> Snapshot {
        let (name, host) = if self.demo {
            ("Yanis".into(), "PC du salon".into())
        } else {
            self.selected
                .as_ref()
                .map(|p| (p.name.clone(), p.host()))
                .unwrap_or_else(|| (String::new(), String::new()))
        };
        Snapshot {
            name,
            host,
            elapsed: if self.demo {
                stream_menu::duration(
                    self.stream_started
                        .map_or(Duration::ZERO, |start| start.elapsed()),
                )
                .to_string()
            } else {
                self.stream_started
                    .map(|start| stream_menu::duration(start.elapsed()))
                    .unwrap_or_default()
            },
            profile: stream_menu::profile(&self.settings),
            latency: if self.demo {
                Some("4 ms".into())
            } else if self.latency_samples.is_empty() {
                None
            } else {
                Some(stream_menu::latency(
                    &self.latency_samples.iter().copied().collect::<Vec<_>>(),
                ))
            },
            controllers: if self.demo {
                Some("1 connectée".into())
            } else {
                None
            },
            reduced_motion: self.settings.reduced_motion,
            state: self.panel.clone(),
        }
    }
    pub(crate) fn update_panel(&mut self, ctx: &egui::Context) {
        #[cfg(windows)]
        if let Some(pid) = self.moonlight_pid {
            let window = crate::stream_windows::moonlight_window(pid);
            if !window.is_null()
                && self.settings.stream_menu_shortcut != "Désactivé"
                && self.hook.is_none()
            {
                let (tx, rx) = std::sync::mpsc::channel();
                self.shortcut_rx = Some(rx);
                self.hook = crate::stream_windows::ShortcutHook::start(
                    pid,
                    &self.settings.stream_menu_shortcut,
                    tx,
                    ctx.clone(),
                );
            }
        }
        #[cfg(windows)]
        let toggles = self
            .shortcut_rx
            .as_ref()
            .map_or(0, |rx| rx.try_iter().count());
        #[cfg(windows)]
        for _ in 0..toggles {
            if self.panel.open {
                self.close_panel();
            } else {
                self.panel.toggle();
                #[cfg(windows)]
                crate::engine::diagnostic("panneau ouvert");
            }
        }
        if let Some(rx) = &self.latency_rx {
            while let Ok(sample) = rx.try_recv() {
                if let Some(ms) = sample {
                    self.latency_samples.push_back(ms);
                    if self.latency_samples.len() > 5 {
                        self.latency_samples.pop_front();
                    }
                } else {
                    self.latency_samples.clear();
                }
            }
        }
        while let Ok(action) = self.panel_rx.try_recv() {
            match action {
                stream_menu::Action::Resume => self.close_panel(),
                stream_menu::Action::ConfirmQuit => self.panel.confirm_quit = true,
                stream_menu::Action::CancelQuit => self.panel.confirm_quit = false,
                stream_menu::Action::Key(key) => {
                    // D'abord fermer le panneau (retire le crochet et rend le focus à Moonlight),
                    // ensuite seulement injecter le raccourci.
                    self.close_panel();
                    #[cfg(windows)]
                    if let Some(pid) = self.moonlight_pid {
                        // Exécuter hors du thread UI pour éviter de geler l'interface pendant
                        // la remise du focus et l'injection du raccourci (300 ms à 1,3 s).
                        std::thread::spawn(move || {
                            if key == b'Z' {
                                let _ = crate::stream_windows::release_mouse(pid);
                            } else {
                                let _ = crate::stream_windows::send_shortcut(pid, key as u16);
                            }
                        });
                    }
                    #[cfg(not(windows))]
                    let _ = key;
                }
                stream_menu::Action::Quit => {
                    #[cfg(windows)]
                    if let Some(pid) = self.moonlight_pid {
                        let _ = crate::stream_windows::send_shortcut(pid, b'Q' as u16);
                    }
                    if let Some(tx) = self.stop_tx.take() {
                        let _ = tx.send(());
                    }
                    self.close_panel();
                    self.screen = Screen::Home;
                }
            }
        }
        let snapshot = self.snapshot();
        let progress = drawer_progress(
            ctx,
            self.panel.open,
            snapshot.reduced_motion || (self.demo && self.screenshot.is_some()),
        );
        if progress <= 0.0 && !self.panel.open {
            return;
        }
        let tx = self.panel_tx.clone();
        if self.demo {
            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("stream-menu-demo"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(
                    screen.right() - 352.0 + (1.0 - progress) * 340.0,
                    screen.top() + 12.0,
                ))
                .show(ctx, |ui| {
                    draw(ui, &snapshot, &tx, screen.height() - 48.0);
                });
            return;
        }
        #[cfg(windows)]
        if let Some(pid) = self.moonlight_pid {
            let moonlight = crate::stream_windows::moonlight_window(pid);
            if let Some((_left, top, right, bottom)) =
                crate::stream_windows::monitor_rect(moonlight)
            {
                let scale = ctx.pixels_per_point();
                let width = 364.0;
                let height = (bottom - top) as f32 / scale;
                let builder = egui::ViewportBuilder::default()
                    .with_title("Kinseat — flux")
                    .with_decorations(false)
                    .with_transparent(true)
                    .with_always_on_top()
                    .with_active(false)
                    .with_resizable(false)
                    .with_inner_size([width, height])
                    .with_position([right as f32 / scale - width, top as f32 / scale]);
                let id = egui::ViewportId::from_hash_of("kinseat-stream-panel");
                // Le viewport ne disparaît qu'après la sortie ; le hook est libéré dès
                // close_panel, afin de rendre le focus au jeu avant le prochain raccourci.
                ctx.show_viewport_immediate(id, builder, move |child, _| {
                    if snapshot.state.open && child.input(|i| i.key_pressed(egui::Key::Escape)) {
                        let _ = tx.send(stream_menu::Action::Resume);
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(Color32::TRANSPARENT))
                        .show(child, |ui| {
                            egui::Area::new(egui::Id::new("stream-drawer"))
                                .fixed_pos(egui::pos2(12.0 + (1.0 - progress) * 340.0, 12.0))
                                .show(child, |ui| {
                                    draw(ui, &snapshot, &tx, height - 48.0);
                                });
                            let _ = ui;
                        });
                });
                if self.panel.open {
                    if let Some(hook) = &self.hook {
                        if !hook.set_panel(crate::stream_windows::panel_window()) {
                            ctx.request_repaint_after(Duration::from_millis(50));
                        }
                    }
                }
            } else {
                self.close_panel();
                self.notice = Some("Fenêtre Moonlight introuvable".into());
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (snapshot, tx);
        }
        let _ = ctx;
    }
    fn close_panel(&mut self) {
        self.panel.close();
        #[cfg(windows)]
        if let Some(pid) = self.moonlight_pid {
            if let Some(hook) = &self.hook {
                hook.set_panel(std::ptr::null_mut());
            }
            if !crate::stream_windows::focus_moonlight(pid) {
                self.notice = Some("Impossible de rendre le focus à Moonlight".into());
            }
        }
    }
}
