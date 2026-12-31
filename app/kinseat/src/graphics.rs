use crate::theme;
use kinseat_ipc::{GpuBudget, GraphicsChoice};

pub fn profile_label(value: &str) -> &'static str {
    match value {
        "Economy" => "Économie",
        "Quality" => "Qualité",
        "Custom" => "Personnalisé",
        _ => "Équilibré",
    }
}

const RESOLUTIONS: [(u32, u32); 5] = [
    (1280, 720),
    (1600, 900),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];

/// Tailles d'écran courantes ; renvoie celle qui vient d'être choisie.
pub fn resolution_chips(ui: &mut egui::Ui, current: (u32, u32)) -> Option<(u32, u32)> {
    let labels = RESOLUTIONS.map(|(w, h)| format!("{w} × {h}"));
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    theme::chips(ui, &labels, |i| RESOLUTIONS[i] == current)
        .map(|i| RESOLUTIONS[i])
        .filter(|size| *size != current)
}

pub fn selector(ui: &mut egui::Ui, id: impl std::hash::Hash, choice: &mut GraphicsChoice) {
    const PROFILES: [&str; 4] = ["Economy", "Balanced", "Quality", "Custom"];
    const PRESETS: [&str; 3] = ["Latency", "Balanced", "Quality"];
    ui.push_id(id, |ui| {
        theme::caption(ui, "Profil graphique");
        if let Some(index) = theme::segments(
            ui,
            &PROFILES.map(profile_label),
            PROFILES.iter().position(|p| *p == choice.graphics_profile),
        ) {
            *choice = GraphicsChoice::preset(PROFILES[index]);
            if PROFILES[index] == "Custom" {
                choice.vram_budget_mb = Some(3072);
                choice.width = Some(1920);
                choice.height = Some(1080);
                choice.fps = Some(60);
                choice.nvenc_preset = Some("Balanced".into());
            }
        }
        if choice.graphics_profile != "Custom" {
            theme::fact(
                ui,
                "Mémoire vidéo prévue",
                &format!("{} Go", choice.budget_mb() / 1024),
            );
            return;
        }
        let mut budget = u32::try_from(choice.budget_mb()).unwrap_or(65536);
        let shown = format!("{:.1} Go", f64::from(budget) / 1024.0).replace('.', ",");
        let most = budget.max(24576);
        theme::slider(
            ui,
            "Mémoire vidéo prévue",
            &shown,
            &mut budget,
            512..=most,
            256,
            theme::GPU,
        );
        choice.vram_budget_mb = Some(u64::from(budget));

        let mut size = (choice.width.unwrap_or(1920), choice.height.unwrap_or(1080));
        theme::caption(ui, "Taille de l'écran");
        if let Some(chosen) = resolution_chips(ui, size) {
            size = chosen;
        }
        ui.horizontal(|ui| {
            ui.set_min_height(34.0);
            theme::note(ui, "Ou une autre taille :", theme::secondary());
            ui.add(egui::DragValue::new(&mut size.0).range(640..=7680));
            ui.label("×");
            ui.add(egui::DragValue::new(&mut size.1).range(480..=4320));
        });
        choice.width = Some(size.0);
        choice.height = Some(size.1);

        let mut fps = choice.fps.unwrap_or(60);
        let shown = fps.to_string();
        theme::slider(
            ui,
            "Images par seconde",
            &shown,
            &mut fps,
            30..=240,
            5,
            theme::CPU,
        );
        choice.fps = Some(fps);

        let preset = choice.nvenc_preset.as_deref().unwrap_or("Balanced");
        theme::caption(ui, "Priorité de l'image");
        let current = PRESETS.iter().position(|p| *p == preset);
        if let Some(index) = theme::segments(ui, &["Réactive", "Équilibrée", "Nette"], current) {
            choice.nvenc_preset = Some(PRESETS[index].into());
        } else if choice.nvenc_preset.is_none() {
            choice.nvenc_preset = Some("Balanced".into());
        }
    });
}

/// Mémoire graphique : déjà prise par les autres places, puis par celle-ci.
pub fn gauge(ui: &mut egui::Ui, budget: Option<&GpuBudget>, choice: &GraphicsChoice) {
    if let Some(budget) = budget {
        let used_mb = budget.usable_mb.saturating_sub(budget.free_mb);
        let over = choice.budget_mb() > budget.free_mb;
        let go = |mb: u64| format!("{:.1}", mb as f64 / 1024.0).replace('.', ",");
        ui.horizontal(|ui| {
            ui.label(theme::text("Mémoire graphique", 14.0, theme::primary()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(theme::title(
                    format!(
                        "{} sur {} Go",
                        go(used_mb.saturating_add(choice.budget_mb())),
                        go(budget.usable_mb)
                    ),
                    14.0,
                ));
            });
        });
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 12.0), egui::Sense::hover());
        let part = |mb: u64| mb as f32 / budget.usable_mb.max(1) as f32;
        let color = if over { theme::warn() } else { theme::accent() };
        theme::live_gauge(
            ui,
            ui.id().with("memoire-graphique"),
            rect,
            &[
                (part(used_mb), theme::border_strong()),
                (part(choice.budget_mb()), color),
            ],
        );
        response.on_hover_text(format!(
            "{}\nGris : autres places. En couleur : ce que prendrait celle-ci.\n{} Go restent réservés au PC.",
            budget.gpu_name,
            go(budget.host_reserve_mb)
        ));
        if over {
            ui.add_space(4.0);
            ui.label(theme::text("Il n’y a pas assez de mémoire graphique libre. Choisis un réglage plus léger ou ferme une autre place.", 13.0, theme::warn()));
        }
    } else {
        ui.label(theme::text(
            "Budget VRAM indisponible : vérifie la connexion ou mets à jour le service.",
            13.0,
            theme::secondary(),
        ));
    }
    ui.label(theme::text("Windows ne réserve pas la VRAM : le budget est indicatif. L'utilisation réelle est mesurée et un dépassement est signalé.", 12.0, theme::faint()));
}

pub fn error_text(error: &str) -> String {
    if error.starts_with("insufficient_vram") {
        format!("VRAM insuffisante pour ce profil. {error} Réduis le budget, libère une place ou ajuste la réserve du poste principal.")
    } else if error.starts_with("unknown_method") {
        "Mets à jour le service Kinseat".into()
    } else {
        crate::notice::seat_error(error)
    }
}
