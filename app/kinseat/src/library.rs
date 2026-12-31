//! Jeux et applications, choisis joueur par joueur comme sur un téléphone.
use crate::{
    apps::{self, App, Kind},
    icons::{Art, Origin, Shelf},
    session::Command,
    theme as t,
};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, Sense, Vec2};
use kinseat_ipc::{Account, GameEntry, Library};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub const ADD_KEY: &str = "\0add";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingAction {
    Add,
    Remove,
    Update,
}

#[derive(Default)]
pub struct Pending {
    actions: HashMap<String, PendingAction>,
}

impl Pending {
    fn begin(&mut self, key: &str, action: PendingAction) -> bool {
        if self.actions.contains_key(key) {
            return false;
        }
        self.actions.insert(key.to_owned(), action);
        true
    }

    pub fn finish(&mut self, key: &str) {
        self.actions.remove(key);
    }

    fn get(&self, key: &str) -> Option<PendingAction> {
        self.actions.get(key).copied()
    }

    pub fn any(&self) -> bool {
        !self.actions.is_empty()
    }
}

#[derive(Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOptions {
    #[serde(default = "default_auto")]
    pub save_isolation: String,
    #[serde(default)]
    pub start_from_host_save: bool,
    #[serde(default)]
    pub anti_cheat: bool,
    #[serde(default)]
    pub save_location: String,
    #[serde(default)]
    pub store: Option<String>,
}

fn default_auto() -> String {
    "auto".into()
}

