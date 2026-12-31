//! Avant de jouer : créer son profil, entrer son code, trouver le PC et attendre son accord.
use crate::theme as t;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke};

/// Hauteur prise par la barre du haut et les marges de la page.
const CHROME: f32 = 132.0;

/// Bulle au milieu de la page, à la hauteur de son contenu.
pub fn stage(ui: &mut egui::Ui, id: &str, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let key = egui::Id::new(("scene", id));
    let room = ui.ctx().screen_rect().height() - CHROME;
    let known: Option<f32> = ui.data(|d| d.get_temp(key));
    ui.add_space(((room - known.unwrap_or(room)) * 0.42).max(0.0));
    let width = width.min(ui.available_width());
    let response = ui
        .vertical_centered(|ui| {
            ui.allocate_ui_with_layout(
                vec2(width, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    t::bubble()
                        .inner_margin(egui::Margin::same(28))
                        .show(ui, |ui| {
                            ui.set_width(width - 56.0);
                            add(ui);
                        })
                        .response
                },
            )
            .inner
        })
        .inner;
    let height = response.rect.height();
    if known.is_none_or(|h| (h - height).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(key, height));
        ui.ctx().request_repaint();
    }
}

/// Portrait d'un joueur : son paysage dans un anneau à sa couleur.
fn portrait(ui: &egui::Ui, center: egui::Pos2, radius: f32, name: &str) {
    let p = ui.painter();
    let ring = (radius * 0.07).max(3.0);
    p.circle_filled(center, radius, t::member_color(name));
    p.circle_filled(center, radius - ring, t::panel());
    let inner = radius - ring * 2.0;
    let picture = t::landscape(ui.ctx(), name);
    let rect = Rect::from_center_size(center, egui::Vec2::splat(inner * 2.0));
    t::cover(ui, rect, &picture, inner.min(255.0) as u8, Color32::WHITE);
}

fn centered(ui: &mut egui::Ui, text: impl Into<String>, size: f32, color: Color32) {
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(text).size(size).color(color));
    });
}

fn centered_title(ui: &mut egui::Ui, text: impl Into<String>, size: f32) {
    ui.vertical_centered(|ui| ui.label(t::title(text, size)));
}

// ---------------------------------------------------------------------------
// Code
// ---------------------------------------------------------------------------

pub struct CodeStage<'a> {
    pub player: Option<&'a str>,
    pub title: &'a str,
    pub hint: &'a str,
    pub cells: t::Cells,
    /// Nombre de chiffres à partir duquel on peut valider.
    pub least: usize,
    pub message: Option<&'a str>,
    pub footer: Option<&'a str>,
}

#[derive(Default)]
pub struct CodeOutcome {
    pub key: Option<t::PadKey>,
    pub entered: bool,
    pub footer: bool,
}

/// Un code dans son cadre : tout est centré, les cases au-dessus du pavé.
/// Avec `field`, la frappe et le collage arrivent directement dans le code.
pub fn code(
    ui: &mut egui::Ui,
    stage_: &CodeStage<'_>,
    value: &mut String,
    limit: Option<usize>,
) -> CodeOutcome {
    let mut out = CodeOutcome::default();
    // Une petite fenêtre garde le pavé entier : il rétrécit, puis le portrait s'efface.
    let room = ui.ctx().screen_rect().height() - CHROME;
    let key = ((room - 330.0) / 4.6).clamp(46.0, 66.0);
    let face = if room >= 600.0 { 46.0 } else { 0.0 };
    stage(ui, "code", 420.0, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        if let Some(player) = stage_.player.filter(|_| face > 0.0) {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), face * 2.0), Sense::hover());
            portrait(ui, rect.center(), face, player);
            ui.add_space(4.0);
        }
        centered_title(ui, stage_.title, 25.0);
        centered(ui, stage_.hint, 14.5, t::secondary());
        ui.add_space(10.0);
        if let Some(limit) = limit {
            let edit = t::code_field(ui, value, limit, stage_.cells);
            out.entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if !edit.has_focus() {
                edit.request_focus();
            }
        } else {
            t::code_cells(ui, value, stage_.cells);
        }
        // La ligne du message garde sa place : le pavé ne saute pas quand elle arrive.
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        if let Some(message) = stage_.message {
            ui.painter().text(
                line.center(),
                Align2::CENTER_CENTER,
                message,
                FontId::proportional(14.0),
                t::err(),
            );
        }
        out.key = t::keypad(ui, key, value.len() >= stage_.least);
        if let Some(footer) = stage_.footer {
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                out.footer = ui.link(t::text(footer, 14.0, t::accent())).clicked();
            });
        }
    });
    out
}

