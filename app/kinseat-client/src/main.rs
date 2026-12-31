#![cfg_attr(windows, windows_subsystem = "windows")]
mod arrival;
mod device;
mod discovery;
mod engine;
mod home;
mod join;
mod link;
mod power;
mod profile;
mod real;
mod recommend;
mod settings;
mod settings_page;
mod stream_menu;
mod stream_panel;
#[cfg(windows)]
mod stream_windows;
mod theme;
mod updates;
mod wake;

use device::Device;
use egui::{pos2, vec2, Align2, Color32, Key, RichText, Sense};
use recommend::{recommend, Decoder, ScreenSpec};

fn recommended_quality(screen: ScreenSpec, codec: &str) -> String {
    let decoder = match codec {
        "AV1" => Decoder::Av1,
        "HEVC" => Decoder::Hevc,
        "H.264" => Decoder::H264,
        _ => Decoder::Unknown,
    };
    let profile = recommend(screen, None, None, decoder);
    format!(
        "Pour cet écran : {} × {}, {} images par seconde, environ {} Mb/s.",
        profile.width, profile.height, profile.fps, profile.bitrate_mbps
    )
}
use settings::Settings;

/// Raccourcis clavier de Moonlight Qt 6.2 pendant un flux.
const STREAM_SHORTCUTS: [(&str, &str); 6] = [
    ("Ctrl + Alt + Maj + Q", "Quitter le flux"),
    (
        "Ctrl + Alt + Maj + Z",
        "Libérer / capturer la souris et le clavier",
    ),
    ("Ctrl + Alt + Maj + X", "Plein écran / fenêtré"),
    ("Ctrl + Alt + Maj + S", "Afficher les statistiques"),
    ("Ctrl + Alt + Maj + D", "Réduire la fenêtre"),
    ("Ctrl + Alt + Maj + V", "Coller le texte du presse-papiers"),
];
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use theme as t;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Screen {
    Search,
    Pair,
    Members,
    Pin,
    Home,
    Stream,
    Settings,
    Profile,
    Waiting,
    Lock,
}
impl Screen {
    fn from_number(n: u8) -> Option<Self> {
        Some(match n {
            1 => Self::Search,
            2 => Self::Pair,
            3 => Self::Members,
            4 => Self::Pin,
            5 => Self::Home,
            6 => Self::Stream,
            7..=9 => Self::Settings,
            10 => Self::Profile,
            11 => Self::Waiting,
            12 => Self::Lock,
            _ => return None,
        })
    }
    fn previous(self) -> Self {
        match self {
            Self::Search => Self::Search,
            Self::Pair => Self::Search,
            Self::Members => Self::Pair,
            Self::Pin => Self::Members,
            Self::Home => Self::Members,
            Self::Stream => Self::Home,
            Self::Settings => Self::Home,
            Self::Profile => Self::Profile,
            Self::Waiting => Self::Search,
            Self::Lock => Self::Lock,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Session {
    Available,
    Paused,
    Busy,
}
const MEMBERS: [&str; 3] = ["Yanis", "Lina", "Adam"];
struct Client {
    updates: updates::Panel,
    screen: Screen,
    return_to: Screen,
    category: usize,
    settings: Settings,
    device: Device,
    screenshot: Option<PathBuf>,
    frames: u8,
    requested: bool,
    started: Instant,
    discovered: bool,
    code: String,
    error: bool,
    member: usize,
    game: usize,
    attempts: u8,
    session: Session,
    menu: bool,
    connect_started: Option<Instant>,
    fullscreen: bool,
    notice: Option<String>,
    demo: bool,
    /// Adresses annoncées sur le réseau local.
    addresses: Vec<String>,
    found: std::sync::mpsc::Receiver<String>,
    link: link::Watcher,
    wake: wake::Wake,
    power: power::Power,
    /// Réglages modifiés, pas encore écrits sur le disque.
    unsaved_since: Option<Instant>,
    /// Dernière recherche de Moonlight : instant, chemin saisi, programme trouvé.
    engine_seen: Option<(Instant, String, Option<PathBuf>)>,
    events_tx: std::sync::mpsc::Sender<engine::Event>,
    events_rx: std::sync::mpsc::Receiver<engine::Event>,
    selected: Option<discovery::Place>,
    address: String,
    join: join::JoinUi,
    form: profile::Form,
    after_lock: Screen,
    playing: bool,
    launching: bool,
    stop_tx: Option<std::sync::mpsc::Sender<()>>,
    panel: stream_menu::Panel,
    panel_tx: std::sync::mpsc::Sender<stream_menu::Action>,
    panel_rx: std::sync::mpsc::Receiver<stream_menu::Action>,
    moonlight_pid: Option<u32>,
    stream_started: Option<Instant>,
    latency_rx: Option<std::sync::mpsc::Receiver<Option<u32>>>,
    latency_samples: std::collections::VecDeque<u32>,
    probe_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(windows)]
    hook: Option<stream_windows::ShortcutHook>,
    #[cfg(windows)]
    shortcut_rx: Option<std::sync::mpsc::Receiver<()>>,
    manual_entry: bool,
    manual_modal: t::AnimatedModal,
}
fn text(ui: &mut egui::Ui, label: impl Into<String>, size: f32, color: Color32) {
    ui.label(RichText::new(label.into()).size(size).color(color));
}
fn space(ui: &mut egui::Ui, n: f32) {
    ui.add_space(n);
}
pub(crate) fn pill_badge(ui: &mut egui::Ui, label: &str, fill: Color32, color: Color32) {
    // Taille calculée sur le texte : dans une barre centrée, un `Frame` prendrait toute la hauteur.
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), egui::FontId::proportional(11.5), color);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(18.0, 6.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(99), fill);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
}