pub fn parse_library(
    value: serde_json::Value,
) -> serde_json::Result<(Library, HashMap<String, SaveOptions>)> {
    let options = value
        .get("games")
        .and_then(|v| v.as_array())
        .map(|games| {
            games
                .iter()
                .filter_map(|game| {
                    let id = game.get("id")?.as_str()?.to_owned();
                    let options = serde_json::from_value(game.clone()).ok()?;
                    Some((id, options))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((serde_json::from_value(value)?, options))
}

fn save_label(options: &SaveOptions) -> &'static str {
    if options.anti_cheat {
        "Sauvegardes : Anti-triche détecté : fichiers non séparés"
    } else if options.save_location == "profile" {
        "Sauvegardes : dans le profil du joueur"
    } else if options.save_isolation == "auto" {
        "Sauvegardes : séparées par joueur"
    } else {
        "Sauvegardes : fichiers non séparés"
    }
}

fn access_folder(game: &kinseat_ipc::GameEntry) -> &str {
    game.exe_path
        .as_deref()
        .filter(|path| !path.is_empty())
        .and_then(|path| path.rsplit_once(['\\', '/']).map(|(folder, _)| folder))
        .filter(|folder| !folder.is_empty())
        .unwrap_or(&game.install_path)
}

fn access_warning(status: Option<&str>) -> Option<(egui::Color32, &'static str)> {
    match status {
        Some("denied") => Some((
            t::warn(),
            "ne peut pas ouvrir ce jeu : il est dans un dossier auquel son compte n'a pas accès.",
        )),
        Some("missing") => Some((t::err(), "fichier introuvable")),
        _ => None,
    }
}

fn source_label(source: &str) -> &str {
    if source.eq_ignore_ascii_case("steam") {
        "Steam"
    } else if source.eq_ignore_ascii_case("epic") {
        "Epic"
    } else if source.eq_ignore_ascii_case("gog") {
        "GOG"
    } else if source.eq_ignore_ascii_case("ea") {
        "EA"
    } else if source.eq_ignore_ascii_case("ubisoft") {
        "Ubisoft"
    } else if source.eq_ignore_ascii_case("manual") {
        "Manuel"
    } else {
        source
    }
}

/// Une vignette : un jeu du catalogue ou une application trouvée sur ce PC.
struct Entry {
    /// Identifiant du catalogue, sinon chemin de l'exécutable.
    key: String,
    name: String,
    kind: Kind,
    about: String,
    exe: Option<String>,
    origin: Origin,
    game: Option<GameEntry>,
    allowed: bool,
    warning: Option<(Color32, &'static str)>,
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Catalogue du service, complété par ce qui est installé et pas encore ajouté.
fn entries(
    library: Option<&Library>,
    options: &HashMap<String, SaveOptions>,
    installed: &[App],
    player: &str,
) -> Vec<Entry> {
    let games = library.map_or(&[][..], |library| &library.games[..]);
    let mut list: Vec<Entry> = games
        .iter()
        .map(|game| {
            let manual = game.source.eq_ignore_ascii_case("manual");
            let known = game.exe_path.as_deref().and_then(apps::known);
            let shared = options
                .get(&game.id)
                .is_some_and(|options| options.save_isolation == "off");
            let (kind, about) = match known {
                Some((_, kind, about)) if manual => (kind, about),
                _ if manual && shared => (Kind::Other, "Application"),
                _ => (Kind::Game, source_label(&game.source)),
            };
            let allowed = game.assigned_to.iter().any(|name| same(name, player));
            let steam = game.id.strip_prefix("steam:");
            Entry {
                key: game.id.clone(),
                name: game.name.clone(),
                kind,
                about: about.to_owned(),
                exe: game.exe_path.clone(),
                origin: match (&game.exe_path, steam) {
                    (_, Some(id)) => {
                        Origin::Steam(id.to_owned(), PathBuf::from(&game.install_path))
                    }
                    (Some(exe), None) => Origin::Exe(PathBuf::from(exe)),
                    (None, None) => Origin::Folder(PathBuf::from(&game.install_path)),
                },
                allowed,
                warning: game
                    .access
                    .iter()
                    .find(|(name, _)| allowed && same(name, player))
                    .and_then(|(_, state)| access_warning(Some(state))),
                game: Some(game.clone()),
            }
        })
        .collect();
    let taken: HashSet<String> = games
        .iter()
        .filter_map(|game| game.exe_path.as_deref().map(str::to_lowercase))
        .collect();
    // Le menu Démarrer liste aussi les jeux des boutiques : ils sont déjà au catalogue.
    let folders: Vec<String> = games
        .iter()
        .filter(|game| !game.source.eq_ignore_ascii_case("manual"))
        .map(|game| {
            format!(
                "{}\\",
                game.install_path.trim_end_matches('\\').to_lowercase()
            )
        })
        .filter(|folder| folder.len() > 4)
        .collect();
    list.extend(
        installed
            .iter()
            .filter(|app| {
                let exe = app.exe.to_lowercase();
                !taken.contains(&exe) && !folders.iter().any(|folder| exe.starts_with(folder))
            })
            .map(|app| Entry {
                key: app.exe.clone(),
                name: app.name.clone(),
                kind: app.kind,
                about: app.about.to_owned(),
                exe: Some(app.exe.clone()),
                origin: Origin::Exe(PathBuf::from(&app.exe)),
                game: None,
                allowed: false,
                warning: None,
            }),
    );
    list.sort_by_key(|entry| (entry.kind, entry.name.to_lowercase()));
    list
}

/// Onglets : 0 tout, 1 jeux, 2 émulateurs, 3 applications.
fn shown(entry: &Entry, filter: usize, search: &str) -> bool {
    let tab = match entry.kind {
        Kind::Game => 1,
        Kind::Emulator => 2,
        _ => 3,
    };
    (filter == 0 || filter == tab)
        && (entry.name.to_lowercase().contains(search)
            || entry.about.to_lowercase().contains(search))
}

fn initials(name: &str) -> String {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .filter_map(|word| word.chars().next())
        .take(if name.starts_with(|c: char| c.is_ascii_digit()) {
            1
        } else {
            2
        })
        .flat_map(char::to_uppercase)
        .collect()
}

/// Icône d'application : jaquette bord à bord, icône sur une carte à sa couleur, ou initiales.
fn paint_icon(ui: &egui::Ui, rect: Rect, name: &str, art: Option<&Art>) {
    let radius = rect.width() * 0.235;
    let p = ui.painter();
    match art {
        Some(art) if art.cover => {
            t::cover(ui, rect, &art.texture, radius as u8, Color32::WHITE);
        }
        Some(art) => {
            let light = t::shade(art.color, 0.84);
            t::gradient(p, rect, radius, t::shade(light, 0.5), light);
            let inner = Rect::from_center_size(rect.center(), rect.size() * 0.66);
            egui::Image::from_texture(&art.texture).paint_at(ui, inner);
        }
        None => {
            // Teinte stable tirée du nom, tant qu'il n'y a pas d'image.
            let hue = name
                .bytes()
                .fold(7_u32, |h, b| h.wrapping_mul(31) + u32::from(b))
                % 360;
            let color: Color32 = egui::ecolor::HsvaGamma {
                h: hue as f32 / 360.0,
                s: 0.58,
                v: 0.66,
                a: 1.0,
            }
            .into();
            t::gradient(p, rect, radius, t::shade(color, 0.22), color);
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                initials(name),
                t::title_font(rect.width() * 0.34),
                Color32::WHITE,
            );
        }
    }
}

/// Nom sous une icône, deux lignes au plus.
fn caption(
    ui: &egui::Ui,
    center_top: egui::Pos2,
    width: f32,
    name: &str,
    size: f32,
    color: Color32,
) {
    let mut job =
        egui::text::LayoutJob::simple(name.to_owned(), FontId::proportional(size), color, width);
    job.halign = egui::Align::Center;
    job.wrap.max_rows = 2;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(center_top, galley, color);
}

/// Position entre 0 et 1 d'une icône qui vient d'arriver ; 1 si elle était déjà là.
fn arrival(ctx: &egui::Context, id: egui::Id, new: bool) -> f32 {
    if new {
        t::settle(ctx, id, 0.0);
    }
    t::glide(ctx, id, 1.0, 0.28)
}

fn scaled(rect: Rect, scale: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * scale)
}

/// Fenêtre « Ajouter » : l'exécutable choisi et le nom à lui donner.
pub(crate) struct Draft {
    name: String,
    exe: String,
    game: bool,
}

#[derive(Default)]
pub struct Panel {
    pub data: Option<Library>,
    pub options: HashMap<String, SaveOptions>,
    pub loading: bool,
    pub pending: Pending,
    pub error: Option<String>,
    /// Applications trouvées ; `None` tant que la recherche n'est pas finie.
    pub installed: Option<Vec<App>>,
    pub player: Option<String>,
    pub filter: usize,
    pub(crate) search: String,
    pub(crate) scan: Option<std::sync::mpsc::Receiver<Vec<App>>>,
    pub(crate) shelf: Shelf,
    /// Icônes déjà posées sur l'écran du joueur, pour n'animer que les nouvelles.
    pub(crate) on_screen: Option<(String, HashSet<String>)>,
    pub(crate) details: Option<String>,
    pub(crate) details_modal: t::AnimatedModal,
    pub(crate) draft: Option<Draft>,
    pub(crate) draft_modal: t::AnimatedModal,
    pub(crate) picker: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
}

impl Panel {
    /// Fenêtres ouvertes d'office pour les captures de démonstration.
    pub fn demo_open(&mut self, key: Option<&str>, exe: Option<&str>) {
        self.details = key.map(str::to_owned);
        self.draft = exe.map(draft);
    }

    /// Cherche les applications de ce PC en arrière-plan.
    pub fn scan_apps(&mut self, ctx: &egui::Context) {
        if self.scan.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.scan = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(apps::scan());
            ctx.request_repaint();
        });
    }

    fn browse(&mut self, ctx: egui::Context) {
        if self.picker.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.picker = Some(rx);
        std::thread::spawn(move || {
            #[cfg(windows)]
            let result = rfd::FileDialog::new()
                .set_title("Choisir un jeu ou une application")
                .add_filter("Programme", &["exe"])
                .pick_file();
            #[cfg(not(windows))]
            let result: Option<PathBuf> = None;
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    fn receive(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        self.shelf.receive(ctx);
        if let Some(rx) = &self.scan {
            match rx.try_recv() {
                Ok(found) => {
                    self.installed = Some(found);
                    self.scan = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.installed.get_or_insert_default();
                    self.scan = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.picker {
            match rx.try_recv() {
                Ok(path) => {
                    self.picker = None;
                    if let Some(path) = path {
                        self.draft = Some(draft(&path.to_string_lossy()));
                        self.draft_modal.reset();
                    }
                }
                Err(TryRecvError::Disconnected) => self.picker = None,
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    /// Bascule l'autorisation du joueur ; une application inconnue est d'abord ajoutée.
    fn toggle(&mut self, entry: &Entry, player: &str) -> Option<Command> {
        if self.loading || !self.pending.begin(&entry.key, PendingAction::Update) {
            return None;
        }
        self.error = None;
        Some(match (&entry.game, &entry.exe) {
            (Some(game), _) => Command::LibraryAssign {
                game_id: game.id.clone(),
                account: player.to_owned(),
                allowed: !entry.allowed,
            },
            (None, exe) => Command::LibraryAdd {
                key: entry.key.clone(),
                name: entry.name.clone(),
                exe_path: exe.clone().unwrap_or_default(),
                account: Some(player.to_owned()),
                separate_saves: entry.kind <= Kind::Emulator,
            },
        })
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        accounts: Option<&[Account]>,
        reduced: bool,
    ) -> Option<Command> {
        self.receive(ui.ctx());
        let Some(accounts) = accounts else {
            waiting(ui, "Lecture des joueurs");
            return None;
        };
        let players: Vec<&str> = accounts
            .iter()
            .filter(|account| account.is_managed)
            .map(|account| account.username.as_str())
            .collect();
        if players.is_empty() {
            crate::views::empty(
                ui,
                "Aucun joueur",
                "Crée d'abord un membre : tu choisiras ensuite ici ce qu'il peut lancer.",
            );
            return None;
        }
        let player = self
            .player
            .clone()
            .filter(|player| players.iter().any(|name| name == player))
            .unwrap_or_else(|| players[0].to_owned());
        if let Some(index) = player_row(ui, &players, &player) {
            self.player = Some(players[index].to_owned());
            self.on_screen = None;
        }
        ui.add_space(18.0);
        let list = entries(
            self.data.as_ref(),
            &self.options,
            self.installed.as_deref().unwrap_or_default(),
            &player,
        );

        let mut action = None;
        let area = ui.available_rect_before_wrap();
        // L'écran du joueur occupe la hauteur visible ; la liste, elle, défile.
        let height = (ui.ctx().screen_rect().bottom() - area.top() - 32.0).clamp(300.0, 720.0);
        if area.width() < 820.0 {
            let (rect, _) = ui.allocate_exact_size(vec2(area.width(), 260.0), Sense::hover());
            action = self.player_screen(ui, rect, &list, &player).or(action);
            ui.add_space(18.0);
            action = self.catalogue(ui, &list, &player).or(action);
        } else {
            const SIDE: f32 = 324.0;
            const GAP: f32 = 24.0;
            // Il reste en vue quand la liste défile.
            let top = area.top().max(ui.clip_rect().top() + 12.0);
            let rect = Rect::from_min_size(pos2(area.left(), top), vec2(SIDE, height));
            let right = Rect::from_min_max(
                pos2(area.left() + SIDE + GAP, area.top()),
                pos2(area.right(), area.bottom()),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(right));
            action = self.catalogue(&mut child, &list, &player).or(action);
            let used = child.min_rect().height().max(height);
            ui.allocate_rect(
                Rect::from_min_size(area.min, vec2(area.width(), used)),
                Sense::hover(),
            );
            action = self.player_screen(ui, rect, &list, &player).or(action);
        }
        action = self.details(ui.ctx(), &list, &player, reduced).or(action);
        self.add_window(ui.ctx(), &player, reduced).or(action)
    }

    /// L'écran du joueur, comme son téléphone : son paysage et ce qu'il peut lancer.
    fn player_screen(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        list: &[Entry],
        player: &str,
    ) -> Option<Command> {
        let mine: Vec<&Entry> = list.iter().filter(|entry| entry.allowed).collect();
        t::paint_bubble(ui.painter(), rect, 34, 0.0);
        let screen = rect.shrink(7.0);
        let texture = t::landscape(ui.ctx(), player);
        t::cover(ui, screen, &texture, 28, Color32::WHITE);
        ui.painter().rect_filled(
            screen,
            CornerRadius::same(28),
            t::alpha(Color32::from_rgb(8, 14, 24), 96),
        );
        let p = ui.painter();
        p.text(
            screen.left_top() + vec2(20.0, 30.0),
            Align2::LEFT_CENTER,
            player,
            t::title_font(21.0),
            Color32::WHITE,
        );
        let count = match mine.len() {
            0 => String::new(),
            1 => "1 autorisé".to_owned(),
            n => format!("{n} autorisés"),
        };
        p.text(
            screen.right_top() + vec2(-20.0, 30.0),
            Align2::RIGHT_CENTER,
            count,
            FontId::proportional(14.0),
            Color32::WHITE,
        );
        let inner =
            Rect::from_min_max(screen.min + vec2(14.0, 58.0), screen.max - vec2(14.0, 14.0));
        if mine.is_empty() {
            let text = format!(
                "L'écran de {player} est vide.\nTouche un jeu ou une application pour l'y poser."
            );
            let mut job = egui::text::LayoutJob::simple(
                text,
                FontId::proportional(15.0),
                Color32::WHITE,
                inner.width() - 24.0,
            );
            job.halign = egui::Align::Center;
            let galley = p.layout_job(job);
            p.galley(
                pos2(inner.center().x, inner.center().y - galley.size().y * 0.5),
                galley,
                Color32::WHITE,
            );
        }
        let before = self.on_screen.take().filter(|(name, _)| name == player);
        let mut removed = None;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        egui::ScrollArea::vertical()
            .id_salt(("ecran", player))
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let columns = ((inner.width() / 74.0).floor() as usize).max(1);
                let cell = vec2(inner.width() / columns as f32, 92.0);
                let rows = mine.len().div_ceil(columns);
                let (area, _) = ui
                    .allocate_exact_size(vec2(inner.width(), rows as f32 * cell.y), Sense::hover());
                for (index, entry) in mine.iter().enumerate() {
                    let place = vec2((index % columns) as f32, (index / columns) as f32);
                    let slot = Rect::from_min_size(area.min + place * cell, cell);
                    if !ui.is_rect_visible(slot) {
                        continue;
                    }
                    let id = ui.id().with(("icone", player, &entry.key));
                    let new = before
                        .as_ref()
                        .is_some_and(|(_, keys)| !keys.contains(&entry.key));
                    let there = arrival(ui.ctx(), id.with("arrivee"), new);
                    let icon = Rect::from_center_size(
                        pos2(slot.center().x, slot.top() + 32.0),
                        Vec2::splat(56.0),
                    );
                    let response = ui.interact(slot.shrink(3.0), id, Sense::click());
                    let start = t::press_start(ui);
                    let hover = t::fade(ui.ctx(), id.with("survol"), response.hovered());
                    let art = self
                        .shelf
                        .art(ui.ctx(), &entry.key, || entry.origin.clone());
                    let opacity = ui.opacity();
                    ui.multiply_opacity(there);
                    paint_icon(ui, scaled(icon, 0.9 + 0.1 * there), &entry.name, art);
                    ui.set_opacity(opacity);
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        entry.name.clone(),
                        FontId::proportional(12.5),
                        Color32::WHITE,
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width(cell.x - 6.0);
                    let galley = ui.painter().layout_job(job);
                    ui.painter().galley(
                        pos2(slot.center().x - galley.size().x * 0.5, icon.bottom() + 5.0),
                        galley,
                        Color32::WHITE,
                    );
                    if self.pending.get(&entry.key).is_some() {
                        ui.painter()
                            .rect_filled(icon, 13.0, t::alpha(Color32::BLACK, 120));
                        let size = 24.0;
                        t::paint_loader(
                            ui,
                            Rect::from_center_size(icon.center(), vec2(size * 0.8, size)),
                            Color32::WHITE,
                        );
                    } else if hover > 0.0 || response.has_focus() {
                        let at = icon.left_top() + vec2(3.0, 3.0);
                        let strong = if response.has_focus() { 1.0 } else { hover };
                        let p = ui.painter();
                        p.circle_filled(at, 10.0, Color32::WHITE.gamma_multiply(strong));
                        p.line_segment(
                            [at - vec2(4.5, 0.0), at + vec2(4.5, 0.0)],
                            egui::Stroke::new(2.0_f32, t::primary().gamma_multiply(strong)),
                        );
                    }
                    t::press_end(ui, start, &response);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            format!("Retirer {}", entry.name),
                        )
                    });
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(format!("Retirer « {} »", entry.name))
                        .clicked()
                    {
                        removed = Some(*entry);
                    }
                }
            });
        self.on_screen = Some((
            player.to_owned(),
            mine.iter().map(|entry| entry.key.clone()).collect(),
        ));
        removed.and_then(|entry| self.toggle(entry, player))
    }

    /// Tout ce que ce PC peut proposer.
    fn catalogue(&mut self, ui: &mut egui::Ui, list: &[Entry], player: &str) -> Option<Command> {
        let mut action = None;
        ui.spacing_mut().item_spacing.y = 12.0;
        ui.horizontal(|ui| {
            let buttons = 206.0;
            ui.allocate_ui(
                vec2((ui.available_width() - buttons).max(140.0), 38.0),
                |ui| {
                    t::input(
                        ui,
                        &mut self.search,
                        "Chercher un jeu, une application…",
                        false,
                        60,
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if t::small_button(ui, "Ajouter", t::Look::Primary)
                    .on_hover_text("Choisir un programme (.exe) qui n'est pas dans la liste")
                    .clicked()
                {
                    self.browse(ui.ctx().clone());
                }
                let searching = self.loading || self.scan.is_some();
                ui.add_enabled_ui(!searching, |ui| {
                    if t::small_button(ui, "Actualiser", t::Look::Plain)
                        .on_hover_text("Rechercher à nouveau ce qui est installé sur ce PC")
                        .clicked()
                    {
                        self.loading = true;
                        self.scan_apps(ui.ctx());
                        action = Some(Command::LibraryScan);
                    }
                });
            });
        });
        const TABS: [&str; 4] = ["Tout", "Jeux", "Émulateurs", "Applications"];
        if let Some(index) = t::segments(ui, &TABS, Some(self.filter)) {
            self.filter = index;
        }
        if let Some(error) = &self.error {
            t::note(ui, error, t::err());
        }
        let search = self.search.trim().to_lowercase();
        const SECTIONS: [(&str, &[Kind]); 4] = [
            ("Jeux", &[Kind::Game]),
            ("Émulateurs", &[Kind::Emulator]),
            ("Navigateurs et bureautique", &[Kind::Browser, Kind::Office]),
            ("Autres applications", &[Kind::Other]),
        ];
        let mut empty = true;
        for (title, kinds) in SECTIONS {
            let found: Vec<&Entry> = list
                .iter()
                .filter(|e| kinds.contains(&e.kind) && shown(e, self.filter, &search))
                .collect();
            if found.is_empty() {
                continue;
            }
            empty = false;
            ui.add_space(4.0);
            // Le menu Démarrer contient surtout des outils : ils attendent dans leur onglet.
            if kinds == [Kind::Other] && self.filter == 0 && search.is_empty() {
                let kept: Vec<&Entry> = found
                    .iter()
                    .copied()
                    .filter(|e| e.allowed || !e.about.is_empty())
                    .collect();
                let hidden = found.len() - kept.len();
                if !kept.is_empty() {
                    ui.label(t::title(title, 17.0));
                    action = self.grid(ui, &kept, player).or(action);
                }
                if hidden > 0 {
                    let label = format!("Voir {hidden} autres applications");
                    if t::small_button(ui, &label, t::Look::Plain).clicked() {
                        self.filter = 3;
                    }
                }
                continue;
            }
            ui.label(t::title(title, 17.0));
            action = self.grid(ui, &found, player).or(action);
        }
        let searching = self.loading || self.installed.is_none();
        if searching {
            waiting(ui, "Recherche des jeux et des applications");
        } else if empty {
            let (title, text) = match (search.is_empty(), self.filter) {
                (false, _) => (
                    "Rien ne porte ce nom",
                    "Essaie un autre mot, ou choisis toi-même le programme.",
                ),
                (true, 2) => (
                    "Aucun émulateur trouvé",
                    "Kinseat reconnaît Ryujinx, Cemu, Dolphin, PCSX2, RetroArch et une trentaine d'autres. S'il est rangé dans un dossier inhabituel, choisis-le toi-même.",
                ),
                (true, _) => (
                    "Rien trouvé sur ce PC",
                    "Kinseat regarde dans Steam, Epic, GOG, EA, Ubisoft, le menu Démarrer et tes dossiers d'émulateurs. Installe un jeu puis actualise, ou choisis toi-même un programme.",
                ),
            };
            ui.add_space(4.0);
            t::bubble().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.label(t::title(title, 18.0));
                t::note(ui, text, t::secondary());
                ui.add_space(4.0);
                if t::small_button(ui, "Choisir un programme", t::Look::Plain).clicked() {
                    self.browse(ui.ctx().clone());
                }
            });
        }
        ui.add_space(16.0);
        action
    }

    fn grid(&mut self, ui: &mut egui::Ui, found: &[&Entry], player: &str) -> Option<Command> {
        let mut touched = None;
        let width = ui.available_width();
        let columns = ((width / 112.0).floor() as usize).max(2);
        let cell = vec2(width / columns as f32, 134.0);
        let rows = found.len().div_ceil(columns);
        let (area, _) = ui.allocate_exact_size(vec2(width, rows as f32 * cell.y), Sense::hover());
        for (index, entry) in found.iter().enumerate() {
            let place = vec2((index % columns) as f32, (index / columns) as f32);
            let slot = Rect::from_min_size(area.min + place * cell, cell);
            if !ui.is_rect_visible(slot) {
                continue;
            }
            let id = ui.id().with(("choix", &entry.key));
            let response = ui.interact(slot.shrink(4.0), id, Sense::click());
            let on = t::glide(
                ui.ctx(),
                id.with((player, "coche")),
                if entry.allowed { 1.0 } else { 0.0 },
                t::MOVE,
            );
            let hover = t::fade(ui.ctx(), id.with("survol"), response.hovered());
            let icon =
                Rect::from_center_size(pos2(slot.center().x, slot.top() + 48.0), Vec2::splat(76.0));
            let start = t::press_start(ui);
            // Contour à la couleur du joueur, qui s'écarte de l'icône choisie.
            let ring = icon.expand(1.0 + 3.0 * on);
            if on > 0.0 {
                ui.painter().rect_filled(
                    ring.expand(2.5),
                    CornerRadius::same(23),
                    t::member_color(player).gamma_multiply(on),
                );
                ui.painter()
                    .rect_filled(ring, CornerRadius::same(21), t::panel());
            } else if hover > 0.0 {
                ui.painter().rect_filled(
                    icon.expand(5.0),
                    CornerRadius::same(22),
                    t::alpha(t::glow(), (190.0 * hover) as u8),
                );
            }
            let art = self
                .shelf
                .art(ui.ctx(), &entry.key, || entry.origin.clone());
            paint_icon(ui, icon, &entry.name, art);
            if response.has_focus() {
                ui.painter().rect_stroke(
                    icon.expand(6.0),
                    CornerRadius::same(24),
                    egui::Stroke::new(2.0_f32, t::accent()),
                    egui::StrokeKind::Inside,
                );
            }
            if self.pending.get(&entry.key).is_some() {
                ui.painter()
                    .rect_filled(icon, 18.0, t::alpha(Color32::BLACK, 120));
                let size = 30.0;
                t::paint_loader(
                    ui,
                    Rect::from_center_size(icon.center(), vec2(size * 0.8, size)),
                    Color32::WHITE,
                );
            } else if on > 0.0 {
                let badge = Rect::from_center_size(
                    icon.right_top() + vec2(-2.0, 2.0),
                    Vec2::splat(26.0 * (0.9 + 0.1 * on)),
                );
                let opacity = ui.opacity();
                ui.multiply_opacity(on);
                let p = ui.painter();
                let color = entry
                    .warning
                    .map_or_else(|| t::member_color(player), |(color, _)| color);
                p.circle_filled(badge.center(), badge.width() * 0.5 + 2.0, t::panel());
                p.circle_filled(badge.center(), badge.width() * 0.5, color);
                if entry.warning.is_some() {
                    let font = t::title_font(16.0);
                    p.text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        "!",
                        font,
                        Color32::WHITE,
                    );
                } else {
                    t::glyph(p, badge.shrink(5.0), t::Glyph::Check, Color32::WHITE);
                }
                ui.set_opacity(opacity);
            }
            caption(
                ui,
                pos2(slot.center().x, icon.bottom() + 8.0),
                cell.x - 12.0,
                &entry.name,
                13.5,
                t::primary(),
            );
            if entry.kind == Kind::Emulator {
                caption(
                    ui,
                    pos2(slot.center().x, icon.bottom() + 27.0),
                    cell.x - 6.0,
                    &entry.about,
                    12.5,
                    t::secondary(),
                );
            }
            t::press_end(ui, start, &response);

            // Réglages du jeu : clic droit, ou les trois points au survol.
            let more = Rect::from_center_size(icon.left_top() + vec2(4.0, 4.0), Vec2::splat(26.0));
            let over = response.hovered() || ui.rect_contains_pointer(more);
            let mut details = response.secondary_clicked();
            if entry.game.is_some() && (over || entry.warning.is_some()) {
                let button = ui
                    .interact(more, id.with("plus"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Réglages");
                button.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        format!("Réglages de {}", entry.name),
                    )
                });
                t::paint_raised(ui.painter(), more, 13.0);
                for x in [-5.0, 0.0, 5.0] {
                    ui.painter()
                        .circle_filled(more.center() + vec2(x, 0.0), 1.7, t::primary());
                }
                details |= button.clicked();
            }
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Checkbox,
                    true,
                    entry.allowed,
                    &entry.name,
                )
            });
            if details && entry.game.is_some() {
                self.details = Some(entry.key.clone());
                self.details_modal.reset();
            } else if response.clicked() {
                touched = Some(*entry);
            }
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_ui(|ui| {
                    ui.set_max_width(300.0);
                    ui.label(t::title(&entry.name, 14.5));
                    if !entry.about.is_empty() {
                        ui.label(t::text(&entry.about, 13.5, t::secondary()));
                    }
                    if let Some((color, message)) = entry.warning {
                        ui.label(t::text(format!("{player} {message}"), 13.5, color));
                    }
                });
        }
        touched.and_then(|entry| self.toggle(entry, player))
    }

    /// Réglages d'un jeu du catalogue.
    fn details(
        &mut self,
        ctx: &egui::Context,
        list: &[Entry],
        player: &str,
        reduced: bool,
    ) -> Option<Command> {
        let key = self.details.clone()?;
        let Some(entry) = list.iter().find(|entry| entry.key == key) else {
            self.details = None;
            return None;
        };
        let game = entry.game.as_ref()?;
        let options = self.options.get(&key).cloned().unwrap_or(SaveOptions {
            save_isolation: default_auto(),
            ..Default::default()
        });
        let free = !self.loading && self.pending.get(&key).is_none();
        let mut modal = std::mem::take(&mut self.details_modal);
        let mut action = None;
        let state = modal.show(ctx, egui::Id::new("jeu-reglages"), 440.0, reduced, |ui, close| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
                let art = self.shelf.art(ui.ctx(), &key, || entry.origin.clone());
                paint_icon(ui, icon, &entry.name, art);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    ui.label(t::title(&entry.name, 19.0));
                    ui.label(t::text(&entry.about, 14.0, t::secondary()));
                });
            });
            if let Some((color, message)) = entry.warning {
                t::note(ui, format!("{player} {message}"), color);
                if color == t::warn() {
                    t::note(
                        ui,
                        format!(
                            "Kinseat peut lui donner le droit de lire et de lancer ce qui est dans « {} ».",
                            access_folder(game)
                        ),
                        t::secondary(),
                    );
                    ui.add_enabled_ui(free, |ui| {
                        if t::small_button(ui, "Donner l'accès au dossier", t::Look::Primary).clicked() {
                            action = Some(Command::LibraryGrant {
                                game_id: key.clone(),
                                account: player.to_owned(),
                            });
                        }
                    });
                }
            }
            if matches!(entry.kind, Kind::Game | Kind::Emulator) {
                t::note(ui, save_label(&options), t::secondary());
                let mut from_host = options.start_from_host_save;
                ui.add_enabled_ui(free, |ui| {
                    if t::switch(
                        ui,
                        "Commencer avec ma sauvegarde",
                        "Copie une fois ta sauvegarde de ce jeu vers celle du joueur.",
                        &mut from_host,
                    )
                    .changed()
                    {
                        action = Some(Command::LibrarySetOptions {
                            game_id: key.clone(),
                            start_from_host_save: from_host,
                        });
                    }
                });
                if let Some(store) = options.save_location.strip_prefix("cloud:") {
                    let store = options.store.as_deref().unwrap_or(store);
                    t::note(
                        ui,
                        format!("Un joueur connecté à ton compte {store} partage tes parties en ligne."),
                        t::warn(),
                    );
                }
            }
            if entry.warning.is_none() {
                ui.label(t::text(&game.install_path, 13.0, t::secondary()));
            }
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if t::small_button(ui, "Fermer", t::Look::Plain).clicked() {
                    *close = true;
                }
                if game.source.eq_ignore_ascii_case("manual") {
                    ui.add_enabled_ui(free, |ui| {
                        if t::small_button(ui, "Retirer pour tous", t::Look::Danger)
                            .on_hover_text("L'enlève de l'écran de tous les joueurs. Rien n'est désinstallé.")
                            .clicked()
                        {
                            action = Some(Command::LibraryRemove(key.clone()));
                            *close = true;
                        }
                    });
                }
            });
        });
        self.details_modal = modal;
        if state == t::ModalAction::Closed {
            self.details = None;
            self.details_modal.reset();
        }
        let kind = match action {
            Some(Command::LibraryRemove(_)) => PendingAction::Remove,
            _ => PendingAction::Update,
        };
        action.filter(|_| self.pending.begin(&key, kind))
    }

    fn add_window(&mut self, ctx: &egui::Context, player: &str, reduced: bool) -> Option<Command> {
        let draft = self.draft.as_mut()?;
        let mut modal = std::mem::take(&mut self.draft_modal);
        let mut add = false;
        let state = modal.show(
            ctx,
            egui::Id::new("jeu-ajout"),
            420.0,
            reduced,
            |ui, close| {
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.label(t::title("Ajouter un programme", 19.0));
                ui.horizontal(|ui| {
                    let (icon, _) = ui.allocate_exact_size(Vec2::splat(76.0), Sense::hover());
                    let art = self.shelf.art(ui.ctx(), &draft.exe, || {
                        Origin::Exe(PathBuf::from(&draft.exe))
                    });
                    paint_icon(ui, icon, &draft.name, art);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        t::caption(ui, "Nom affiché");
                        t::input(
                            ui,
                            &mut draft.name,
                            "Nom du jeu ou de l'application",
                            false,
                            80,
                        );
                    });
                });
                let choice = usize::from(!draft.game);
                if let Some(index) = t::segments(ui, &["Jeu", "Application"], Some(choice)) {
                    draft.game = index == 0;
                }
                t::note(
                    ui,
                    if draft.game {
                        "Chaque joueur garde ses propres sauvegardes."
                    } else {
                        "Lancée telle quelle, sans séparation des fichiers."
                    },
                    t::secondary(),
                );
                ui.label(t::text(&draft.exe, 13.0, t::secondary()));
                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let named = !draft.name.trim().is_empty();
                    ui.add_enabled_ui(named, |ui| {
                        let label = format!("Ajouter pour {player}");
                        if t::small_button(ui, &label, t::Look::Primary).clicked() {
                            add = true;
                            *close = true;
                        }
                    });
                    if t::small_button(ui, "Annuler", t::Look::Plain).clicked() {
                        *close = true;
                    }
                });
            },
        );
        self.draft_modal = modal;
        let action = (add && self.pending.begin(ADD_KEY, PendingAction::Add)).then(|| {
            self.error = None;
            Command::LibraryAdd {
                key: ADD_KEY.into(),
                name: draft.name.trim().to_owned(),
                exe_path: draft.exe.clone(),
                account: Some(player.to_owned()),
                separate_saves: draft.game,
            }
        });
        if state == t::ModalAction::Closed {
            self.draft = None;
            self.draft_modal.reset();
        }
        action
    }
}

