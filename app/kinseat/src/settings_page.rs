//! Paramètres de l'Hôte, par catégories, et réglages d'une place.
use crate::{
    graphics, logging, open_report_folder,
    session::Command,
    theme::{self, Glyph, Look},
    Kinseat,
};
use kinseat_ipc::DiagnosticLevel;

const TABS: [(Glyph, egui::Color32, &str); 3] = [
    (Glyph::Sliders, theme::OTHER, "Application"),
    (Glyph::Screen, theme::CPU, "Image"),
    (Glyph::Windows, theme::MEMBERS[2], "Windows"),
];
pub const WINDOWS_TAB: usize = 2;
pub const TAB_COUNT: usize = TABS.len();

/// « 2048 » → « 2 Go », « 1536 » → « 1,5 Go ».
fn gigabytes(mb: u64) -> String {
    let tenths = (mb * 10 + 512) / 1024;
    if tenths % 10 == 0 {
        format!("{} Go", tenths / 10)
    } else {
        format!("{},{} Go", tenths / 10, tenths % 10)
    }
}

impl Kinseat {
    pub(crate) fn settings_panel(&mut self, ui: &mut egui::Ui) {
        let previous = self.ui_preferences();
        if self.refresh_rate.is_none()
            && !self.refresh_rate_pending
            && self.refresh_rate_error.is_none()
        {
            self.refresh_rate_pending = true;
            self.dispatch(Command::RefreshRateGet);
        }
        let mut tab = self.settings_tab.min(TAB_COUNT - 1);
        theme::settings_layout(ui, &TABS, &mut tab, |ui| {
            theme::tiles(ui, |ui, column| match (self.settings_tab, column) {
                (0, 0) => {
                    let playing = self
                        .seats
                        .iter()
                        .filter(|s| s.status == "Streaming")
                        .count();
                    self.updates.settings(ui, playing);
                    self.report_tile(ui);
                }
                (0, _) => {
                    self.updates.startup(ui);
                    theme::tile(ui, Glyph::Eye, theme::CPU, "Affichage", "", |ui| {
                        theme::switch(ui, "Thème sombre", "", &mut self.dark);
                        theme::switch(
                            ui,
                            "Réduire les animations",
                            "Les pages et les fenêtres s'ouvrent sans mouvement.",
                            &mut self.reduced_motion,
                        );
                    });
                    self.privacy_tile(ui);
                    self.log_tile(ui);
                }
                (1, 0) => {
                    self.frame_rate_tile(ui);
                    self.new_seats_tile(ui);
                }
                (1, _) => self.graphics_tile(ui),
                (_, 0) => {
                    if let Some(command) = self.wake.show(ui) {
                        self.dispatch(command);
                    }
                    self.logon_tile(ui);
                }
                (_, _) => {
                    let active = self.health.as_ref().map(|h| h.rdp_wrapper_active);
                    self.multisession.show(ui, self.demo, active);
                    self.authorization_tile(ui);
                }
            });
        });
        self.settings_tab = tab;
        if previous != self.ui_preferences() {
            self.save_ui_preferences();
        }
    }

    fn frame_rate_tile(&mut self, ui: &mut egui::Ui) {
        theme::tile(
            ui,
            Glyph::Bolt,
            theme::CPU,
            "Fluidité",
            "Images par seconde, commun à toutes les places. Plus c'est élevé, plus le jeu est fluide et plus la carte graphique travaille. Une place déjà ouverte garde sa fréquence jusqu'à son prochain démarrage.",
            |ui| {
                if let Some(rate) = self.refresh_rate.clone() {
                    let labels: Vec<String> = rate
                        .allowed_intervals_ms
                        .iter()
                        .map(|ms| kinseat_ipc::interval_hz(*ms).to_string())
                        .collect();
                    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                    let current = rate
                        .allowed_intervals_ms
                        .iter()
                        .position(|ms| *ms == rate.interval_ms);
                    theme::caption(ui, "Images par seconde");
                    if let Some(index) = theme::segments(ui, &labels, current) {
                        if !self.refresh_rate_pending {
                            self.refresh_rate_pending = true;
                            self.dispatch(Command::RefreshRateSet(
                                rate.allowed_intervals_ms[index],
                            ));
                        }
                    }
                    theme::note(
                        ui,
                        format!(
                            "Conseillé : {}. Pris en compte au prochain démarrage de chaque place.",
                            kinseat_ipc::interval_hz(rate.default_interval_ms)
                        ),
                        theme::secondary(),
                    );
                } else if let Some(error) = &self.refresh_rate_error {
                    theme::note(ui, error, theme::err());
                } else {
                    theme::note(ui, "Chargement du réglage…", theme::secondary());
                }
            },
        );
    }

