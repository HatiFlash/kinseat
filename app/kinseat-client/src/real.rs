use crate::{
    action, card,
    discovery::{self, Place},
    engine::{self, Engine, Event},
    game_tile, host_list_panel, inspector_value,
    join::{HostInfo, JoinParams, Phase},
    numeric_pad, pairing_stepper, panel_card, picker, pin_boxes, profile, profile_row, radar_panel,
    section, space, split_stage, text, theme as t, title, toggle, wide_button, Client, RadarHost,
    Screen, StepItem, StepState,
};

/// Champ de saisie d'un écran de profil (étiquette, aide, masque pour les codes).
fn field(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    hint: &str,
    secret: bool,
    limit: usize,
) -> egui::Response {
    text(ui, label, 14.0, t::SECONDARY);
    space(ui, 4.0);
    let response = ui.add_sized(
        [360.0, 36.0],
        egui::TextEdit::singleline(value)
            .password(secret)
            .hint_text(hint)
            .vertical_align(egui::Align::Center)
            .margin(egui::Margin::symmetric(10, 4))
            .char_limit(limit),
    );
    space(ui, 10.0);
    response
}
const MOONLIGHT_MISSING: &str = "Moonlight est introuvable : installe-le (Flatpak com.moonlight_stream.Moonlight ou AppImage) ou indique son chemin dans Paramètres.";
fn entered(ui: &egui::Ui, response: &egui::Response) -> bool {
    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}
fn feedback(ui: &mut egui::Ui, message: &Option<(bool, String)>) {
    if let Some((ok, message)) = message {
        text(ui, message, 13.0, if *ok { t::OK } else { t::ERR });
        space(ui, 8.0);
    }
}