// ---------------------------------------------------------------------------
// Joueurs
// ---------------------------------------------------------------------------

/// « Qui joue ? » : un grand portrait par joueur. Rend celui qui est choisi.
pub fn players(ui: &mut egui::Ui, names: &[&str], current: usize) -> Option<usize> {
    let mut chosen = None;
    let room = ui.ctx().screen_rect().height() - CHROME;
    ui.add_space(((room - 330.0) * 0.4).max(0.0));
    centered_title(ui, "Qui joue ?", 34.0);
    ui.add_space(26.0);
    const CELL: egui::Vec2 = vec2(190.0, 214.0);
    let total = CELL.x * names.len() as f32;
    let (row, area) = ui.allocate_exact_size(vec2(ui.available_width(), CELL.y), Sense::hover());
    for (index, name) in names.iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(
                row.center().x - total * 0.5 + index as f32 * CELL.x,
                row.top(),
            ),
            CELL,
        );
        let response = ui.interact(cell, area.id.with(index), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, *name));
        let marked = index == current || response.has_focus();
        let grow = t::fade(ui.ctx(), response.id, response.hovered() || marked);
        let start = t::press_start(ui);
        portrait(
            ui,
            pos2(cell.center().x, cell.top() + 84.0),
            68.0 + 6.0 * grow,
            name,
        );
        ui.painter().text(
            pos2(cell.center().x, cell.bottom() - 26.0),
            Align2::CENTER_CENTER,
            *name,
            t::title_font(19.0),
            t::secondary().lerp_to_gamma(t::primary(), grow),
        );
        t::press_end(ui, start, &response);
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            chosen = Some(index);
        }
    }
    chosen
}

/// Création du profil. Le portrait prend la couleur et le paysage du pseudo pendant la frappe.
/// Rend vrai quand le joueur valide.
pub fn profile(ui: &mut egui::Ui, form: &mut crate::profile::Form) -> bool {
    let mut submit = false;
    stage(ui, "profil", 440.0, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let name = form.pseudo.trim().to_owned();
        let shown = if name.is_empty() { "Joueur" } else { &name };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
        portrait(ui, rect.center(), 52.0, shown);
        centered_title(
            ui,
            if name.is_empty() {
                "Crée ton profil".to_owned()
            } else {
                format!("Salut {name}")
            },
            26.0,
        );
        centered(
            ui,
            "Le PC hôte le verra quand tu demanderas l'accès.",
            14.0,
            t::secondary(),
        );
        ui.add_space(6.0);
        let pseudo = t::field(
            ui,
            "Pseudo",
            &mut form.pseudo,
            "Ton pseudo",
            false,
            crate::profile::PSEUDO_MAX,
        );
        submit |= pseudo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if t::switch(
            ui,
            "Demander un code à l'ouverture",
            "Sans ce code, personne d'autre ne peut jouer à ta place depuis cet appareil.",
            &mut form.with_pin,
        )
        .changed()
        {
            form.clear_pins();
        }
        if form.with_pin {
            code_frame(
                ui,
                [
                    ("4 à 8 chiffres", &mut form.pin),
                    ("Encore une fois", &mut form.confirm),
                ],
            );
        }
        let failed = form.message.as_ref().filter(|(ok, _)| !ok);
        t::error(ui, failed.map(|(_, text)| text.as_str()));
        ui.add_space(6.0);
        let width = ui.available_width();
        submit |= t::button(
            ui,
            "Commencer",
            t::Look::Primary,
            width,
            46.0,
            t::title_font(16.0),
        )
        .clicked();
    });
    submit
}

