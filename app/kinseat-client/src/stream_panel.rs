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
    profile: String,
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
const DRAWER_MARGIN: f32 = 12.0;
const DRAWER_INNER_W: f32 = DRAWER_W - DRAWER_MARGIN * 2.0;

fn fact(ui: &mut egui::Ui, label: &str, value: &str, width: f32, height: f32) {
    let display = if value.is_empty() { "—" } else { value };
    let pad = 10.0;
    let inner_w = (width - pad * 2.0).max(0.0);
    let inner_h = (height - pad * 2.0).max(0.0);
    let frame = egui::Frame::new()
        .fill(t::SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, t::BORDER))
        .corner_radius(10)
        .inner_margin(pad)
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(inner_w, inner_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_min_size(egui::vec2(inner_w, inner_h));
                    ui.set_max_size(egui::vec2(inner_w, inner_h));
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.add(egui::Label::new(t::text(label, 10.0, t::FAINT)).truncate());
                    ui.add(egui::Label::new(t::mono(display, 11.0, t::PRIMARY)).truncate());
                },
            );
        });
    if !value.is_empty() {
        frame.response.on_hover_text(value);
    }
}

/// Tiroir complet : corps défilant + pied fixé en bas, sur `inner_height` points.
fn draw(
    ui: &mut egui::Ui,
    snapshot: &Snapshot,
    actions: &std::sync::mpsc::Sender<stream_menu::Action>,
    inner_height: f32,
) {
    let footer = if snapshot.state.confirm_quit {
        150.0
    } else {
        90.0
    };
    ui.set_min_width(DRAWER_INNER_W);
    ui.set_max_width(DRAWER_INNER_W);
    ui.set_min_height(inner_height);
    ui.set_max_height(inner_height);
    let content_w = ui.available_width();
    let body = (inner_height - footer).max(120.0);
    egui::ScrollArea::vertical()
        .id_salt("stream-drawer-body")
        .max_height(body)
        .min_scrolled_height(body)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(content_w);
            ui.set_max_width(content_w);
            draw_body(ui, snapshot, actions, content_w);
        });
    ui.add_space(8.0);
    draw_footer(ui, snapshot, actions, content_w);
}

fn draw_body(
    ui: &mut egui::Ui,
    snapshot: &Snapshot,
    actions: &std::sync::mpsc::Sender<stream_menu::Action>,
    content_w: f32,
) {
    ui.allocate_ui_with_layout(
        egui::vec2(content_w, 28.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
            t::emblem(ui.painter(), rect);
            ui.label(t::title("Kinseat · Session", 16.0));
            if let Some(latency) = &snapshot.latency {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::Frame::new()
                        .fill(t::OK_SOFT)
                        .corner_radius(12)
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(t::mono(latency, 10.0, t::OK));
                        });
                });
            }
        },
    );
    ui.add_space(14.0);
    let gap = 8.0;
    let tile_w = (content_w - gap) / 2.0;
    let tile_h = 56.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        fact(ui, "Place", snapshot.name.as_str(), tile_w, tile_h);
        fact(ui, "PC hôte", snapshot.host.as_str(), tile_w, tile_h);
    });
    ui.add_space(gap);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        fact(ui, "Durée", snapshot.elapsed.as_str(), tile_w, tile_h);
        fact(ui, "Profil", snapshot.profile.as_str(), tile_w, tile_h);
    });
    ui.add_space(gap);
    if let Some(controllers) = &snapshot.controllers {
        fact(ui, "Manettes", controllers, content_w, 54.0);
        ui.add_space(12.0);
    } else {
        ui.add_space(4.0);
    }
    ui.label(t::text("ACTIONS RAPIDES", 10.0, t::FAINT));
    ui.add_space(6.0);
    for (title, key) in [
        ("Afficher les statistiques", b'S'),
        ("Libérer la souris", b'Z'),
        ("Plein écran / fenêtré", b'X'),
        ("Coller le presse-papiers", b'V'),
        ("Réduire", b'D'),
    ] {
        // Les libellés reflètent exactement les combinaisons injectées par send_shortcut.
        let shortcut = STREAM_SHORTCUTS
            .iter()
            .find(|(keys, _)| keys.ends_with(key as char))
            .map_or("", |(keys, _)| *keys);
        let row_inner_w = (content_w - 20.0).max(0.0);
        let frame = egui::Frame::new()
            .fill(t::SURFACE)
            .stroke(egui::Stroke::new(1.0_f32, t::BORDER))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(row_inner_w, 18.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label(t::text(title, 12.0, t::PRIMARY));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(t::mono(shortcut, 10.0, t::FAINT));
                        });
                    },
                );
            });
        if ui
            .interact(frame.response.rect, ui.id().with(key), egui::Sense::click())
            .clicked()
        {
            let _ = actions.send(stream_menu::Action::Key(key));
        }
        ui.add_space(4.0);
    }
    if ui
        .add_sized(
            [content_w, 28.0],
            egui::Button::new(t::text("Raccourcis clavier", 11.0, t::SECONDARY)),
        )
        .clicked()
    {
        let _ = actions.send(stream_menu::Action::Shortcuts);
    }
    if snapshot.state.shortcuts {
        for (keys, name) in STREAM_SHORTCUTS {
            ui.label(t::mono(format!("{keys}  {name}"), 10.0, t::SECONDARY));
        }
    }
}

