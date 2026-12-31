#![cfg_attr(windows, windows_subsystem = "windows")]
mod apps;
mod demo;
mod dialog;
mod errors;
mod fonts;
mod graphics;
mod icons;
mod join;
mod library;
mod logging;
mod logon_tasks;
mod multisession;
mod notice;
mod overview;
mod people;
mod preferences;
mod seat_page;
mod session;
mod settings_page;
mod theme;
mod updates;
mod views;
mod wake;

use kinseat_ipc::{DiagnosticLevel, Health, NoticePhase, PreviewFrame, Seat};
use session::{Command, Event};
use std::collections::{HashMap, VecDeque};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum CredentialMode {
    #[default]
    Pin,
    None,
    Password,
}

impl CredentialMode {
    fn credential(self, value: String) -> session::Credential {
        match self {
            Self::Pin => session::Credential::Pin(value),
            Self::None => session::Credential::None,
            Self::Password => session::Credential::Password(value),
        }
    }

    fn validate(self, value: &str, confirmation: &str) -> Result<(), &'static str> {
        match self {
            Self::Pin if value.len() != 4 || !value.bytes().all(|c| c.is_ascii_digit()) => {
                Err("Le code doit contenir exactement 4 chiffres.")
            }
            Self::Password if value.chars().count() < 8 => {
                Err("Mot de passe trop court : 8 caractères minimum.")
            }
            Self::None => Ok(()),
            Self::Pin if value != confirmation => Err("Les deux codes ne correspondent pas."),
            Self::Password if value != confirmation => {
                Err("Les deux mots de passe ne correspondent pas.")
            }
            _ => Ok(()),
        }
    }
}

/// Nom de compte proposé depuis le pseudo du Client, sans modifier les comptes existants.
fn derive_member_name(pseudo: &str, existing: &[String]) -> String {
    let mut base = String::new();
    for c in pseudo.chars() {
        let replacement = match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => "a",
            'À' | 'Á' | 'Â' | 'Ä' | 'Ã' | 'Å' => "A",
            'é' | 'è' | 'ê' | 'ë' => "e",
            'É' | 'È' | 'Ê' | 'Ë' => "E",
            'î' | 'ï' | 'ì' | 'í' => "i",
            'Î' | 'Ï' | 'Ì' | 'Í' => "I",
            'ô' | 'ö' | 'ò' | 'ó' | 'õ' => "o",
            'Ô' | 'Ö' | 'Ò' | 'Ó' | 'Õ' => "O",
            'ù' | 'ú' | 'û' | 'ü' => "u",
            'Ù' | 'Ú' | 'Û' | 'Ü' => "U",
            'ÿ' | 'ý' => "y",
            'Ÿ' | 'Ý' => "Y",
            'ç' => "c",
            'Ç' => "C",
            'ñ' => "n",
            'Ñ' => "N",
            'œ' => "oe",
            'Œ' => "OE",
            'æ' => "ae",
            'Æ' => "AE",
            _ if c.is_ascii_alphanumeric() || c == '-' || c == '_' => {
                base.push(c);
                continue;
            }
            _ => continue,
        };
        base.push_str(replacement);
        if base.len() >= 20 {
            break;
        }
    }
    base.truncate(20);
    if base.is_empty() {
        base = "joueur".into();
    }
    let mut candidate = base.clone();
    let mut suffix = 2;
    while existing
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&candidate))
    {
        let tail = suffix.to_string();
        candidate = format!("{}{}", &base[..base.len().min(20 - tail.len())], tail);
        suffix += 1;
    }
    candidate
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JoinCreateStage {
    Member,
    Seat,
    Accept,
    RetrySeat,
}

/// Cadre d'un code : son libellé et ses cases, centrés.
fn code_frame(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::canvas())
        .corner_radius(16)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(add);
        });
}

fn member_credentials(
    ui: &mut egui::Ui,
    mode: &mut CredentialMode,
    pw: &mut String,
    pw2: &mut String,
) {
    const MODES: [CredentialMode; 3] = [
        CredentialMode::Pin,
        CredentialMode::None,
        CredentialMode::Password,
    ];
    theme::caption(ui, "Pour ouvrir sa session");
    let current = MODES.iter().position(|m| m == mode);
    if let Some(index) = theme::segments(
        ui,
        &["Code à 4 chiffres", "Sans code", "Mot de passe"],
        current,
    ) {
        *mode = MODES[index];
        pw.clear();
        pw2.clear();
    }
    match mode {
        CredentialMode::Pin => {
            code_frame(ui, |ui| {
                for (label, value) in [("Son code", pw), ("Encore une fois", pw2)] {
                    ui.push_id(label, |ui| {
                        theme::note(ui, label, theme::secondary());
                        dialog::code(ui, value, true);
                    });
                }
            });
            theme::note(
                ui,
                "C'est aussi le mot de passe Windows du compte : il ouvre la session à la main sur ce PC.",
                theme::secondary(),
            );
        }
        CredentialMode::Password => {
            dialog::field(ui, "Mot de passe", pw, "8 caractères minimum", true, 127);
            dialog::field(ui, "Encore une fois", pw2, "", true, 127);
        }
        CredentialMode::None => theme::note(
            ui,
            "Rien à retenir : Kinseat ouvre la session. Ce compte ne pourra pas s'ouvrir à la main sur l'écran de connexion de Windows.",
            theme::secondary(),
        ),
    }
}

fn valid_member_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 20
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn account_create_error(error: &str) -> String {
    if error.split(':').next() == Some("password_policy") {
        "La stratégie de mot de passe de ce PC exige un mot de passe plus long. Choisis « Mot de passe » ou « Sans mot de passe ».".into()
    } else {
        notice::seat_error(error)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    Overview,
    Seats,
    Preview,
    Notice,
    Members,
    Devices,
    Library,
    Settings,
}
impl Page {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "overview" => Some(Self::Overview),
            "seats" => Some(Self::Seats),
            "preview" => Some(Self::Preview),
            "notice" => Some(Self::Notice),
            "members" => Some(Self::Members),
            "devices" => Some(Self::Devices),
            "library" => Some(Self::Library),
            "settings" => Some(Self::Settings),
            _ => None,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Overview | Self::Seats | Self::Preview | Self::Notice => "Places",
            Self::Members => "Membres",
            Self::Devices => "Appareils",
            Self::Library => "Jeux",
            Self::Settings => "Paramètres",
        }
    }
}

pub(crate) const LOAD_HISTORY_CAPACITY: usize = 30;

#[derive(Clone, Debug, Default)]
pub(crate) struct LoadHistory {
    pub(crate) cpu: VecDeque<f32>,
    pub(crate) gpu: VecDeque<f32>,
    pub(crate) encoder: VecDeque<f32>,
}

impl LoadHistory {
    fn push_capped(buf: &mut VecDeque<f32>, value: f32) {
        if buf.len() >= LOAD_HISTORY_CAPACITY {
            buf.pop_front();
        }
        buf.push_back(value.clamp(0.0, 100.0));
    }

    pub(crate) fn push_health(&mut self, health: &Health) {
        if let Some(cpu) = &health.cpu {
            Self::push_capped(&mut self.cpu, cpu.utilization_percent as f32);
        }
        if let Some(gpu) = &health.gpu {
            Self::push_capped(&mut self.gpu, gpu.utilization_percent as f32);
            Self::push_capped(&mut self.encoder, gpu.encoder_utilization_percent as f32);
        }
    }
}

