//! Paramètres du Client : catégories à gauche, tuiles à droite. Même page en démonstration.
use crate::{
    arrival, engine, profile, recommended_quality,
    theme::{self as t, Glyph, Look},
    Client, Screen, STREAM_SHORTCUTS,
};
use std::time::Instant;

const TABS: [(Glyph, egui::Color32, &str); 6] = [
    (Glyph::Screen, t::CPU, "Image"),
    (Glyph::Sound, t::GPU, "Son et affichage"),
    (Glyph::Gamepad, t::MEMORY, "Commandes"),
    (Glyph::Person, t::MEMBERS[0], "Mon profil"),
    (Glyph::Chip, t::ENCODER, "Cet appareil"),
    (Glyph::Sliders, t::OTHER, "Application"),
];
pub const TAB_COUNT: usize = TABS.len();

/// Choix parmi des textes enregistrés tels quels ; `shown` donne le libellé affiché.
fn choice(ui: &mut egui::Ui, value: &mut String, options: &[(&str, &str)]) {
    let labels: Vec<&str> = options.iter().map(|(_, shown)| *shown).collect();
    let current = options.iter().position(|(stored, _)| stored == value);
    if let Some(index) = t::segments(ui, &labels, current) {
        *value = options[index].0.to_owned();
    }
}

