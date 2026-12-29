//! Mises à jour de Kinseat et ouverture avec Windows (Paramètres et rappel en haut de page).
use crate::{logging, theme};
use kinseat_update::{autostart, Product, State, Updater};

const AUTOSTART: &str = "Kinseat Hôte";

pub struct Panel {
    updater: Updater,
    /// Chercher à chaque ouverture (préférence enregistrée avec les autres).
    pub automatic: bool,
    demo: bool,
    starts_with_windows: bool,
    error: Option<String>,
    closing: bool,
}
impl Panel {
    pub fn new(ctx: &egui::Context, automatic: bool, demo: bool) -> Self {
        let ctx = ctx.clone();
        let mut updater = Updater::new(Product::Host, env!("CARGO_PKG_VERSION"), move || {
            ctx.request_repaint()
        });
        if demo && std::env::var_os("KINSEAT_DEMO_UPDATE").is_some() {
            updater.preview("9.9.9");
        }
        Self {
            updater,
            automatic,
            demo,
            starts_with_windows: !demo && autostart::enabled(AUTOSTART),
            error: None,
            closing: false,
        }
    }
    /// À chaque image : recherche automatique, puis fermeture quand l'installateur a pris le relais.
    pub fn tick(&mut self, ctx: &egui::Context) {
        if self.demo {
            return;
        }
        if self.automatic {
            self.updater.auto_check();
        }
        if self.updater.state() == State::Launched && !self.closing {
            self.closing = true;
            logging::record("INFO", "Mise à jour lancée : fermeture de l'application");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    /// Pastille « nouvelle version » ; vrai si elle est cliquée.
    pub fn badge(&self, ui: &mut egui::Ui) -> bool {
        let label = match self.updater.state() {
            State::Available(release) => format!("Version {} disponible", release.version),
            State::Downloading { percent, .. } => format!("Mise à jour : {percent} %"),
            _ => return false,
        };
        ui.add(
            egui::Button::new(theme::text(label, 12.0, theme::ON_ACCENT))
                .fill(theme::ACCENT)
                .corner_radius(6),
        )
        .on_hover_text("Ouvrir Paramètres pour installer la mise à jour")
        .clicked()
    }
    pub fn settings(&mut self, ui: &mut egui::Ui, playing: usize, reduced: bool) {
        theme::frame().inner_margin(24).show(ui, |ui| {
            ui.set_width(ui.available_width().min(640.0));
            ui.label(theme::title("Application", 19.0));
            ui.add_space(14.0);
            let state = self.updater.state();
            let (line, color) = match &state {
                State::Idle => (
                    format!("Version installée : {}", env!("CARGO_PKG_VERSION")),
                    theme::SECONDARY,
                ),
                State::Checking => ("Recherche d'une mise à jour…".into(), theme::SECONDARY),
                State::UpToDate => (
                    format!("Kinseat est à jour (version {}).", env!("CARGO_PKG_VERSION")),
                    theme::OK,
                ),
                State::Available(release) => (
                    format!(
                        "La version {} est disponible (vous avez la {}).",
                        release.version,
                        env!("CARGO_PKG_VERSION")
                    ),
                    theme::ACCENT,
                ),
                State::Downloading { version, percent } => (
                    format!("Téléchargement de la version {version} : {percent} %"),
                    theme::SECONDARY,
                ),
                State::Launched => (
                    "Installation lancée, Kinseat va se fermer…".into(),
                    theme::SECONDARY,
                ),
                State::Failed(error) => (error.clone(), theme::WARN),
            };
            ui.label(theme::text(line, 14.0, color));
            ui.add_space(8.0);
            match &state {
                State::Available(release) => {
                    ui.label(theme::text(
                        match playing {
                            0 => "Les places s'arrêtent pendant l'installation, puis Kinseat se rouvre. Windows demandera votre accord.".into(),
                            1 => "Attention : un joueur est connecté, sa partie sera coupée.".to_owned(),
                            n => format!("Attention : {n} joueurs sont connectés, leurs parties seront coupées."),
                        },
                        13.0,
                        if playing == 0 { theme::SECONDARY } else { theme::WARN },
                    ));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let label = if playing == 0 {
                            "Mettre à jour"
                        } else {
                            "Mettre à jour quand même"
                        };
                        let button = egui::Button::new(
                            theme::title(label, 14.0).color(theme::ON_ACCENT),
                        )
                        .fill(theme::ACCENT)
                        .corner_radius(6)
                        .min_size(egui::vec2(170.0, 36.0));
                        if release.installable() && ui.add(button).clicked() && !self.demo {
                            logging::record(
                                "INFO",
                                &format!("Mise à jour vers la version {} demandée", release.version),
                            );
                            self.updater.install();
                        }
                        if ui.button("Voir les nouveautés").clicked() {
                            kinseat_update::open_releases_page();
                        }
                    });
                }
                State::Downloading { percent, .. } => {
                    ui.add(
                        egui::ProgressBar::new(f32::from(*percent) / 100.0)
                            .desired_width(320.0)
                            .fill(theme::ACCENT),
                    );
                }
                State::Checking | State::Launched => {
                    ui.add(egui::Spinner::new());
                }
                _ => {
                    if ui.button("Rechercher une mise à jour").clicked() && !self.demo {
                        self.updater.check();
                    }
                }
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                theme::toggle(ui, &mut self.automatic, reduced);
                ui.label(theme::text(
                    "Chercher les mises à jour à l'ouverture",
                    14.0,
                    theme::PRIMARY,
                ));
            });
            if autostart::AVAILABLE || self.demo {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let mut wanted = self.starts_with_windows;
                    if theme::toggle(ui, &mut wanted, reduced).changed() && !self.demo {
                        self.error = autostart::set(AUTOSTART, "--minimized", wanted)
                            .err()
                            .map(|e| format!("Réglage refusé par Windows : {e}"));
                        self.starts_with_windows = autostart::enabled(AUTOSTART);
                    }
                    ui.label(theme::text(
                        "Ouvrir Kinseat au démarrage de Windows (fenêtre réduite)",
                        14.0,
                        theme::PRIMARY,
                    ));
                });
                ui.label(theme::text(
                    "Ce choix ne concerne que cette fenêtre : le service et les places ont leur propre démarrage automatique.",
                    13.0,
                    theme::SECONDARY,
                ));
            }
            if let Some(error) = &self.error {
                ui.label(theme::text(error, 13.0, theme::ERR));
            }
        });
    }
}