struct Fault {
    kind: errors::Kind,
    detail: String,
}
struct Kinseat {
    page: Page,
    seats: Vec<Seat>,
    health: Option<Health>,
    notices: Vec<notice::TimedNotice>,
    fault: Option<Fault>,
    pending: bool,
    tx: Option<Sender<Command>>,
    rx: Option<Receiver<Event>>,
    demo: bool,
    demo_ipc_delay: Duration,
    demo_commands: Vec<(Instant, Command)>,
    preview: Option<String>,
    preview_frame: Option<PreviewFrame>,
    preview_texture: Option<egui::TextureHandle>,
    preview_error: Option<String>,
    preview_started: Instant,
    preview_modal: theme::AnimatedModal,
    add_seat_modal: theme::AnimatedModal,
    settings_tab: usize,
    seat_settings_tab: usize,
    seat_settings_modal: theme::AnimatedModal,
    dialog_modals: HashMap<&'static str, theme::AnimatedModal>,
    /// Recette : ouvrir l'aperçu de la première place active puis capturer une image réelle.
    capture_preview: bool,
    schedule: Option<String>,
    minutes: String,
    message: String,
    modal_error: Option<String>,
    confirm_close: Option<String>,
    clients: HashMap<String, Vec<String>>,
    pairing: bool,
    pair_seat: String,
    pair_name: String,
    pair_pin: String,
    pair_pending: bool,
    remove_client: Option<(String, String)>,
    accounts: Option<Vec<kinseat_ipc::Account>>,
    members_error: Option<String>,
    /// Dialogue « Ajouter une place » : (compte choisi, nom affiché).
    add_seat: Option<(String, String)>,
    delete_seat: Option<String>,
    purge_account: bool,
    delete_report: Option<kinseat_ipc::DeleteReport>,
    delete_retry_id: Option<String>,
    created_highlight: Option<(String, Instant)>,
    join_after_create: Option<(String, kinseat_ipc::GraphicsChoice)>,
    join_new_member: bool,
    join_create_stage: Option<JoinCreateStage>,
    logon_tasks: Option<Vec<kinseat_ipc::LogonTask>>,
    logon_confirm: Option<Vec<(String, String, bool)>>,
    logon_selected: Vec<String>,
    logon_details: bool,
    logon_report: Vec<String>,
    dismissed_logon_tasks: Vec<String>,
    logon_error: Option<String>,
    delete_member: Option<String>,
    delete_member_checked: bool,
    member_delete_report: Option<kinseat_ipc::DeleteReport>,
    member_delete_retry: Option<String>,
    /// Dialogue « Ajouter un membre » : (nom, mode justificatif, valeur, confirmation).
    new_member: Option<(String, CredentialMode, String, String)>,
    seat_pending: bool,
    seat_actions_pending: HashMap<String, &'static str>,
    /// Dernière demande de la liste des appareils, par place.
    clients_asked: HashMap<String, Instant>,
    /// Lu par le fil de rafraîchissement, qui ralentit quand la fenêtre est réduite.
    window_minimized: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Fins de session masquées localement (« Effacer l’historique »), en mémoire seulement.
    hidden_notices: std::collections::HashSet<String>,
    accounts_requested: bool,
    refresh_rate: Option<kinseat_ipc::RefreshRate>,
    refresh_rate_error: Option<String>,
    refresh_rate_pending: bool,
    wake: wake::Panel,
    /// Fenêtre « Réglages de la place » : identifiant de la place.
    seat_settings: Option<String>,
    seat_settings_status: Option<(bool, String)>,
    /// Résolution saisie : (largeur, hauteur).
    seat_resolution: (u32, u32),
    devices_error: Option<String>,
    screenshot: Option<PathBuf>,
    screenshot_requested: bool,
    screenshot_frames: u8,
    screenshot_error: Option<String>,
    show_indicator: Option<bool>,
    settings_pending: bool,
    settings_error: Option<String>,
    diagnostic_level: Option<DiagnosticLevel>,
    diagnostic_pending: bool,
    authorization: Option<kinseat_ipc::Authorization>,
    authorization_pending: bool,
    authorization_message: Option<(String, bool)>,
    diagnostic_error: Option<String>,
    export_pending: bool,
    export_path: Option<String>,
    export_error: Option<String>,
    multisession: multisession::Panel,
    join: join::Panel,
    library: library::Panel,
    gpu_budget: Option<kinseat_ipc::GpuBudget>,
    /// Join request for which the VRAM budget was last fetched (the dialog shows the gauge).
    budget_for_join: Option<String>,
    gpu_error: Option<String>,
    graphics_choice: kinseat_ipc::GraphicsChoice,
    default_profile: String,
    reduced_motion: bool,
    dark: bool,
    reserve_mb: u64,
    gpu_reserve_pending: bool,
    lightening_report: Option<kinseat_ipc::LighteningReport>,
    lightening_draft: kinseat_ipc::Lightening,
    desktop_browser: HashMap<String, bool>,
    desktop_browser_draft: bool,
    pub(crate) selected_seat: Option<String>,
    pub(crate) load_history: LoadHistory,
    updates: updates::Panel,
}
impl Kinseat {
    fn new(
        cc: &eframe::CreationContext<'_>,
        page: Page,
        demo: bool,
        screenshot: Option<PathBuf>,
        open_logon_tasks: bool,
        search: String,
    ) -> Self {
        theme::install(&cc.egui_ctx);
        fonts::install(&cc.egui_ctx);
        let prefs = preferences::load();
        let window_minimized = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (tx, rx) = if demo {
            (None, None)
        } else {
            let (tx, rx) = session::start(cc.egui_ctx.clone(), window_minimized.clone());
            (Some(tx), Some(rx))
        };
        let (health, seats, notices) = if demo {
            let (health, mut seats) = demo::data();
            // Variante de capture : KINSEAT_DEMO_SEATS=0..8 (données fictives).
            if let Some(n) = std::env::var("KINSEAT_DEMO_SEATS")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
            {
                let base = seats.clone();
                seats = (0..n)
                    .filter_map(|i| {
                        let mut seat = base.get(i % base.len().max(1))?.clone();
                        if i >= base.len() {
                            seat.id = format!("{}-{i}", seat.id);
                            seat.account_name =
                                ["Noé", "Inès", "Sami", "Jade", "Malo"][i % 5].into();
                        }
                        Some(seat)
                    })
                    .collect();
            }
            // Variante de capture : une place en panne et une place arrêtée.
            if std::env::var_os("KINSEAT_DEMO_PROBLEM").is_some() {
                if let Some(seat) = seats.first_mut() {
                    seat.status = "Error".into();
                    seat.error_message = Some("Windows session terminated unexpectedly".into());
                }
                if let Some(seat) = seats.get_mut(2) {
                    seat.status = "Idle".into();
                    seat.session_id = -1;
                }
            }
            (Some(health), seats, demo::notices())
        } else {
            (None, Vec::new(), Vec::new())
        };
        let preview = if page == Page::Preview && demo {
            seats.first().map(|s| s.id.clone())
        } else {
            None
        };
        let clients = if demo {
            seats
                .iter()
                .map(|seat| {
                    (
                        seat.id.clone(),
                        vec![format!("Appareil fictif · {}", seat.account_name)],
                    )
                })
                .collect()
        } else {
            HashMap::new()
        };
        let selected_seat = seats.first().map(|seat| seat.id.clone());
        let load_history = if demo {
            let (cpu, gpu, encoder) = demo::load_history();
            LoadHistory {
                cpu: VecDeque::from(cpu),
                gpu: VecDeque::from(gpu),
                encoder: VecDeque::from(encoder),
            }
        } else {
            LoadHistory::default()
        };
        Self {
            page: if matches!(page, Page::Preview | Page::Notice) {
                Page::Seats
            } else {
                page
            },
            seats,
            health,
            notices: notices.into_iter().map(notice::TimedNotice::new).collect(),
            fault: None,
            multisession: multisession::Panel::new(demo),
            join: join::Panel::default(),
            library: library::Panel {
                data: demo.then(demo::library),
                search,
                ..Default::default()
            },
            gpu_budget: demo.then(demo::budget),
            budget_for_join: None,
            gpu_error: None,
            graphics_choice: kinseat_ipc::GraphicsChoice::preset(&prefs.default_profile),
            default_profile: prefs.default_profile,
            reduced_motion: prefs.reduced_motion,
            // Démonstration : thème indiqué par KINSEAT_DEMO_THEME=sombre, jamais le choix enregistré.
            dark: if demo {
                std::env::var("KINSEAT_DEMO_THEME").as_deref() == Ok("sombre")
            } else {
                prefs.dark
            },
            updates: updates::Panel::new(&cc.egui_ctx, prefs.check_updates, demo),
            reserve_mb: prefs.reserve_mb,
            gpu_reserve_pending: false,
            lightening_report: None,
            lightening_draft: kinseat_ipc::Lightening::default(),
            desktop_browser: HashMap::new(),
            desktop_browser_draft: false,
            selected_seat,
            load_history,
            pending: !demo,
            tx,
            rx,
            demo,
            demo_ipc_delay: if demo {
                Duration::from_millis(
                    std::env::var("KINSEAT_DEMO_IPC_DELAY_MS")
                        .ok()
                        .and_then(|value| value.parse::<u64>().ok())
                        .unwrap_or(0),
                )
            } else {
                Duration::ZERO
            },
            demo_commands: Vec::new(),
            preview,
            preview_modal: theme::AnimatedModal::new(),
            add_seat_modal: theme::AnimatedModal::new(),
            settings_tab: std::env::var("KINSEAT_DEMO_SETTINGS")
                .ok()
                .filter(|_| demo)
                .and_then(|v| v.parse().ok())
                .filter(|tab| *tab < settings_page::TAB_COUNT)
                .unwrap_or(0),
            seat_settings_tab: std::env::var("KINSEAT_DEMO_SETTINGS")
                .ok()
                .filter(|_| demo)
                .and_then(|v| v.parse().ok())
                .filter(|tab: &usize| *tab < 4)
                .unwrap_or(0),
            seat_settings_modal: theme::AnimatedModal::new(),
            dialog_modals: HashMap::new(),
            preview_frame: None,
            preview_texture: None,
            preview_error: None,
            preview_started: Instant::now(),
            capture_preview: false,
            schedule: if page == Page::Notice && demo {
                Some("1".into())
            } else {
                None
            },
            minutes: "15".into(),
            message: session::DEFAULT_MESSAGE.into(),
            modal_error: None,
            confirm_close: None,
            clients,
            pairing: false,
            pair_seat: String::new(),
            accounts: None,
            members_error: None,
            add_seat: None,
            delete_seat: None,
            purge_account: false,
            delete_report: None,
            delete_retry_id: None,
            created_highlight: None,
            join_after_create: None,
            join_new_member: false,
            join_create_stage: None,
            logon_tasks: None,
            logon_confirm: None,
            logon_selected: Vec::new(),
            logon_details: open_logon_tasks,
            logon_report: Vec::new(),
            dismissed_logon_tasks: prefs.dismissed_logon_tasks,
            logon_error: None,
            delete_member: None,
            delete_member_checked: false,
            member_delete_report: None,
            member_delete_retry: None,
            new_member: None,
            seat_pending: false,
            seat_actions_pending: HashMap::new(),
            clients_asked: HashMap::new(),
            window_minimized,
            hidden_notices: std::collections::HashSet::new(),
            accounts_requested: false,
            refresh_rate: None,
            refresh_rate_error: None,
            refresh_rate_pending: false,
            wake: wake::Panel::default(),
            seat_settings: None,
            seat_settings_status: None,
            seat_resolution: (1920, 1080),
            pair_name: String::new(),
            pair_pin: String::new(),
            pair_pending: false,
            remove_client: None,
            devices_error: None,
            screenshot,
            screenshot_requested: false,
            screenshot_frames: 0,
            screenshot_error: None,
            show_indicator: if demo { Some(true) } else { None },
            settings_pending: false,
            settings_error: None,
            diagnostic_level: if demo {
                Some(DiagnosticLevel::Normal)
            } else {
                None
            },
            diagnostic_pending: false,
            authorization: if demo {
                Some(kinseat_ipc::Authorization {
                    authorized: true,
                    elevated: false,
                })
            } else {
                None
            },
            authorization_pending: false,
            authorization_message: None,
            diagnostic_error: None,
            export_pending: false,
            export_path: None,
            export_error: None,
        }
    }
    fn dispatch(&mut self, command: Command) {
        if let Command::Action { seat, action } = &command {
            if self.seat_actions_pending.contains_key(seat) {
                return;
            }
            self.seat_actions_pending.insert(seat.clone(), action);
        }
        if self.demo {
            if !self.demo_ipc_delay.is_zero()
                && matches!(
                    command,
                    Command::LibraryAdd { .. }
                        | Command::LibraryRemove(_)
                        | Command::LibraryAssign { .. }
                        | Command::LibraryGrant { .. }
                        | Command::LibrarySetOptions { .. }
                        | Command::AccountDelete(_)
                        | Command::SeatDelete { .. }
                        | Command::Action { .. }
                )
            {
                self.demo_commands
                    .push((Instant::now() + self.demo_ipc_delay, command));
            } else {
                self.demo_command(command);
            }
        } else if let Some(tx) = &self.tx {
            if tx.send(command).is_err() {
                self.modal_error = Some("Connexion au service interrompue".into());
            }
        }
    }
    fn demo_command(&mut self, command: Command) {
        match command {
            Command::ClientsList(_) => {}
            Command::JoinAccept { request_id, .. } => {
                self.join.demo_set_status(&request_id, "paired")
            }
            Command::JoinRefuse(request_id) => self.join.demo_set_status(&request_id, "refused"),
            Command::AccountsList => {
                let taken: Vec<String> =
                    self.seats.iter().map(|s| s.account_name.clone()).collect();
                let mut names: Vec<String> = taken.clone();
                names.push("Invité".into());
                self.accounts = Some(
                    names
                        .into_iter()
                        .filter_map(|n| {
                            serde_json::from_value(serde_json::json!({"username": n, "isManaged": true, "managed": true, "deletable": true, "hasSeat": taken.contains(&n)})).ok()
                        })
                        .collect(),
                );
            }
            Command::AccountCreate { name, .. } => {
                if self.join_create_stage == Some(JoinCreateStage::Member) {
                    self.join_create_stage = None;
                    self.modal_error =
                        Some("Démonstration : aucun membre ni place n'est réellement créé.".into());
                    self.add_seat = None;
                    self.join_after_create = None;
                    self.new_member = None;
                    return;
                }
                if let Some(list) = self.accounts.as_mut() {
                    if let Ok(a) = serde_json::from_value(
                        serde_json::json!({"username": name, "isManaged": true, "managed": true, "deletable": true, "hasSeat": false}),
                    ) {
                        list.push(a);
                    }
                }
                self.new_member = None;
            }
            Command::GpuBudget => {}
            Command::GpuReserve(value) => {
                self.reserve_mb = value;
                self.gpu_budget = Some(demo::budget_with_reserve(value));
            }
            Command::LighteningReport(_) => {
                self.lightening_report = Some(demo::lightening_report());
            }
            Command::LibraryList | Command::LibraryScan => {
                self.library.data = Some(demo::library());
                self.library.loading = false;
            }
            Command::LibraryAdd {
                key,
                name,
                exe_path,
                account,
                separate_saves,
            } => {
                if let Some(data) = &mut self.library.data {
                    let id = format!("manual:demo-{}", data.games.len());
                    data.games.push(
                        serde_json::from_value(serde_json::json!({
                            "id": id, "name": name, "source": "manual", "installPath": exe_path,
                            "exePath": exe_path, "assignedTo": account.as_slice()
                        }))
                        .expect("demo game"),
                    );
                    self.library.options.insert(
                        id,
                        library::SaveOptions {
                            save_isolation: if separate_saves { "auto" } else { "off" }.into(),
                            ..Default::default()
                        },
                    );
                }
                self.library.loading = false;
                self.library.pending.finish(&key);
            }
            Command::LibraryRemove(id) => {
                if let Some(data) = &mut self.library.data {
                    data.games.retain(|g| g.id != id);
                }
                self.library.pending.finish(&id);
            }
            Command::LibraryAssign {
                game_id,
                account,
                allowed,
            } => {
                if let Some(game) = self
                    .library
                    .data
                    .as_mut()
                    .and_then(|d| d.games.iter_mut().find(|g| g.id == game_id))
                {
                    game.assigned_to.retain(|a| a != &account);
                    if allowed {
                        game.assigned_to.push(account);
                    }
                }
                self.library.pending.finish(&game_id);
            }
            Command::LibrarySetOptions {
                game_id,
                start_from_host_save,
            } => {
                self.library
                    .options
                    .entry(game_id.clone())
                    .or_insert_with(|| library::SaveOptions {
                        save_isolation: "auto".into(),
                        ..Default::default()
                    })
                    .start_from_host_save = start_from_host_save;
                self.library.pending.finish(&game_id);
            }
            Command::SeatCreate { .. } => {
                self.add_seat = None;
                self.modal_error =
                    Some("Démonstration : aucune place n’est réellement créée.".into());
            }
            Command::WakeGet | Command::WakePrepare => {
                let ready = matches!(command, Command::WakePrepare);
                self.wake.received(Ok(kinseat_ipc::HostWake {
                    adapter: Some("Carte réseau de démonstration".into()),
                    supported: true,
                    adapter_ready: true,
                    fast_startup: !ready,
                    ..Default::default()
                }));
            }
            Command::RefreshRateGet | Command::RefreshRateSet(_) => {
                let current = match command {
                    Command::RefreshRateSet(ms) => ms,
                    _ => self.refresh_rate.as_ref().map_or(16, |r| r.interval_ms),
                };
                self.refresh_rate = serde_json::from_value(serde_json::json!({
                    "intervalMs": current, "defaultIntervalMs": 16, "allowedIntervalsMs": [33, 16, 8, 6]
                }))
                .ok();
            }
            Command::SeatSetting {
                seat,
                method,
                params,
            } => {
                if let Some(s) = self.seats.iter_mut().find(|s| s.id == seat) {
                    match method {
                        "seat.autostart.set" => {
                            s.auto_start = params["enabled"].as_bool().unwrap_or(false)
                        }
                        "seat.playerStart.set" => s.player_can_start = params["enabled"].as_bool(),
                        "seat.preset.set" => {
                            s.nvenc_preset = params["preset"].as_str().map(str::to_owned)
                        }
                        "seat.graphics.set" => {
                            s.graphics_profile =
                                params["graphicsProfile"].as_str().map(str::to_owned);
                            s.vram_budget_mb =
                                params["vramBudgetMb"].as_u64().unwrap_or_else(|| {
                                    kinseat_ipc::GraphicsChoice::preset(
                                        s.graphics_profile.as_deref().unwrap_or("Balanced"),
                                    )
                                    .budget_mb()
                                });
                        }
                        "seat.lightening.set" => {
                            if let Ok(value) = serde_json::from_value(params.clone()) {
                                s.lightening = value;
                            }
                        }
                        "seat.resolution.set" => {
                            s.width = params["width"].as_u64().unwrap_or(1920) as u32;
                            s.height = params["height"].as_u64().unwrap_or(1080) as u32;
                        }
                        _ => {}
                    }
                }
                self.seat_settings_status = Some((true, "Démonstration : réglage simulé.".into()));
            }
            Command::SeatDelete { seat: id, .. } => {
                self.seats.retain(|s| s.id != id);
                self.sync_selected_seat();
                self.delete_seat = None;
                self.delete_report = serde_json::from_value(serde_json::json!({"ok":true,"removed":["preset","account"],"failed":[],"accountKept":null})).ok();
                self.seat_pending = false;
            }
            Command::LogonTasksList => {}
            Command::LogonTaskChange {
                path,
                name,
                restore,
            } => {
                if let Some(task) = self
                    .logon_tasks
                    .as_mut()
                    .and_then(|tasks| tasks.iter_mut().find(|t| t.path == path && t.name == name))
                {
                    task.restricted = !restore;
                }
            }
            Command::Pair { seat, pin: _, name } => {
                self.clients.entry(seat).or_default().push(name);
                self.pairing = false;
                self.pair_pending = false;
                self.pair_pin.clear();
            }
            Command::ClientsRemove { seat, name } => {
                if let Some(list) = self.clients.get_mut(&seat) {
                    list.retain(|n| n != &name);
                }
            }
            Command::Schedule {
                seat,
                minutes,
                message,
            } => {
                if self
                    .notices
                    .iter()
                    .any(|n| n.active() && n.notice.seat_id == seat)
                {
                    self.modal_error = Some(notice::service_error("conflict"));
                    return;
                }
                let account = self
                    .seats
                    .iter()
                    .find(|s| s.id == seat)
                    .map(|s| s.account_name.clone())
                    .unwrap_or_default();
                let value = serde_json::json!({"id":"demo-new","seatId":seat,"accountName":account,"message":message,"minutes":minutes,"createdAtUtc":"2026-11-13T18:00:00Z","deadlineUtc":"2026-11-13T18:15:00Z","remainingSeconds":minutes * 60,"phase":"Displayed"});
                if let Ok(n) = serde_json::from_value(value) {
                    self.notices.insert(0, notice::TimedNotice::new(n));
                    self.schedule = None;
                }
            }
            Command::Cancel(seat) => {
                if let Some(n) = self
                    .notices
                    .iter_mut()
                    .find(|n| n.active() && n.notice.seat_id == seat)
                {
                    if n.notice.phase != NoticePhase::Closing {
                        n.notice.phase = NoticePhase::Cancelled;
                    }
                }
            }
            Command::Action { seat, action } => {
                self.seat_actions_pending.remove(&seat);
                if let Some(s) = self.seats.iter_mut().find(|s| s.id == seat) {
                    if action == "close" {
                        s.status = "Idle".into();
                        s.session_id = -1;
                    } else if matches!(action, "disconnect" | "start") {
                        s.error_message = None;
                        s.status = "Ready".into();
                    } else {
                        s.status = "Streaming".into();
                    }
                }
            }
            Command::SettingsGet => {}
            Command::SettingsSet(value) => self.show_indicator = Some(value),
            Command::DiagnosticsGetLevel => {}
            Command::DiagnosticsSetLevel(level) => self.diagnostic_level = Some(level),
            Command::AuthorizationGet => {}
            Command::AuthorizationRevoke => {
                self.authorization = Some(kinseat_ipc::Authorization {
                    authorized: false,
                    elevated: false,
                });
                self.authorization_pending = false;
            }
            Command::DiagnosticsExport => {
                self.export_path = Some("C:\\Kinseat\\diagnostic-demo.zip".into());
                self.export_pending = false;
            }
            Command::AccountDelete(account) => {
                self.seats.retain(|seat| seat.account_name != account);
                self.sync_selected_seat();
                if let Some(accounts) = &mut self.accounts {
                    accounts.retain(|a| a.username != account);
                }
                self.delete_member = None;
                self.member_delete_retry = None;
                self.member_delete_report = serde_json::from_value(serde_json::json!({"ok":true,"removed":["seat","shortcuts","account"],"failed":[],"accountKept":null})).ok();
                self.seat_pending = false;
            }
            Command::LibraryGrant { game_id, .. } => self.library.pending.finish(&game_id),
            Command::PreviewStart(_) | Command::PreviewStop(_) | Command::Refresh => {}
        }
    }
    fn refresh(&mut self, _ctx: &egui::Context) {
        self.dispatch(Command::Refresh);
    }
    fn sync_selected_seat(&mut self) {
        let still_present = self
            .selected_seat
            .as_deref()
            .is_some_and(|id| self.seats.iter().any(|seat| seat.id == id));
        if !still_present {
            self.selected_seat = self.seats.first().map(|seat| seat.id.clone());
        }
    }
    fn read_events(&mut self, ctx: &egui::Context) {
        while let Some(event) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            // Une capture attend que la page ait reçu ses données, puis ses images.
            if !matches!(event, Event::Snapshot { .. }) {
                self.screenshot_frames = 0;
            }
            match event {
                Event::Snapshot {
                    seats,
                    health,
                    notices,
                } => {
                    logging::record("DEBUG", "Actualisation de l'état du service");
                    self.pending = false;
                    match health {
                        Ok(h) => {
                            self.load_history.push_health(&h);
                            self.health = Some(h);
                            self.fault = None;
                        }
                        Err(e) => {
                            self.health = None;
                            self.fault = Some(Fault {
                                kind: errors::classify(&e),
                                detail: e.to_string(),
                            });
                        }
                    }
                    match seats {
                        Ok((s, browser)) => {
                            self.desktop_browser = browser;
                            if matches!(
                                self.page,
                                Page::Devices | Page::Overview | Page::Seats | Page::Members
                            ) && !self.demo
                            {
                                let every = Duration::from_secs(if self.page == Page::Devices {
                                    10
                                } else {
                                    60
                                });
                                // Une place arrêtée n'a pas de serveur à qui poser la question.
                                for seat in s.iter().filter(|s| views::seat_running(&s.status)) {
                                    let recent = self
                                        .clients_asked
                                        .get(&seat.id)
                                        .is_some_and(|at| at.elapsed() < every);
                                    if !recent {
                                        self.clients_asked.insert(seat.id.clone(), Instant::now());
                                        self.dispatch(Command::ClientsList(seat.id.clone()));
                                    }
                                }
                            }
                            self.seats = s;
                            self.sync_selected_seat();
                        }
                        // Dernière liste connue conservée : un relevé manqué ne vide pas l'écran.
                        Err(e) => {
                            if self.fault.is_none() {
                                self.fault = Some(Fault {
                                    kind: errors::classify(&e),
                                    detail: e.to_string(),
                                });
                            }
                        }
                    }
                    match notices {
                        Ok(n) => {
                            self.notices = n.into_iter().map(notice::TimedNotice::new).collect()
                        }
                        // L'état de panne (droits, service arrêté) est déjà affiché en pleine page.
                        Err(e) if self.fault.is_none() => {
                            self.modal_error = Some(notice::service_error(&e.to_string()))
                        }
                        Err(_) => {}
                    }
                }
                Event::Notice(Ok(n)) => {
                    self.notices.retain(|old| old.notice.id != n.id);
                    self.notices.insert(0, notice::TimedNotice::new(n));
                    self.schedule = None;
                    self.modal_error = None;
                }
                Event::Notice(Err(e)) => {
                    self.modal_error = Some(notice::service_error(&e.to_string()))
                }
                Event::PreviewStarted(seat, Err(e)) if self.preview.as_deref() == Some(&seat) => {
                    self.preview_error = Some(notice::service_error(&e.to_string()));
                }
                Event::PreviewFrame(seat, result) if self.preview.as_deref() == Some(&seat) => {
                    match result {
                        Ok(frame) if frame.active => {
                            match notice::image_from_frame(&frame) {
                                Ok(Some(image)) => {
                                    if let Some(texture) = &mut self.preview_texture {
                                        texture.set(image, egui::TextureOptions::LINEAR);
                                    } else {
                                        self.preview_texture = Some(ctx.load_texture(
                                            "aperçu-place",
                                            image,
                                            egui::TextureOptions::LINEAR,
                                        ));
                                    }
                                    self.preview_error = None;
                                }
                                Ok(None) => {}
                                Err(e) => self.preview_error = Some(e),
                            }
                            self.preview_frame = Some(frame);
                        }
                        Ok(_) => self.preview_error = Some("capture arrêtée par le service".into()),
                        Err(e) => self.preview_error = Some(notice::service_error(&e.to_string())),
                    }
                }
                Event::Accounts(result) => {
                    self.accounts_requested = false;
                    match result {
                        Ok(list) => {
                            if self.join_after_create.is_some() && self.join_create_stage.is_none()
                            {
                                if let (Some((request_id, _)), Some((name, _, _, _))) =
                                    (&self.join_after_create, &mut self.new_member)
                                {
                                    let pseudo = self.join.pseudo(request_id).unwrap_or("");
                                    if *name == derive_member_name(pseudo, &[]) {
                                        let existing: Vec<String> =
                                            list.iter().map(|a| a.username.clone()).collect();
                                        *name = derive_member_name(pseudo, &existing);
                                    }
                                }
                            }
                            self.accounts = Some(list);
                            if self.join_create_stage.is_none() {
                                self.members_error = None;
                            }
                        }
                        Err(e) => self.members_error = Some(notice::service_error(&e.to_string())),
                    }
                }
                Event::AccountCreated(result) => {
                    self.seat_pending = false;
                    match result {
                        Ok(_) => {
                            if self.join_create_stage == Some(JoinCreateStage::Member) {
                                self.join_create_stage = Some(JoinCreateStage::Seat);
                                self.new_member = None;
                                if let Some((account, display_name)) = self.add_seat.clone() {
                                    self.seat_pending = true;
                                    self.dispatch(Command::SeatCreate {
                                        account,
                                        display_name,
                                        graphics: self.graphics_choice.clone(),
                                    });
                                }
                            } else {
                                self.new_member = None;
                            }
                            self.members_error = None;
                            self.accounts = None;
                            self.request_accounts();
                        }
                        Err(e) => {
                            self.join_create_stage = None;
                            self.members_error = Some(account_create_error(&e.to_string()));
                        }
                    }
                }
                Event::AccountDeleted(result) => {
                    self.seat_pending = false;
                    match result {
                        Ok(report) => {
                            self.member_delete_retry = self.delete_member.take();
                            self.member_delete_report = Some(report);
                            self.accounts = None;
                            self.request_accounts();
                            self.dispatch(Command::Refresh);
                        }
                        Err(e) => self.modal_error = Some(e.to_string()),
                    }
                }
                Event::GpuBudget(result) => {
                    self.gpu_reserve_pending = false;
                    match result {
                        Ok(b) => {
                            self.reserve_mb = b.host_reserve_mb;
                            self.gpu_budget = Some(b);
                            self.gpu_error = None;
                        }
                        Err(e) => self.gpu_error = Some(graphics::error_text(&e.to_string())),
                    }
                }
                Event::LighteningReport(id, result) => {
                    if self.seat_settings.as_deref() == Some(&id) {
                        match result {
                            Ok(r) => self.lightening_report = Some(r),
                            Err(e) => {
                                self.seat_settings_status =
                                    Some((false, graphics::error_text(&e.to_string())))
                            }
                        }
                    }
                }
                Event::Library(result) => {
                    self.library.loading = false;
                    match result {
                        Ok((data, options)) => {
                            self.library.options = options;
                            self.library.data = Some(data);
                            self.library.error = None;
                        }
                        Err(e) => self.library.error = Some(graphics::error_text(&e.to_string())),
                    }
                }
                Event::LibraryChanged(key, result) => {
                    self.library.pending.finish(&key);
                    match result {
                        Ok(_) => {
                            self.dispatch(Command::LibraryList);
                        }
                        Err(e) => self.library.error = Some(e.to_string()),
                    }
                }
                Event::SeatCreated(result) => {
                    self.seat_pending = false;
                    match result {
                        Ok(seat) => {
                            self.members_error = None;
                            self.page = Page::Seats;
                            self.created_highlight = Some((seat.id.clone(), Instant::now()));
                            if let Some((request_id, graphics)) = self.join_after_create.take() {
                                if self.join.accept_created(&request_id, &seat) {
                                    self.join_create_stage = Some(JoinCreateStage::Accept);
                                    self.seat_pending = true;
                                    self.dispatch(Command::JoinAccept {
                                        request_id,
                                        seat_id: seat.id.clone(),
                                        graphics,
                                    });
                                } else {
                                    self.modal_error = Some("La demande a expiré, le membre et la place sont prêts ; demande au joueur de réessayer.".into());
                                    self.add_seat = None;
                                    self.join_create_stage = None;
                                }
                            } else {
                                self.add_seat = None;
                                self.join_create_stage = None;
                            }
                            self.new_member = None;
                            self.accounts = None;
                            self.request_accounts();
                            self.dispatch(Command::LogonTasksList);
                        }
                        Err(e) => {
                            if self.join_create_stage == Some(JoinCreateStage::Seat)
                                && self.join_new_member
                            {
                                self.join_create_stage = Some(JoinCreateStage::RetrySeat);
                                self.members_error = Some(format!("Le membre a été créé et conservé, mais la place n'a pas pu être créée : {}", graphics::error_text(&e.to_string())));
                            } else {
                                self.join_create_stage = None;
                                self.members_error = Some(graphics::error_text(&e.to_string()));
                            }
                        }
                    }
                }
                Event::SeatDeleted(result) => {
                    self.seat_pending = false;
                    match result {
                        Ok(report) => {
                            self.delete_retry_id = self.delete_seat.take();
                            self.delete_report = Some(report);
                            self.dispatch(Command::AccountsList);
                        }
                        Err(e) => self.modal_error = Some(notice::seat_error(&e.to_string())),
                    }
                }
                Event::LogonTasks(result) => {
                    self.logon_tasks = match result {
                        Ok(tasks) => {
                            if self.logon_tasks.is_none() {
                                self.logon_selected = tasks
                                    .iter()
                                    .filter(|task| !task.restricted)
                                    .map(logon_tasks::key)
                                    .collect();
                            }
                            self.logon_error = None;
                            Some(tasks)
                        }
                        Err(e) if join::is_unknown_method(&e.to_string()) => {
                            self.logon_details = false;
                            None
                        }
                        Err(e) => {
                            self.logon_error = Some(e.to_string());
                            None
                        }
                    };
                }
                Event::LogonTaskChanged(name, restore, result) => match result {
                    Ok(_) => {
                        self.logon_report.push(format!(
                            "{name} : {}.",
                            if restore {
                                "rétabli à chaque place"
                            } else {
                                "limité à ma session"
                            }
                        ));
                        self.dispatch(Command::LogonTasksList);
                    }
                    Err(e) => {
                        self.logon_report.push(format!("{name} : échec — {e}"));
                        self.logon_error = Some(e.to_string());
                    }
                },
                Event::Wake(result) => self
                    .wake
                    .received(result.map_err(|e| notice::seat_error(&e.to_string()))),
                Event::RefreshRate(result) => {
                    self.refresh_rate_pending = false;
                    match result {
                        Ok(rate) => {
                            self.refresh_rate = Some(rate);
                            self.refresh_rate_error = None;
                        }
                        Err(e) => {
                            self.refresh_rate_error = Some(notice::seat_error(&e.to_string()))
                        }
                    }
                }
                Event::SeatSetting(method, result) => {
                    self.seat_pending = false;
                    self.seat_settings_status = Some(match result {
                        Ok(_) => (
                            true,
                            match method {
                                "seat.repair" => "Réparation effectuée.".into(),
                                "seat.resolution.set" => "Résolution appliquée.".into(),
                                _ => "Réglage enregistré.".into(),
                            },
                        ),
                        Err(e) => (false, notice::seat_error(&e.to_string())),
                    });
                }
                Event::JoinRequests(Ok(list)) => self.join.apply_list(list),
                // Liste illisible : silencieux, la panne du service est déjà signalée ailleurs.
                Event::JoinRequests(Err(_)) => {}
                Event::JoinAnswered(id, accepted, result) => {
                    let error = result.err().map(|e| e.to_string());
                    if accepted && self.join_create_stage == Some(JoinCreateStage::Accept) {
                        self.seat_pending = false;
                        self.add_seat = None;
                        self.join_create_stage = None;
                        if error.as_deref().is_some_and(|e| {
                            e.starts_with("not_found") || e.starts_with("conflict")
                        }) {
                            self.modal_error = Some("La demande a expiré, le membre et la place sont prêts ; demande au joueur de réessayer.".into());
                        }
                    }
                    self.join.answered(&id, accepted, error.as_deref());
                }
                Event::Clients(seat, Ok(names)) => {
                    self.clients.insert(seat, names);
                    self.devices_error = None;
                }
                Event::Clients(_, Err(e)) => {
                    self.devices_error = Some(notice::service_error(&e.to_string()))
                }
                Event::Pair(Ok(())) => {
                    self.clients_asked.clear();
                    self.pair_pending = false;
                    self.pairing = false;
                    self.pair_pin.clear();
                    self.devices_error = None;
                }
                Event::Pair(Err(e)) => {
                    self.pair_pending = false;
                    self.devices_error = Some(notice::service_error(&e.to_string()));
                }
                Event::ClientsRemoved(Err(e)) => {
                    self.devices_error = Some(notice::service_error(&e.to_string()))
                }
                Event::ClientsRemoved(Ok(())) => {
                    self.clients_asked.clear();
                    self.devices_error = None;
                }
                Event::Settings(result) => {
                    self.settings_pending = false;
                    match result {
                        Ok(settings) => {
                            self.show_indicator = Some(settings.preview.show_indicator);
                            self.settings_error = None;
                        }
                        Err(e) => self.settings_error = Some(notice::service_error(&e.to_string())),
                    }
                }
                Event::Authorization(result) => {
                    let revoking = self.authorization_pending;
                    self.authorization_pending = false;
                    match result {
                        Ok(state) => {
                            if revoking && !state.authorized {
                                logging::record(
                                    "INFO",
                                    "Autorisation d'ouverture sans UAC retirée pour ce compte",
                                );
                                self.authorization_message = Some((
                                    "Autorisation retirée. La prochaine ouverture de Kinseat demandera de nouveau les droits administrateur.".into(),
                                    false,
                                ));
                            }
                            self.authorization = Some(state);
                        }
                        Err(e) => {
                            self.authorization_message =
                                Some((notice::service_error(&e.to_string()), true))
                        }
                    }
                }
                Event::DiagnosticsLevel(result) => {
                    self.diagnostic_pending = false;
                    match result {
                        Ok(level) => {
                            self.diagnostic_level = Some(level);
                            logging::set_detailed(level == DiagnosticLevel::Detailed);
                            self.diagnostic_error = None;
                        }
                        Err(_) => {
                            self.diagnostic_error = Some(
                                "Impossible de lire ou modifier le niveau des journaux.".into(),
                            )
                        }
                    }
                }
                Event::DiagnosticsExport(result) => {
                    self.export_pending = false;
                    match result {
                        Ok(path) => {
                            self.export_path = Some(path);
                            self.export_error = None;
                            logging::record("INFO", "Rapport de diagnostic créé");
                        }
                        Err(_) => self.export_error = Some("Création du rapport impossible. Vérifie la connexion au service et les droits administrateur.".into()),
                    }
                }
                Event::Action(seat, action, result) => {
                    self.seat_actions_pending.remove(&seat);
                    if let Err(e) = result {
                        let label = match action.as_str() {
                            "disconnect" => "Déconnecter le flux",
                            "restart_stream" => "Relancer le flux",
                            "close" => "Fermer la session",
                            "start" => "Démarrer la place",
                            _ => "Action",
                        };
                        self.modal_error = Some(format!(
                            "{label} : {}",
                            notice::action_error(&e.to_string())
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    fn stop_preview(&mut self) {
        if let Some(seat) = self.preview.take() {
            self.dispatch(Command::PreviewStop(seat));
        }
        self.preview_texture = None;
        self.preview_frame = None;
        self.preview_error = None;
    }
    fn open_preview(&mut self, seat: String) {
        self.stop_preview();
        self.preview = Some(seat.clone());
        self.preview_modal.reset();
        self.preview_started = Instant::now();
        if !self.demo {
            self.dispatch(Command::PreviewStart(seat));
        }
    }
    fn open_schedule(&mut self, seat: String) {
        self.minutes = "15".into();
        self.message = session::DEFAULT_MESSAGE.into();
        self.modal_error = None;
        self.schedule = Some(seat);
    }
    fn ui_preferences(&self) -> preferences::Preferences {
        preferences::Preferences {
            reduced_motion: self.reduced_motion,
            dark: self.dark,
            default_profile: self.default_profile.clone(),
            reserve_mb: self.reserve_mb,
            dismissed_logon_tasks: self.dismissed_logon_tasks.clone(),
            check_updates: self.updates.automatic,
        }
    }
    fn save_ui_preferences(&self) {
        if self.demo {
            return;
        }
        if let Err(error) = preferences::store(&self.ui_preferences()) {
            logging::record(
                "WARN",
                &format!("Préférences d'interface non enregistrées : {error}"),
            );
        }
    }
    fn service_status_indicator(&self) -> (egui::Color32, &'static str, &'static str) {
        if self.fault.is_some() {
            (theme::err(), "Service indisponible", "Streaming")
        } else if self.pending && self.health.is_none() {
            (theme::warn(), "Connexion…", "Connecting")
        } else if self.demo {
            (theme::ok(), "Démonstration", "Streaming")
        } else if let Some(health) = &self.health {
            if health.health.status.eq_ignore_ascii_case("Error")
                || health.health.status.eq_ignore_ascii_case("Critical")
            {
                (theme::err(), "Service en alerte", "Streaming")
            } else if !health.rdp_wrapper_active
                || health.health.status.eq_ignore_ascii_case("Warning")
                || !health.health.issues.is_empty()
            {
                (theme::warn(), "Service actif · avertissement", "Streaming")
            } else {
                (theme::ok(), "Service en cours", "Streaming")
            }
        } else {
            (theme::ok(), "Service en cours", "Streaming")
        }
    }
    /// Barre du haut : nom, onglets dans une bulle, état du service.
    fn top_bar(&mut self, ctx: &egui::Context) {
        const PAGES: [Page; 5] = [
            Page::Overview,
            Page::Members,
            Page::Devices,
            Page::Library,
            Page::Settings,
        ];
        egui::TopBottomPanel::top("navigation")
            .exact_height(88.0)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let area = ui.max_rect();
                let line = area.top() + 46.0;
                let wide = area.width() >= 960.0;
                let margin = page_margin(area.width());

                // Le logo compte les places : une barre par joueur, haute quand il joue.
                let count = self.seats.len();
                let slots = if count > 6 { 2 } else { count.max(2) };
                let emblem = egui::Rect::from_min_size(
                    egui::pos2(area.left() + margin, line - 13.5),
                    egui::vec2((slots * 12) as f32, 27.0),
                );
                if (1..=6).contains(&count) {
                    let bars: Vec<(f32, egui::Color32)> = self
                        .seats
                        .iter()
                        .map(|seat| {
                            let height = match seat.status.as_str() {
                                "Streaming" => 1.0,
                                "Ready" => 0.66,
                                "Provisioning" => 0.5,
                                _ => 0.34,
                            };
                            let color = theme::member_color(&seat.account_name);
                            let faded = seat.status == "Offline" || seat.status == "Error";
                            (height, if faded { theme::alpha(color, 120) } else { color })
                        })
                        .collect();
                    theme::bars(ui, emblem, ui.id().with("logo"), &bars);
                    let playing = self.seats.iter().filter(|s| s.status == "Streaming").count();
                    ui.interact(emblem, ui.id().with("logo-aide"), egui::Sense::hover())
                        .on_hover_text(format!(
                            "Une barre par place, haute quand le joueur est en jeu.\n{playing} en jeu sur {count}."
                        ));
                } else {
                    theme::emblem(ui.painter(), emblem);
                }
                if wide {
                    ui.painter().text(
                        egui::pos2(emblem.right() + 10.0, line),
                        egui::Align2::LEFT_CENTER,
                        "Kinseat",
                        theme::title_font(19.0),
                        theme::primary(),
                    );
                }

                let places = matches!(self.page, Page::Seats | Page::Preview | Page::Notice);
                let selected = PAGES
                    .iter()
                    .position(|page| self.page == *page || (places && *page == Page::Overview))
                    .unwrap_or(0);
                let (bar, chosen) = theme::tabs(
                    ui,
                    egui::pos2(area.center().x, line),
                    &PAGES.map(|page| theme::Tab {
                        label: page.label(),
                        blocked: "",
                    }),
                    selected,
                    if wide { 21.0 } else { 14.0 },
                );
                if let Some(index) = chosen {
                    self.open_page(PAGES[index]);
                }

                let right = egui::Rect::from_min_max(
                    egui::pos2(bar.right() + 12.0, line - 20.0),
                    egui::pos2(area.right() - margin, line + 20.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(right)
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                if theme::theme_button(&mut child, &mut self.dark).changed() {
                    self.save_ui_preferences();
                }
                self.service_pill(&mut child, ctx, wide);
                if self.updates.badge(&mut child) {
                    self.page = Page::Settings;
                }
            });
    }
    fn service_pill(&self, ui: &mut egui::Ui, ctx: &egui::Context, wide: bool) {
        let (color, label, state) = self.service_status_indicator();
        let dot = if state == "Connecting" {
            theme::pulse(ctx, state, self.reduced_motion, color)
        } else {
            color
        };
        // La phrase complète reste dans l'infobulle : la place manque à côté des onglets.
        let short = label.split(" · ").next().unwrap_or(label);
        let galley = ui.painter().layout_no_wrap(
            short.to_owned(),
            egui::FontId::proportional(14.0),
            theme::primary(),
        );
        let show_text = wide && galley.size().x + 44.0 <= ui.available_width();
        let width = if show_text {
            galley.size().x + 44.0
        } else {
            40.0
        };
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, 40.0), egui::Sense::hover());
        theme::paint_bubble(ui.painter(), rect, 20, 0.0);
        let center = if show_text {
            egui::pos2(rect.left() + 19.0, rect.center().y)
        } else {
            rect.center()
        };
        ui.painter().circle_filled(center, 5.0, dot);
        if show_text {
            ui.painter().galley(
                egui::pos2(center.x + 12.0, rect.center().y - galley.size().y * 0.5),
                galley,
                theme::primary(),
            );
        }
        response.on_hover_text(format!(
            "{label}\n{}\nVersion {}",
            self.machine_name(),
            env!("CARGO_PKG_VERSION")
        ));
    }
    fn machine_name(&self) -> String {
        if self.demo {
            return "PC du salon".into();
        }
        std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Ce PC".into())
    }
    fn open_page(&mut self, page: Page) {
        if self.page != page {
            self.stop_preview();
        }
        self.page = page;
        if page == Page::Settings && !self.demo {
            self.settings_pending = true;
            self.diagnostic_pending = true;
            self.dispatch(Command::SettingsGet);
            self.dispatch(Command::DiagnosticsGetLevel);
            self.dispatch(Command::AuthorizationGet);
        }
        logging::record("INFO", "Navigation dans l'application");
    }
    fn seat_intent(&mut self, intent: views::SeatIntent) {
        match intent {
            views::SeatIntent::ClearHistory(ids) => self.hidden_notices.extend(ids),
            views::SeatIntent::Delete(id) => {
                self.purge_account = self
                    .seats
                    .iter()
                    .find(|s| s.id == id)
                    .and_then(|s| {
                        self.accounts.as_ref().and_then(|accounts| {
                            accounts.iter().find(|a| a.username == s.account_name)
                        })
                    })
                    .is_some_and(|account| account.is_managed);
                self.delete_seat = Some(id);
                self.delete_report = None;
            }
            views::SeatIntent::Settings(id) => {
                if let Some(s) = self.seats.iter().find(|s| s.id == id) {
                    self.seat_resolution = (s.width, s.height);
                }
                self.seat_settings_status = None;
                self.lightening_report = None;
                if let Some(s) = self.seats.iter().find(|s| s.id == id) {
                    self.graphics_choice = settings_page::applied_graphics(s);
                    self.lightening_draft = s.lightening.clone();
                    self.desktop_browser_draft =
                        self.desktop_browser.get(&id).copied().unwrap_or(false);
                }
                self.seat_settings = Some(id.clone());
                if !self.demo {
                    self.dispatch(Command::LighteningReport(id));
                }
            }
            views::SeatIntent::Preview(id) => self.open_preview(id),
            views::SeatIntent::Schedule(id) => self.open_schedule(id),
            views::SeatIntent::ConfirmClose(id) => self.confirm_close = Some(id),
            views::SeatIntent::Command(cmd) => self.dispatch(cmd),
        }
    }
    fn show_fault(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if let Some(fault) = &self.fault {
            let (title, explanation) = errors::description(fault.kind);
            let mut retry = false;
            let mut elevate = false;
            ui.add_space(32.0);
            theme::frame().inner_margin(24).show(ui, |ui| {
                ui.set_width(ui.available_width().min(620.0));
                views::badge(
                    ui,
                    if fault.kind == errors::Kind::Permission {
                        "Accès limité"
                    } else {
                        "Hors ligne"
                    },
                    theme::warn(),
                );
                ui.add_space(8.0);
                ui.label(theme::title(title, 21.0));
                ui.add_space(8.0);
                ui.label(theme::text(explanation, 14.0, theme::secondary()));
                ui.add_space(24.0);
                let label = if fault.kind == errors::Kind::Permission {
                    "Autoriser Kinseat sur ce compte (une seule fois)"
                } else {
                    "Réessayer"
                };
                let clicked = theme::small_button(ui, label, theme::Look::Primary).clicked();
                if fault.kind == errors::Kind::Permission {
                    elevate = clicked;
                } else {
                    retry = clicked;
                }
                ui.add_space(16.0);
                egui::CollapsingHeader::new(theme::text(
                    "Détails techniques",
                    12.0,
                    theme::secondary(),
                ))
                .show(ui, |ui| {
                    ui.label(theme::text(&fault.detail, 12.0, theme::secondary()));
                });
            });
            if retry {
                self.refresh(ctx);
            }
            if elevate {
                #[cfg(windows)]
                match errors::elevate() {
                    Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(error) => {
                        self.screenshot_error =
                            Some(format!("Relance annulée ou impossible : {error}"))
                    }
                }
            }
        }
        if let Some(error) = &self.screenshot_error {
            ui.label(theme::text(error, 14.0, theme::err()));
        }
    }
    fn preview_panel(&mut self, ctx: &egui::Context) {
        let Some(seat) = self.preview.clone() else {
            return;
        };
        if self.demo {
            let image = notice::demo_image(self.preview_started.elapsed());
            if let Some(texture) = &mut self.preview_texture {
                texture.set(image, egui::TextureOptions::LINEAR);
            } else {
                self.preview_texture =
                    Some(ctx.load_texture("image-démo", image, egui::TextureOptions::LINEAR));
            }
        }
        let mut close = false;
        let mut schedule = false;
        let member = self
            .seats
            .iter()
            .find(|s| s.id == seat)
            .map(|s| s.account_name.as_str())
            .unwrap_or("Membre inconnu");
        // Entrée programme la fin de session, sauf si un bouton ou un champ a le focus clavier.
        if !self.preview_modal.is_closing()
            && ctx.input(|i| i.key_pressed(egui::Key::Enter))
            && ctx.memory(|m| m.focused().is_none())
        {
            schedule = true;
        }
        let screen = ctx.screen_rect().size();
        let modal_state = self.preview_modal.show(
            ctx,
            egui::Id::new("seat-preview"),
            (screen.x - 80.0).clamp(320.0, 740.0),
            self.reduced_motion,
            |ui, close_req| {
                ui.label(theme::title("Aperçu de session", 18.0));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(theme::title(member, 17.0));
                    let (label, color) = if self.demo { ("Image de démonstration".into(), theme::warn()) }
                        else if let Some(f) = &self.preview_frame {
                            if f.live && f.age_seconds.unwrap_or(0.0) <= 3.0 {
                                ("En direct".into(), theme::ok())
                            } else {
                                let time = f.captured_at_utc.as_deref().map(views::local_time).and_then(|s| s.get(11..19).map(str::to_owned)).unwrap_or_else(|| "--:--:--".into());
                                (format!("Image du {time} — pas de direct"), theme::warn())
                            }
                        } else { ("Démarrage de l'aperçu…".into(), theme::warn()) };
                    views::badge(ui, &label, color);
                });
                ui.add_space(12.0);
                if let Some(error) = &self.preview_error { ui.label(theme::text(format!("Aperçu indisponible : {error}"), 14.0, theme::err())); }
                if let Some(texture) = &self.preview_texture {
                    let size = texture.size_vec2();
                    let room_h = (ui.ctx().screen_rect().height() - 250.0).max(140.0);
                    let width = ui.available_width().min(700.0).min(room_h * size.x / size.y);
                    ui.image((texture.id(), egui::vec2(width, width * size.y / size.x)));
                } else if self.preview_error.is_none() { ui.label("Démarrage de l'aperçu…"); }
                ui.add_space(12.0);
                ui.label(theme::text(if self.show_indicator == Some(false) { "L’indicateur est masqué chez le joueur. Aucune image n’est enregistrée." } else { "Le joueur voit un badge “Aperçu en cours” pendant l’observation. Aucune image n’est enregistrée." }, 14.0, theme::secondary()));
                ui.add_space(12.0);
                let (stopped, ending) = dialog::actions(
                    ui,
                    "Arrêter l'aperçu",
                    "Programmer la fin…",
                    theme::Look::Primary,
                    true,
                );
                *close_req |= stopped;
                schedule |= ending;
            },
        );
        if modal_state == theme::ModalAction::Closed {
            close = true;
            self.preview_modal.reset();
        }
        if close {
            self.stop_preview();
        }
        if schedule {
            self.open_schedule(seat);
        }
    }
    fn logon_tasks_banner(&mut self, ui: &mut egui::Ui) {
        let Some(tasks) = self.logon_tasks.clone() else {
            return;
        };
        if !logon_tasks::visible(&tasks, &self.dismissed_logon_tasks) {
            return;
        }
        let n = tasks.iter().filter(|task| !task.restricted).count();
        theme::frame().inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let message = logon_tasks::count_label(n);
            // Les actions passent à la ligne plutôt que de sortir de la fenêtre.
            ui.spacing_mut().interact_size.y = 38.0;
            ui.horizontal_wrapped(|ui| {
                ui.label(theme::text(&message, 14.0, theme::primary()));
                ui.add_space(12.0);
                if theme::small_button(ui, "Les limiter à ma session…", theme::Look::Primary)
                    .clicked()
                {
                    self.limit_all_logon_tasks();
                }
                if theme::small_button(ui, "Détails", theme::Look::Plain).clicked() {
                    self.logon_details = true;
                }
                if theme::small_button(ui, "Ne plus afficher", theme::Look::Plain).clicked() {
                    self.dismissed_logon_tasks = tasks
                        .iter()
                        .filter(|t| !t.restricted)
                        .map(logon_tasks::key)
                        .collect();
                    self.save_ui_preferences();
                }
            });
        });
        ui.add_space(20.0);
    }
    /// Prépare la confirmation pour tous les programmes qui s'ouvrent dans chaque place.
    fn limit_all_logon_tasks(&mut self) {
        let open: Vec<_> = self
            .logon_tasks
            .iter()
            .flatten()
            .filter(|t| !t.restricted)
            .collect();
        self.logon_selected = open.iter().map(|t| logon_tasks::key(t)).collect();
        let changes = open
            .iter()
            .map(|t| (t.path.clone(), t.name.clone(), false))
            .collect();
        self.logon_confirm = Some(changes);
    }
    fn request_accounts(&mut self) {
        if self.accounts.is_none() && !self.accounts_requested {
            self.accounts_requested = true;
            self.dispatch(Command::AccountsList);
        }
    }
    fn open_add_seat(&mut self, account: Option<String>) {
        self.members_error = None;
        self.request_accounts();
        self.add_seat = Some((account.unwrap_or_default(), String::new()));
        self.add_seat_modal.reset();
        self.graphics_choice = kinseat_ipc::GraphicsChoice::preset(&self.default_profile);
        if !self.demo {
            self.dispatch(Command::GpuBudget);
        }
    }
    fn seat_modals(&mut self, ctx: &egui::Context) {
        if let Some((mut account, mut display)) = self.add_seat.clone() {
            let (mut cancel, mut submit, mut open_member) = (false, false, false);
            let modal_state = self.add_seat_modal.show(
                ctx,
                egui::Id::new("add-seat-modal"),
                440.0_f32.min(ctx.screen_rect().width() - 80.0),
                self.reduced_motion,
                |ui, close_req| {
                    ui.label(theme::title("Nouvelle place", 20.0));
                    ui.add_space(12.0);
                    let free: Vec<String> = self.accounts.as_deref().unwrap_or_default().iter()
                        .filter(|a| a.is_managed && !a.has_seat).map(|a| a.username.clone()).collect();
                    let max_body = (ctx.screen_rect().height() - 240.0).max(200.0);
                    // Hauteur du corps fixée d'emblée (contenu mesuré à l'image précédente, sinon
                    // maximum) : sans cela la zone défilante grandit de ~50 px par image et les
                    // boutons du bas restent sans place tant que la fenêtre n'a pas fini de se
                    // dimensionner.
                    let body_key = egui::Id::new("add-seat-body-height");
                    let body_h = ctx
                        .data(|d| d.get_temp::<f32>(body_key))
                        .map_or(max_body, |h| h.clamp(80.0, max_body));
                    let so = egui::ScrollArea::vertical()
                        .id_salt("add-seat-scroll")
                        .auto_shrink([false, false])
                        .min_scrolled_height(body_h)
                        .max_height(body_h)
                        .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    let from_join = self.join_after_create.is_some();
                    if from_join {
                        if free.is_empty() {
                            self.join_new_member = true;
                        } else if self.join_create_stage.is_none() {
                            let current = usize::from(!self.join_new_member);
                            if let Some(index) =
                                theme::segments(ui, &["Nouveau membre", "Membre existant"], Some(current))
                            {
                                self.join_new_member = index == 0;
                            }
                        }
                    }
                    if from_join && self.join_new_member {
                        if let Some((name, mode, pw, pw2)) = self.new_member.as_mut() {
                            ui.add_enabled_ui(!self.seat_pending && self.join_create_stage.is_none(), |ui| {
                                dialog::field(ui, "Nom du compte", name, "Lettres sans accent, chiffres ou tiret", false, 20);
                            });
                            if self.join_create_stage.is_none() { member_credentials(ui, mode, pw, pw2); }
                        }
                    } else {
                        theme::caption(ui, "Pour qui ?");
                        if self.accounts.is_none() {
                            theme::note(ui, "Lecture des comptes", theme::secondary());
                        } else if free.is_empty() {
                            theme::note(ui, "Tous les membres ont déjà une place. Ajoute d'abord un membre.", theme::secondary());
                            if theme::small_button(ui, "Ajouter un membre", theme::Look::Plain).clicked() {
                                open_member = true;
                                cancel = true;
                            }
                        } else {
                            let names: Vec<&str> = free.iter().map(String::as_str).collect();
                            if let Some(index) = dialog::people(ui, &names, &account) {
                                account = free[index].clone();
                            }
                        }
                    }
                    dialog::field(ui, "Nom affiché (facultatif)", &mut display, "Salon, Chambre de Léa…", false, 40);
                    graphics::selector(ui, "create-graphics", &mut self.graphics_choice);
                    graphics::gauge(ui, self.gpu_budget.as_ref(), &self.graphics_choice);
                    if let Some(error) = &self.gpu_error { ui.label(theme::text(error, 13.0, theme::warn())); }
                    if let Some(error) = &self.members_error { ui.add_space(6.0); ui.label(theme::text(error, 13.0, theme::err())); }
                    if self.seat_pending {
                        ui.horizontal(|ui| {
                            theme::loader(ui, 20.0, theme::accent());
                            ui.label(match self.join_create_stage {
                                Some(JoinCreateStage::Member) => "Création du membre…",
                                Some(JoinCreateStage::Accept) => "Acceptation de la demande…",
                                _ => "Préparation de la place…",
                            });
                        });
                    }
                    });
                    let measured = so.content_size.y;
                    if (measured - body_h).abs() > 0.5 && measured < max_body {
                        ctx.request_repaint();
                    }
                    ctx.data_mut(|d| d.insert_temp(body_key, measured));
                        let new_member = self.join_after_create.is_some() && self.join_new_member;
                        let ready = if self.join_create_stage == Some(JoinCreateStage::RetrySeat) {
                            !account.is_empty()
                        } else if new_member {
                            self.new_member.is_some() && self.accounts.is_some()
                        } else {
                            !account.is_empty() && free.contains(&account)
                        };
                        let label = if self.join_create_stage == Some(JoinCreateStage::RetrySeat) {
                            "Réessayer"
                        } else if new_member { "Créer le membre et la place" } else { "Créer la place" };
                        let can_submit = !self.seat_pending && ready;
                        let (cancelled, accepted) =
                            dialog::actions(ui, "Annuler", label, theme::Look::Primary, can_submit);
                        if cancelled && !self.seat_pending {
                            *close_req = true;
                        }
                        if can_submit && (accepted || ctx.input(|i| i.key_pressed(egui::Key::Enter))) {
                            submit = true;
                        }
                },
            );
            if modal_state == theme::ModalAction::Closed {
                cancel = true;
                self.add_seat_modal.reset();
            }
            if cancel && !self.seat_pending {
                self.add_seat = None;
                self.join_after_create = None;
                self.join_create_stage = None;
                self.new_member = if open_member {
                    Some((
                        String::new(),
                        CredentialMode::default(),
                        String::new(),
                        String::new(),
                    ))
                } else {
                    None
                };
                self.members_error = None;
            } else {
                self.add_seat = Some((account.clone(), display.clone()));
            }
            if submit {
                self.members_error = None;
                if self.join_after_create.is_some()
                    && self.join_new_member
                    && self.join_create_stage != Some(JoinCreateStage::RetrySeat)
                {
                    if let Some((name, mode, pw, pw2)) = self.new_member.clone() {
                        if !valid_member_name(&name) {
                            self.members_error = Some("Nom invalide : 1 à 20 caractères, lettres sans accent, chiffres, - ou _.".into());
                        } else if let Err(error) = mode.validate(&pw, &pw2) {
                            self.members_error = Some(error.into());
                        } else if self.accounts.as_ref().is_some_and(|list| {
                            list.iter().any(|a| a.username.eq_ignore_ascii_case(&name))
                        }) {
                            self.members_error = Some("Ce nom de membre est déjà utilisé.".into());
                        } else {
                            self.seat_pending = !self.demo;
                            self.join_create_stage = Some(JoinCreateStage::Member);
                            self.add_seat = Some((name.clone(), display));
                            self.new_member =
                                Some((name.clone(), mode, String::new(), String::new()));
                            self.dispatch(Command::AccountCreate {
                                name,
                                credential: mode.credential(pw),
                            });
                        }
                    }
                } else {
                    self.seat_pending = !self.demo;
                    if self.join_after_create.is_some() {
                        self.join_create_stage = Some(JoinCreateStage::Seat);
                    }
                    self.dispatch(Command::SeatCreate {
                        account,
                        display_name: display.trim().to_owned(),
                        graphics: self.graphics_choice.clone(),
                    });
                }
            }
        }
        if self.new_member.is_some() && self.add_seat.is_none() {
            if let Some((mut name, mut mode, mut pw, mut pw2)) = self.new_member.clone() {
                let mut submit = false;
                let state = self.show_dialog(
                    ctx,
                    "add-member",
                    "Ajouter un membre",
                    440.0,
                    |this, ui, close_req| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        dialog::field(
                            ui,
                            "Nom du compte",
                            &mut name,
                            "Lettres sans accent, chiffres ou tiret",
                            false,
                            20,
                        );
                        let previous_mode = mode;
                        member_credentials(ui, &mut mode, &mut pw, &mut pw2);
                        if mode != previous_mode {
                            this.members_error = None;
                        }
                        theme::note(
                            ui,
                            "Un compte Windows standard sera créé, sans droits d'administrateur.",
                            theme::secondary(),
                        );
                        dialog::error(ui, this.members_error.as_deref());
                        let (cancelled, accepted) = dialog::actions(
                            ui,
                            "Annuler",
                            "Créer le membre",
                            theme::Look::Primary,
                            !this.seat_pending,
                        );
                        *close_req |= cancelled;
                        submit = accepted;
                    },
                );
                if state == theme::ModalAction::Closed {
                    self.new_member = None;
                    self.members_error = None;
                } else if submit {
                    let valid_name = !name.is_empty()
                        && name.len() <= 20
                        && name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                    if !valid_name {
                        self.members_error = Some(
                        "Nom invalide : 1 à 20 caractères, lettres sans accent, chiffres, - ou _."
                            .into(),
                    );
                        self.new_member = Some((name, mode, pw, pw2));
                    } else if let Err(error) = mode.validate(&pw, &pw2) {
                        self.members_error = Some(error.into());
                        if pw != pw2 {
                            pw2.clear();
                        }
                        self.new_member = Some((name, mode, pw, pw2));
                    } else {
                        self.seat_pending = !self.demo;
                        self.members_error = None;
                        self.new_member = Some((name.clone(), mode, String::new(), String::new()));
                        self.dispatch(Command::AccountCreate {
                            name,
                            credential: mode.credential(pw),
                        });
                    }
                } else {
                    self.new_member = Some((name, mode, pw, pw2));
                }
            }
        }
        if let Some(id) = self.delete_seat.clone() {
            let mut confirm = false;
            let who = self
                .seats
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.account_name.clone())
                .unwrap_or_default();
            let state = self.show_dialog(
                ctx,
                "delete-seat",
                "Supprimer cette place ?",
                440.0,
                |this, ui, close_req| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    dialog::person_line(ui, &who, &who, "Sa session Windows sera fermée.");
                    theme::note(ui, "Ce qui n'est pas sauvegardé sera perdu.", theme::err());
                    theme::switch(
                        ui,
                        "Supprimer aussi son compte Windows et ses fichiers",
                        "",
                        &mut this.purge_account,
                    );
                    if this.seat_pending {
                        theme::loader(ui, 20.0, theme::accent());
                    }
                    let (cancelled, accepted) = dialog::actions(
                        ui,
                        "Annuler",
                        "Supprimer la place",
                        theme::Look::Danger,
                        !this.seat_pending,
                    );
                    *close_req |= cancelled;
                    confirm = accepted;
                },
            );
            let cancel = state == theme::ModalAction::Closed;
            if cancel {
                self.delete_seat = None;
            }
            if confirm {
                self.seat_pending = !self.demo;
                self.dispatch(Command::SeatDelete {
                    seat: id,
                    purge_account: self.purge_account,
                });
            }
        }
        if let Some(report) = self.delete_report.clone() {
            let mut retry = false;
            let state = self.show_dialog(
                ctx,
                "delete-report",
                "Compte rendu de suppression",
                440.0,
                |this, ui, close_req| {
                    ui.label(errors::removed_summary(&report.removed));
                    for failure in &report.failed {
                        ui.label(theme::text(
                            format!(
                                "{} : {}",
                                errors::delete_item_label(&failure.item),
                                failure.reason
                            ),
                            13.0,
                            theme::err(),
                        ));
                    }
                    if let Some(reason) = &report.account_kept {
                        ui.label(format!(
                            "Compte Windows conservé : {}",
                            errors::account_kept_label(reason)
                        ));
                    }
                    if report.failed.is_empty() || this.delete_retry_id.is_none() {
                        *close_req |= dialog::close(ui);
                    } else {
                        let (closed, again) =
                            dialog::actions(ui, "Fermer", "Réessayer", theme::Look::Primary, true);
                        *close_req |= closed;
                        retry = again;
                    }
                },
            );
            if retry {
                self.delete_report = None;
                self.delete_seat = self.delete_retry_id.clone();
                if let Some(id) = self.delete_seat.clone() {
                    self.seat_pending = !self.demo;
                    self.dispatch(Command::SeatDelete {
                        seat: id,
                        purge_account: self.purge_account,
                    });
                }
            } else if state == theme::ModalAction::Closed {
                self.delete_report = None;
                self.delete_retry_id = None;
            }
        }
        if let Some(account) = self.delete_member.clone() {
            let has_seat = self.accounts.as_ref().is_some_and(|accounts| {
                accounts.iter().any(|a| a.username == account && a.has_seat)
            }) || self.seats.iter().any(|seat| seat.account_name == account);
            let mut confirm = false;
            let state = self.show_dialog(
                ctx,
                "delete-member",
                "Supprimer ce membre ?",
                440.0,
                |this, ui, close_req| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    dialog::person_line(
                        ui,
                        &account,
                        &account,
                        if has_seat {
                            "Sa place sera supprimée aussi."
                        } else {
                            ""
                        },
                    );
                    theme::note(
                        ui,
                        "Son compte Windows et tous ses fichiers seront supprimés définitivement.",
                        theme::err(),
                    );
                    theme::switch(
                        ui,
                        "J'ai compris, supprimer ses fichiers",
                        "",
                        &mut this.delete_member_checked,
                    );
                    if this.seat_pending {
                        theme::loader(ui, 20.0, theme::accent());
                    }
                    let ready =
                        views::member_delete_enabled(this.delete_member_checked, this.seat_pending);
                    let (cancelled, accepted) = dialog::actions(
                        ui,
                        "Annuler",
                        "Supprimer le membre",
                        theme::Look::Danger,
                        ready,
                    );
                    *close_req |= cancelled;
                    confirm = accepted;
                },
            );
            let cancel = state == theme::ModalAction::Closed;
            if cancel && !self.seat_pending {
                self.delete_member = None;
                self.delete_member_checked = false;
            } else if confirm {
                self.seat_pending = !self.demo;
                self.dispatch(Command::AccountDelete(account));
            }
        }
        if let Some(report) = self.member_delete_report.clone() {
            let mut retry = false;
            let state = self.show_dialog(
                ctx,
                "member-delete-report",
                "Compte rendu de suppression du membre",
                440.0,
                |this, ui, close_req| {
                    ui.label(errors::removed_summary(&report.removed));
                    for failure in &report.failed {
                        ui.label(theme::text(
                            format!(
                                "{} : {}",
                                errors::delete_item_label(&failure.item),
                                failure.reason
                            ),
                            13.0,
                            theme::err(),
                        ));
                    }
                    if let Some(reason) = &report.account_kept {
                        ui.label(format!(
                            "Compte Windows conservé : {}",
                            errors::account_kept_label(reason)
                        ));
                    }
                    if report.failed.is_empty() || this.member_delete_retry.is_none() {
                        *close_req |= dialog::close(ui);
                    } else {
                        let (closed, again) =
                            dialog::actions(ui, "Fermer", "Réessayer", theme::Look::Primary, true);
                        *close_req |= closed;
                        retry = again;
                    }
                },
            );
            if retry {
                self.member_delete_report = None;
                if let Some(account) = self.member_delete_retry.clone() {
                    self.delete_member = Some(account.clone());
                    self.seat_pending = !self.demo;
                    self.dispatch(Command::AccountDelete(account));
                }
            } else if state == theme::ModalAction::Closed {
                self.member_delete_report = None;
                self.member_delete_retry = None;
                self.delete_member_checked = false;
            }
        }
    }
    fn join_modals(&mut self, ctx: &egui::Context) {
        if self.add_seat.is_some()
            && (self.join_after_create.is_some()
                || self.join_create_stage == Some(JoinCreateStage::Accept))
        {
            return;
        }
        let first = self.join.pending().first().map(|r| r.id.clone());
        if !self.demo && first.is_some() && first != self.budget_for_join {
            // Fresh budget for each new request: seats may have changed since the last fetch.
            self.dispatch(Command::GpuBudget);
        }
        self.budget_for_join = first;
        for action in self.join.show(
            ctx,
            &self.seats,
            self.gpu_budget.as_ref(),
            self.reduced_motion,
        ) {
            match action {
                join::Action::Accept {
                    request_id,
                    seat_id,
                    graphics,
                } => {
                    if self.join.accept(&request_id, &seat_id, &self.seats) {
                        self.dispatch(Command::JoinAccept {
                            request_id,
                            seat_id,
                            graphics,
                        });
                    }
                }
                join::Action::CreateSeat {
                    request_id,
                    graphics,
                } => {
                    self.open_add_seat(None);
                    self.graphics_choice = graphics.clone();
                    let existing: Vec<String> = self
                        .accounts
                        .as_deref()
                        .unwrap_or_default()
                        .iter()
                        .map(|a| a.username.clone())
                        .collect();
                    let proposed =
                        derive_member_name(self.join.pseudo(&request_id).unwrap_or(""), &existing);
                    self.join_new_member = self
                        .accounts
                        .as_ref()
                        .is_some_and(|accounts| accounts.iter().all(|a| a.has_seat));
                    self.new_member = Some((
                        proposed,
                        CredentialMode::default(),
                        String::new(),
                        String::new(),
                    ));
                    self.join_create_stage = None;
                    self.join_after_create = Some((request_id, graphics));
                }
                join::Action::Refuse(request_id) => {
                    self.join.refuse(&request_id);
                    self.dispatch(Command::JoinRefuse(request_id));
                }
                join::Action::GoToSeats => self.page = Page::Seats,
                join::Action::Dismiss(request_id) => self.join.dismiss(&request_id),
            }
        }
    }
    fn show_dialog(
        &mut self,
        ctx: &egui::Context,
        key: &'static str,
        title: &str,
        width: f32,
        contents: impl FnOnce(&mut Self, &mut egui::Ui, &mut bool),
    ) -> theme::ModalAction {
        let mut modal = self.dialog_modals.remove(key).unwrap_or_default();
        let state = modal.show(
            ctx,
            egui::Id::new(key),
            width.min((ctx.screen_rect().width() - 80.0).max(200.0)),
            self.reduced_motion,
            |ui, close_req| {
                ui.label(theme::title(title, 20.0));
                ui.add_space(12.0);
                contents(self, ui, close_req);
            },
        );
        if state != theme::ModalAction::Closed {
            self.dialog_modals.insert(key, modal);
        }
        state
    }
    fn modals(&mut self, ctx: &egui::Context) {
        if self.logon_details {
            let state = self.show_dialog(
                ctx,
                "logon-details",
                "Programmes au démarrage des places",
                630.0,
                |this, ui, close_req| {
                    theme::note(
                        ui,
                        "Activé : le programme s'ouvre dans chaque place. Désactivé : seulement dans ta session.",
                        theme::secondary(),
                    );
                    ui.add_space(6.0);
                    let mut change = None;
                    let mut all = false;
                    if let Some(mut tasks) = this.logon_tasks.clone() {
                        logon_tasks::sort(&mut tasks);
                        egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                            ui.set_width(ui.available_width() - 14.0);
                            for task in &tasks {
                                let mut everywhere = !task.restricted;
                                let detail = format!(
                                    "{}{}\n{}\nCompte : {}",
                                    task.path, task.name, task.execute, task.run_as
                                );
                                if theme::switch(ui, &logon_tasks::name(task), &detail, &mut everywhere).changed() {
                                    change = Some((task.path.clone(), task.name.clone(), everywhere));
                                }
                            }
                        });
                        all = tasks.iter().filter(|t| !t.restricted).count() > 1;
                    } else if this.logon_error.is_none() {
                        theme::loader(ui, 22.0, theme::accent());
                    }
                    if let Some(change) = change {
                        if !change.2 {
                            this.logon_selected.push(format!("{}{}", change.0, change.1));
                        }
                        this.logon_confirm = Some(vec![change]);
                    }
                    dialog::error(ui, this.logon_error.as_deref());
                    for report in &this.logon_report {
                        theme::note(ui, report, theme::secondary());
                    }
                    if all {
                        let (closed, limit) =
                            dialog::actions(ui, "Fermer", "Tout limiter à ma session…", theme::Look::Primary, true);
                        *close_req |= closed;
                        if limit {
                            this.limit_all_logon_tasks();
                        }
                    } else {
                        *close_req |= dialog::close(ui);
                    }
                },
            );
            if state == theme::ModalAction::Closed {
                self.logon_details = false;
            }
        }
        if let Some(changes) = self.logon_confirm.clone() {
            let mut confirm = false;
            let state = self.show_dialog(
                ctx,
                "logon-confirm",
                "Modifier ces programmes ?",
                460.0,
                |this, ui, close_req| {
                    let restoring = changes.iter().any(|(_, _, restore)| *restore);
                    theme::note(
                        ui,
                        if restoring {
                            "Ce programme s'ouvrira de nouveau dans chaque place."
                        } else {
                            "Ces programmes ne s'ouvriront plus que dans ta session. Tu pourras revenir en arrière."
                        },
                        theme::secondary(),
                    );
                    for (path, name, restore) in &changes {
                        let key = format!("{path}{name}");
                        let display = this
                            .logon_tasks
                            .iter()
                            .flatten()
                            .find(|t| t.path == *path && t.name == *name)
                            .map(logon_tasks::name)
                            .unwrap_or_else(|| name.clone());
                        if *restore || changes.len() == 1 {
                            ui.label(theme::title(display, 15.0));
                            continue;
                        }
                        let mut selected = this.logon_selected.contains(&key);
                        if theme::switch(ui, &display, "", &mut selected).changed() {
                            if selected {
                                this.logon_selected.push(key);
                            } else {
                                this.logon_selected.retain(|k| k != &key);
                            }
                        }
                    }
                    let (cancelled, accepted) =
                        dialog::actions(ui, "Annuler", "Confirmer", theme::Look::Primary, true);
                    *close_req |= cancelled || accepted;
                    confirm = accepted;
                },
            );
            if state == theme::ModalAction::Closed {
                self.logon_confirm = None;
            }
            if confirm {
                self.logon_error = None;
                self.logon_report.clear();
                for (path, name, restore) in changes {
                    if restore || self.logon_selected.contains(&format!("{path}{name}")) {
                        self.dispatch(Command::LogonTaskChange {
                            path,
                            name,
                            restore,
                        });
                    }
                }
            }
        }
        self.seat_modals(ctx);
        self.join_modals(ctx);
        self.seat_settings_window(ctx);
        if self.pairing {
            let mut submit = false;
            let state = self.show_dialog(ctx, "pair-manual", "Associer un appareil", 420.0, |this, ui, close_req| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    theme::note(ui, "Sur l'appareil, ouvre Kinseat Client et choisis cette place : un code s'affiche.", theme::secondary());
                    let ready: Vec<(String, String)> = this.seats.iter()
                        .filter(|s| views::seat_running(&s.status))
                        .map(|s| (s.id.clone(), s.account_name.clone()))
                        .collect();
                    theme::caption(ui, "Place");
                    if ready.is_empty() {
                        theme::note(ui, "Aucune place n'est démarrée. Démarre-la depuis Places.", theme::warn());
                    }
                    let names: Vec<&str> = ready.iter().map(|(_, name)| name.as_str()).collect();
                    let current = ready.iter().find(|(id, _)| *id == this.pair_seat).map_or("", |(_, name)| name);
                    if let Some(index) = dialog::people(ui, &names, current) {
                        this.pair_seat = ready[index].0.clone();
                    }
                    code_frame(ui, |ui| {
                        theme::note(ui, "Code affiché sur l'appareil", theme::secondary());
                        dialog::code(ui, &mut this.pair_pin, false);
                    });
                    dialog::field(ui, "Nom de l'appareil", &mut this.pair_name, "PC portable, Salon…", false, 40);
                    dialog::error(ui, this.devices_error.as_deref());
                    let (cancelled, accepted) = dialog::actions(
                        ui, "Annuler", "Associer", theme::Look::Primary, !this.pair_pending && !ready.is_empty());
                    *close_req |= cancelled;
                    submit = accepted;
                });
            if state == theme::ModalAction::Closed {
                self.pairing = false;
                self.pair_pin.clear();
                self.devices_error = None;
            }
            if submit {
                if self.pair_seat.is_empty()
                    || self.pair_name.trim().is_empty()
                    || self.pair_name.chars().any(char::is_control)
                    || self.pair_pin.len() != 4
                    || !self.pair_pin.bytes().all(|c| c.is_ascii_digit())
                {
                    self.devices_error =
                        Some("Choisis une place, donne un nom et entre les 4 chiffres.".into());
                } else {
                    self.pair_pending = true;
                    self.devices_error = None;
                    let command = Command::Pair {
                        seat: self.pair_seat.clone(),
                        pin: std::mem::take(&mut self.pair_pin),
                        name: self.pair_name.trim().to_owned(),
                    };
                    self.dispatch(command);
                }
            }
        }
        if let Some((seat, name)) = self.remove_client.clone() {
            let mut confirm = false;
            let state = self.show_dialog(ctx, "remove-client", "Retirer cet appareil ?", 400.0, |_this, ui, close_req| {
                    theme::note(ui, format!("{name} ne pourra plus se connecter à cette place sans être associé de nouveau."), theme::secondary());
                    let (cancelled, accepted) =
                        dialog::actions(ui, "Annuler", "Retirer", theme::Look::Danger, true);
                    *close_req |= cancelled || accepted;
                    confirm = accepted;
                });
            if state == theme::ModalAction::Closed {
                self.remove_client = None;
            }
            if confirm {
                self.dispatch(Command::ClientsRemove { seat, name });
            }
        }
        if let Some(seat) = self.schedule.clone() {
            let member = self
                .seats
                .iter()
                .find(|s| s.id == seat)
                .map(|s| s.account_name.clone())
                .unwrap_or_else(|| "Membre inconnu".into());
            let mut submit = false;
            let state = self.show_dialog(ctx, "schedule-modal", "Programmer la fin de session", 440.0, |this, ui, close_req| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    dialog::person_line(ui, &member, &member, "Prévenu tout de suite, puis déconnecté à la fin.");
                    const DELAYS: [&str; 5] = ["5 min", "10 min", "15 min", "30 min", "1 heure"];
                    const MINUTES: [u32; 5] = [5, 10, 15, 30, 60];
                    let mut minutes = this.minutes.parse::<u32>().unwrap_or(10).clamp(1, 120);
                    let shown = format!("{minutes} min");
                    theme::slider(ui, "Dans combien de temps ?", &shown, &mut minutes, 1..=120, 1, theme::accent());
                    if let Some(index) = theme::chips(ui, &DELAYS, |i| MINUTES[i] == minutes) {
                        minutes = MINUTES[index];
                    }
                    this.minutes = minutes.to_string();
                    theme::caption(ui, "Message affiché au joueur");
                    ui.add(
                        egui::TextEdit::multiline(&mut this.message)
                            .desired_width(f32::INFINITY)
                            .desired_rows(3)
                            .margin(egui::Margin::symmetric(12, 9)),
                    )
                    .on_hover_text(format!("{} caractères sur 220", this.message.chars().count()));
                    theme::note(ui, "À zéro, le jeu et toutes ses applications se ferment, même sans sauvegarde.", theme::warn());
                    dialog::error(ui, this.modal_error.as_deref());
                    let (cancelled, accepted) =
                        dialog::actions(ui, "Annuler", "Programmer", theme::Look::Primary, true);
                    *close_req |= cancelled;
                    submit = accepted;
                });
            if state == theme::ModalAction::Closed {
                self.schedule = None;
                self.modal_error = None;
            }
            if submit {
                match notice::validate(&self.minutes, &self.message) {
                    Ok(minutes) => self.dispatch(Command::Schedule {
                        seat,
                        minutes,
                        message: self.message.clone(),
                    }),
                    Err(e) => self.modal_error = Some(e.into()),
                }
            }
        }
        if let Some(seat) = self.confirm_close.clone() {
            let mut confirm = false;
            let mut warn = false;
            let mut disconnect = false;
            let state = self.show_dialog(
                ctx,
                "confirm-close",
                "Fermer la session ?",
                420.0,
                |this, ui, close_req| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    theme::note(
                        ui,
                        "Fermer maintenant fait perdre les parties non sauvegardées. La place reste là et peut être redémarrée.",
                        theme::secondary(),
                    );
                    let busy = this.seat_actions_pending.contains_key(&seat);
                    let width = ui.available_width();
                    let choice = |ui: &mut egui::Ui, label: &str, look, enabled| {
                        ui.add_enabled_ui(enabled, |ui| {
                            theme::button(ui, label, look, width, 42.0, theme::title_font(14.5)).clicked()
                        })
                        .inner
                    };
                    warn = choice(ui, "Prévenir puis fermer…", theme::Look::Primary, true);
                    disconnect = choice(ui, "Couper seulement l'image", theme::Look::Plain, !busy);
                    confirm = choice(ui, "Fermer maintenant", theme::Look::Danger, !busy);
                    if busy {
                        theme::loader(ui, 20.0, theme::accent());
                    }
                    *close_req |= warn || disconnect || confirm || dialog::dismiss(ui, "Annuler");
                },
            );
            if state == theme::ModalAction::Closed {
                self.confirm_close = None;
            }
            if warn {
                self.open_schedule(seat.clone());
            }
            if disconnect {
                self.dispatch(Command::Action {
                    seat: seat.clone(),
                    action: "disconnect",
                });
            }
            if confirm {
                self.dispatch(Command::Action {
                    seat,
                    action: "close",
                });
            }
        }
        if self.schedule.is_none() && self.confirm_close.is_none() {
            if let Some(error) = self.modal_error.clone() {
                let state = self.show_dialog(
                    ctx,
                    "action-error",
                    "Action impossible",
                    400.0,
                    |_this, ui, close_req| {
                        theme::note(ui, error, theme::err());
                        *close_req |= dialog::close(ui);
                    },
                );
                if state == theme::ModalAction::Closed {
                    self.modal_error = None;
                }
            }
        }
    }
    fn capture(&mut self, ctx: &egui::Context) {
        if let Some(path) = &self.screenshot {
            for event in ctx.input(|input| input.events.clone()) {
                if let egui::Event::Screenshot { image, .. } = event {
                    let mut bytes = Vec::with_capacity(image.pixels.len() * 4);
                    for pixel in &image.pixels {
                        bytes.extend_from_slice(&pixel.to_array());
                    }
                    match image::save_buffer(
                        path,
                        &bytes,
                        image.size[0] as u32,
                        image.size[1] as u32,
                        image::ColorType::Rgba8,
                    ) {
                        Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => {
                            self.screenshot_error = Some(format!("Capture impossible : {e}"));
                            self.screenshot = None;
                        }
                    }
                    return;
                }
            }
            self.screenshot_frames = self.screenshot_frames.saturating_add(1);
            // Laisser finir fondus et dimensionnement des fenêtres avant de capturer.
            ctx.request_repaint_after(Duration::from_millis(25));
            if !self.screenshot_requested
                && self.screenshot_frames >= 40
                && !self.pending
                && (self.health.is_some() || self.fault.is_some())
                && (!self.capture_preview
                    || self.preview_texture.is_some()
                    || self.preview_error.is_some()
                    || self.preview_started.elapsed() > Duration::from_secs(20))
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                self.screenshot_requested = true;
            }
        }
    }
}
impl eframe::App for Kinseat {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.window_minimized.store(
            ctx.input(|i| i.viewport().minimized.unwrap_or(false)),
            std::sync::atomic::Ordering::Relaxed,
        );
        self.read_events(ctx);
        if self.demo && !self.demo_commands.is_empty() {
            let now = Instant::now();
            let mut remaining = Vec::new();
            for (deadline, command) in std::mem::take(&mut self.demo_commands) {
                if deadline <= now {
                    self.demo_command(command);
                } else {
                    remaining.push((deadline, command));
                }
            }
            self.demo_commands.extend(remaining);
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if self.library.pending.any() || self.seat_pending || !self.seat_actions_pending.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if self.capture_preview && self.preview.is_none() {
            if let Some(id) = self
                .seats
                .iter()
                .find(|s| s.session_id > 0)
                .map(|s| s.id.clone())
            {
                self.page = Page::Seats;
                self.open_preview(id);
            }
        }
        if self.notices.iter().any(notice::TimedNotice::active) {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        self.updates.tick(ctx);
        theme::set_reduced(ctx, self.reduced_motion);
        theme::set_dark(ctx, self.dark);
        theme::backdrop(ctx);
        self.top_bar(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                theme::page_transition(ui, self.page, self.reduced_motion, |ui| {
                    let scroll = egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                        // La marge est dans la zone défilante : l'ombre des bulles n'est pas coupée.
                        let margin = page_margin(ui.available_width()) as i8;
                        egui::Frame::new()
                            .inner_margin(egui::Margin {
                                left: margin,
                                right: margin,
                                top: 8,
                                bottom: 32,
                            })
                            .show(ui, |ui| {
                        if !matches!(self.page, Page::Overview | Page::Seats | Page::Preview | Page::Notice | Page::Library | Page::Members | Page::Devices) {
                            ui.label(theme::title(self.page.label(), 28.0));
                            ui.add_space(12.0);
                        }
                        if self.fault.is_some() && self.page != Page::Settings {
                            self.show_fault(ui, ctx);
                            return;
                        }
                        if matches!(self.page, Page::Overview | Page::Settings) {
                            self.logon_tasks_banner(ui);
                        }
                        if matches!(self.page, Page::Overview | Page::Seats) && !self.seats.is_empty() && self.health.as_ref().is_some_and(|h| !h.rdp_wrapper_active) {
                            theme::frame().show(ui, |ui| {
                                ui.label(theme::text("Plusieurs sessions Windows ne sont pas actives : les places ne pourront pas démarrer.", 14.0, theme::warn()));
                                ui.add_space(6.0);
                                if theme::small_button(ui, "Voir les réglages Windows", theme::Look::Primary).clicked() {
                                    self.page = Page::Settings;
                                    self.settings_tab = settings_page::WINDOWS_TAB;
                                }
                            });
                            ui.add_space(12.0);
                        }
                        match self.page {
                            Page::Overview => {
                                let machine = self.machine_name();
                                if let Some(health) = &self.health {
                                    let intent = overview::show(
                                        ui,
                                        overview::Props {
                                            health,
                                            seats: &self.seats,
                                            notices: &self.notices,
                                            actions_pending: &self.seat_actions_pending,
                                            load_history: &self.load_history,
                                            machine: &machine,
                                            highlight: self.created_highlight.as_ref().and_then(
                                                |(id, at)| {
                                                    (at.elapsed().as_secs() < 3)
                                                        .then_some(id.as_str())
                                                },
                                            ),
                                            reduced: self.reduced_motion,
                                        },
                                    );
                                    match intent {
                                        Some(overview::Intent::Open(id)) => {
                                            self.selected_seat = Some(id);
                                            self.page = Page::Seats;
                                        }
                                        Some(overview::Intent::Preview(id)) => self.open_preview(id),
                                        Some(overview::Intent::Start(id)) => {
                                            self.dispatch(Command::Action {
                                                seat: id,
                                                action: "start",
                                            });
                                        }
                                        Some(overview::Intent::AddSeat) => self.open_add_seat(None),
                                        None => {}
                                    }
                                } else {
                                    ui.label("Chargement de la machine…");
                                }
                            }
                            Page::Seats | Page::Preview | Page::Notice => {
                                let seat = self
                                    .selected_seat
                                    .as_deref()
                                    .and_then(|id| self.seats.iter().find(|s| s.id == id));
                                match seat {
                                    Some(seat) => {
                                        let intent = seat_page::show(
                                            ui,
                                            seat_page::Props {
                                                seat,
                                                notices: &self.notices,
                                                devices: self
                                                    .clients
                                                    .get(&seat.id)
                                                    .map(Vec::as_slice),
                                                hidden_notices: &self.hidden_notices,
                                                busy: self
                                                    .seat_actions_pending
                                                    .contains_key(&seat.id),
                                            },
                                        );
                                        match intent {
                                            Some(seat_page::Intent::Back) => {
                                                self.page = Page::Overview
                                            }
                                            Some(seat_page::Intent::Seat(intent)) => {
                                                self.seat_intent(intent)
                                            }
                                            None => {}
                                        }
                                    }
                                    None if self.pending && self.health.is_none() => {
                                        ui.label("Chargement des places…");
                                    }
                                    // La place vient d'être supprimée.
                                    None => self.page = Page::Overview,
                                }
                            }
                            Page::Members => {
                                self.request_accounts();
                                let error = self.members_error.clone();
                                match people::members(
                                    ui,
                                    self.accounts.as_deref(),
                                    &self.seats,
                                    &self.clients,
                                    error.as_deref(),
                                )
                                {
                                    Some(people::MemberIntent::Refresh) => {
                                        self.accounts = None;
                                        self.members_error = None;
                                        self.request_accounts();
                                    }
                                    Some(people::MemberIntent::Create) => {
                                        self.members_error = None;
                                        self.new_member = Some((
                                            String::new(),
                                            CredentialMode::default(),
                                            String::new(),
                                            String::new(),
                                        ));
                                    }
                                    Some(people::MemberIntent::AddSeat(name)) => {
                                        self.open_add_seat(Some(name))
                                    }
                                    Some(people::MemberIntent::Open(id)) => {
                                        self.selected_seat = Some(id);
                                        self.page = Page::Seats;
                                    }
                                    Some(people::MemberIntent::Games(name)) => {
                                        self.library.player = Some(name);
                                        self.page = Page::Library;
                                    }
                                    Some(people::MemberIntent::Delete(name)) => {
                                        self.delete_member = Some(name);
                                        self.delete_member_checked = false;
                                        self.modal_error = None;
                                    }
                                    None => {}
                                }
                            }
                            Page::Devices => {
                                if let Some(intent) = people::devices(
                                    ui,
                                    &self.seats,
                                    &self.clients,
                                    self.devices_error.as_deref(),
                                ) {
                                    match intent {
                                        people::DeviceIntent::Associate(seat) => {
                                            self.pairing = true;
                                            self.pair_seat = seat;
                                            self.pair_pin.clear();
                                            self.devices_error = None;
                                        }
                                        people::DeviceIntent::Remove(seat, name) => {
                                            self.remove_client = Some((seat, name))
                                        }
                                    }
                                }
                            }
                            Page::Library => {
                                self.request_accounts();
                                if self.library.data.is_none()
                                    && !self.library.loading
                                    && self.library.error.is_none()
                                    && !self.demo
                                {
                                    self.library.loading = true;
                                    self.dispatch(Command::LibraryList);
                                }
                                if self.library.installed.is_none() {
                                    if self.demo && !demo::real_apps() {
                                        self.library.installed = Some(demo::apps());
                                    } else {
                                        self.library.scan_apps(ui.ctx());
                                    }
                                }
                                if let Some(command) = self.library.show(
                                    ui,
                                    self.accounts.as_deref(),
                                    self.reduced_motion,
                                ) {
                                    self.dispatch(command);
                                }
                            }
                            Page::Settings => {
                                // Ouverte par un raccourci (mise à jour, bandeau) : charger comme par l'onglet.
                                if self.diagnostic_level.is_none()
                                    && !self.diagnostic_pending
                                    && self.diagnostic_error.is_none()
                                {
                                    self.open_page(Page::Settings);
                                }
                                if self.show_indicator.is_none()
                                    && !self.settings_pending
                                    && !self.demo
                                {
                                    self.settings_pending = true;
                                    self.dispatch(Command::SettingsGet);
                                }
                                self.settings_panel(ui);
                            }
                        }
                            });
                    });
                    scroll_shadows(ui, &scroll);
                });
            });
        self.preview_panel(ctx);
        self.modals(ctx);
        self.capture(ctx);
    }
}