// ---------------------------------------------------------------------------
// Trouver le PC
// ---------------------------------------------------------------------------

pub struct Computer<'a> {
    pub name: &'a str,
    pub address: &'a str,
}

pub enum SearchChoice {
    /// Demander l'accès au PC de cet indice.
    Ask(usize),
    Manual,
}

pub fn search(
    ui: &mut egui::Ui,
    player: &str,
    computers: &[Computer<'_>],
    warning: Option<&str>,
) -> Option<SearchChoice> {
    const GAP: f32 = 24.0;
    let mut choice = None;
    if let Some(warning) = warning {
        t::bubble().show(ui, |ui| {
            ui.set_width(ui.available_width());
            t::note(ui, warning, t::err());
        });
        ui.add_space(GAP);
    }
    let area = ui.available_rect_before_wrap();
    let room = ui.ctx().screen_rect().height() - CHROME;
    if area.width() < 820.0 {
        let (rect, _) = ui.allocate_exact_size(vec2(area.width(), 200.0), Sense::hover());
        picture(ui, rect, player, computers.len());
        ui.add_space(GAP);
        return list(ui, computers).or(choice);
    }
    let left = (area.width() * 0.42).floor();
    let rect = Rect::from_min_size(area.min, vec2(left, (room - 24.0).clamp(380.0, 560.0)));
    picture(ui, rect, player, computers.len());
    let right = Rect::from_min_max(
        pos2(area.left() + left + GAP, area.top()),
        pos2(area.right(), area.bottom()),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("pc")
            .max_rect(right)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    choice = list(&mut child, computers).or(choice);
    ui.allocate_rect(rect.union(child.min_rect()), Sense::hover());
    choice
}

/// Le paysage du joueur, et les deux barres du logo qui bougent tant qu'on cherche.
fn picture(ui: &mut egui::Ui, rect: Rect, player: &str, found: usize) {
    t::paint_bubble(ui.painter(), rect, t::RADIUS, 0.0);
    let inside = rect.shrink(10.0);
    let texture = t::landscape(ui.ctx(), player);
    t::cover(ui, inside, &texture, 14, Color32::WHITE);
    let shade = Rect::from_min_max(
        pos2(inside.left(), inside.bottom() - inside.height() * 0.6),
        inside.max,
    );
    t::gradient(
        ui.painter(),
        shade,
        14.0,
        Color32::TRANSPARENT,
        t::alpha(Color32::from_rgb(8, 14, 24), 215),
    );
    let (title, text) = match found {
        0 => (
            "On cherche ton PC".to_owned(),
            "Kinseat regarde les PC allumés de la maison.",
        ),
        1 => (
            "Un PC trouvé".to_owned(),
            "Demande l'accès : il suffit d'accepter dessus.",
        ),
        n => (
            format!("{n} PC trouvés"),
            "Choisis celui sur lequel tu veux jouer.",
        ),
    };
    let x = inside.left() + 26.0;
    let bottom = inside.bottom() - 26.0;
    let bars = Rect::from_min_size(pos2(x, bottom - 134.0), vec2(38.0, 48.0));
    if found == 0 {
        t::paint_loader(ui, bars, Color32::WHITE);
    } else {
        t::bars(
            ui,
            bars,
            ui.id().with("barres"),
            &[(0.7, t::alpha(Color32::WHITE, 170)), (1.0, Color32::WHITE)],
        );
    }
    let p = ui.painter();
    p.text(
        pos2(x, bottom - 52.0),
        Align2::LEFT_CENTER,
        title,
        t::title_font(27.0),
        Color32::WHITE,
    );
    let galley = p.layout(
        text.to_owned(),
        FontId::proportional(15.0),
        t::alpha(Color32::WHITE, 225),
        inside.width() - 52.0,
    );
    p.galley(pos2(x, bottom - 28.0), galley, Color32::WHITE);
}

fn list(ui: &mut egui::Ui, computers: &[Computer<'_>]) -> Option<SearchChoice> {
    let mut choice = None;
    ui.spacing_mut().item_spacing.y = 18.0;
    for (index, computer) in computers.iter().enumerate() {
        t::bubble().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (row, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
            let tile = Rect::from_min_size(row.min + vec2(0.0, 2.0), vec2(52.0, 52.0));
            t::paint_color(ui.painter(), tile, 15.0, t::accent());
            t::glyph(
                ui.painter(),
                tile.shrink(14.0),
                t::Glyph::Screen,
                Color32::WHITE,
            );
            let font = t::title_font(14.5);
            let label = "Demander l'accès";
            let width = ui
                .painter()
                .layout_no_wrap(label.to_owned(), font.clone(), t::primary())
                .size()
                .x
                + 40.0;
            let button = Rect::from_min_size(
                pos2(row.right() - width, row.center().y - 21.0),
                vec2(width, 42.0),
            );
            let button = ui.interact(button, response.id.with("acces"), Sense::click());
            if t::button_in(ui, button, label, t::Look::Primary, font).clicked() {
                choice = Some(SearchChoice::Ask(index));
            }
            let room = row.width() - width - 84.0;
            for (text, font, color, y) in [
                (computer.name, t::title_font(18.0), t::primary(), 5.0),
                (
                    computer.address,
                    FontId::proportional(14.0),
                    t::secondary(),
                    31.0,
                ),
            ] {
                let mut job =
                    egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(40.0));
                let galley = ui.painter().layout_job(job);
                ui.painter().galley(row.min + vec2(68.0, y), galley, color);
            }
        });
    }
    t::bubble().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.label(t::title(
            if computers.is_empty() {
                "Pendant ce temps, vérifie"
            } else {
                "Ton PC n'est pas là ?"
            },
            18.0,
        ));
        for (kind, line) in [
            (t::Glyph::Power, "Le PC hôte est allumé, et pas en veille."),
            (
                t::Glyph::Windows,
                "Kinseat Hôte est installé et ouvert dessus.",
            ),
            (
                t::Glyph::Globe,
                "Les deux PC sont sur le même réseau, sans VPN.",
            ),
        ] {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
            let p = ui.painter();
            t::glyph(
                p,
                Rect::from_center_size(pos2(row.left() + 11.0, row.center().y), vec2(20.0, 20.0)),
                kind,
                t::secondary(),
            );
            let galley = p.layout(
                line.to_owned(),
                FontId::proportional(14.5),
                t::primary(),
                row.width() - 36.0,
            );
            p.galley(
                pos2(row.left() + 34.0, row.center().y - galley.size().y * 0.5),
                galley,
                t::primary(),
            );
        }
        ui.add_space(4.0);
        if t::small_button(ui, "Entrer son adresse", t::Look::Plain).clicked() {
            choice = Some(SearchChoice::Manual);
        }
    });
    choice
}