impl Client {
    /// Paysage plein écran sur l'accueil et le verrouillage, fond de couleur ailleurs.
    pub(crate) fn paint_background(&self, ctx: &egui::Context) {
        let player = if self.demo {
            MEMBERS[self.member]
        } else {
            &self.settings.pseudo
        };
        if self.screen == Screen::Home {
            home::background(ctx, player);
        } else {
            t::backdrop(ctx);
        }
    }
    fn new(
        screen: Screen,
        category: usize,
        screenshot: Option<PathBuf>,
        session: Session,
        demo: bool,
        ctx: &egui::Context,
    ) -> Self {
        // Démonstrations et captures : aucune recherche de version sur Internet.
        let offline = demo || screenshot.is_some();
        t::install(ctx);
        let (found_tx, found) = std::sync::mpsc::channel();
        if !demo {
            discovery::browse(found_tx);
        }
        let (events_tx, events_rx) = std::sync::mpsc::channel();
        let (panel_tx, panel_rx) = std::sync::mpsc::channel();
        let (mut settings, settings_warning) = Settings::load();
        if demo {
            // Thème indiqué par KINSEAT_DEMO_THEME=sombre, jamais le choix enregistré.
            settings.dark = std::env::var("KINSEAT_DEMO_THEME").as_deref() == Ok("sombre");
        }
        let selected = if demo {
            None
        } else {
            settings.linked_place.clone()
        };
        let mut screen = if selected.is_some() {
            Screen::Home
        } else {
            screen
        };
        let after_lock = screen;
        if !demo {
            if settings.pseudo.is_empty() {
                screen = Screen::Profile;
            } else if profile::has_pin(&settings) {
                screen = Screen::Lock;
            }
        }
        let mut join = join::JoinUi::default();
        let mut form = profile::Form {
            pseudo: settings.pseudo.clone(),
            ..Default::default()
        };
        if demo {
            match screen {
                Screen::Profile => form.pseudo = "Yanis".into(),
                Screen::Waiting => {
                    join.phase = Some(join::Phase::Waiting);
                    join.host = Some(join::HostInfo {
                        name: "KINSEAT-HOST".into(),
                        address: "192.168.1.20".into(),
                        version: env!("CARGO_PKG_VERSION").into(),
                        wake: None,
                    });
                }
                _ => {}
            }
        }
        Self {
            demo,
            found,
            events_tx,
            events_rx,
            selected,
            addresses: Vec::new(),
            link: link::Watcher::default(),
            wake: wake::Wake::default(),
            power: power::Power::default(),
            unsaved_since: None,
            updates: updates::Panel::new(ctx, offline),
            engine_seen: None,
            manual_entry: false,
            manual_modal: t::AnimatedModal::new(),
            address: String::new(),
            join,
            form,
            after_lock,
            playing: false,
            launching: false,
            stop_tx: None,
            panel: stream_menu::Panel::default(),
            panel_tx,
            panel_rx,
            moonlight_pid: None,
            stream_started: None,
            latency_rx: None,
            latency_samples: std::collections::VecDeque::new(),
            probe_stop: None,
            #[cfg(windows)]
            hook: None,
            #[cfg(windows)]
            shortcut_rx: None,
            screen,
            return_to: Screen::Home,
            category,
            settings,
            device: Device::detect(ctx),
            discovered: screenshot.is_some(),
            screenshot,
            frames: 0,
            requested: false,
            started: Instant::now(),
            code: String::new(),
            error: false,
            member: 0,
            game: 0,
            attempts: 3,
            session,
            menu: false,
            connect_started: None,
            fullscreen: false,
            notice: settings_warning.filter(|_| !demo),
        }
    }
    fn navigate(&mut self, screen: Screen) {
        self.screen = screen;
        self.code.clear();
        self.error = false;
        self.notice = None;
    }
    fn digit(&mut self, d: char) {
        if self.attempts > 0 && d.is_ascii_digit() && self.code.len() < 6 {
            self.code.push(d);
            self.error = false;
        }
    }
    fn submit(&mut self) {
        match self.screen {
            Screen::Pair if self.code.len() == 6 => {
                if self.code == "482731" {
                    self.navigate(Screen::Members)
                } else {
                    self.code.clear();
                    self.error = true;
                }
            }
            Screen::Pin if (4..=6).contains(&self.code.len()) && self.attempts > 0 => {
                if self.code == "1234" {
                    self.navigate(Screen::Home)
                } else {
                    self.attempts -= 1;
                    self.code.clear();
                    self.error = true;
                }
            }
            Screen::Search if self.discovered => self.navigate(Screen::Pair),
            Screen::Members => self.navigate(Screen::Pin),
            Screen::Home if self.session != Session::Busy => {
                self.navigate(Screen::Stream);
                self.connect_started = Some(Instant::now());
            }
            Screen::Stream => self.menu = !self.menu,
            _ => {}
        }
    }
    fn keyboard(&mut self, ctx: &egui::Context) {
        if !self.demo {
            if self.manual_entry {
                return;
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                if self.screen == Screen::Settings {
                    self.screen = self.return_to;
                } else if self.screen == Screen::Waiting {
                    self.join.cancel();
                    self.screen = Screen::Search;
                }
            }
            if ctx.input(|i| i.key_pressed(Key::F11)) {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
            return;
        }
        if self.manual_entry {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            match event {
                egui::Event::Text(s)
                    if s.len() == 1 && matches!(self.screen, Screen::Pin | Screen::Pair) =>
                {
                    if let Some(c) = s.chars().next() {
                        self.digit(c);
                    }
                }
                egui::Event::Key {
                    key: Key::Backspace,
                    pressed: true,
                    ..
                } if matches!(self.screen, Screen::Pin | Screen::Pair) => {
                    self.code.pop();
                }
                egui::Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    ..
                } => self.submit(),
                egui::Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => {
                    if self.demo && self.screen == Screen::Stream && self.panel.open {
                        self.panel.close();
                    } else if self.menu {
                        self.menu = false
                    } else if self.screen == Screen::Settings {
                        self.screen = self.return_to
                    } else {
                        self.navigate(self.screen.previous())
                    }
                }
                egui::Event::Key {
                    key: Key::ArrowLeft,
                    pressed: true,
                    ..
                } if self.screen == Screen::Members => self.member = (self.member + 2) % 3,
                egui::Event::Key {
                    key: Key::ArrowRight,
                    pressed: true,
                    ..
                } if self.screen == Screen::Members => self.member = (self.member + 1) % 3,
                egui::Event::Key {
                    key: Key::ArrowLeft | Key::ArrowUp,
                    pressed: true,
                    ..
                } if self.screen == Screen::Home => self.game = self.game.saturating_sub(1),
                egui::Event::Key {
                    key: Key::ArrowRight | Key::ArrowDown,
                    pressed: true,
                    ..
                } if self.screen == Screen::Home => self.game = (self.game + 1).min(1),
                egui::Event::Key {
                    key: Key::F11,
                    pressed: true,
                    ..
                } => {
                    self.fullscreen = !self.fullscreen;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                }
                egui::Event::Key {
                    key: Key::K,
                    pressed: true,
                    modifiers,
                    ..
                } if self.screen == Screen::Stream
                    && modifiers.alt
                    && !modifiers.ctrl
                    && !modifiers.shift =>
                {
                    if self.stream_started.is_some() {
                        self.panel.toggle();
                    } else {
                        self.menu = !self.menu;
                    }
                }
                egui::Event::Key {
                    key: Key::M,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.ctrl
                    && modifiers.alt
                    && modifiers.shift
                    && self.screen == Screen::Stream =>
                {
                    self.menu = !self.menu
                }
                _ => {}
            }
        }
    }
    /// Barre du haut : nom, onglets dans une bulle, mise à jour. Pas d'onglets tant que le
    /// profil n'est pas ouvert.
    pub(crate) fn top_bar(&mut self, ctx: &egui::Context) {
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        enum Tab {
            Play,
            Computer,
            Settings,
        }
        const HEIGHT: f32 = 48.0;
        let locked = matches!(self.screen, Screen::Profile | Screen::Lock);
        let busy = self.playing || self.launching;
        let can_play = if self.demo {
            matches!(
                self.screen,
                Screen::Home | Screen::Stream | Screen::Settings
            )
        } else {
            self.selected.is_some()
        };
        let current = match self.screen {
            Screen::Settings => Tab::Settings,
            Screen::Search | Screen::Pair | Screen::Waiting => Tab::Computer,
            _ => Tab::Play,
        };
        let mut chosen = None;
        let mut open_settings = false;
        egui::TopBottomPanel::top("topbar")
            .exact_height(88.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let area = ui.max_rect();
                let line = area.top() + 46.0;
                let logo = egui::Rect::from_min_size(
                    pos2(area.left() + 32.0, line - HEIGHT / 2.0),
                    vec2(122.0, HEIGHT),
                );
                t::paint_bubble(ui.painter(), logo, 24, 0.0);
                t::emblem(
                    ui.painter(),
                    egui::Rect::from_center_size(pos2(logo.left() + 25.0, line), vec2(20.0, 22.0)),
                );
                ui.painter().text(
                    pos2(logo.left() + 42.0, line),
                    Align2::LEFT_CENTER,
                    "Kinseat",
                    t::title_font(16.0),
                    t::primary(),
                );

                if !locked {
                    let tabs = [
                        (Tab::Play, "Jouer", can_play, "Associe d'abord un PC"),
                        (
                            Tab::Computer,
                            "PC hôte",
                            !busy,
                            "Arrête d'abord le jeu en cours",
                        ),
                        (Tab::Settings, "Paramètres", true, ""),
                    ];
                    let items = tabs.map(|(_, label, enabled, why)| t::Tab {
                        label,
                        blocked: if enabled { "" } else { why },
                    });
                    let selected = tabs.iter().position(|tab| tab.0 == current).unwrap_or(0);
                    let center = pos2(area.center().x, line);
                    chosen = t::tabs(ui, center, &items, selected, 22.0)
                        .1
                        .map(|index| tabs[index].0);
                }

                let right = egui::Rect::from_min_max(
                    pos2(area.right() - 330.0, line - 20.0),
                    pos2(area.right() - 32.0, line + 20.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(right)
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                if t::theme_button(&mut child, &mut self.settings.dark).changed() {
                    self.persist();
                }
                if self.demo {
                    pill_badge(&mut child, "Démonstration", t::panel(), t::secondary());
                }
                open_settings = self.updates.badge(&mut child);
            });
        if open_settings && !locked && self.screen != Screen::Settings {
            chosen = Some(Tab::Settings);
        }
        let Some(tab) = chosen.filter(|tab| *tab != current) else {
            return;
        };
        if self.screen == Screen::Waiting && !self.demo {
            self.join.cancel();
        }
        match tab {
            Tab::Settings => {
                self.return_to = match self.screen {
                    Screen::Waiting => Screen::Search,
                    other => other,
                };
                self.screen = Screen::Settings;
            }
            Tab::Play if self.demo => self.navigate(Screen::Home),
            Tab::Computer if self.demo => self.navigate(Screen::Search),
            Tab::Play => self.screen = Screen::Home,
            Tab::Computer => self.screen = Screen::Search,
        }
    }

    pub(crate) fn show_manual_modal(&mut self, ctx: &egui::Context) {
        if !self.manual_entry {
            return;
        }
        let mut submit = false;
        let action_state = self.manual_modal.show(
            ctx,
            egui::Id::new("manual_ip_modal"),
            420.0,
            self.settings.reduced_motion,
            |ui, close| {
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.label(t::title("Entrer l'adresse du PC", 20.0));
                t::note(
                    ui,
                    "Son adresse IP ou son nom sur le réseau de la maison.",
                    t::secondary(),
                );
                let edit = t::input(ui, &mut self.address, "192.168.1.20", false, 80);
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let pending = self.join.manual_pending;
                let label = if pending {
                    "Recherche…"
                } else {
                    "Chercher ce PC"
                };
                let (cancelled, accepted) =
                    t::actions(ui, "Annuler", label, t::Look::Primary, !pending);
                *close |= cancelled;
                submit = (accepted || enter) && !pending;
            },
        );
        if submit {
            if self.demo {
                self.notice = Some("Saisie indisponible en démonstration".into());
                self.manual_modal.request_close();
            } else {
                match discovery::parse_address(&self.address) {
                    Ok(p) => {
                        self.join.probe_manual(p.address);
                        self.manual_modal.request_close();
                    }
                    Err(e) => self.notice = Some(e.into()),
                }
            }
        }
        if action_state == t::ModalAction::Closed {
            self.manual_entry = false;
        }
    }

    fn persist(&mut self) {
        self.unsaved_since = None;
        if self.demo {
            return;
        }
        if let Err(e) = self.settings.save() {
            self.notice = Some(format!("Paramètres non enregistrés : {e}"));
        }
    }
    fn search(&mut self, ui: &mut egui::Ui) {
        let found = [arrival::Computer {
            name: "PC du salon",
            address: "192.168.1.20",
        }];
        let computers = if self.discovered { &found[..] } else { &[] };
        match arrival::search(ui, MEMBERS[self.member], computers, None) {
            Some(arrival::SearchChoice::Ask(_)) => self.submit(),
            Some(arrival::SearchChoice::Manual) => {
                self.manual_entry = true;
                self.manual_modal.reset();
            }
            None => {}
        }
    }
    /// Touche du pavé, ou lien sous le pavé, sur les écrans à code de la démonstration.
    fn demo_code(&mut self, ui: &mut egui::Ui, stage: &arrival::CodeStage<'_>, back: Screen) {
        let mut code = self.code.clone();
        let out = arrival::code(ui, stage, &mut code, None);
        match out.key {
            Some(t::PadKey::Digit(digit)) => self.digit(digit),
            Some(t::PadKey::Back) => {
                self.code.pop();
            }
            Some(t::PadKey::Enter) => self.submit(),
            None => {}
        }
        if out.footer {
            self.navigate(back);
        }
    }
    fn pair(&mut self, ui: &mut egui::Ui) {
        let stage = arrival::CodeStage {
            player: None,
            title: "Entre le code du PC",
            hint: "Six chiffres affichés sur le PC du salon (démo : 482731)",
            cells: t::Cells {
                count: 6,
                secret: false,
                error: self.error,
            },
            least: 6,
            message: self.error.then_some("Ce n'est pas le bon code."),
            footer: Some("Choisir un autre PC"),
        };
        self.demo_code(ui, &stage, Screen::Search);
    }
    fn members(&mut self, ui: &mut egui::Ui) {
        if let Some(index) = arrival::players(ui, &MEMBERS, self.member) {
            self.member = index;
            self.attempts = 3;
            self.navigate(Screen::Pin);
        }
    }
    fn pin(&mut self, ui: &mut egui::Ui) {
        let name = MEMBERS[self.member];
        let title = format!("Bonjour {name}");
        let message = if self.attempts == 0 {
            Some("Trop d'essais.".to_owned())
        } else {
            self.error
                .then(|| format!("Code incorrect, encore {} essais.", self.attempts))
        };
        let stage = arrival::CodeStage {
            player: Some(name),
            title: &title,
            hint: "Entre ton code pour jouer (démo : 1234)",
            cells: t::Cells {
                count: self.code.len().clamp(4, 6),
                secret: true,
                error: self.error,
            },
            least: 4,
            message: message.as_deref(),
            footer: Some("Changer de joueur"),
        };
        self.demo_code(ui, &stage, Screen::Members);
    }
    fn home(&mut self, ui: &mut egui::Ui) {
        const GAMES: [&str; 2] = ["Rocket League", "Minecraft"];
        let quality = self.settings.quality_label();
        let suggestion = recommended_quality(self.device.screen, &self.settings.codec);
        let busy = self.session == Session::Busy;
        let choice = home::show(
            ui,
            &home::Props {
                player: MEMBERS[self.member],
                computer: "PC du salon",
                game: GAMES[self.game],
                state: if busy { "Occupé" } else { "Prête" },
                state_color: if busy { t::NOTICE } else { t::ok() },
                waiting: false,
                quality: &quality,
                latency_ms: None,
                messages: &[if busy {
                    (t::warn(), "Aucune place n'est libre sur ce PC.".to_owned())
                } else {
                    (t::secondary(), suggestion)
                }],
                action: (!busy).then(|| format!("Jouer à {}", GAMES[self.game])),
                stop: false,
                others: &GAMES,
            },
        );
        match choice {
            Some(home::Choice::Main) => self.submit(),
            Some(home::Choice::Settings) => {
                self.return_to = Screen::Home;
                self.navigate(Screen::Settings);
            }
            Some(home::Choice::Game(index)) => self.game = index,
            None => {}
        }
    }
    fn stream(&mut self, ui: &mut egui::Ui) {
        const MENU: [&str; 4] = ["Reprendre", "Qualité réseau", "Mettre en pause", "Quitter"];
        let menu = self.menu;
        let mut chosen = None;
        arrival::stage(ui, "flux", 420.0, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.vertical_centered(|ui| {
                ui.label(t::title("Ton jeu s'affiche ici", 25.0));
                t::note(
                    ui,
                    "Démonstration : aucune image n'est reçue.",
                    t::secondary(),
                );
            });
            ui.add_space(6.0);
            let width = ui.available_width();
            let labels = if menu { &MENU[..] } else { &["Ouvrir le menu"] };
            for label in labels {
                if t::button(ui, label, t::Look::Plain, width, 42.0, t::title_font(15.0)).clicked()
                {
                    chosen = Some(*label);
                }
            }
        });
        match chosen {
            Some("Ouvrir le menu") => self.menu = true,
            Some("Reprendre") => self.menu = false,
            Some("Qualité réseau") => {
                self.notice = Some("Qualité non mesurée en démonstration".into());
            }
            Some("Mettre en pause") => {
                self.session = Session::Paused;
                self.navigate(Screen::Home);
            }
            Some(_) => {
                self.session = Session::Available;
                self.navigate(Screen::Home);
            }
            None => {}
        }
    }
    fn capture(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.screenshot else { return };
        for event in ctx.input(|i| i.events.clone()) {
            if let egui::Event::Screenshot { image, .. } = event {
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                if let Err(e) = image::save_buffer(
                    path,
                    &bytes,
                    image.size[0] as u32,
                    image.size[1] as u32,
                    image::ColorType::Rgba8,
                ) {
                    eprintln!("Capture impossible : {e}");
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        self.frames = self.frames.saturating_add(1);
        // Laisse finir les animations d'entrée (≤ 220 ms) avant de capturer.
        if self.frames >= 3 && !self.requested && ctx.input(|i| i.time) >= 1.0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.requested = true;
        }
        // L'image arrive avec une trame suivante : sans cela, un écran immobile l'attendrait toujours.
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}
impl eframe::App for Client {
    fn on_exit(&mut self) {
        if self.unsaved_since.is_some() {
            self.persist();
        }
    }
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        t::set_reduced(ctx, self.settings.reduced_motion);
        t::set_dark(ctx, self.settings.dark);
        self.keyboard(ctx);
        if !self.demo {
            if self.frames < 2 {
                self.device = Device::detect(ctx);
            }
            self.real_update(ctx);
            self.update_panel(ctx);
            self.capture(ctx);
            return;
        }
        if self.frames < 2 {
            self.device = Device::detect(ctx);
        }
        if self.screen == Screen::Search && !self.discovered {
            if self.started.elapsed() > Duration::from_secs(2) {
                self.discovered = true;
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        self.paint_background(ctx);
        self.top_bar(ctx);
        let screen = self.screen;
        let reduced = self.settings.reduced_motion;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let scroll = !matches!(self.screen, Screen::Stream | Screen::Settings);
                egui::ScrollArea::vertical()
                    .id_salt("page")
                    .auto_shrink([false, false])
                    .scroll_source(if scroll {
                        egui::scroll_area::ScrollSource::ALL
                    } else {
                        egui::scroll_area::ScrollSource::NONE
                    })
                    .show(ui, |ui| {
                        let width = (ui.available_width() - 64.0).clamp(560.0, 1120.0);
                        let margin = (ui.available_width() - width).max(0.0) / 2.0;
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add_space(margin);
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                t::page_transition(ui, screen, reduced, |ui| {
                                    match self.screen {
                                        Screen::Search => self.search(ui),
                                        Screen::Pair => self.pair(ui),
                                        Screen::Members => self.members(ui),
                                        Screen::Pin => self.pin(ui),
                                        Screen::Home => self.home(ui),
                                        Screen::Stream => self.stream(ui),
                                        Screen::Settings => self.settings_ui(ui),
                                        Screen::Profile => self.profile_ui(ui),
                                        Screen::Waiting => self.waiting_ui(ui),
                                        Screen::Lock => self.lock_ui(ui),
                                    }
                                    if let Some(notice) = &self.notice {
                                        space(ui, 10.0);
                                        text(ui, notice, 13.0, t::accent());
                                    }
                                });
                            });
                        });
                        ui.add_space(24.0);
                    });
            });
        self.show_manual_modal(ctx);
        self.update_panel(ctx);
        self.capture(ctx);
    }
}
fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let mut screen = Screen::Search;
    let mut demo = false;
    let mut demo_stream_menu = false;
    let mut category = 0;
    let mut screenshot = None;
    let mut session = Session::Available;
    let mut size = [1280.0, 720.0];
    let mut real_screen = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            // Capture d'un écran réel sans hôte (validation visuelle) : exige --screenshot.
            "--real-screen" => {
                real_screen = match args.next().as_deref() {
                    Some("pair" | "waiting") => Some(Screen::Waiting),
                    Some("profile") => Some(Screen::Profile),
                    Some("lock") => Some(Screen::Lock),
                    Some("home") => Some(Screen::Home),
                    Some("settings") => Some(Screen::Settings),
                    _ => {
                        eprintln!("--real-screen attend waiting|profile|lock|home|settings");
                        std::process::exit(2)
                    }
                };
            }
            "--demo-stream-menu" => {
                demo = true;
                demo_stream_menu = true;
                screen = Screen::Stream;
                size = [1280.0, 900.0];
            }
            "--demo-screen" => {
                demo = true;
                let n = args
                    .next()
                    .and_then(|v| v.parse::<u8>().ok())
                    .filter(|n| (1..=12).contains(n))
                    .unwrap_or_else(|| {
                        eprintln!("--demo-screen attend un nombre de 1 à 12");
                        std::process::exit(2)
                    });
                screen = Screen::from_number(n).unwrap();
                category = std::env::var("KINSEAT_DEMO_CATEGORY")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .filter(|c: &usize| *c < settings_page::TAB_COUNT)
                    .unwrap_or(match n {
                        8 => 2,
                        9 => 4,
                        _ => 0,
                    });
            }
            "--demo-state" => {
                session = match args.next().as_deref() {
                    Some("pause") => Session::Paused,
                    Some("occupe") => Session::Busy,
                    Some("libre") => Session::Available,
                    _ => {
                        eprintln!("--demo-state attend pause|occupe|libre");
                        std::process::exit(2)
                    }
                };
            }
            "--screenshot" => {
                screenshot = Some(PathBuf::from(args.next().unwrap_or_else(|| {
                    eprintln!("--screenshot attend un chemin");
                    std::process::exit(2)
                })))
            }
            "--window-size" => {
                let raw = args.next().unwrap_or_default();
                size = raw
                    .split_once('x')
                    .and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?]))
                    .filter(|s| s[0] >= 900.0 && s[1] >= 600.0)
                    .unwrap_or_else(|| {
                        eprintln!("--window-size attend WxH (min. 900x600)");
                        std::process::exit(2)
                    });
            }
            _ => {
                eprintln!("Argument inconnu : {arg}");
                std::process::exit(2)
            }
        }
    }
    if real_screen.is_some() && (demo || screenshot.is_none()) {
        eprintln!("--real-screen s'utilise avec --screenshot, sans --demo-screen");
        std::process::exit(2)
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/kinseat-64.png"))
                    .expect("icône Kinseat invalide"),
            )
            .with_inner_size(size)
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Kinseat Client",
        options,
        Box::new(move |cc| {
            let mut client = Client::new(
                screen,
                category,
                screenshot.clone(),
                session,
                demo,
                &cc.egui_ctx,
            );
            if demo_stream_menu {
                client.panel.open = true;
                client.stream_started = Some(Instant::now() - Duration::from_secs(15 * 60));
            }
            if let Some(screen) = real_screen {
                client.preview_real(screen);
            }
            Ok(Box::new(client))
        }),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation() {
        assert_eq!(Screen::Pair.previous(), Screen::Search);
        assert_eq!(Screen::Stream.previous(), Screen::Home);
        assert_eq!(Screen::from_number(9), Some(Screen::Settings));
    }
    #[test]
    fn pair_and_pin() {
        let ctx = egui::Context::default();
        let mut c = Client::new(Screen::Pair, 0, None, Session::Available, true, &ctx);
        for d in "482731".chars() {
            c.digit(d);
        }
        c.submit();
        assert_eq!(c.screen, Screen::Members);
        c.submit();
        for d in "1234".chars() {
            c.digit(d);
        }
        c.submit();
        assert_eq!(c.screen, Screen::Home);
    }
}
