use crate::session::Command;
use crate::theme as t;
use egui::{pos2, vec2, Color32, CornerRadius, FontId, Sense, Stroke};
use kinseat_ipc::Seat;

pub fn status(value: &str) -> (&'static str, Color32) {
    match value {
        "Streaming" => ("Joue", t::ok()),
        "Ready" => ("Prête", t::faint()),
        "Idle" => ("Arrêtée", t::faint()),
        "Provisioning" => ("Préparation", t::warn()),
        "Configuring" => ("Configuration", t::warn()),
        "Connecting" => ("Connexion", t::warn()),
        "TearingDown" => ("Arrêt en cours", t::warn()),
        "Error" => ("Problème", t::err()),
        "Recovering" => ("Rétablissement", t::warn()),
        _ => ("État inconnu", t::warn()),
    }
}

pub fn issue(message: &str) -> (String, &'static str) {
    for (prefix, translated, advice) in [
        (
            "CPU critical: ",
            "Processeur saturé : ",
            "Ferme les applications gourmandes avant de lancer une autre place.",
        ),
        (
            "CPU high: ",
            "Processeur très sollicité : ",
            "Surveille les jeux en cours et ferme les applications inutiles.",
        ),
        (
            "Memory critical: ",
            "Mémoire presque épuisée : ",
            "Ferme des applications pour libérer de la mémoire.",
        ),
        (
            "Memory high: ",
            "Mémoire très utilisée : ",
            "Surveille la mémoire avant d’ouvrir un autre jeu.",
        ),
        (
            "GPU near capacity: ",
            "Carte graphique proche de sa limite : ",
            "Réduis la charge graphique ou le nombre de flux.",
        ),
    ] {
        if let Some(value) = message.strip_prefix(prefix) {
            return (format!("{translated}{value}"), advice);
        }
    }
    if message == "RDP Wrapper inactive — multi-session unavailable" {
        return (
            "Une seule session Windows à la fois".into(),
            "Sans l'option Plusieurs sessions, démarrer une place déconnecte l'autre utilisateur. Active-la dans Paramètres.",
        );
    }
    (
        format!("Signalement du service (non traduit) : {message}"),
        "Consulte le service pour plus de détails.",
    )
}

pub fn controller(seat: &Seat) -> &'static str {
    if seat.vi_gem_controller_index.is_some_and(|i| i >= 0) {
        "Connectée"
    } else {
        "Aucune"
    }
}

/// Le joueur peut être connecté, ou se connecter tout de suite.
pub fn seat_running(status: &str) -> bool {
    matches!(status, "Streaming" | "Ready")
}

/// Rien ne tourne : la place peut être démarrée depuis l'application.
pub fn seat_startable(status: &str) -> bool {
    matches!(status, "Idle" | "Error")
}

/// Message du service (en anglais, technique) → explication et remède.
pub fn seat_problem(raw: &str) -> Option<(&'static str, &'static str)> {
    let has = |needles: &[&str]| needles.iter().any(|n| raw.contains(n));
    if has(&["No stored credential"]) {
        return Some((
            "Kinseat ne connaît pas le mot de passe de ce compte.",
            "Supprime la place, puis recrée le membre depuis Membres.",
        ));
    }
    if has(&["does not exist. Create it first"]) {
        return Some((
            "Le compte Windows de cette place n’existe plus.",
            "Supprime la place, puis recrée le membre depuis Membres.",
        ));
    }
    if has(&["terminated unexpectedly", "no longer belongs", "has ended"]) {
        return Some((
            "La session Windows de cette place s’est fermée.",
            "C’est normal après une déconnexion ou un redémarrage. Démarre la place pour la rouvrir.",
        ));
    }
    if has(&[
        "Failed to create session",
        "RDP session did not",
        "Session reconnect failed",
    ]) {
        return Some((
            "Windows n’a pas pu ouvrir la session de cette place.",
            "Vérifie « Plusieurs sessions » dans Paramètres, puis démarre la place.",
        ));
    }
    if has(&[
        "Apollo executable not found",
        "Apollo installation is incomplete",
    ]) {
        return Some((
            "Le moteur de streaming est absent ou incomplet.",
            "Relance l’installateur de Kinseat Hôte pour le réparer.",
        ));
    }
    if has(&["quit from its web UI"]) {
        return Some((
            "Le moteur de streaming a été arrêté à la main.",
            "Utilise « Relancer le flux » dans Autres actions, sur la page de la place.",
        ));
    }
    if has(&["Apollo"]) {
        return Some((
            "Le moteur de streaming n’a pas démarré.",
            "Démarre de nouveau la place. Si cela se répète, crée un rapport dans Paramètres › Application.",
        ));
    }
    None
}