// ---------------------------------------------------------------------------
// Attendre l'accord
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Done,
    Active,
    Pending,
    Error,
}

pub struct Step<'a> {
    pub title: &'a str,
    pub detail: &'a str,
    pub state: StepState,
}

pub struct Waiting<'a> {
    pub title: &'a str,
    pub computer: &'a str,
    pub steps: [Step<'a>; 3],
    /// La demande est encore en cours : on ne peut que l'annuler.
    pub active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitingChoice {
    Cancel,
    Retry,
}

pub fn waiting(ui: &mut egui::Ui, props: &Waiting<'_>) -> Option<WaitingChoice> {
    let mut choice = None;
    stage(ui, "attente", 500.0, |ui| {
        centered_title(ui, props.title, 25.0);
        centered(ui, props.computer, 14.5, t::secondary());
        ui.add_space(20.0);
        for (index, step) in props.steps.iter().enumerate() {
            step_row(ui, index, step, index + 1 < props.steps.len());
        }
        if props.active {
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                if t::small_button(ui, "Annuler la demande", t::Look::Plain).clicked() {
                    choice = Some(WaitingChoice::Cancel);
                }
            });
        } else {
            let (back, retry) = t::actions(ui, "Retour", "Réessayer", t::Look::Primary, true);
            if back {
                choice = Some(WaitingChoice::Cancel);
            } else if retry {
                choice = Some(WaitingChoice::Retry);
            }
        }
    });
    choice
}