impl Client {
    pub(crate) fn settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(t::title("Paramètres", 28.0));
        ui.add_space(10.0);
        let before = self.settings.clone();
        let current = self.category.min(TAB_COUNT - 1);
        let mut tab = current;
        t::settings_layout(ui, &TABS, &mut tab, |ui| {
            t::tiles(ui, |ui, column| match (current, column) {
                (0, 0) => {
                    self.resolution_tile(ui);
                    self.frame_rate_tile(ui);
                }
                (0, _) => {
                    self.bitrate_tile(ui);
                    self.decoding_tile(ui);
                }
                (1, 0) => self.sound_tile(ui),
                (1, _) => self.window_tile(ui),
                (2, 0) => {
                    self.keyboard_tile(ui);
                    self.gamepad_tile(ui);
                }
                (2, _) => self.shortcuts_tile(ui),
                (3, 0) => self.name_tile(ui),
                (3, _) => self.pin_tile(ui),
                (4, 0) => self.host_tile(ui),
                (4, _) => self.device_tile(ui),
                (_, 0) => {
                    let streaming = self.stream_started.is_some();
                    self.updates
                        .settings(ui, &mut self.settings.check_updates, streaming);
                }
                (_, _) => {
                    self.updates.startup(ui);
                    self.engine_tile(ui);
                }
            });
        });
        self.category = tab;
        if self.settings != before {
            // Écriture groupée : une frappe ou un curseur ne doit pas écrire à chaque image.
            self.unsaved_since = Some(Instant::now());
        }
    }

    fn resolution_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Screen,
            t::CPU,
            "Taille de l'image",
            "Automatique suit l'écran de cet appareil. Une taille plus petite allège le réseau et le PC hôte.",
            |ui| {
                let screen = self.device.screen;
                let mut options = vec!["Automatique".to_owned()];
                options.extend(
                    crate::recommend::same_ratio_options(screen)
                        .iter()
                        .map(|(w, h)| format!("{w} × {h}")),
                );
                options.push("Personnalisée".to_owned());
                let labels: Vec<&str> = options.iter().map(String::as_str).collect();
                let current = self.settings.resolution.clone();
                if let Some(index) = t::chips(ui, &labels, |i| options[i] == current) {
                    self.settings.resolution.clone_from(&options[index]);
                }
                if self.settings.resolution == "Personnalisée" {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut self.settings.custom_width).range(640..=7680),
                        );
                        ui.label("×");
                        ui.add(
                            egui::DragValue::new(&mut self.settings.custom_height)
                                .range(360..=4320),
                        );
                    });
                }
                t::fact(
                    ui,
                    "Cet écran",
                    &self.device.screen_label(),
                );
            },
        );
    }

    fn frame_rate_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Bolt,
            t::MEMORY,
            "Fluidité",
            "Images par seconde. « Écran » suit la fréquence de cet écran.",
            |ui| {
                const RATES: [(&str, &str); 7] = [
                    ("Automatique", "Automatique"),
                    ("30", "30"),
                    ("60", "60"),
                    ("90", "90"),
                    ("120", "120"),
                    ("144", "144"),
                    ("Fréquence écran", "Écran"),
                ];
                choice(ui, &mut self.settings.fps, &RATES);
                t::switch(
                    ui,
                    "Images régulières",
                    "Répartit les images dans le temps pour éviter les saccades.",
                    &mut self.settings.frame_pacing,
                );
                t::switch(
                    ui,
                    "Synchronisation verticale",
                    "Évite les images coupées en deux (V-Sync).",
                    &mut self.settings.vsync,
                );
            },
        );
    }

    fn bitrate_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Globe,
            t::ENCODER,
            "Débit",
            "Plus de débit donne une image plus nette, mais demande un meilleur réseau.",
            |ui| {
                t::switch(
                    ui,
                    "Débit automatique",
                    "",
                    &mut self.settings.automatic_bitrate,
                );
                if !self.settings.automatic_bitrate {
                    let shown = format!("{} Mb/s", self.settings.bitrate);
                    t::slider(
                        ui,
                        "Débit choisi",
                        &shown,
                        &mut self.settings.bitrate,
                        1..=150,
                        1,
                        t::ENCODER,
                    );
                }
            },
        );
    }

    fn decoding_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Chip,
            t::GPU,
            "Format de l'image",
            "Laisse Automatique si tu ne sais pas : le Client choisit ce que ton appareil lit le mieux.",
            |ui| {
                t::caption(ui, "Codec");
                choice(
                    ui,
                    &mut self.settings.codec,
                    &[
                        ("Automatique", "Auto"),
                        ("H.264", "H.264"),
                        ("HEVC", "HEVC"),
                        ("AV1", "AV1"),
                    ],
                );
                t::caption(ui, "Lecture de l'image");
                choice(
                    ui,
                    &mut self.settings.decoder,
                    &[
                        ("Automatique", "Auto"),
                        ("Matériel", "Matérielle"),
                        ("Logiciel", "Logicielle"),
                    ],
                );
                t::switch(
                    ui,
                    "HDR",
                    "Couleurs plus vives, si l'écran et le jeu le permettent.",
                    &mut self.settings.hdr,
                );
                t::switch(
                    ui,
                    "Couleurs complètes (4:4:4)",
                    "Texte plus net sur le bureau, demande plus de débit.",
                    &mut self.settings.yuv444,
                );
                t::note(
                    ui,
                    recommended_quality(self.device.screen, &self.settings.codec),
                    t::secondary(),
                );
            },
        );
    }

    fn sound_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(ui, Glyph::Sound, t::GPU, "Son", "", |ui| {
            choice(
                ui,
                &mut self.settings.audio,
                &[("Stéréo", "Stéréo"), ("5.1", "5.1"), ("7.1", "7.1")],
            );
            t::switch(
                ui,
                "Couper le son en arrière-plan",
                "Le son s'arrête quand tu passes à une autre fenêtre.",
                &mut self.settings.mute_focus,
            );
            t::switch(
                ui,
                "Laisser aussi le son sur le PC hôte",
                "Utile si quelqu'un écoute près du PC hôte. Sinon, le son ne sort qu'ici.",
                &mut self.settings.play_on_host,
            );
        });
        t::tile(ui, Glyph::Bolt, t::MEMORY, "Pendant la partie", "", |ui| {
            t::switch(
                ui,
                "Garder l'écran allumé",
                "",
                &mut self.settings.keep_awake,
            );
            t::switch(
                ui,
                "Adapter les réglages du jeu",
                "Le PC hôte ajuste le jeu à la taille et à la fluidité choisies ici.",
                &mut self.settings.game_optimization,
            );
            t::switch(
                ui,
                "Fermer le jeu en quittant",
                "Sinon, il reste ouvert et tu le retrouves à la prochaine connexion.",
                &mut self.settings.quit_after,
            );
            t::switch(
                ui,
                "Afficher les statistiques",
                "Images par seconde, latence, débit et pertes, dans un coin de l'écran.",
                &mut self.settings.osd,
            );
        });
    }

    fn window_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(ui, Glyph::Expand, t::CPU, "Fenêtre du jeu", "", |ui| {
            choice(
                ui,
                &mut self.settings.display_mode,
                &[
                    ("Plein écran", "Plein écran"),
                    ("Fenêtré sans bordure", "Sans bordure"),
                    ("Fenêtré", "Fenêtre"),
                ],
            );
        });
        t::tile(ui, Glyph::Eye, t::OTHER, "Interface", "", |ui| {
            t::switch(ui, "Thème sombre", "", &mut self.settings.dark);
            t::switch(
                ui,
                "Réduire les animations",
                "",
                &mut self.settings.reduced_motion,
            );
        });
    }

    fn keyboard_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Keyboard,
            t::CPU,
            "Clavier et souris",
            "Les touches système (Windows, Alt + Tab) peuvent être envoyées à ta place au lieu d'agir sur cet appareil.",
            |ui| {
                t::caption(ui, "Touches système envoyées à la place");
                choice(
                    ui,
                    &mut self.settings.keyboard_capture,
                    &[
                        ("Toujours", "Toujours"),
                        ("En plein écran seulement", "Plein écran"),
                        ("Jamais", "Jamais"),
                    ],
                );
                t::switch(
                    ui,
                    "Souris de bureau",
                    "Plus pratique pour le bureau Windows, à éviter dans les jeux à la première personne.",
                    &mut self.settings.remote_mouse,
                );
                t::switch(
                    ui,
                    "Inverser les boutons",
                    "",
                    &mut self.settings.invert_mouse,
                );
                t::switch(
                    ui,
                    "Inverser le défilement",
                    "",
                    &mut self.settings.invert_scroll,
                );
            },
        );
    }

    fn gamepad_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Gamepad,
            t::MEMORY,
            "Manettes",
            "Maintiens Start pour piloter la souris avec la manette. Select + L1 + R1 + Start quitte la partie.",
            |ui| {
                t::switch(
                    ui,
                    "Plusieurs manettes",
                    "",
                    &mut self.settings.multiple_gamepads,
                );
                t::switch(
                    ui,
                    "Boutons façon Nintendo",
                    "Échange A et B, X et Y.",
                    &mut self.settings.swap_gamepad,
                );
                t::switch(
                    ui,
                    "Active en arrière-plan",
                    "La manette agit même quand le jeu n'est pas au premier plan.",
                    &mut self.settings.background_gamepad,
                );
            },
        );
    }

    fn shortcuts_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Grid,
            t::MEMBERS[2],
            "Raccourcis en jeu",
            "Le menu en jeu fait la même chose à la souris. Les autres raccourcis sont fixés par le moteur de streaming.",
            |ui| {
                #[cfg(windows)]
                {
                    t::caption(ui, "Ouvrir le menu en jeu");
                    choice(
                        ui,
                        &mut self.settings.stream_menu_shortcut,
                        &[
                            ("Alt+K", "Alt + K"),
                            ("Ctrl+Alt+Maj+K", "Ctrl + Alt + Maj + K"),
                            ("Désactivé", "Désactivé"),
                        ],
                    );
                }
                t::note(ui, "Ctrl + Alt + Maj, puis :", t::secondary());
                for (keys, name) in STREAM_SHORTCUTS {
                    let key = keys.rsplit(' ').next().unwrap_or(keys);
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 30.0),
                        egui::Sense::hover(),
                    );
                    let cap = egui::Rect::from_min_size(rect.min, egui::Vec2::splat(30.0));
                    t::paint_raised(ui.painter(), cap, 9.0);
                    ui.painter().text(
                        cap.center(),
                        egui::Align2::CENTER_CENTER,
                        key,
                        t::title_font(14.0),
                        t::primary(),
                    );
                    ui.painter().text(
                        egui::pos2(cap.right() + 12.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        name,
                        egui::FontId::proportional(14.0),
                        t::secondary(),
                    );
                }
            },
        );
    }

    fn name_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Person,
            t::MEMBERS[0],
            "Pseudo",
            "Il est montré au PC hôte quand tu demandes l'accès.",
            |ui| {
                if self.settings.pseudo.is_empty() {
                    t::note(ui, "Aucun pseudo pour l'instant.", t::secondary());
                } else {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::Vec2::splat(44.0), egui::Sense::hover());
                        t::avatar(
                            ui.painter(),
                            rect.center(),
                            22.0,
                            &self.settings.pseudo,
                            t::AvatarState::Idle,
                        );
                        ui.add_space(4.0);
                        ui.label(t::title(&self.settings.pseudo, 18.0));
                    });
                }
                t::input(ui, &mut self.form.pseudo, "Nouveau pseudo", false, 24);
                if t::small_button(ui, "Enregistrer", Look::Primary).clicked() {
                    self.form.message = Some(
                        match profile::change_pseudo(&mut self.settings, &self.form.pseudo) {
                            Ok(()) => (true, "Pseudo enregistré.".into()),
                            Err(e) => (false, e),
                        },
                    );
                }
                if let Some((ok, message)) = &self.form.message {
                    t::note(ui, message, if *ok { t::ok() } else { t::err() });
                }
            },
        );
    }

    fn pin_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Lock,
            t::ENCODER,
            "Code PIN",
            "De 4 à 8 chiffres, demandé à l'ouverture du Client.",
            |ui| {
                let has_pin = profile::has_pin(&self.settings);
                t::note(
                    ui,
                    if has_pin {
                        "Un code est demandé à l'ouverture."
                    } else {
                        "Aucun code : le Client s'ouvre directement."
                    },
                    t::secondary(),
                );
                let current = has_pin.then_some(("Code actuel", &mut self.form.current));
                arrival::code_frame(
                    ui,
                    current.into_iter().chain([
                        ("Nouveau code", &mut self.form.pin),
                        ("Encore une fois", &mut self.form.confirm),
                    ]),
                );
                ui.horizontal_wrapped(|ui| {
                    let label = if has_pin {
                        "Changer le code"
                    } else {
                        "Définir le code"
                    };
                    let result = if t::small_button(ui, label, Look::Primary).clicked() {
                        Some((
                            profile::change_pin(
                                &mut self.settings,
                                &self.form.current,
                                &self.form.pin,
                                &self.form.confirm,
                            ),
                            "Code PIN enregistré.",
                        ))
                    } else if has_pin
                        && t::small_button(ui, "Retirer le code", Look::Danger).clicked()
                    {
                        Some((
                            profile::remove_pin(&mut self.settings, &self.form.current),
                            "Code PIN retiré.",
                        ))
                    } else {
                        None
                    };
                    if let Some((result, done)) = result {
                        self.form.message = Some(match result {
                            Ok(()) => {
                                self.form.clear_pins();
                                (true, done.into())
                            }
                            Err(e) => (false, e),
                        });
                    }
                });
            },
        );
    }

    fn host_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Windows,
            t::MEMBERS[2],
            "PC hôte",
            "Oublier ce PC retire seulement le lien sur cet appareil. Tu pourras refaire une demande d'accès.",
            |ui| {
                let linked = if self.demo {
                    Some("PC du salon".to_owned())
                } else {
                    self.settings.linked_place.as_ref().map(|p| p.host())
                };
                t::fact(ui, "PC lié", linked.as_deref().unwrap_or("Aucun"));
                t::caption(ui, "Application à lancer");
                t::input(ui, &mut self.settings.app_name, "Desktop", false, 120);
                if linked.is_some()
                    && t::small_button(ui, "Oublier ce PC", Look::Danger).clicked()
                {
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
            },
        );
    }

    fn device_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(ui, Glyph::Chip, t::ENCODER, "Cet appareil", "", |ui| {
            t::caption(ui, "Nom montré au PC hôte");
            t::input(
                ui,
                &mut self.settings.device_name,
                "Nom de l'appareil",
                false,
                60,
            );
            for (label, value) in [
                ("Processeur", self.device.cpu.as_str()),
                ("Mémoire", self.device.ram.as_str()),
                ("Carte graphique", self.device.gpu.as_str()),
            ] {
                if !value.is_empty() {
                    t::fact(ui, label, value);
                }
            }
        });
    }

    fn engine_tile(&mut self, ui: &mut egui::Ui) {
        t::tile(
            ui,
            Glyph::Wrench,
            t::OTHER,
            "Assistance",
            "Kinseat Client utilise Moonlight pour recevoir l'image. Laisse le chemin vide pour la détection automatique.",
            |ui| {
                let found = self.demo || self.engine_program().is_some();
                t::fact(
                    ui,
                    "Moteur Moonlight",
                    if found { "Détecté" } else { "Introuvable" },
                );
                if !found {
                    t::input(
                        ui,
                        &mut self.settings.engine_path,
                        "Chemin de Moonlight",
                        false,
                        400,
                    );
                }
                if t::small_button(ui, "Ouvrir les journaux", Look::Plain).clicked() && !self.demo {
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
                t::note(ui, "Logiciel libre, licence GPLv3.", t::secondary());
            },
        );
    }
}
