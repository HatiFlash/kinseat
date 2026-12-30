//! Paramètres : autoriser l'allumage de ce PC depuis un Client (Wake-on-LAN).
use crate::{session::Command, theme};
use kinseat_ipc::HostWake;

#[derive(Default)]
pub struct Panel {
    status: Option<Result<HostWake, String>>,
    pending: bool,
    /// Gardé jusqu'à la fermeture de l'application : le service relit ensuite des réglages déjà bons.
    restart: bool,
    /// « Préparer ce PC » a déjà répondu : le proposer encore ne changerait rien.
    prepared: bool,
    preparing: bool,
}

/// État en une phrase, et vrai si le bouton de préparation a un effet.
fn summary(wake: &HostWake, restart: bool, prepared: bool) -> (String, egui::Color32, bool) {
    let Some(card) = &wake.adapter else {
        return ("Aucune carte réseau connectée.".into(), theme::WARN, false);
    };
    if !wake.supported {
        return (
            format!("La carte réseau « {card} » ne permet pas d'allumer ce PC à distance."),
            theme::WARN,
            false,
        );
    }
    if restart {
        return (
            "Réglages enregistrés. Redémarrez ce PC une fois pour les appliquer.".into(),
            theme::WARN,
            false,
        );
    }
    match (wake.adapter_ready, wake.fast_startup) {
        (true, false) => ("Windows est prêt.".into(), theme::OK, false),
        (true, true) => (
            "Le démarrage rapide de Windows bloque l'allumage après un arrêt.".into(),
            theme::WARN,
            true,
        ),
        (false, false) if prepared => (
            format!("Windows n'autorise pas la carte réseau « {card} » à allumer ce PC. Mettez à jour son pilote, puis réessayez."),
            theme::WARN,
            false,
        ),
        (false, _) => (
            format!("La carte réseau « {card} » n'est pas autorisée à allumer le PC."),
            theme::WARN,
            true,
        ),
    }
}

impl Panel {
    pub fn received(&mut self, status: Result<HostWake, String>) {
        self.pending = false;
        self.prepared |= std::mem::take(&mut self.preparing) && status.is_ok();
        self.restart |= status.as_ref().is_ok_and(|s| s.restart_needed);
        self.status = Some(status);
    }

    #[must_use]
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<Command> {
        let mut command = None;
        if self.status.is_none() && !self.pending {
            command = Some(Command::WakeGet);
        }
        let note = |ui: &mut egui::Ui, text: &str| {
            ui.label(theme::text(text, 13.0, theme::SECONDARY));
        };
        theme::frame().inner_margin(24).show(ui, |ui| {
            ui.set_width(ui.available_width().min(640.0));
            ui.label(theme::title("Allumage à distance", 19.0));
            ui.add_space(14.0);
            note(ui, "Un joueur peut allumer ce PC depuis son Client, sur le même réseau.");
            ui.add_space(6.0);
            match &self.status {
                None => note(ui, "Chargement du réglage…"),
                Some(Err(error)) => {
                    ui.label(theme::text(error, 14.0, theme::ERR));
                    if ui
                        .add_enabled(!self.pending, egui::Button::new("Réessayer"))
                        .clicked()
                    {
                        command = Some(Command::WakeGet);
                    }
                }
                Some(Ok(wake)) => {
                    let (line, color, can_prepare) = summary(wake, self.restart, self.prepared);
                    ui.label(theme::text(line, 14.0, color));
                    if wake.supported && wake.wireless {
                        note(ui, "Ce PC est en Wi-Fi : l'allumage à distance demande presque toujours un câble réseau.");
                    }
                    if can_prepare {
                        ui.add_space(8.0);
                        if ui
                            .add_enabled(!self.pending, egui::Button::new("Préparer ce PC"))
                            .clicked()
                        {
                            command = Some(Command::WakePrepare);
                            self.preparing = true;
                        }
                        note(ui, "Autorise la carte réseau à allumer le PC et désactive le démarrage rapide de Windows. Le PC mettra un peu plus de temps à démarrer.");
                    }
                    if wake.supported {
                        ui.add_space(6.0);
                        note(ui, "Depuis la veille, cela suffit. PC éteint, il faut aussi activer « Wake on LAN » dans le BIOS, si la carte mère le propose.");
                    }
                }
            }
        });
        self.pending |= command.is_some();
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wake(supported: bool, adapter_ready: bool, fast_startup: bool) -> HostWake {
        HostWake {
            adapter: Some("Carte".into()),
            supported,
            adapter_ready,
            fast_startup,
            ..Default::default()
        }
    }

    #[test]
    fn the_button_is_offered_only_when_it_changes_something() {
        let offered = |wake: &HostWake| summary(wake, false, false).2;
        assert!(!offered(&HostWake::default()));
        assert!(!offered(&wake(false, false, true)));
        assert!(!offered(&wake(true, true, false)));
        assert!(offered(&wake(true, true, true)));
        assert!(offered(&wake(true, false, false)));
        // Déjà fait : redémarrer d'abord, puis dire que Windows refuse au lieu de le reproposer.
        assert!(!summary(&wake(true, false, false), true, true).2);
        let (line, _, again) = summary(&wake(true, false, false), false, true);
        assert!(!again && line.contains("pilote"));
    }

    #[test]
    fn the_restart_reminder_survives_the_next_reading() {
        let mut panel = Panel::default();
        panel.received(Ok(HostWake {
            restart_needed: true,
            ..wake(true, true, false)
        }));
        panel.received(Ok(wake(true, true, false)));
        assert!(panel.restart && !panel.pending);
    }

    #[test]
    fn reads_the_answer_of_the_service() {
        let wake: HostWake = serde_json::from_str(
            r#"{"adapter":"Carte","wireless":false,"supported":true,"adapterReady":true,"fastStartup":true,"restartNeeded":false}"#,
        )
        .unwrap();
        assert!(wake.adapter_ready && wake.fast_startup && !wake.restart_needed);
    }
}