/// Une étape, reliée à la suivante par un trait qui se remplit.
fn step_row(ui: &mut egui::Ui, index: usize, step: &Step<'_>, linked: bool) {
    const SIZE: f32 = 34.0;
    let done = step.state == StepState::Done;
    let detail_color = if step.state == StepState::Error {
        t::err()
    } else {
        t::secondary()
    };
    let detail = ui.painter().layout(
        step.detail.to_owned(),
        FontId::proportional(14.0),
        detail_color,
        ui.available_width() - SIZE - 18.0,
    );
    let height = (32.0 + detail.size().y + 20.0).max(66.0);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let c = pos2(rect.left() + SIZE * 0.5, rect.top() + SIZE * 0.5);
    let id = response.id.with(index);
    let full = t::fade(ui.ctx(), id, done);
    if linked {
        let x = c.x;
        let (top, bottom) = (rect.top() + SIZE + 5.0, rect.bottom() - 5.0);
        let p = ui.painter();
        p.line_segment(
            [pos2(x, top), pos2(x, bottom)],
            Stroke::new(3.0_f32, t::track()),
        );
        if full > 0.0 {
            p.line_segment(
                [pos2(x, top), pos2(x, top + (bottom - top) * full)],
                Stroke::new(3.0_f32, t::ok()),
            );
        }
    }
    let disc = Rect::from_center_size(c, vec2(SIZE, SIZE));
    let white = Stroke::new(2.4_f32, Color32::WHITE);
    match step.state {
        StepState::Done => {
            t::paint_color(ui.painter(), disc, SIZE * 0.5, t::ok());
            ui.painter().line(
                vec![
                    c + vec2(-6.0, 0.5),
                    c + vec2(-1.8, 5.0),
                    c + vec2(6.5, -4.5),
                ],
                white,
            );
        }
        StepState::Active => {
            t::paint_raised(ui.painter(), disc, SIZE * 0.5);
            t::paint_loader(ui, Rect::from_center_size(c, vec2(13.0, 16.0)), t::accent());
        }
        StepState::Pending => {
            ui.painter().circle_filled(c, SIZE * 0.5, t::track());
            ui.painter().text(
                c,
                Align2::CENTER_CENTER,
                index + 1,
                t::title_font(14.5),
                t::secondary(),
            );
        }
        StepState::Error => {
            t::paint_color(ui.painter(), disc, SIZE * 0.5, t::err());
            for (a, b) in [
                (vec2(-5.0, -5.0), vec2(5.0, 5.0)),
                (vec2(-5.0, 5.0), vec2(5.0, -5.0)),
            ] {
                ui.painter().line_segment([c + a, c + b], white);
            }
        }
    }
    let left = rect.left() + SIZE + 18.0;
    let title_color = if step.state == StepState::Pending {
        t::secondary()
    } else {
        t::primary()
    };
    ui.painter().text(
        pos2(left, rect.top() + 11.0),
        Align2::LEFT_CENTER,
        step.title,
        t::title_font(16.0),
        title_color,
    );
    ui.painter()
        .galley(pos2(left, rect.top() + 26.0), detail, detail_color);
}

/// Codes à choisir ou à redonner : libellés et cases centrés dans un même cadre.
pub fn code_frame<'a>(
    ui: &mut egui::Ui,
    codes: impl IntoIterator<Item = (&'static str, &'a mut String)>,
) {
    egui::Frame::new()
        .fill(t::canvas())
        .corner_radius(CornerRadius::same(16))
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (label, value) in codes {
                centered(ui, label, 13.5, t::secondary());
                let look = t::Cells {
                    count: value.len().clamp(4, 8),
                    secret: true,
                    error: false,
                };
                ui.push_id(label, |ui| t::code_field(ui, value, 8, look));
            }
        });
}