fn draw_footer(
    ui: &mut egui::Ui,
    snapshot: &Snapshot,
    actions: &std::sync::mpsc::Sender<stream_menu::Action>,
    inner_w: f32,
) {
    if ui
        .add_sized(
            [inner_w, 38.0],
            egui::Button::new(t::text("Reprendre le jeu (Alt+K)", 13.0, t::ON_ACCENT))
                .fill(t::ACCENT)
                .corner_radius(10),
        )
        .clicked()
    {
        let _ = actions.send(stream_menu::Action::Resume);
    }
    ui.add_space(6.0);
    let quit = |ui: &mut egui::Ui, text: &str, action| {
        if ui
            .add_sized(
                [inner_w, 36.0],
                egui::Button::new(t::text(text, 12.0, t::ERR))
                    .fill(t::ERR_SOFT)
                    .stroke(egui::Stroke::new(1.0_f32, t::ERR.gamma_multiply(0.35)))
                    .corner_radius(10),
            )
            .clicked()
        {
            let _ = actions.send(action);
        }
    };
    if snapshot.state.confirm_quit {
        ui.label(t::text("Quitter ce flux ?", 12.0, t::ERR));
        quit(ui, "Confirmer la sortie", stream_menu::Action::Quit);
        if ui
            .add_sized([inner_w, 30.0], egui::Button::new("Annuler"))
            .clicked()
        {
            let _ = actions.send(stream_menu::Action::CancelQuit);
        }
    } else {
        quit(ui, "Quitter le flux", stream_menu::Action::ConfirmQuit);
    }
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
            ("Place démo".into(), "192.0.2.10:48100 (démo)".into())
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
                format!(
                    "{} (démo)",
                    stream_menu::duration(
                        self.stream_started
                            .map_or(Duration::ZERO, |start| start.elapsed())
                    )
                )
            } else {
                self.stream_started
                    .map(|start| stream_menu::duration(start.elapsed()))
                    .unwrap_or_default()
            },
            profile: if self.demo {
                "1920×1080 · 60 i/s · 40 Mb/s · HEVC · Fenêtré sans bordure (démo)".into()
            } else {
                stream_menu::profile(&self.settings)
            },
            latency: if self.demo {
                Some("18 ms (démo)".into())
            } else if self.latency_samples.is_empty() {
                None
            } else {
                Some(stream_menu::latency(
                    &self.latency_samples.iter().copied().collect::<Vec<_>>(),
                ))
            },
            controllers: if self.demo {
                Some("1 manette (démo)".into())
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
                stream_menu::Action::Shortcuts => self.panel.shortcuts = !self.panel.shortcuts,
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
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(20, 22, 28, 240))
                        .stroke(egui::Stroke::new(1.0_f32, t::BORDER_STRONG))
                        .corner_radius(16)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            draw(ui, &snapshot, &tx, screen.height() - 48.0);
                        });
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
                                    egui::Frame::new()
                                        .fill(Color32::from_rgba_unmultiplied(20, 22, 28, 240))
                                        .stroke(egui::Stroke::new(1.0_f32, t::BORDER_STRONG))
                                        .corner_radius(16)
                                        .inner_margin(12.0)
                                        .show(ui, |ui| {
                                            draw(ui, &snapshot, &tx, height - 48.0);
                                        });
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