fn draft(exe: &str) -> Draft {
    let known = apps::known(exe);
    Draft {
        name: known.map_or_else(
            || apps::stem(exe).to_owned(),
            |(name, _, _)| name.to_owned(),
        ),
        exe: exe.to_owned(),
        game: known.is_none_or(|(_, kind, _)| kind <= Kind::Emulator),
    }
}

fn waiting(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        t::loader(ui, 20.0, t::accent());
        ui.add_space(4.0);
        ui.label(t::text(text, 14.5, t::secondary()));
    });
}

/// Choix du joueur : une pastille par membre, à sa couleur quand elle est choisie.
fn player_row(ui: &mut egui::Ui, players: &[&str], selected: &str) -> Option<usize> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        ui.label(t::title("L'écran de", 28.0));
        ui.add_space(6.0);
        for (index, player) in players.iter().enumerate() {
            let active = *player == selected;
            if crate::dialog::person_chip(ui, player, active).clicked() && !active {
                chosen = Some(index);
            }
        }
    });
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_labels_and_legacy_defaults() {
        let legacy: SaveOptions = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(legacy.save_isolation, "auto");
        assert!(!legacy.start_from_host_save);
        assert_eq!(save_label(&legacy), "Sauvegardes : séparées par joueur");
        let profile: SaveOptions =
            serde_json::from_value(serde_json::json!({"saveLocation":"profile"})).unwrap();
        assert_eq!(
            save_label(&profile),
            "Sauvegardes : dans le profil du joueur"
        );
        let anti: SaveOptions =
            serde_json::from_value(serde_json::json!({"antiCheat":true,"saveLocation":"profile"}))
                .unwrap();
        assert_eq!(
            save_label(&anti),
            "Sauvegardes : Anti-triche détecté : fichiers non séparés"
        );
        let off: SaveOptions =
            serde_json::from_value(serde_json::json!({"saveIsolation":"off"})).unwrap();
        assert_eq!(save_label(&off), "Sauvegardes : fichiers non séparés");
        let (_, options) = parse_library(serde_json::json!({"games":[{"id":"g","name":"Jeu","source":"manual","installPath":"C:\\Jeux","assignedTo":[]}],"scannedAt":null})).unwrap();
        assert_eq!(options["g"].save_isolation, "auto");
    }

    #[test]
    fn pending_lifecycle() {
        let mut pending = Pending::default();
        assert!(pending.begin("game", PendingAction::Remove));
        assert!(!pending.begin("game", PendingAction::Update));
        assert_eq!(pending.get("game"), Some(PendingAction::Remove));
        pending.finish("game"); // succès : la carte sera retirée au rechargement
        assert_eq!(pending.get("game"), None);
        assert!(pending.begin("game", PendingAction::Update));
        pending.finish("game"); // erreur : la carte existante reste visible
        assert!(!pending.any());
        assert!(pending.begin(ADD_KEY, PendingAction::Add));
        assert!(!pending.begin(ADD_KEY, PendingAction::Add));
        pending.finish(ADD_KEY);
        assert!(!pending.any());
    }

    #[test]
    fn access_states_and_legacy_response() {
        assert_eq!(access_warning(None), None);
        assert_eq!(access_warning(Some("unknown")), None);
        assert_eq!(access_warning(Some("ok")), None);
        assert_eq!(access_warning(Some("denied")).unwrap().0, t::warn());
        assert_eq!(access_warning(Some("missing")).unwrap().0, t::err());
        let legacy: kinseat_ipc::GameEntry = serde_json::from_value(serde_json::json!({
            "id":"game", "name":"Jeu", "source":"manual", "installPath":"C:\\Jeux\\Jeu",
            "exePath":"C:\\Jeux\\Jeu\\game.exe", "assignedTo":["Alice"]
        }))
        .unwrap();
        assert!(legacy.access.is_empty());
        assert_eq!(access_folder(&legacy), "C:\\Jeux\\Jeu");
    }

    fn entry(name: &str, kind: Kind) -> Entry {
        Entry {
            key: name.into(),
            name: name.into(),
            kind,
            about: String::new(),
            exe: None,
            origin: Origin::Folder(PathBuf::new()),
            game: None,
            allowed: false,
            warning: None,
        }
    }

    #[test]
    fn installed_apps_and_library_are_merged() {
        let library: Library = serde_json::from_value(serde_json::json!({"scannedAt":null,"games":[
            {"id":"steam:10","name":"Jeu","source":"steam","installPath":"C:\\Steam\\Jeu","launchUri":"steam://rungameid/10","assignedTo":["Lea"]},
            {"id":"manual:1","name":"Cemu","source":"manual","installPath":"D:\\Cemu","exePath":"D:\\Cemu\\Cemu.exe","assignedTo":[],"access":{"lea":"denied"}}
        ]})).unwrap();
        let app = |name: &str, exe: &str, kind| App {
            name: name.into(),
            exe: exe.into(),
            kind,
            about: "",
        };
        let installed = [
            app("Cemu", r"d:\cemu\cemu.exe", Kind::Emulator),
            app("Éditeur du jeu", r"C:\Steam\Jeu\editeur.exe", Kind::Other),
            app("VLC", r"C:\VLC\vlc.exe", Kind::Other),
        ];
        let found = entries(Some(&library), &HashMap::new(), &installed, "lea");
        let names: Vec<_> = found
            .iter()
            .map(|e| (e.name.as_str(), e.kind, e.allowed))
            .collect();
        assert_eq!(
            names,
            [
                ("Jeu", Kind::Game, true),
                ("Cemu", Kind::Emulator, false),
                ("VLC", Kind::Other, false)
            ]
        );
        assert_eq!(
            found[1].warning, None,
            "un jeu non autorisé n'a pas à prévenir"
        );
    }

    #[test]
    fn filters_and_search() {
        let game = entry("Zelda", Kind::Game);
        let app = entry("Éditeur", Kind::Office);
        assert!(shown(&game, 0, "zel") && shown(&game, 1, "") && !shown(&game, 2, ""));
        assert!(shown(&app, 3, "édit") && !shown(&app, 1, ""));
        assert_eq!(initials("The Legend"), "TL");
        assert_eq!(initials("7-Zip"), "7");
    }
}