fn open_report_folder(path: &str) -> io::Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{path}"))
            .spawn()?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err(io::Error::other("Explorateur Windows indisponible"))
    }
}

struct Launch {
    demo: bool,
    page: Page,
    screenshot: Option<PathBuf>,
    size: [f32; 2],
    zoom: f32,
    search: String,
    #[cfg_attr(not(windows), allow(dead_code))]
    authorize: bool,
    demo_join: bool,
    logon_tasks: bool,
    minimized: bool,
}
fn options() -> Result<Launch, String> {
    let mut args = std::env::args().skip(1);
    let mut demo = !cfg!(windows);
    let mut page = Page::Overview;
    let mut screenshot = None;
    let mut size = [1280.0, 800.0];
    let mut zoom = 1.0;
    let mut search = String::new();
    let mut authorize = false;
    let mut demo_join = false;
    let mut logon_tasks = false;
    let mut minimized = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--logon-tasks" => logon_tasks = true,
            "--demo" => demo = true,
            // Lancement avec Windows : la fenêtre attend dans la barre des tâches.
            "--minimized" => minimized = true,
            "--authorize" => authorize = true,
            // Capture de la fenêtre « Demande d'accès » avec une demande fictive (implique --demo).
            "--demo-join" => {
                demo = true;
                demo_join = true;
            }
            "--page" => {
                page = Page::parse(&args.next().ok_or("Page manquante")?).ok_or("Page inconnue")?
            }
            "--screenshot" => {
                screenshot = Some(PathBuf::from(args.next().ok_or("Chemin PNG manquant")?))
            }
            "--size" => {
                let v = args.next().ok_or("Taille manquante (ex. 1280x800)")?;
                let (w, h) = v.split_once('x').ok_or("Taille attendue LxH")?;
                size = [
                    w.parse().map_err(|_| "Largeur invalide")?,
                    h.parse().map_err(|_| "Hauteur invalide")?,
                ];
            }
            "--zoom" => {
                zoom = args
                    .next()
                    .ok_or("Zoom manquant")?
                    .parse::<f32>()
                    .map_err(|_| "Zoom invalide")?
                    .clamp(0.5, 3.0)
            }
            // Pré-remplit la recherche de la Bibliothèque (captures de qualification).
            "--search" => search = args.next().ok_or("Texte de recherche manquant")?,
            _ => return Err(format!("Option inconnue : {arg}")),
        }
    }
    Ok(Launch {
        demo,
        page,
        screenshot,
        size,
        zoom,
        search,
        authorize,
        demo_join,
        logon_tasks,
        minimized,
    })
}

