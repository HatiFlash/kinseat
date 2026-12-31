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
        theme::small_button(ui, &label, theme::Look::Primary)
            .on_hover_text("Ouvrir Paramètres pour installer la mise à jour")
            .clicked()
    }
    pub fn settings(&mut self, ui: &mut egui::Ui, playing: usize) {
        theme::tile(
            ui,
            theme::Glyph::Download,
            theme::GPU,
            "Mise à jour",
            "",
            |ui| {
                let state = self.updater.state();
                let (line, color) = match &state {
                    State::Idle => (
                        format!("Version installée : {}", env!("CARGO_PKG_VERSION")),
                        theme::secondary(),
                    ),
                    State::Checking => ("Recherche d'une mise à jour…".into(), theme::secondary()),
                    State::UpToDate => (
                        format!(
                            "Kinseat est à jour (version {}).",
                            env!("CARGO_PKG_VERSION")
                        ),
                        theme::ok(),
                    ),
                    State::Available(release) => (
                        format!(
                            "La version {} est disponible (tu as la {}).",
                            release.version,
                            env!("CARGO_PKG_VERSION")
                        ),
                        theme::accent(),
                    ),
                    State::Downloading { version, percent } => (
                        format!("Téléchargement de la version {version} : {percent} %"),
                        theme::secondary(),
                    ),
                    State::Launched => (
                        "Installation lancée, Kinseat va se fermer…".into(),
                        theme::secondary(),
                    ),
                    State::Failed(error) => (error.clone(), theme::warn()),
                };
                ui.label(theme::text(line, 14.0, color));
                match &state {
                    State::Available(release) => {
                        ui.label(theme::text(
                        match playing {
                            0 => "Les places s'arrêtent pendant l'installation, puis Kinseat se rouvre. Windows demandera ton accord.".into(),
                            1 => "Attention : un joueur est connecté, sa partie sera coupée.".to_owned(),
                            n => format!("Attention : {n} joueurs sont connectés, leurs parties seront coupées."),
                        },
                        13.0,
                        if playing == 0 { theme::secondary() } else { theme::warn() },
                    ));
                        ui.horizontal(|ui| {
                            let label = if playing == 0 {
                                "Mettre à jour"
                            } else {
                                "Mettre à jour quand même"
                            };
                            if release.installable()
                                && theme::small_button(ui, label, theme::Look::Primary).clicked()
                                && !self.demo
                            {
                                logging::record(
                                    "INFO",
                                    &format!(
                                        "Mise à jour vers la version {} demandée",
                                        release.version
                                    ),
                                );
                                self.updater.install();
                            }
                            if theme::small_button(ui, "Voir les nouveautés", theme::Look::Plain)
                                .clicked()
                            {
                                kinseat_update::open_releases_page();
                            }
                        });
                    }
                    State::Downloading { percent, .. } => {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 10.0),
                            egui::Sense::hover(),
                        );
                        theme::live_gauge(
                            ui,
                            ui.id().with("telechargement"),
                            rect,
                            &[(f32::from(*percent) / 100.0, theme::accent())],
                        );
                    }
                    State::Checking | State::Launched => {
                        theme::loader(ui, 20.0, theme::accent());
                    }
                    _ => {
                        if theme::small_button(ui, "Rechercher", theme::Look::Plain).clicked()
                            && !self.demo
                        {
                            self.updater.check();
                        }
                    }
                }
                theme::switch(
                ui,
                "Chercher à chaque ouverture",
                "Kinseat regarde s'il existe une nouvelle version quand tu l'ouvres. Rien ne s'installe sans ton accord.",
                &mut self.automatic,
            );
            },
        );
    }
    pub fn startup(&mut self, ui: &mut egui::Ui) {
        if !autostart::AVAILABLE && !self.demo {
            return;
        }
        theme::tile(
            ui,
            theme::Glyph::Power,
            theme::ENCODER,
            "Avec Windows",
            "Ce choix ne concerne que cette fenêtre : le service et les places ont leur propre démarrage automatique.",
            |ui| {
                let mut wanted = self.starts_with_windows;
                if theme::switch(ui, "Ouvrir Kinseat au démarrage", "La fenêtre s'ouvre réduite.", &mut wanted).changed()
                    && !self.demo
                {
                    self.error = autostart::set(AUTOSTART, "--minimized", wanted)
                        .err()
                        .map(|e| format!("Réglage refusé par Windows : {e}"));
                    self.starts_with_windows = autostart::enabled(AUTOSTART);
                }
                if let Some(error) = &self.error {
                    theme::note(ui, error, theme::err());
                }
            },
        );
    }
}