    fn graphics_tile(&mut self, ui: &mut egui::Ui) {
        theme::tile(
            ui,
            Glyph::Chip,
            theme::GPU,
            "Mémoire de la carte graphique",
            "La réserve garde de la mémoire vidéo pour ta propre session. C'est un repère pour les places, Windows ne bloque pas vraiment cette mémoire.",
            |ui| {
                let total = self
                    .gpu_budget
                    .as_ref()
                    .map_or(16384, |b| b.usable_mb + b.host_reserve_mb)
                    .clamp(2048, 65536);
                let mut reserve = u32::try_from(self.reserve_mb).unwrap_or(65536);
                let most = (total as u32).max(reserve);
                theme::slider(
                    ui,
                    "Gardée pour toi",
                    &gigabytes(self.reserve_mb),
                    &mut reserve,
                    0..=most,
                    256,
                    theme::GPU,
                );
                self.reserve_mb = u64::from(reserve);
                let applied = self.gpu_budget.as_ref().map(|b| b.host_reserve_mb);
                if applied.is_none_or(|a| a != self.reserve_mb) {
                    ui.add_enabled_ui(!self.gpu_reserve_pending, |ui| {
                        if theme::small_button(ui, "Appliquer", Look::Primary).clicked() {
                            self.gpu_reserve_pending = !self.demo;
                            self.dispatch(Command::GpuReserve(self.reserve_mb));
                        }
                    });
                }
                if let Some(budget) = &self.gpu_budget {
                    theme::fact(ui, "Prise par les places", &gigabytes(budget.allocated_mb));
                    theme::fact(ui, "Encore libre", &gigabytes(budget.free_mb));
                }
                if let Some(error) = &self.gpu_error {
                    theme::note(ui, error, theme::err());
                }
            },
        );
    }

    fn new_seats_tile(&mut self, ui: &mut egui::Ui) {
        theme::tile(
            ui,
            Glyph::Plus,
            theme::MEMBERS[0],
            "Nouvelles places",
            "Le profil proposé quand tu crées une place. La résolution et la qualité se règlent ensuite place par place : ouvre une place, puis « Réglages de la place ».",
            |ui| {
                const PROFILES: [&str; 3] = ["Economy", "Balanced", "Quality"];
                theme::caption(ui, "Profil graphique de départ");
                if let Some(index) = theme::segments(
                    ui,
                    &PROFILES.map(graphics::profile_label),
                    PROFILES.iter().position(|p| *p == self.default_profile),
                ) {
                    self.default_profile = PROFILES[index].to_owned();
                }
            },
        );
    }

    fn logon_tile(&mut self, ui: &mut egui::Ui) {
        theme::tile(
            ui,
            Glyph::Grid,
            theme::MEMORY,
            "Programmes des autres sessions",
            "Certains programmes s'ouvrent sur ton écran à chaque démarrage de place. Tu peux les limiter à ta session.",
            |ui| {
                let Some(tasks) = &self.logon_tasks else {
                    theme::note(ui, "Aucun programme à signaler.", theme::secondary());
                    return;
                };
                let open = tasks.iter().filter(|task| !task.restricted).count();
                if open == 0 {
                    theme::note(ui, "Tout est déjà limité à ta session.", theme::ok());
                } else {
                    theme::note(ui, crate::logon_tasks::count_label(open), theme::primary());
                }
                if theme::small_button(ui, "Voir la liste", Look::Plain).clicked() {
                    self.logon_details = true;
                    self.dispatch(Command::LogonTasksList);
                }
            },
        );
    }