/// Première ouverture sur un compte : une seule demande UAC, puis ouverture sans élévation.
/// Renvoie true si cette instance (non élevée) doit se fermer au profit de l'instance élevée.
#[cfg(windows)]
fn first_launch_authorization(authorize: bool) -> bool {
    let state = kinseat_ipc::app_authorization();
    let elevated = errors::is_elevated();
    match state {
        // Instance élevée (relance --authorize ou « Exécuter en tant qu'administrateur ») :
        // l'UAC vient d'être acceptée, on enregistre ce compte.
        Ok(s) if elevated && !s.authorized && (authorize || s.elevated) => {
            match kinseat_ipc::app_authorize() {
                Ok(_) => logging::record(
                    "INFO",
                    "Compte autorisé : Kinseat s'ouvrira désormais sans demande d'autorisation",
                ),
                Err(e) => logging::record("WARN", &format!("Autorisation du compte refusée : {e}")),
            }
            false
        }
        // Pas d'autorisation : une seule relance élevée, jamais depuis une instance déjà élevée.
        Err(e) if kinseat_ipc::is_forbidden(&e) && !elevated && !authorize => {
            logging::record(
                "INFO",
                "Première ouverture sur ce compte : demande des droits administrateur",
            );
            match errors::elevate() {
                Ok(()) => true,
                Err(e) => {
                    logging::record("WARN", &format!("Demande d'autorisation annulée : {e}"));
                    false
                }
            }
        }
        _ => false,
    }
}
fn main() -> eframe::Result {
    logging::init();
    logging::record(
        "INFO",
        concat!("Démarrage de Kinseat version ", env!("CARGO_PKG_VERSION")),
    );
    let launch = options().map_err(|e| {
        eprintln!("{e}");
        eframe::Error::AppCreation(Box::new(io::Error::other(e)))
    })?;
    #[cfg(windows)]
    if !launch.demo && launch.screenshot.is_none() && first_launch_authorization(launch.authorize) {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(launch.size)
            .with_min_inner_size([740.0, 600.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/kinseat-256.png"))
                    .unwrap_or_default(),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "Kinseat",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_zoom_factor(launch.zoom);
            let mut app = Kinseat::new(
                cc,
                launch.page,
                launch.demo,
                launch.screenshot.clone(),
                launch.logon_tasks,
                launch.search.clone(),
            );
            // Captures de recette : KINSEAT_DEMO_DIALOG=add-seat|new-member|delete-seat|schedule|close|pair… (démo uniquement).
            if launch.minimized {
                cc.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            if launch.demo_join {
                app.join.demo_request();
            }
            // Recette sur un vrai service : seul le dialogue « Ajouter une place » (sans effet tant
            // qu'on ne valide pas) peut être ouvert d'office.
            match std::env::var("KINSEAT_DEMO_DIALOG").as_deref() {
                Ok("add-seat") if !launch.demo => app.open_add_seat(None),
                Ok("preview") if !launch.demo => app.capture_preview = true,
                _ => {}
            }
            if launch.demo {
                match std::env::var("KINSEAT_DEMO_DIALOG").as_deref() {
                    Ok("add-seat") => {
                        app.open_add_seat(None);
                        app.graphics_choice = kinseat_ipc::GraphicsChoice {
                            graphics_profile: "Custom".into(),
                            vram_budget_mb: Some(4096),
                            width: Some(2560),
                            height: Some(1440),
                            fps: Some(60),
                            nvenc_preset: Some("Quality".into()),
                        };
                    }
                    Ok("logon-tasks-1") | Ok("logon-tasks") => {
                        app.page = Page::Overview;
                        app.logon_tasks = Some(demo::logon_tasks().into_iter().take(1).collect());
                        app.dismissed_logon_tasks.clear();
                    }
                    Ok("logon-tasks-6") | Ok("logon-tasks-details") => {
                        app.page = Page::Overview;
                        app.logon_tasks = Some(demo::logon_tasks());
                        app.dismissed_logon_tasks.clear();
                        app.logon_details = matches!(
                            std::env::var("KINSEAT_DEMO_DIALOG").as_deref(),
                            Ok("logon-tasks-details")
                        );
                    }
                    Ok("delete-member") => {
                        app.page = Page::Members;
                        app.dispatch(Command::AccountsList);
                        app.delete_member = Some("Camille".into());
                    }
                    Ok("game-settings") => {
                        app.page = Page::Library;
                        app.library.demo_open(Some("steam:945360"), None);
                        app.dispatch(Command::AccountsList);
                    }
                    Ok("game-add") => {
                        app.page = Page::Library;
                        app.library
                            .demo_open(None, Some(r"C:\Windows\explorer.exe"));
                        app.dispatch(Command::AccountsList);
                    }
                    Ok("new-member") => {
                        app.new_member = Some((
                            "lea".into(),
                            CredentialMode::Pin,
                            String::new(),
                            String::new(),
                        ))
                    }
                    Ok("schedule") => app.open_schedule(app.seats[0].id.clone()),
                    Ok("close") => app.confirm_close = Some(app.seats[0].id.clone()),
                    Ok("pair") => {
                        app.page = Page::Devices;
                        app.pairing = true;
                        app.pair_seat = app.seats[0].id.clone();
                        app.pair_pin = "48".into();
                    }
                    Ok("delete-seat") => {
                        app.delete_seat = app.seats.first().map(|s| s.id.clone());
                        app.purge_account = true;
                    }
                    Ok("seat-settings") => {
                        app.seat_settings = app.seats.first().map(|s| s.id.clone())
                    }
                    _ => {}
                }
            }
            Ok(Box::new(app))
        }),
    )
}

/// Marge gauche et droite des pages, réduite dans une petite fenêtre.
fn page_margin(width: f32) -> f32 {
    if width >= 1000.0 {
        40.0
    } else {
        24.0
    }
}

/// Dégradés d’ombre en haut/bas d’une zone défilante : indiquent qu’il reste du contenu.
fn scroll_shadows<T>(ui: &egui::Ui, out: &egui::scroll_area::ScrollAreaOutput<T>) {
    const H: f32 = 36.0;
    let rect = out.inner_rect;
    let offset = out.state.offset.y;
    let max = (out.content_size.y - rect.height()).max(0.0);
    if max <= 1.0 {
        return;
    }
    let painter = ui.painter().with_clip_rect(rect);
    let screen = ui.ctx().screen_rect();
    let strip = |top: bool, strength: f32| {
        const COLUMNS: u32 = 16;
        let (y0, y1) = if top {
            (rect.top(), rect.top() + H)
        } else {
            (rect.bottom() - H, rect.bottom())
        };
        let v = (if top { y0 } else { y1 } - screen.top()) / screen.height();
        let mut mesh = egui::Mesh::default();
        for i in 0..=COLUMNS {
            let x = rect.left() + rect.width() * i as f32 / COLUMNS as f32;
            let solid = theme::backdrop_color((x - screen.left()) / screen.width(), v)
                .gamma_multiply(0.92 * strength);
            let clear = egui::Color32::TRANSPARENT;
            let (c0, c1) = if top { (solid, clear) } else { (clear, solid) };
            mesh.colored_vertex(egui::pos2(x, y0), c0);
            mesh.colored_vertex(egui::pos2(x, y1), c1);
        }
        for i in 0..COLUMNS {
            let a = 2 * i;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 3, a + 2);
        }
        painter.add(egui::Shape::mesh(mesh));
    };
    if offset > 1.0 {
        strip(true, (offset / H).min(1.0));
    }
    if max - offset > 1.0 {
        strip(false, ((max - offset) / H).min(1.0));
    }
}

