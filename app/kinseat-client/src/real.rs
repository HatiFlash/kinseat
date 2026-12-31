use crate::{
    arrival::{self, StepState},
    discovery::{self, Place},
    engine::{Engine, Event},
    join::{HostInfo, JoinParams, Phase},
    profile, space, text, theme as t, Client, Screen,
};

const MOONLIGHT_MISSING: &str = "Moonlight est introuvable : installe-le (Flatpak com.moonlight_stream.Moonlight ou AppImage) ou indique son chemin dans Paramètres.";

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
    pub(crate) fn engine_program(&mut self) -> Option<std::path::PathBuf> {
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
        self.paint_background(ctx);
        self.top_bar(ctx);
        let screen = self.screen;
        let reduced = self.settings.reduced_motion;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("page")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let width = (ui.available_width() - 64.0).clamp(560.0, 1120.0);
                        let margin = (ui.available_width() - width).max(0.0) / 2.0;
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add_space(margin);
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                t::page_transition(ui, screen, reduced, |ui| {
                                    match self.screen {
                                        Screen::Search => self.real_search(ui),
                                        Screen::Waiting => self.waiting_ui(ui),
                                        Screen::Home => self.real_home(ui),
                                        Screen::Settings => self.settings_ui(ui),
                                        Screen::Profile => self.profile_ui(ui),
                                        Screen::Lock => self.lock_ui(ui),
                                        _ => self.screen = Screen::Search,
                                    }
                                    if let Some(notice) = &self.notice {
                                        // L'accueil l'affiche dans sa propre bulle.
                                        if self.screen != Screen::Home
                                            && !(self.screen == Screen::Search
                                                && notice == MOONLIGHT_MISSING)
                                        {
                                            space(ui, 10.0);
                                            text(ui, notice, 13.0, t::accent());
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
        let computers: Vec<arrival::Computer<'_>> = self
            .join
            .hosts
            .iter()
            .map(|h| arrival::Computer {
                name: &h.name,
                address: &h.address,
            })
            .collect();
        let warning = self.notice.as_deref().filter(|n| *n == MOONLIGHT_MISSING);
        match arrival::search(ui, &self.settings.pseudo, &computers, warning) {
            Some(arrival::SearchChoice::Ask(index)) => {
                if let Some(host) = self.join.hosts.get(index).cloned() {
                    self.request_access(host);
                }
            }
            Some(arrival::SearchChoice::Manual) => {
                self.manual_entry = true;
                self.manual_modal.reset();
            }
            None => {}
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
            Phase::Sending | Phase::Waiting => "On attend une réponse",
            Phase::Pairing => "C'est accepté",
            Phase::Ready(_) => "Prêt à jouer",
            Phase::Refused => "Demande refusée",
            Phase::Expired => "Personne n'a répondu",
            Phase::Failed(_) => "La liaison a échoué",
            Phase::Cancelled => return,
        };
        let sent = match &phase {
            Phase::Sending => (StepState::Active, "Envoi en cours."),
            _ => (StepState::Done, "Le PC a bien reçu ta demande."),
        };
        let accepted = match &phase {
            Phase::Sending => (
                StepState::Pending,
                "Sur le PC hôte, par la personne qui le gère.",
            ),
            Phase::Waiting => (
                StepState::Active,
                "Quelqu'un doit cliquer sur « Accepter » dans Kinseat Hôte.",
            ),
            Phase::Refused => (StepState::Error, "Le PC hôte a dit non."),
            Phase::Expired => (
                StepState::Error,
                "La demande a expiré. Préviens la personne près du PC, puis réessaie.",
            ),
            _ => (StepState::Done, "Le PC hôte a dit oui."),
        };
        let linked = match &phase {
            Phase::Pairing => (StepState::Active, "Quelques secondes."),
            Phase::Ready(_) => (StepState::Done, "La prochaine fois, ce sera direct."),
            Phase::Failed(message) => (StepState::Error, message.as_str()),
            _ => (
                StepState::Pending,
                "Cet appareil sera reconnu les prochaines fois.",
            ),
        };
        let step = |title, (state, detail)| arrival::Step {
            title,
            detail,
            state,
        };
        let choice = arrival::waiting(
            ui,
            &arrival::Waiting {
                title: heading,
                computer: &host.name,
                steps: [
                    step("Demande envoyée", sent),
                    step("Accord du PC hôte", accepted),
                    step("Appareil associé", linked),
                ],
                active: phase.is_active(),
            },
        );
        match choice {
            Some(arrival::WaitingChoice::Cancel) => {
                self.join.cancel();
                self.screen = Screen::Search;
            }
            Some(arrival::WaitingChoice::Retry) => self.request_access(host),
            None => {}
        }
    }
    /// Création du profil au premier lancement (écran réel et démonstration).
    pub fn profile_ui(&mut self, ui: &mut egui::Ui) {
        if arrival::profile(ui, &mut self.form) {
            self.submit_profile();
        }
    }
    fn submit_profile(&mut self) {
        if self.demo {
            self.notice = Some("Indisponible en démonstration".into());
            return;
        }
        if self.form.with_pin && self.form.pin.is_empty() {
            self.form.message = Some((false, "Entre un code, ou désactive-le.".into()));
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
        let pseudo = if self.settings.pseudo.is_empty() {
            "joueur".to_owned()
        } else {
            self.settings.pseudo.clone()
        };
        let title = format!("Bonjour {pseudo}");
        let failure = self.form.message.clone().filter(|(ok, _)| !ok);
        let stage = arrival::CodeStage {
            player: Some(&pseudo),
            title: &title,
            hint: "Entre ton code pour jouer",
            cells: t::Cells {
                count: self
                    .form
                    .current
                    .len()
                    .clamp(profile::PIN_MIN, profile::PIN_MAX),
                secret: true,
                error: failure.is_some(),
            },
            least: profile::PIN_MIN,
            message: failure.as_ref().map(|(_, text)| text.as_str()),
            footer: None,
        };
        let before = self.form.current.len();
        let out = arrival::code(ui, &stage, &mut self.form.current, Some(profile::PIN_MAX));
        let mut submit = out.entered;
        match out.key {
            Some(t::PadKey::Back) => {
                self.form.current.pop();
            }
            Some(t::PadKey::Enter) => submit = true,
            Some(t::PadKey::Digit(digit)) if self.form.current.len() < profile::PIN_MAX => {
                self.form.current.push(digit);
            }
            _ => {}
        }
        // Un nouvel essai efface le refus précédent.
        if self.form.current.len() > before && self.form.blocked_until.is_none() {
            self.form.message = None;
        }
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
        if submit && wait.is_none() && !self.form.current.is_empty() {
            if self.demo {
                self.notice = Some("Indisponible en démonstration".into());
            } else if profile::check_pin(&self.settings, &self.form.current) {
                self.form.clear_pins();
                self.form.message = None;
                self.form.failures = 0;
                self.screen = self.after_lock;
            } else {
                self.form.current.clear();
                self.form.message = Some((false, "Ce n'est pas le bon code.".into()));
                self.form.failures += 1;
                let delay = profile::lock_delay(self.form.failures);
                if !delay.is_zero() {
                    self.form.blocked_until = Some(std::time::Instant::now() + delay);
                }
            }
        }
    }
    /// Carte « Profil » des Paramètres : pseudo, définir / changer / retirer le PIN.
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
        let version = self
            .link
            .host_version
            .as_deref()
            .and_then(|v| crate::link::version_advice(v, env!("CARGO_PKG_VERSION")));
        let quality = self.settings.quality_label();
        let mut messages: Vec<(egui::Color32, String)> = Vec::new();
        if let Some(advice) = advice {
            let color = if waking || powering {
                t::secondary()
            } else {
                t::warn()
            };
            messages.push((color, advice.to_owned()));
        }
        if let Some(error) = wake_error.or(power_error) {
            messages.push((t::err(), error));
        }
        if let Some(version) = version {
            messages.push((t::warn(), version));
        }
        if game.is_empty() {
            messages.push((
                t::secondary(),
                "Aucun jeu configuré : choisis-en un dans Paramètres.".to_owned(),
            ));
        }
        if let Some(notice) = self.notice.clone() {
            messages.push((t::accent(), notice));
        }
        let running = self.playing || self.launching;
        let action = if running {
            Some("Arrêter".to_owned())
        } else if can_wake {
            Some("Démarrer ma place".to_owned())
        } else if can_power {
            Some("Allumer le PC".to_owned())
        } else if !game.is_empty() && !waking && !powering {
            Some(if game == "Bureau Windows" {
                "Ouvrir le bureau".to_owned()
            } else {
                format!("Jouer à {game}")
            })
        } else {
            None
        };
        let latency_ms = match self.link.state {
            State::Ready { latency_ms } => Some(latency_ms),
            _ => None,
        };
        let status = if running {
            if self.playing {
                "En cours".to_owned()
            } else {
                "Connexion…".to_owned()
            }
        } else if latency_ms.is_some() && !waking {
            // Le temps de réponse a sa propre case.
            "Prête".to_owned()
        } else {
            status
        };
        let state_color = match self.link.state {
            State::Ready { .. } => t::ok(),
            State::Checking => t::secondary(),
            _ if waking || powering => t::secondary(),
            _ => t::NOTICE,
        };
        let choice = crate::home::show(
            ui,
            &crate::home::Props {
                player: &self.settings.pseudo,
                computer: &place.name,
                game: if game.is_empty() { "Aucun jeu" } else { &game },
                state: &status,
                state_color,
                waiting: waking || powering || self.launching,
                quality: &quality,
                latency_ms,
                messages: &messages,
                action,
                stop: running,
                others: &[],
            },
        );
        let main = matches!(choice, Some(crate::home::Choice::Main));
        let stop = main && running;
        let wake = main && !running && can_wake;
        let power = main && !running && !can_wake && can_power;
        let launch = main && !running && !can_wake && !can_power;
        let settings = matches!(choice, Some(crate::home::Choice::Settings));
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