    fn authorization_tile(&mut self, ui: &mut egui::Ui) {
        theme::tile(
            ui,
            Glyph::Shield,
            theme::ENCODER,
            "Ouverture de Kinseat",
            "L'autorisation est donnée une fois avec les droits administrateur. Elle cesse si le compte n'est plus administrateur du PC.",
            |ui| {
                match self.authorization {
                    Some(state) if state.authorized => {
                        theme::note(
                            ui,
                            "Ce compte ouvre Kinseat sans demande d'autorisation.",
                            theme::primary(),
                        );
                        ui.add_enabled_ui(!self.authorization_pending, |ui| {
                            if theme::small_button(ui, "Retirer l'autorisation", Look::Plain)
                                .clicked()
                            {
                                self.authorization_pending = true;
                                self.authorization_message = None;
                                logging::record(
                                    "INFO",
                                    "Retrait de l'autorisation d'ouverture demandé",
                                );
                                self.dispatch(Command::AuthorizationRevoke);
                            }
                        });
                    }
                    Some(state) => theme::note(
                        ui,
                        if state.elevated {
                            "Kinseat est ouvert en administrateur. À la prochaine ouverture, Windows demandera une seule fois les droits."
                        } else {
                            "Ce compte n'est pas autorisé. À la prochaine ouverture, Windows demandera une seule fois les droits administrateur."
                        },
                        theme::primary(),
                    ),
                    None => theme::note(ui, "Chargement…", theme::secondary()),
                }
                if let Some((message, error)) = &self.authorization_message {
                    theme::note(
                        ui,
                        message,
                        if *error { theme::err() } else { theme::secondary() },
                    );
                }
            },
        );
    }

    fn privacy_tile(&mut self, ui: &mut egui::Ui) {
        theme::tile(
            ui,
            Glyph::Eye,
            theme::CPU,
            "Quand tu regardes un écran",
            "Masquer ce message ne coupe pas l'aperçu. Le préavis de fin, lui, reste toujours visible.",
            |ui| {
                if let Some(mut enabled) = self.show_indicator {
                    let changed = ui
                        .add_enabled_ui(!self.settings_pending, |ui| {
                            theme::switch(ui, "Prévenir le joueur", "", &mut enabled).changed()
                        })
                        .inner;
                    if changed {
                        self.settings_pending = true;
                        self.dispatch(Command::SettingsSet(enabled));
                    }
                } else {
                    theme::note(ui, "Chargement du réglage…", theme::secondary());
                }
                if let Some(error) = &self.settings_error {
                    theme::note(ui, error, theme::err());
                }
            },
        );
    }

    fn report_tile(&mut self, ui: &mut egui::Ui) {
        theme::tile(
            ui,
            Glyph::Document,
            theme::GPU,
            "Signaler un problème",
            "Le rapport rassemble les journaux de Kinseat, l'état des places et des informations sur le PC. Les mots de passe, codes PIN et clés sont masqués.",
            |ui| {
                theme::note(
                    ui,
                    "Crée un rapport, puis envoie le fichier .zip.",
                    theme::secondary(),
                );
                ui.add_enabled_ui(!self.export_pending, |ui| {
                    if theme::small_button(ui, "Créer un rapport", Look::Primary).clicked() {
                        self.export_pending = true;
                        self.export_path = None;
                        self.export_error = None;
                        logging::record("INFO", "Création d'un rapport de diagnostic demandée");
                        self.dispatch(Command::DiagnosticsExport);
                    }
                });
                if self.export_pending {
                    theme::note(ui, "Création du rapport en cours…", theme::secondary());
                }
                if let Some(path) = self.export_path.clone() {
                    theme::note(
                        ui,
                        if self.demo {
                            "Rapport fictif (démonstration)"
                        } else {
                            "Rapport créé"
                        },
                        theme::ok(),
                    );
                    theme::note(ui, &path, theme::secondary());
                    let open = ui
                        .add_enabled_ui(!self.demo, |ui| {
                            theme::small_button(ui, "Ouvrir le dossier", Look::Plain).clicked()
                        })
                        .inner;
                    if open && open_report_folder(&path).is_err() {
                        self.export_error =
                            Some("Impossible d'ouvrir le dossier du rapport.".into());
                    }
                }
                if let Some(error) = &self.export_error {
                    theme::note(ui, error, theme::err());
                }
            },
        );
    }