impl Client {
    fn engine(&self) -> Option<Engine> {
        Engine::locate(&self.settings.engine_path)
    }
    /// Envoie la demande d'accès à l'Hôte ; l'appairage ne démarre qu'après son accord.
    fn request_access(&mut self, host: HostInfo) {
        if self.demo {
            self.notice = Some("Indisponible en démonstration".into());
            return;
        }
        if self.join.is_active() {
            return;
        }
        let Some(engine) = self.engine() else {
            self.notice = Some(MOONLIGHT_MISSING.into());
            return;
        };
        if profile::ensure_device_id(&mut self.settings) {
            self.persist();
        }
        let params = JoinParams {
            pseudo: self.settings.pseudo.clone(),
            device: profile::device_name(&self.settings),
            device_id: self.settings.device_id.clone(),
        };
        self.notice = None;
        self.join.start(host, params, engine);
        self.screen = Screen::Waiting;
    }
    /// Pose un état d'aperçu (PC fictif, aucun appel réseau) pour capturer un écran réel.
    pub fn preview_real(&mut self, screen: Screen) {
        let host = HostInfo {
            name: "KINSEAT-HOST".into(),
            address: "192.168.1.20".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            wake: None,
        };
        self.selected = Some(Place {
            name: host.name.clone(),
            address: host.address.clone(),
            port: 48100,
            session_access: None,
        });
        if self.settings.pseudo.is_empty() {
            self.settings.pseudo = "Yanis".into();
        }
        if screen == Screen::Profile {
            self.form.pseudo = "Yanis".into();
        }
        if screen == Screen::Waiting {
            self.join.phase = Some(Phase::Waiting);
            self.join.host = Some(host.clone());
            self.join.hosts.push(host);
        }
        self.return_to = Screen::Home;
        self.screen = screen;
    }
    fn start_stream(&mut self) {
        let (Some(engine), Some(place)) = (self.engine(), self.selected.clone()) else {
            self.notice = Some("Place ou moteur Moonlight indisponible.".into());
            return;
        };
        let args = crate::engine::stream_args(
            &place.host(),
            &self.settings.app_name,
            &self.settings,
            (self.device.screen.width, self.device.screen.height),
            self.device.screen.hz,
        );
        self.launching = true;
        self.notice = None;
        self.stop_tx = Some(crate::engine::stream(
            engine,
            place,
            args,
            self.events_tx.clone(),
        ));
    }
    fn poll(&mut self) {
        while let Ok(address) = self.found.try_recv() {
            discovery::remember(&mut self.addresses, address);
        }
        if self.screen == Screen::Search {
            self.join.schedule(&self.addresses);
        }
        self.watch_link();
        if let Some(notice) = self.join.poll_probes() {
            self.notice = Some(notice);
        }
        if let Some(place) = self.join.poll_phases() {
            self.settings.linked_place = Some(place.clone());
            self.settings.linked_uuid.clear();
            self.settings.linked_wake = None;
            self.link.reset();
            self.wake = Default::default();
            self.power = Default::default();
            self.selected = Some(place);
            self.notice = None;
            self.persist();
            self.screen = Screen::Home;
        }
        while let Ok(event) = self.events_rx.try_recv() {
            match event {
                // L'appairage est suivi par le flux de demande d'accès (join.rs).
                Event::Pair(_) => {}
                Event::Started(pid) => {
                    self.moonlight_pid = Some(pid);
                    self.stream_started = Some(std::time::Instant::now());
                    self.start_probe();
                    self.launching = false;
                    self.playing = true;
                    self.notice = None;
                }
                Event::Retrying(message) => {
                    self.moonlight_pid = None;
                    self.notice = Some(message);
                }
                Event::Terminated(message) => {
                    self.stop_panel();
                    self.link.reset();
                    self.launching = false;
                    self.playing = false;
                    self.stop_tx = None;
                    self.screen = Screen::Home;
                    self.notice = Some(message);
                }
                Event::Stopped(message) => {
                    self.stop_panel();
                    self.link.reset();
                    self.launching = false;
                    self.playing = false;
                    self.stop_tx = None;
                    self.notice = Some(message);
                }
            }
        }
    }
    /// Hors flux, vérifie que la place répond et suit le PC hôte s'il a changé d'adresse.
    fn watch_link(&mut self) {
        if self.screenshot.is_some()
            || self.playing
            || self.launching
            || self.screen != Screen::Home
        {
            return;
        }
        let Some(place) = self.selected.clone() else {
            return;
        };
        let Some(report) = self
            .link
            .poll(&place, &self.settings.linked_uuid, &self.addresses)
        else {
            return;
        };
        let mut changed = false;
        if let Some(uuid) = report.uuid.filter(|u| *u != self.settings.linked_uuid) {
            self.settings.linked_uuid = uuid;
            changed = true;
        }
        if report.wake.is_some() && report.wake != self.settings.linked_wake {
            self.settings.linked_wake = report.wake;
            changed = true;
        }
        if let Some(address) = report.moved_to {
            let mut moved = place;
            moved.address = address.clone();
            if let Some(access) = &mut moved.session_access {
                access.address = address.clone();
            }
            self.notice = Some(format!(
                "Le PC hôte a changé d'adresse ({address}) : la liaison a été mise à jour."
            ));
            self.settings.linked_place = Some(moved.clone());
            self.selected = Some(moved);
            changed = true;
        }
        if changed {
            self.persist();
        }
    }
    /// Cadence de réveil sans interaction : le PC du joueur sert d'abord au décodage du flux.
    fn idle_interval(&self) -> std::time::Duration {
        #[cfg(windows)]
        let waiting_for_window = self.moonlight_pid.is_some() && self.hook.is_none();
        #[cfg(not(windows))]
        let waiting_for_window = false;
        std::time::Duration::from_millis(
            if self.launching || waiting_for_window || self.join.is_active() {
                100
            } else {
                500
            },
        )
    }
    /// Programme Moonlight trouvé ; la recherche (dossiers, PATH) est refaite toutes les 3 s au plus.
    fn engine_program(&mut self) -> Option<std::path::PathBuf> {
        let path = self.settings.engine_path.clone();
        if let Some((at, seen, program)) = &self.engine_seen {
            if *seen == path && at.elapsed().as_secs() < 3 {
                return program.clone();
            }
        }
        let program = self.engine().map(|e| e.program);
        self.engine_seen = Some((std::time::Instant::now(), path, program.clone()));
        program
    }
    pub fn real_update(&mut self, ctx: &egui::Context) {
        self.poll();
        if self.updates.tick(ctx, self.settings.check_updates) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self
            .unsaved_since
            .is_some_and(|at| at.elapsed().as_millis() >= 600)
        {
            self.persist();
        }
        ctx.request_repaint_after(self.idle_interval());
        self.dock(ctx);
        self.top_bar(ctx);
        let screen = self.screen;
        let reduced = self.settings.reduced_motion;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(t::CANVAS))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("page")
                    .auto_shrink([false, false])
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
                                        Screen::Search => self.real_search(ui),
                                        Screen::Waiting => self.waiting_ui(ui),
                                        Screen::Home => self.real_home(ui),
                                        Screen::Settings => self.real_settings(ui),
                                        Screen::Profile => self.profile_ui(ui),
                                        Screen::Lock => self.lock_ui(ui),
                                        _ => self.screen = Screen::Search,
                                    }
                                    if let Some(notice) = &self.notice {
                                        if !(self.screen == Screen::Search
                                            && notice == MOONLIGHT_MISSING)
                                        {
                                            space(ui, 10.0);
                                            text(ui, notice, 13.0, t::ACCENT);
                                        }
                                    }
                                });
                            });
                        });
                        ui.add_space(24.0);
                    });
            });
        self.show_manual_modal(ctx);
    }
    fn real_search(&mut self, ui: &mut egui::Ui) {
        let hosts: Vec<RadarHost<'_>> = self
            .join
            .hosts
            .iter()
            .map(|h| RadarHost {
                name: &h.name,
                address: &h.address,
                latency_ms: None,
            })
            .collect();
        let selected = if hosts.is_empty() {
            None
        } else {
            self.selected_host_addr
                .as_deref()
                .and_then(|addr| hosts.iter().position(|h| h.address == addr))
                .or(Some(0))
        };
        let stacked = ui.ctx().screen_rect().width() < 900.0 || ui.available_width() < 720.0;
        if self.notice.as_deref() == Some(MOONLIGHT_MISSING) {
            feedback(ui, &Some((false, MOONLIGHT_MISSING.to_string())));
            space(ui, 8.0);
        }
        let reduced = self.settings.reduced_motion;
        let mut clicked_host = None;
        let mut open_manual = false;
        let mut request_idx = None;
        if stacked {
            let radar_out = radar_panel(ui, &hosts, selected, reduced);
            clicked_host = radar_out.clicked_host;
            open_manual = radar_out.open_manual;
            space(ui, 16.0);
            let list_out = host_list_panel(ui, &hosts, selected, reduced);
            if let Some(idx) = list_out.selected {
                clicked_host = Some(idx);
            }
            request_idx = list_out.request_idx;
        } else {
            let gap = 20.0;
            let col = ((ui.available_width() - gap) * 0.5).max(300.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.vertical(|ui| {
                    ui.set_width(col);
                    let radar_out = radar_panel(ui, &hosts, selected, reduced);
                    clicked_host = radar_out.clicked_host;
                    open_manual = radar_out.open_manual;
                });
                ui.add_space(gap);
                ui.vertical(|ui| {
                    ui.set_width(col);
                    let list_out = host_list_panel(ui, &hosts, selected, reduced);
                    if let Some(idx) = list_out.selected {
                        clicked_host = Some(idx);
                    }
                    request_idx = list_out.request_idx;
                });
            });
        }
        if let Some(host) = clicked_host.and_then(|idx| self.join.hosts.get(idx)) {
            self.selected_host_addr = Some(host.address.clone());
        }
        if open_manual {
            self.manual_entry = true;
            self.manual_modal.reset();
        }
        if let Some(host) = request_idx.and_then(|idx| self.join.hosts.get(idx).cloned()) {
            self.request_access(host);
        }
    }
    /// Attente de l'accord de l'Hôte, puis appairage (écran réel et démonstration).
    pub fn waiting_ui(&mut self, ui: &mut egui::Ui) {
        let (Some(host), Some(phase)) = (self.join.host.clone(), self.join.phase.clone()) else {
            self.screen = Screen::Search;
            return;
        };
        if matches!(phase, Phase::Cancelled) {
            self.screen = Screen::Search;
            return;
        }
        let heading = match &phase {
            Phase::Sending | Phase::Waiting => format!("Demande envoyée à {}", host.name),
            Phase::Pairing => format!("Demande acceptée par {}", host.name),
            Phase::Ready(_) => "Prêt à jouer".to_owned(),
            Phase::Refused => "Demande refusée".to_owned(),
            Phase::Expired => "Demande expirée".to_owned(),
            Phase::Failed(_) => "Demande interrompue".to_owned(),
            Phase::Cancelled => return,
        };
        let (s1_state, s1_detail) = match &phase {
            Phase::Sending => (StepState::Active, "Envoi de la demande…"),
            _ => (StepState::Done, "Canal chiffré établi"),
        };
        let (s2_state, s2_detail) = match &phase {
            Phase::Sending => (
                StepState::Pending,
                "En attente de validation sur le PC hôte",
            ),
            Phase::Waiting => (
                StepState::Active,
                "Quelqu'un doit cliquer sur Accepter sur le PC hôte.\nEn attente de validation…",
            ),
            Phase::Pairing | Phase::Ready(_) => (StepState::Done, "Accord reçu par le PC hôte"),
            Phase::Refused => (StepState::Error, "Le PC hôte a refusé la demande."),
            Phase::Expired => (StepState::Error, "La demande a expiré."),
            Phase::Failed(_) => (StepState::Done, "Accord reçu"),
            Phase::Cancelled => return,
        };
        let (s3_state, s3_detail): (StepState, &str) = match &phase {
            Phase::Pairing => (StepState::Active, "Échange du certificat unique en cours…"),
            Phase::Ready(_) => (StepState::Done, "Certificat unique enregistré"),
            Phase::Failed(msg) => (StepState::Error, msg.as_str()),
            _ => (StepState::Pending, "Certificat unique"),
        };
        let steps = [
            StepItem {
                title: "Connexion au PC",
                detail: s1_detail,
                state: s1_state,
            },
            StepItem {
                title: "Validation sur le PC hôte",
                detail: s2_detail,
                state: s2_state,
            },
            StepItem {
                title: "Appairage sécurisé",
                detail: s3_detail,
                state: s3_state,
            },
        ];
        let card_w = ui.available_width().min(580.0);
        let margin = ((ui.available_width() - card_w) * 0.5).max(0.0);
        ui.horizontal(|ui| {
            ui.add_space(margin);
            ui.vertical(|ui| {
                ui.set_width(card_w);
                panel_card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(t::mono("02 / DEMANDE D'ACCÈS", 11.5, t::ACCENT));
                    space(ui, 8.0);
                    title(ui, &heading);
                    ui.label(t::mono(
                        format!("{}  ·  {}", host.name, host.address),
                        12.5,
                        t::SECONDARY,
                    ));
                    space(ui, 18.0);
                    pairing_stepper(ui, &steps, self.settings.reduced_motion);
                    space(ui, 20.0);
                    ui.horizontal(|ui| {
                        if phase.is_active() {
                            if action(ui, "← Annuler (Échap)", false) {
                                self.join.cancel();
                                self.screen = Screen::Search;
                            }
                        } else {
                            if action(ui, "Réessayer", true) {
                                self.request_access(host.clone());
                            }
                            if action(ui, "← Annuler (Échap)", false) {
                                self.join.cancel();
                                self.screen = Screen::Search;
                            }
                        }
                    });
                });
            });
        });
    }
    /// Création du profil au premier lancement (écran réel et démonstration).
    pub fn profile_ui(&mut self, ui: &mut egui::Ui) {
        text(ui, "BIENVENUE", 12.0, t::ACCENT);
        space(ui, 12.0);
        title(ui, "Créer ton profil");
        text(
            ui,
            "Le pseudo est montré au PC hôte quand tu demandes l'accès.",
            15.0,
            t::SECONDARY,
        );
        space(ui, 20.0);
        let mut submit = false;
        let mut clicked = false;
        split_stage(
            ui,
            0.5,
            |ui| {
                text(ui, "03 / PROFIL JOUEUR", 12.0, t::ACCENT);
                section(ui, "Créer ton profil");
                text(ui, "Ton pseudo est montré au PC hôte.", 14.0, t::SECONDARY);
                field(
                    ui,
                    "Pseudo (obligatoire)",
                    &mut self.form.pseudo,
                    "Ton pseudo",
                    false,
                    24,
                );
                field(
                    ui,
                    "Code PIN (4 à 8 chiffres)",
                    &mut self.form.pin,
                    "Laisser vide : aucun code",
                    true,
                    8,
                );
                let confirm = field(
                    ui,
                    "Confirmer le code PIN",
                    &mut self.form.confirm,
                    "Retape le code",
                    true,
                    8,
                );
                submit = entered(ui, &confirm);
                feedback(ui, &self.form.message);
            },
            |ui| {
                section(ui, "Inspecteur de connexion");
                space(ui, 16.0);
                text(
                    ui,
                    "● Session prête",
                    18.0,
                    t::pulse(ui.ctx(), "Connecting", self.settings.reduced_motion, t::OK),
                );
                text(
                    ui,
                    "Sauvegardes et manettes isolées pour chaque joueur.",
                    14.0,
                    t::SECONDARY,
                );
                space(ui, 24.0);
                clicked = wide_button(ui, "Créer mon profil →", true);
            },
        );
        if submit || clicked {
            self.submit_profile();
        }
    }
    fn submit_profile(&mut self) {
        if self.demo {
            self.notice = Some("Indisponible en démonstration".into());
            return;
        }
        match profile::create_profile(
            &mut self.settings,
            &self.form.pseudo,
            &self.form.pin,
            &self.form.confirm,
        ) {
            Ok(()) => {
                self.form.clear_pins();
                self.form.message = None;
                self.notice = None;
                self.persist();
                self.screen = self.after_lock;
            }
            Err(e) => self.form.message = Some((false, e)),
        }
    }
    /// Code PIN demandé à l'ouverture quand il est défini.
    pub fn lock_ui(&mut self, ui: &mut egui::Ui) {
        text(ui, "CLIENT VERROUILLÉ", 12.0, t::ACCENT);
        space(ui, 12.0);
        let pseudo = if self.settings.pseudo.is_empty() {
            "joueur".to_owned()
        } else {
            self.settings.pseudo.clone()
        };
        title(ui, &format!("Bonjour {pseudo}"));
        text(
            ui,
            "Saisis ton code PIN pour ouvrir Kinseat.",
            15.0,
            t::SECONDARY,
        );
        space(ui, 20.0);
        let mut submit = false;
        let mut clicked = false;
        let mut pad_key = None;
        let count = self.form.current.len().clamp(4, 8);
        split_stage(
            ui,
            0.5,
            |ui| {
                section(ui, "Profil joueur");
                profile_row(ui, &pseudo, &self.settings.quality_label(), true, true);
            },
            |ui| {
                section(ui, "Inspecteur de connexion");
                text(
                    ui,
                    "Saisis ton code PIN pour ouvrir Kinseat.",
                    14.0,
                    t::SECONDARY,
                );
                pin_boxes(
                    ui,
                    &self.form.current,
                    count,
                    self.form.message.as_ref().is_some_and(|(ok, _)| !ok),
                );
                let edit = field(ui, "Code PIN", &mut self.form.current, "••••", true, 8);
                if !edit.has_focus() {
                    edit.request_focus();
                }
                submit = entered(ui, &edit);
                pad_key = numeric_pad(ui);
                feedback(ui, &self.form.message);
                clicked = wide_button(ui, &format!("Ouvrir l'espace de {pseudo} →"), true);
            },
        );
        if let Some(key) = pad_key {
            match key {
                "←" => {
                    self.form.current.pop();
                }
                "OK" => clicked = true,
                _ if self.form.current.len() < 8 => self.form.current.push_str(key),
                _ => {}
            }
        }
        submit |= clicked;
        let wait = self
            .form
            .blocked_until
            .map(|until| {
                until
                    .saturating_duration_since(std::time::Instant::now())
                    .as_secs()
            })
            .filter(|s| *s > 0);
        if let Some(seconds) = wait {
            self.form.message =
                Some((false, format!("Trop d'essais : réessaie dans {seconds} s.")));
        } else if self.form.blocked_until.take().is_some() {
            self.form.message = None;
        }
        if submit && wait.is_none() {
            if self.demo {
                self.notice = Some("Indisponible en démonstration".into());
            } else if profile::check_pin(&self.settings, &self.form.current) {
                self.form.clear_pins();
                self.form.message = None;
                self.form.failures = 0;
                self.screen = self.after_lock;
            } else {
                self.form.current.clear();
                self.form.message = Some((false, "Code PIN incorrect.".into()));
                self.form.failures += 1;
                let delay = profile::lock_delay(self.form.failures);
                if !delay.is_zero() {
                    self.form.blocked_until = Some(std::time::Instant::now() + delay);
                }
            }
        }
    }
    /// Carte « Profil » des Paramètres : pseudo, définir / changer / retirer le PIN.
    fn profile_card(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, "Profil");
            space(ui, 8.0);
            field(ui, "Pseudo", &mut self.form.pseudo, "Ton pseudo", false, 24);
            if action(ui, "Enregistrer le pseudo", false) {
                self.form.message =
                    match profile::change_pseudo(&mut self.settings, &self.form.pseudo) {
                        Ok(()) => Some((true, "Pseudo enregistré.".into())),
                        Err(e) => Some((false, e)),
                    };
            }
            space(ui, 14.0);
            let has_pin = profile::has_pin(&self.settings);
            text(
                ui,
                if has_pin {
                    "Code PIN : défini (demandé à l'ouverture)"
                } else {
                    "Code PIN : aucun"
                },
                14.0,
                t::SECONDARY,
            );
            space(ui, 8.0);
            if has_pin {
                field(
                    ui,
                    "Code PIN actuel",
                    &mut self.form.current,
                    "Code actuel",
                    true,
                    8,
                );
            }
            field(
                ui,
                "Nouveau code PIN (4 à 8 chiffres)",
                &mut self.form.pin,
                "Nouveau code",
                true,
                8,
            );
            field(
                ui,
                "Confirmer le nouveau code",
                &mut self.form.confirm,
                "Retape le code",
                true,
                8,
            );
            ui.horizontal(|ui| {
                if action(
                    ui,
                    if has_pin {
                        "Changer le code"
                    } else {
                        "Définir le code"
                    },
                    false,
                ) {
                    let result = profile::change_pin(
                        &mut self.settings,
                        &self.form.current,
                        &self.form.pin,
                        &self.form.confirm,
                    );
                    self.form.message = Some(match result {
                        Ok(()) => {
                            self.form.clear_pins();
                            (true, "Code PIN enregistré.".into())
                        }
                        Err(e) => (false, e),
                    });
                }
                if has_pin && action(ui, "Retirer le code", false) {
                    self.form.message = Some(
                        match profile::remove_pin(&mut self.settings, &self.form.current) {
                            Ok(()) => {
                                self.form.clear_pins();
                                (true, "Code PIN retiré.".into())
                            }
                            Err(e) => (false, e),
                        },
                    );
                }
            });
            space(ui, 8.0);
            feedback(ui, &self.form.message);
        });
    }
    fn real_home(&mut self, ui: &mut egui::Ui) {
        let Some(place) = self.selected.clone() else {
            self.screen = Screen::Search;
            return;
        };
        let game = if self.settings.app_name == "Desktop" {
            "Bureau Windows".to_owned()
        } else {
            self.settings.app_name.clone()
        };
        use crate::link::State;
        let stopped = self.link.state == State::SeatStopped;
        let off = self.link.state == State::Unreachable;
        let answers = stopped || matches!(self.link.state, State::Ready { .. });
        // Le joueur a demandé le PC pour jouer : sa place suit, sans second clic.
        if self.power.poll(answers) && stopped && !self.settings.linked_uuid.is_empty() {
            self.wake.begin(&place, &self.settings.linked_uuid);
        }
        self.wake
            .poll(matches!(self.link.state, State::Ready { .. }));
        let waking = self.wake.busy();
        let powering = self.power.busy();
        let can_power = off && !powering && self.settings.linked_wake.is_some();
        let power_error = self.power.error.clone().filter(|_| off);
        let mut power = false;
        let (status, advice) = if powering {
            (
                "Allumage du PC…".to_owned(),
                Some("Le PC hôte s’allume, cela peut prendre une à deux minutes."),
            )
        } else if can_power {
            (
                self.link.label(),
                Some("Le PC hôte est éteint, en veille, ou sur un autre réseau."),
            )
        } else if waking {
            (
                "Démarrage en cours…".to_owned(),
                Some("Ta place démarre, cela prend environ une demi-minute."),
            )
        } else {
            (self.link.label(), self.link.advice())
        };
        // Sans identifiant retenu, l'Hôte ne peut pas savoir de quelle place il s'agit.
        let can_wake = stopped && !waking && !self.settings.linked_uuid.is_empty();
        let wake_error = self.wake.error.clone().filter(|_| stopped);
        let mut wake = false;
        let version = self
            .link
            .host_version
            .as_deref()
            .and_then(|v| crate::link::version_advice(v, env!("CARGO_PKG_VERSION")));
        let quality = self.settings.quality_label();
        let reduced = self.settings.reduced_motion;
        let mut launch = false;
        let mut settings = false;
        let mut stop = false;
        split_stage(
            ui,
            0.58,
            |ui| {
                text(ui, "TA PLACE", 12.0, t::ACCENT);
                section(
                    ui,
                    &format!("ESPACE DE {}", self.settings.pseudo.to_uppercase()),
                );
                text(
                    ui,
                    format!("{} · {}", place.name, place.address),
                    13.0,
                    t::FAINT,
                );
                space(ui, 16.0);
                if game.is_empty() {
                    text(
                        ui,
                        "Aucun jeu configuré : voir Paramètres.",
                        14.0,
                        t::SECONDARY,
                    );
                } else {
                    ui.columns(2, |cols| {
                        game_tile(&mut cols[0], &game, None, true, reduced);
                    });
                }
            },
            |ui| {
                t::inspector_slide(ui, &game, reduced, |ui| {
                    section(ui, "Inspecteur de lancement");
                    space(ui, 12.0);
                    ui.label(t::title(
                        if game.is_empty() { "Aucun jeu" } else { &game },
                        23.0,
                    ));
                    ui.separator();
                    inspector_value(ui, "Place", &status);
                    inspector_value(ui, "Qualité flux", &quality);
                    if let Some(advice) = advice {
                        space(ui, 8.0);
                        text(
                            ui,
                            advice,
                            13.0,
                            if waking || powering {
                                t::SECONDARY
                            } else {
                                t::WARN
                            },
                        );
                    }
                    if let Some(error) = wake_error.as_ref().or(power_error.as_ref()) {
                        space(ui, 8.0);
                        text(ui, error, 13.0, t::ERR);
                    }
                    if let Some(version) = &version {
                        space(ui, 8.0);
                        text(ui, version, 13.0, t::WARN);
                    }
                    space(ui, 20.0);
                    if self.playing || self.launching {
                        stop = wide_button(ui, "Arrêter", false);
                    } else if can_wake {
                        wake = wide_button(ui, "Démarrer ma place", true);
                    } else if can_power {
                        power = wide_button(ui, "Allumer le PC hôte", true);
                    } else if !game.is_empty() && !waking && !powering {
                        launch = wide_button(ui, &format!("Lancer {game}"), true);
                    }
                    settings = wide_button(ui, "Régler qualité & audio", false);
                });
            },
        );
        if stop {
            if let Some(tx) = self.stop_tx.take() {
                let _ = tx.send(());
            }
        }
        if wake {
            self.wake.begin(&place, &self.settings.linked_uuid);
        }
        if power {
            if let Some(target) = self.settings.linked_wake.clone() {
                self.power.begin(target, &place.address);
            }
        }
        if launch {
            // La fenêtre a pu changer d'écran depuis le démarrage.
            self.device = crate::device::Device::detect(ui.ctx());
            self.start_stream();
        }
        if settings {
            self.return_to = Screen::Home;
            self.screen = Screen::Settings;
        }
    }
    fn real_settings(&mut self, ui: &mut egui::Ui) {
        text(ui, "PARAMÈTRES", 12.0, t::ACCENT);
        space(ui, 12.0);
        title(ui, "Paramètres");
        space(ui, 18.0);
        let before = self.settings.clone();
        ui.vertical(|ui| {
            let streaming = self.stream_started.is_some();
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                self.updates
                    .settings(ui, &mut self.settings.check_updates, streaming);
            });
            space(ui, 12.0);
            self.profile_card(ui);
            space(ui, 12.0);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                section(ui, "Vidéo");
                text(
                    ui,
                    format!(
                        "Écran de cet appareil : {} × {}, {} Hz{}",
                        self.device.screen.width,
                        self.device.screen.height,
                        self.device.screen.hz,
                        if self.device.hz_measured {
                            ""
                        } else {
                            " (estimation)"
                        }
                    ),
                    13.0,
                    t::SECONDARY,
                );
                let mut options = vec!["Automatique".to_owned(), "Personnalisée".to_owned()];
                options.extend(
                    crate::recommend::same_ratio_options(self.device.screen)
                        .iter()
                        .map(|(w, h)| format!("{w} × {h}")),
                );
                picker(
                    ui,
                    "Résolution",
                    &mut self.settings.resolution,
                    &options.iter().map(String::as_str).collect::<Vec<_>>(),
                );
                if self.settings.resolution == "Personnalisée" {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut self.settings.custom_width).range(640..=7680),
                        );
                        ui.add(
                            egui::DragValue::new(&mut self.settings.custom_height)
                                .range(360..=4320),
                        );
                    });
                }
                picker(
                    ui,
                    "Images/s",
                    &mut self.settings.fps,
                    &[
                        "Automatique",
                        "Fréquence écran",
                        "30",
                        "60",
                        "90",
                        "120",
                        "144",
                    ],
                );
                toggle(
                    ui,
                    "Débit automatique (Moonlight)",
                    &mut self.settings.automatic_bitrate,
                );
                if !self.settings.automatic_bitrate {
                    ui.add(egui::Slider::new(&mut self.settings.bitrate, 1..=150).text("Mb/s"));
                }
                picker(
                    ui,
                    "Codec",
                    &mut self.settings.codec,
                    &["Automatique", "H.264", "HEVC", "AV1"],
                );
                text(
                    ui,
                    crate::recommended_quality(self.device.screen, &self.settings.codec),
                    12.0,
                    t::OK,
                );
                picker(
                    ui,
                    "Décodeur",
                    &mut self.settings.decoder,
                    &["Automatique", "Matériel", "Logiciel"],
                );
                for (name, val) in [
                    ("HDR", &mut self.settings.hdr),
                    ("YUV 4:4:4", &mut self.settings.yuv444),
                    ("V-Sync", &mut self.settings.vsync),
                    (
                        "Images régulières (frame pacing)",
                        &mut self.settings.frame_pacing,
                    ),
                    (
                        "Adapter les réglages du jeu au flux",
                        &mut self.settings.game_optimization,
                    ),
                    (
                        "Garder l'écran allumé pendant le jeu",
                        &mut self.settings.keep_awake,
                    ),
                ] {
                    toggle(ui, name, val);
                }
            });
            space(ui, 12.0);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                section(ui, "Affichage & audio");
                picker(
                    ui,
                    "Mode",
                    &mut self.settings.display_mode,
                    &["Plein écran", "Fenêtré sans bordure", "Fenêtré"],
                );
                picker(
                    ui,
                    "Audio",
                    &mut self.settings.audio,
                    &["Stéréo", "5.1", "7.1"],
                );
                toggle(
                    ui,
                    "Couper le son quand la fenêtre passe en arrière-plan",
                    &mut self.settings.mute_focus,
                );
                toggle(
                    ui,
                    "Réduire les animations",
                    &mut self.settings.reduced_motion,
                );
            });
            space(ui, 12.0);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                section(ui, "Entrées & statistiques");
                picker(
                    ui,
                    "Touches système",
                    &mut self.settings.keyboard_capture,
                    &["Toujours", "En plein écran seulement", "Jamais"],
                );
                toggle(ui, "Souris absolue", &mut self.settings.remote_mouse);
                toggle(
                    ui,
                    "Manette en arrière-plan",
                    &mut self.settings.background_gamepad,
                );
                for (name, value) in [
                    ("Plusieurs manettes", &mut self.settings.multiple_gamepads),
                    (
                        "Inverser A/B et X/Y (manettes Nintendo)",
                        &mut self.settings.swap_gamepad,
                    ),
                    (
                        "Inverser les boutons de la souris",
                        &mut self.settings.invert_mouse,
                    ),
                    (
                        "Inverser le sens de défilement",
                        &mut self.settings.invert_scroll,
                    ),
                    (
                        "Statistiques de performance à l'écran",
                        &mut self.settings.osd,
                    ),
                    (
                        "Fermer le programme en quittant le flux",
                        &mut self.settings.quit_after,
                    ),
                ] {
                    toggle(ui, name, value);
                }
                #[cfg(windows)]
                picker(
                    ui,
                    "Raccourci du tiroir en jeu",
                    &mut self.settings.stream_menu_shortcut,
                    &["Alt+K", "Ctrl+Alt+Maj+K", "Désactivé"],
                );
            });
            space(ui, 12.0);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                section(ui, "Appareil");
                ui.horizontal(|ui| {
                    text(ui, "Nom de cet appareil", 14.0, t::SECONDARY);
                    ui.text_edit_singleline(&mut self.settings.device_name);
                });
                ui.horizontal(|ui| {
                    text(ui, "Application à lancer", 14.0, t::SECONDARY);
                    ui.text_edit_singleline(&mut self.settings.app_name);
                });
                ui.horizontal(|ui| {
                    text(ui, "Chemin Moonlight", 14.0, t::SECONDARY);
                    ui.text_edit_singleline(&mut self.settings.engine_path);
                });
                let engine = self.engine_program();
                text(
                    ui,
                    match engine {
                        Some(ref program) => format!("Moteur détecté : {}", program.display()),
                        None => "Moteur Moonlight non détecté".into(),
                    },
                    14.0,
                    if engine.is_some() { t::OK } else { t::ERR },
                );
                text(
                    ui,
                    format!(
                        "PC lié : {}",
                        self.settings
                            .linked_place
                            .as_ref()
                            .map(|p| p.host())
                            .unwrap_or_else(|| "Aucune".into())
                    ),
                    14.0,
                    t::SECONDARY,
                );
                space(ui, 10.0);
                if action(ui, "Oublier ce PC", false) {
                    self.settings.linked_place = None;
                    self.settings.linked_uuid.clear();
                    self.settings.linked_wake = None;
                    self.link.reset();
                    self.wake = Default::default();
                    self.power = Default::default();
                    self.selected = None;
                    self.return_to = Screen::Search;
                    self.screen = Screen::Search;
                }
            });
            space(ui, 12.0);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                section(ui, "À propos & journaux");
                text(
                    ui,
                    format!("Kinseat Client v{} · GPLv3", env!("CARGO_PKG_VERSION")),
                    14.0,
                    t::SECONDARY,
                );
                space(ui, 10.0);
                if action(ui, "Ouvrir les journaux", false) {
                    match engine::log_dir() {
                        Ok(dir) => {
                            #[cfg(windows)]
                            let result =
                                std::process::Command::new("explorer.exe").arg(dir).spawn();
                            #[cfg(not(windows))]
                            let result = std::process::Command::new("xdg-open").arg(dir).spawn();
                            if let Err(e) = result {
                                self.notice = Some(format!("Ouverture impossible : {e}"));
                            }
                        }
                        Err(e) => self.notice = Some(format!("Journaux indisponibles : {e}")),
                    }
                }
            });
        });
        if self.settings != before {
            // Écriture groupée : une frappe ou un curseur ne doit pas écrire à chaque image.
            self.unsaved_since = Some(std::time::Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;
    #[test]
    fn demande_sans_moonlight_laisse_une_erreur_visible() {
        let ctx = egui::Context::default();
        let mut c = Client::new(Screen::Search, 0, None, Session::Available, false, &ctx);
        c.settings.engine_path = "/introuvable/moonlight".into();
        let avant = c.screen;
        c.request_access(HostInfo {
            name: "PC".into(),
            address: "127.0.0.1".into(),
            version: "0".into(),
            wake: None,
        });
        assert_eq!(c.notice.as_deref(), Some(MOONLIGHT_MISSING));
        assert_eq!(c.screen, avant);
    }
}
