//! Mises à jour du Client et ouverture avec Windows.
use crate::theme as t;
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
        t::small_button(ui, &label, t::Look::Primary)
            .on_hover_text("Ouvrir Paramètres pour installer la mise à jour")
            .clicked()
    }
    pub fn settings(&mut self, ui: &mut egui::Ui, automatic: &mut bool, streaming: bool) {
        t::tile(ui, t::Glyph::Download, t::GPU, "Mise à jour", "", |ui| {
            let current = env!("CARGO_PKG_VERSION");
            let state = self.updater.state();
            let (line, color) = match &state {
                State::Idle => (format!("Version installée : {current}"), t::secondary()),
                State::Checking => ("Recherche d'une mise à jour…".into(), t::secondary()),
                State::UpToDate => (
                    format!("Kinseat Client est à jour (version {current})."),
                    t::ok(),
                ),
                State::Available(release) => (
                    format!(
                        "La version {} est disponible (tu as la {current}). Mets aussi à jour le PC hôte.",
                        release.version
                    ),
                    t::accent(),
                ),
                State::Downloading { version, percent } => (
                    format!("Téléchargement de la version {version} : {percent} %"),
                    t::secondary(),
                ),
                State::Launched => (
                    "Installation lancée, le Client va se fermer…".into(),
                    t::secondary(),
                ),
                State::Failed(error) => (error.clone(), t::err()),
            };
            t::note(ui, line, color);
            match &state {
                State::Available(_) if streaming => t::note(
                    ui,
                    "Quitte d'abord la partie en cours pour installer la mise à jour.",
                    t::secondary(),
                ),
                State::Available(release) => {
                    ui.horizontal_wrapped(|ui| {
                        if release.installable()
                            && t::small_button(ui, "Mettre à jour", t::Look::Primary).clicked()
                            && !self.demo
                        {
                            self.updater.install();
                        }
                        if t::small_button(ui, "Voir les nouveautés", t::Look::Plain).clicked() {
                            kinseat_update::open_releases_page();
                        }
                    });
                }
                State::Downloading { percent, .. } => {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 10.0),
                        egui::Sense::hover(),
                    );
                    t::live_gauge(
                        ui,
                        ui.id().with("telechargement"),
                        rect,
                        &[(f32::from(*percent) / 100.0, t::accent())],
                    );
                }
                State::Checking | State::Launched => {
                    t::loader(ui, 20.0, t::accent());
                }
                _ => {
                    if t::small_button(ui, "Rechercher", t::Look::Plain).clicked() && !self.demo {
                        self.updater.check();
                    }
                }
            }
            t::switch(
                ui,
                "Chercher à chaque ouverture",
                "Rien ne s'installe sans ton accord.",
                automatic,
            );
        });
    }
    pub fn startup(&mut self, ui: &mut egui::Ui) {
        if !autostart::AVAILABLE {
            return;
        }
        t::tile(ui, t::Glyph::Power, t::ENCODER, "Avec Windows", "", |ui| {
            let mut wanted = self.starts_with_windows;
            if t::switch(ui, "Ouvrir au démarrage", "", &mut wanted).changed() && !self.demo {
                self.error = autostart::set(AUTOSTART, "", wanted)
                    .err()
                    .map(|e| format!("Réglage refusé par Windows : {e}"));
                self.starts_with_windows = autostart::enabled(AUTOSTART);
            }
            if let Some(error) = &self.error {
                t::note(ui, error, t::err());
            }
        });
    }
}