    fn log_tile(&mut self, ui: &mut egui::Ui) {
        theme::tile(
            ui,
            Glyph::Stats,
            theme::OTHER,
            "Journaux",
            "Le mode détaillé aide à comprendre un problème, mais écrit davantage sur le disque. Reviens à Normal ensuite.",
            |ui| {
                const LEVELS: [DiagnosticLevel; 2] =
                    [DiagnosticLevel::Normal, DiagnosticLevel::Detailed];
                let ready = !self.diagnostic_pending && self.diagnostic_level.is_some();
                let choice = ui
                    .add_enabled_ui(ready, |ui| {
                        theme::segments(
                            ui,
                            &["Normal", "Détaillé"],
                            LEVELS
                                .iter()
                                .position(|l| Some(*l) == self.diagnostic_level),
                        )
                    })
                    .inner;
                if let Some(index) = choice {
                    self.diagnostic_pending = true;
                    logging::record("INFO", "Modification du niveau des journaux demandée");
                    self.dispatch(Command::DiagnosticsSetLevel(LEVELS[index]));
                }
                if self.diagnostic_level.is_none() && !self.demo {
                    theme::note(ui, "Chargement du niveau…", theme::secondary());
                }
                if let Some(error) = &self.diagnostic_error {
                    theme::note(ui, error, theme::err());
                }
            },
        );
    }