pub fn seat_problem_banner(ui: &mut egui::Ui, raw: &str) {
    let (title, advice) = match seat_problem(raw) {
        Some((title, advice)) => (title.to_owned(), advice),
        None => (raw.to_owned(), ""),
    };
    egui::Frame::new()
        .fill(t::err_soft())
        .stroke(Stroke::new(1.0_f32, t::err()))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(t::text(title, 13.0, t::err()));
            if !advice.is_empty() {
                ui.label(t::text(advice, 12.0, t::secondary()));
            }
        })
        .response
        .on_hover_text(format!("Détail technique : {raw}"));
}

/// Étape de préparation envoyée par le service → libellé.
fn step_label(step: &str) -> &str {
    match step {
        "Session" => "ouverture de la session Windows",
        "Display" => "préparation de l’écran",
        "Audio" => "préparation du son",
        "Apollo" => "démarrage du streaming",
        "DetectDisplay" => "vérification de l’image",
        other => other,
    }
}

pub fn activity(seat: &Seat) -> String {
    match seat.status.as_str() {
        "Streaming" => seat
            .launch_app
            .as_deref()
            .map(|app| format!("Programme configuré : {app}"))
            .unwrap_or_else(|| "Sur le bureau".into()),
        "Ready" => "Prêt — en attente de connexion".into(),
        "Error" => "La place rencontre un problème".into(),
        "Provisioning" | "Configuring" | "Connecting" => seat
            .provisioning_step
            .as_deref()
            .map(|s| format!("Démarrage : {}", step_label(s)))
            .unwrap_or_else(|| "Démarrage de la session…".into()),
        _ => status(&seat.status).0.into(),
    }
}

pub fn badge(ui: &mut egui::Ui, label: &str, color: Color32) {
    let (bg, fg) = if color == t::ok() {
        (t::ok_soft(), t::ok())
    } else if color == t::warn() {
        (t::warn_soft(), t::warn())
    } else if color == t::err() {
        (t::err_soft(), t::err())
    } else if color == t::accent() {
        (t::accent_soft(), t::accent())
    } else {
        (t::canvas(), t::secondary())
    };
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(11.5), fg);
    let size = vec2(g.size().x + 24.0, 22.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(99), bg);
    p.circle_filled(pos2(rect.left() + 9.0, rect.center().y), 3.2, color);
    p.galley(
        pos2(rect.left() + 17.0, rect.center().y - g.size().y * 0.5),
        g,
        fg,
    );
}

pub enum SeatIntent {
    Delete(String),
    Settings(String),
    Preview(String),
    Schedule(String),
    ConfirmClose(String),
    Command(Command),
    ClearHistory(Vec<String>),
}

/// « 2026-11-13T18:00:00Z » → « 13/11 à 18:00 » (affichage court, sans dépendance de date).
/// « 2026-12-31T17:36:12Z » → « 2026-12-31T18:36:12 » : le service parle en UTC, l'écran en heure du PC.
pub fn local_time(iso: &str) -> String {
    #[cfg(windows)]
    if let Some(local) = to_local(iso) {
        return local;
    }
    iso.to_owned()
}

