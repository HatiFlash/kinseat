//! Mises à jour du Client et ouverture avec Windows.
use crate::{action, section, space, text, theme as t, toggle};
use kinseat_update::{autostart, Product, State, Updater};

const AUTOSTART: &str = "Kinseat Client";

pub struct Panel {
    updater: Updater,
    demo: bool,
    starts_with_windows: bool,
    error: Option<String>,
    closing: bool,
}
impl Panel {
    pub fn new(ctx: &egui::Context, demo: bool) -> Self {
        let ctx = ctx.clone();
        let mut updater = Updater::new(Product::Client, env!("CARGO_PKG_VERSION"), move || {
            ctx.request_repaint()
        });
        if std::env::var_os("KINSEAT_DEMO_UPDATE").is_some() {
            updater.preview("9.9.9");
        }
        Self {
            updater,
            demo,
            starts_with_windows: !demo && autostart::enabled(AUTOSTART),
            error: None,
            closing: false,
        }
    }
    /// Recherche automatique ; vrai une seule fois, quand l'installateur attend notre fermeture.
    pub fn tick(&mut self, _ctx: &egui::Context, automatic: bool) -> bool {
        // Les tests d'interface et les captures ne doivent jamais sortir sur le réseau.
        if cfg!(test) || self.demo || matches!(self.updater.state(), State::Available(_)) {
            return false;
        }
        if automatic {
            self.updater.auto_check();
        }
        let close = self.updater.state() == State::Launched && !self.closing;
        self.closing |= close;
        close
    }
    /// Pastille « nouvelle version » de la barre du haut ; vrai si elle est cliquée.
    pub fn badge(&self, ui: &mut egui::Ui) -> bool {
        let label = match self.updater.state() {
            State::Available(release) => format!("Version {} disponible", release.version),
            State::Downloading { percent, .. } => format!("Mise à jour : {percent} %"),
            _ => return false,
        };
        ui.add(
            egui::Button::new(egui::RichText::new(label).size(12.0).color(t::ON_ACCENT))
                .fill(t::ACCENT)
                .corner_radius(6),
        )
        .on_hover_text("Ouvrir Paramètres pour installer la mise à jour")
        .clicked()
    }
    pub fn settings(&mut self, ui: &mut egui::Ui, automatic: &mut bool, streaming: bool) {
        section(ui, "Application");
        space(ui, 6.0);
        let current = env!("CARGO_PKG_VERSION");
        let state = self.updater.state();
        let (line, color) = match &state {
            State::Idle => (format!("Version installée : {current}"), t::SECONDARY),
            State::Checking => ("Recherche d'une mise à jour…".into(), t::SECONDARY),
            State::UpToDate => (
                format!("Kinseat Client est à jour (version {current})."),
                t::OK,
            ),
            State::Available(release) => (
                format!(
                    "La version {} est disponible (tu as la {current}). Mets aussi à jour le PC hôte.",
                    release.version
                ),
                t::ACCENT,
            ),
            State::Downloading { version, percent } => (
                format!("Téléchargement de la version {version} : {percent} %"),
                t::SECONDARY,
            ),
            State::Launched => (
                "Installation lancée, le Client va se fermer…".into(),
                t::SECONDARY,
            ),
            State::Failed(error) => (error.clone(), t::ERR),
        };
        text(ui, line, 14.0, color);
        space(ui, 8.0);
        match &state {
            State::Available(_) if streaming => {
                text(
                    ui,
                    "Quitte d'abord la partie en cours pour installer la mise à jour.",
                    13.0,
                    t::SECONDARY,
                );
            }
            State::Available(release) => {
                ui.horizontal(|ui| {
                    if release.installable() && action(ui, "Mettre à jour", true) && !self.demo {
                        self.updater.install();
                    }
                    if action(ui, "Voir les nouveautés", false) {
                        kinseat_update::open_releases_page();
                    }
                });
            }
            State::Downloading { percent, .. } => {
                ui.add(
                    egui::ProgressBar::new(f32::from(*percent) / 100.0)
                        .desired_width(320.0)
                        .fill(t::ACCENT),
                );
            }
            State::Checking | State::Launched => {
                ui.spinner();
            }
            _ => {
                if action(ui, "Rechercher", false) && !self.demo {
                    self.updater.check();
                }
            }
        }
        space(ui, 8.0);
        toggle(ui, "Chercher les mises à jour à l'ouverture", automatic);
        if autostart::AVAILABLE {
            let mut wanted = self.starts_with_windows;
            toggle(
                ui,
                "Ouvrir Kinseat Client au démarrage de Windows",
                &mut wanted,
            );
            if wanted != self.starts_with_windows && !self.demo {
                self.error = autostart::set(AUTOSTART, "", wanted)
                    .err()
                    .map(|e| format!("Réglage refusé par Windows : {e}"));
                self.starts_with_windows = autostart::enabled(AUTOSTART);
            }
        }
        if let Some(error) = &self.error {
            text(ui, error, 13.0, t::ERR);
        }
    }
}