    pub(crate) fn seat_settings_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.seat_settings.clone() else {
            return;
        };
        let Some(seat) = self.seats.iter().find(|s| s.id == id).cloned() else {
            self.seat_settings = None;
            return;
        };
        let mut command: Option<(&'static str, serde_json::Value)> = None;
        let busy = self.seat_pending;
        let screen = ctx.screen_rect().size();
        let mut modal = std::mem::take(&mut self.seat_settings_modal);
        let state = modal.show(
            ctx,
            egui::Id::new("seat-settings"),
            620.0_f32.min(screen.x - 80.0),
            self.reduced_motion,
            |ui, close_req| {
                let name = seat.display_name.as_deref().unwrap_or(&seat.account_name);
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(44.0), egui::Sense::hover());
                    theme::avatar(
                        ui.painter(),
                        rect.center(),
                        22.0,
                        name,
                        theme::AvatarState::Idle,
                    );
                    ui.add_space(4.0);
                    ui.label(theme::title(format!("Réglages de {name}"), 20.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::small_button(ui, "Fermer", Look::Plain).clicked() {
                            *close_req = true;
                        }
                    });
                });
                ui.add_space(8.0);
                if let Some(index) = theme::segments(
                    ui,
                    &["Image", "Session", "Démarrage", "Dépannage"],
                    Some(self.seat_settings_tab),
                ) {
                    self.seat_settings_tab = index;
                }
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    .max_height((screen.y - 260.0).max(120.0))
                    .min_scrolled_height((screen.y - 260.0).max(120.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 10.0;
                        ui.add_enabled_ui(!busy, |ui| {
                            command = match self.seat_settings_tab {
                                0 => self.seat_image(ui, &seat),
                                1 => self.seat_session(ui, &seat),
                                2 => seat_startup(ui, &seat),
                                _ => seat_repair(ui),
                            };
                        });
                        if busy {
                            theme::note(ui, "Opération en cours…", theme::secondary());
                        }
                        if let Some((ok, message)) = &self.seat_settings_status {
                            theme::note(ui, message, if *ok { theme::ok() } else { theme::err() });
                        }
                    });
            },
        );
        self.seat_settings_modal = modal;
        if let Some((method, params)) = command {
            self.seat_pending = !self.demo;
            self.seat_settings_status = None;
            self.dispatch(Command::SeatSetting {
                seat: id.clone(),
                method,
                params,
            });
            if method == "seat.lightening.set" && !self.demo {
                self.dispatch(Command::LighteningReport(id));
            }
        }
        if state == theme::ModalAction::Closed {
            self.seat_settings = None;
            self.seat_settings_modal.reset();
        }
    }

    fn seat_image(&mut self, ui: &mut egui::Ui, seat: &kinseat_ipc::Seat) -> SeatCommand {
        let mut command = None;
        let used = seat
            .vram_used_mb
            .map_or_else(|| "non mesurée".into(), gigabytes);
        theme::fact(
            ui,
            "Mémoire vidéo utilisée",
            &format!("{used} sur {}", gigabytes(seat.vram_budget_mb)),
        );
        if seat.vram_over_budget {
            theme::note(
                ui,
                "La place utilise plus de mémoire vidéo que prévu.",
                theme::warn(),
            );
        }
        graphics::selector(ui, "seat-graphics", &mut self.graphics_choice);
        let current = seat.graphics_profile.as_deref().unwrap_or("Balanced");
        if self.graphics_choice != applied_graphics(seat)
            && theme::small_button(ui, "Appliquer le profil", Look::Primary).clicked()
        {
            let request = kinseat_ipc::graphics_request(70, &seat.id, &self.graphics_choice);
            command = Some(("seat.graphics.set", request.params));
        }
        ui.separator();
        const PRESETS: [&str; 3] = ["Latency", "Balanced", "Quality"];
        let preset = seat.nvenc_preset.as_deref().unwrap_or("Balanced");
        theme::caption(ui, "Priorité de l'image");
        if let Some(index) = theme::segments(
            ui,
            &["Réactive", "Équilibrée", "Nette"],
            PRESETS.iter().position(|p| *p == preset),
        ) {
            command = Some((
                "seat.preset.set",
                serde_json::json!({"preset": PRESETS[index]}),
            ));
        }
        theme::note(
            ui,
            "Réactive pour les jeux rapides, nette pour une image plus fine. Appliqué au prochain lancement.",
            theme::secondary(),
        );
        // Un profil personnalisé porte déjà sa propre résolution, juste au-dessus.
        if current != "Custom" {
            ui.separator();
            theme::caption(ui, "Taille de l'écran");
            if let Some(size) = graphics::resolution_chips(ui, (seat.width, seat.height)) {
                self.seat_resolution = size;
                command = Some((
                    "seat.resolution.set",
                    serde_json::json!({"width": size.0, "height": size.1}),
                ));
            }
        }
        command
    }

    fn seat_session(&mut self, ui: &mut egui::Ui, seat: &kinseat_ipc::Seat) -> SeatCommand {
        let mut command = None;
        let browser = self.desktop_browser.get(&seat.id).copied().unwrap_or(false);
        let light = &mut self.lightening_draft;
        let full = kinseat_ipc::Lightening::default();
        let moderate = kinseat_ipc::Lightening {
            block_vendor_utilities: false,
            close_windhawk_tray: false,
            ..full.clone()
        };
        theme::caption(ui, "Une session légère laisse plus de puissance au jeu.");
        let selected = if *light == full {
            Some(0)
        } else if *light == moderate {
            Some(1)
        } else {
            None
        };
        if let Some(index) = theme::segments(ui, &["Au plus léger", "Modéré"], selected) {
            *light = if index == 0 { full } else { moderate };
        }
        theme::switch(
            ui,
            "Bureau sans raccourcis",
            "Masque les raccourcis du bureau de la place. Les jeux autorisés restent visibles.",
            &mut light.empty_desktop,
        );
        ui.add_enabled_ui(light.empty_desktop, |ui| {
            theme::switch(
                ui,
                "Garder le navigateur sur le bureau",
                "",
                &mut self.desktop_browser_draft,
            );
        });
        theme::switch(
            ui,
            "Bloquer les programmes au démarrage",
            "",
            &mut light.block_startup_apps,
        );
        theme::switch(
            ui,
            "Fermer les utilitaires constructeur",
            "",
            &mut light.block_vendor_utilities,
        );
        theme::switch(
            ui,
            "Fermer Windhawk",
            "Seules l'icône et la fenêtre de Windhawk sont fermées dans cette place : son service, lui, est commun à tout le PC.",
            &mut light.close_windhawk_tray,
        );
        if (*light != seat.lightening || self.desktop_browser_draft != browser)
            && theme::small_button(ui, "Appliquer", Look::Primary).clicked()
        {
            let mut params = serde_json::to_value(&*light).expect("lightening");
            params["desktopBrowser"] = serde_json::json!(self.desktop_browser_draft);
            command = Some(("seat.lightening.set", params));
        }
        if let Some(report) = &self.lightening_report {
            ui.separator();
            theme::fact(
                ui,
                "Programmes fermés",
                &report.stopped_processes.len().to_string(),
            );
            theme::fact(
                ui,
                "Démarrages bloqués",
                &report.blocked_startup_entries.len().to_string(),
            );
            if !report.stopped_processes.is_empty() {
                ui.collapsing("Voir les programmes fermés", |ui| {
                    for process in &report.stopped_processes {
                        theme::note(
                            ui,
                            format!("{}, {}", process.name, process.category),
                            theme::secondary(),
                        );
                    }
                });
            }
        }
        command
    }
}