#[cfg(windows)]
fn to_local(iso: &str) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::SYSTEMTIME, System::Time::SystemTimeToTzSpecificLocalTime,
    };
    if !iso.ends_with('Z') && !iso.ends_with("+00:00") {
        return None;
    }
    let part = |range: std::ops::Range<usize>| iso.get(range)?.parse::<u16>().ok();
    let utc = SYSTEMTIME {
        wYear: part(0..4)?,
        wMonth: part(5..7)?,
        wDayOfWeek: 0,
        wDay: part(8..10)?,
        wHour: part(11..13)?,
        wMinute: part(14..16)?,
        wSecond: part(17..19)?,
        wMilliseconds: 0,
    };
    let mut local = utc;
    // SAFETY: deux structures valides ; sans fuseau donné, Windows prend celui du PC.
    let done = unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) };
    (done != 0).then(|| {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute, local.wSecond
        )
    })
}

pub fn short_time(iso: &str) -> String {
    let iso = &local_time(iso);
    let (date, time) = iso.split_once('T').unwrap_or((iso, ""));
    let mut d = date.split('-');
    match (d.next(), d.next(), d.next(), time.get(0..5)) {
        (Some(_), Some(m), Some(day), Some(hm)) => format!("{day}/{m} à {hm}"),
        _ => iso.to_owned(),
    }
}

/// Rien à montrer : dit quoi faire ensuite.
pub fn empty(ui: &mut egui::Ui, title: &str, explanation: &str) {
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width().min(640.0));
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(t::title(title, 18.0));
        ui.label(t::text(explanation, 14.5, t::secondary()));
    });
}

pub fn member_delete_enabled(checked: bool, pending: bool) -> bool {
    checked && !pending
}

pub fn member_not_deletable(reason: Option<&str>) -> &'static str {
    match reason {
        Some("not_managed") => "Ce compte n'a pas été créé par Kinseat.",
        Some("caller") => "Tu ne peux pas supprimer ton propre compte.",
        Some("admin") => "Un administrateur ne peut pas être supprimé.",
        Some("console") => "Le compte de la session console ne peut pas être supprimé.",
        _ => "La suppression de ce compte n'est pas disponible.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn service_problems_are_explained_in_french() {
        for raw in [
            "Windows session terminated unexpectedly",
            "Windows session 4 has ended. Auto-start is off, so the seat was not set up again; tear it down and create it again, and turn on auto-start to keep it after a restart.",
            "Session reconnect failed: timeout",
            "RDP session did not become active after reconnect",
            "Apollo did not become ready after reconnect; check its log.",
            "Apollo stopped and could not be restarted; check its log for the cause.",
        ] {
            assert!(seat_problem(raw).is_some(), "{raw}");
        }
        assert!(seat_problem("Réglages d'allègement non appliqués").is_none());
    }

    #[test]
    fn only_a_stopped_seat_can_be_started() {
        for status in ["Idle", "Error"] {
            assert!(seat_startable(status) && !seat_running(status));
        }
        for status in ["Ready", "Streaming"] {
            assert!(!seat_startable(status) && seat_running(status));
        }
        assert!(!seat_startable("Provisioning") && !seat_running("Provisioning"));
    }

    #[test]
    fn known_issues_translated_and_unknown_marked() {
        assert!(issue("CPU critical: 95%").0.contains("Processeur saturé"));
        assert!(issue("RDP Wrapper inactive — multi-session unavailable")
            .0
            .contains("Une seule session Windows"));
        assert!(issue("Surprise").0.contains("non traduit"));
        assert_eq!(status("Recovering").0, "Rétablissement");
        assert_eq!(status("UnknownFuture").0, "État inconnu");
    }
    #[test]
    fn deletion_confirmation_requires_explicit_check_and_idle_state() {
        assert!(!super::member_delete_enabled(false, false));
        assert!(!super::member_delete_enabled(true, true));
        assert!(super::member_delete_enabled(true, false));
        assert_eq!(
            super::member_not_deletable(Some("caller")),
            "Tu ne peux pas supprimer ton propre compte."
        );
    }
    #[test]
    fn short_time_formats() {
        // Sans « Z », l'heure est déjà locale : le résultat ne dépend pas du fuseau du PC de test.
        assert_eq!(short_time("2026-11-13T18:05:00"), "13/11 à 18:05");
        assert!(short_time("2026-11-13T12:05:00Z").contains(":05"));
        assert_eq!(short_time("bizarre"), "bizarre");
    }
}