#[cfg(test)]
mod credential_tests {
    use super::{account_create_error, derive_member_name, CredentialMode};

    #[test]
    fn derive_member_name_handles_accents_spaces_length_collision_and_empty() {
        assert_eq!(derive_member_name("Hélène", &[]), "Helene");
        assert_eq!(derive_member_name(" Jean Pierre ", &[]), "JeanPierre");
        assert_eq!(
            derive_member_name("abcdefghijklmnopqrstuvw", &[]),
            "abcdefghijklmnopqrst"
        );
        assert_eq!(derive_member_name("漢字 ✨", &[]), "joueur");
        assert_eq!(derive_member_name("", &["JOUEUR".into()]), "joueur2");
        assert_eq!(
            derive_member_name("Hélène", &["helene".into(), "HELENE2".into()]),
            "Helene3"
        );
        assert_eq!(
            derive_member_name("abcdefghijklmnopqrstuvw", &["abcdefghijklmnopqrst".into()]),
            "abcdefghijklmnopqrs2"
        );
    }

    #[test]
    fn pin_validation() {
        assert_eq!(CredentialMode::default(), CredentialMode::Pin);
        assert!(CredentialMode::Pin.validate("0123", "0123").is_ok());
        for invalid in ["", "123", "12345", "12a4", "１２３４"] {
            assert!(CredentialMode::Pin.validate(invalid, invalid).is_err());
        }
        assert!(CredentialMode::Pin.validate("1234", "4321").is_err());
    }

    #[test]
    fn password_and_no_password_validation() {
        assert!(CredentialMode::Password
            .validate("1234567", "1234567")
            .is_err());
        assert!(CredentialMode::Password
            .validate("12345678", "87654321")
            .is_err());
        assert!(CredentialMode::Password
            .validate("12345678", "12345678")
            .is_ok());
        assert!(CredentialMode::None.validate("", "").is_ok());
        assert!(CredentialMode::None.validate("old", "different").is_ok());
    }

    #[test]
    fn password_policy_error_is_specific() {
        assert_eq!(account_create_error("password_policy: rejected"), "La stratégie de mot de passe de ce PC exige un mot de passe plus long. Choisis « Mot de passe » ou « Sans mot de passe ».");
        assert_eq!(
            account_create_error("not_found: missing"),
            crate::notice::seat_error("not_found: missing")
        );
    }
}