type SeatCommand = Option<(&'static str, serde_json::Value)>;

/// Profil graphique réellement appliqué à la place.
pub(crate) fn applied_graphics(seat: &kinseat_ipc::Seat) -> kinseat_ipc::GraphicsChoice {
    let mut choice =
        kinseat_ipc::GraphicsChoice::preset(seat.graphics_profile.as_deref().unwrap_or("Balanced"));
    if choice.graphics_profile == "Custom" {
        choice.vram_budget_mb = Some(seat.vram_budget_mb);
        choice.width = Some(seat.width);
        choice.height = Some(seat.height);
        choice.fps = Some(seat.fps);
        choice.nvenc_preset = Some(
            seat.nvenc_preset
                .clone()
                .unwrap_or_else(|| "Balanced".into()),
        );
    }
    choice
}

fn seat_startup(ui: &mut egui::Ui, seat: &kinseat_ipc::Seat) -> SeatCommand {
    let mut command = None;
    let mut auto = seat.auto_start;
    if theme::switch(ui, "Préparer la place au démarrage du PC", "", &mut auto).changed() {
        command = Some(("seat.autostart.set", serde_json::json!({"enabled": auto})));
    }
    theme::note(
        ui,
        "Sinon, elle reste arrêtée jusqu'à ce que tu la démarres.",
        theme::secondary(),
    );
    if let Some(mut allowed) = seat.player_can_start {
        ui.separator();
        if theme::switch(ui, "Le joueur peut démarrer sa place", "", &mut allowed).changed() {
            command = Some((
                "seat.playerStart.set",
                serde_json::json!({"enabled": allowed}),
            ));
        }
        theme::note(
            ui,
            "Depuis son Client. Si tu fermes la place, elle reste fermée jusqu'à ce que tu la rouvres.",
            theme::secondary(),
        );
    }
    command
}

fn seat_repair(ui: &mut egui::Ui) -> SeatCommand {
    let mut command = None;
    for (target, kind, label, help) in [
        (
            "audio",
            Glyph::Sound,
            "Le son ne marche plus",
            "Recrée la sortie audio de la place.",
        ),
        (
            "display",
            Glyph::Screen,
            "L'écran reste noir",
            "Réinitialise l'écran virtuel de la place.",
        ),
        (
            "controller",
            Glyph::Gamepad,
            "La manette ne répond pas",
            "Recrée la manette virtuelle de la place.",
        ),
    ] {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(38.0), egui::Sense::hover());
            theme::glyph_badge(ui.painter(), rect, kind, theme::OTHER);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                theme::caption(ui, label);
                theme::note(ui, help, theme::secondary());
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::small_button(ui, "Réparer", Look::Plain).clicked() {
                    command = Some(("seat.repair", serde_json::json!({"target": target})));
                }
            });
        });
        ui.add_space(4.0);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_shown_in_gigabytes() {
        assert_eq!(gigabytes(2048), "2 Go");
        assert_eq!(gigabytes(1536), "1,5 Go");
        assert_eq!(gigabytes(0), "0 Go");
        assert_eq!(gigabytes(10240), "10 Go");
    }
}
