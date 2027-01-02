//! Les panneaux de l'écran large (SV-349) et leurs fenêtres (SV-456) : le
//! moniteur, la timeline, les sources à gauche et l'inspecteur à droite,
//! chacun chez lui dans la principale, ou dans sa propre fenêtre.
//!
//! **Ce qui reste se réorganise sans trou.** Le centre revient au
//! moniteur ; parti ou masqué (SV-467), à la timeline, qui prend alors
//! toute la hauteur et y agrandit ses pistes ;
//! partis tous deux, aux sources, puis à l'inspecteur. Un panneau de côté
//! détaché rend sa largeur au centre. Rien n'est resté : la principale le
//! dit, et rattache tout d'un clic.
//!
//! **Un seul code par panneau** : [`content`] dessine le même panneau dans
//! la principale ou dans sa fenêtre, sur les mêmes [`Parts`]. Une
//! sélection faite dans la timeline détachée est celle que l'inspecteur
//! lit à l'image suivante, où qu'il soit.

mod away;

use egui::{CentralPanel, Frame, Panel, Rect, Ui, UiBuilder, vec2};

use super::inspector::{self, Inspected};
use super::library::{self, Catalog};
use super::monitor::{self, Feed};
use super::screen::{Ask, Parts, cue, listening, view};
use super::tabs::{self, Tabs};
use super::timeline;
use super::{checks, extensions, forge, lettering};
use super::{shapes, shelves, style};
use crate::domain::Desk;
use crate::split::board::{self, Ask as Request};
use crate::split::{Pane, native, relay};

pub(super) use away::Away;

/// La largeur d'un panneau de côté à l'ouverture.
const SIDE: f32 = 280.0;
/// La largeur des sources au moins (SV-506) : leur plus long onglet,
/// « Bibliothèque », y tient entier, et leurs listes gardent la place
/// d'un nom à côté de sa durée.
pub(super) const SOURCES_MIN: f32 = 200.0;
/// La largeur de l'inspecteur au plus (SV-492) : sa ligne la plus large,
/// un curseur avec unité derrière la colonne des libellés, dans sa carte
/// et son panneau ; à 1280 points, le moniteur garde ainsi la place de son
/// transport. Une ligne plus large passe à la ligne, ou se replie.
const INSPECTOR_MAX: f32 = 400.0;
/// La hauteur de la timeline sous le moniteur, à l'ouverture.
const TIMELINE: f32 = 300.0;

/// L'écran large : les panneaux restés autour du centre, puis la fenêtre
/// de chaque panneau parti.
pub(super) fn wide(ui: &mut Ui, desk: &Desk, parts: &mut Parts<'_>, away: &Away) -> Option<Ask> {
    let central = away.central();
    let stays = |pane| away.home(pane) && central != Some(pane);
    let mut asked = None;
    if stays(Pane::Sources) {
        let panel = Panel::left("medias").frame(style::side()).resizable(true);
        let panel = panel.min_size(SOURCES_MIN);
        let picked = panel.default_size(SIDE).show(ui, |ui| {
            away.header(ui, Pane::Sources);
            sources(ui, desk, parts)
        });
        asked = asked.or(picked.inner);
    }
    if stays(Pane::Inspector) {
        let panel = Panel::right("inspecteur")
            .frame(style::side())
            .resizable(true)
            .max_size(INSPECTOR_MAX);
        let changed = panel.default_size(SIDE).show(ui, |ui| {
            away.header(ui, Pane::Inspector);
            inspect(ui, desk, parts)
        });
        asked = asked.or(changed.inner);
    }
    if stays(Pane::Timeline) {
        let panel = Panel::bottom("timeline")
            .resizable(true)
            .default_size(TIMELINE);
        let edit = panel.show(ui, |ui| {
            away.header(ui, Pane::Timeline);
            timeline::show(ui, view(desk, parts))
        });
        asked = edit.inner.or(asked);
    }
    let centered = centre(ui, (desk, parts), away, central);
    asked.or(centered).or(windows(ui, desk, parts, away))
}

/// Le centre : `central`, le premier panneau resté dans l'ordre du centre,
/// ou, tous partis, de quoi les rattacher.
fn centre(
    ui: &mut Ui,
    (desk, parts): (&Desk, &mut Parts<'_>),
    away: &Away,
    central: Option<Pane>,
) -> Option<Ask> {
    let Some(pane) = central else {
        CentralPanel::default().show(ui, empty);
        return None;
    };
    let panel = CentralPanel::default().frame(frame(pane, ui));
    let shown = panel.show(ui, |ui| {
        away.header(ui, pane);
        content(pane, ui, desk, parts)
    });
    shown.inner
}

/// La fenêtre de chaque panneau parti, son panneau dedans.
pub(super) fn windows(ui: &Ui, desk: &Desk, parts: &mut Parts<'_>, away: &Away) -> Option<Ask> {
    let ctx = ui.ctx().clone();
    let mut asked = None;
    for placement in &away.windows {
        let pane = placement.pane;
        let mut shown = native::show(&ctx, placement, &away.screens, |ui| {
            let arrival = relay::arrive(ui.ctx());
            let frame = frame(pane, ui);
            let inner = CentralPanel::default()
                .frame(frame)
                .show(ui, |ui| content(pane, ui, desk, parts))
                .inner;
            relay::leave(ui.ctx(), arrival);
            inner
        });
        // Échap qui annule un geste tenu ne rattache rien.
        shown.home &= !parts.hand.holding();
        native::report(&ctx, pane, &shown);
        asked = asked.or(shown.inner);
    }
    asked
}

/// Le cadre de `pane`, le même dans la principale et dans sa fenêtre.
fn frame(pane: Pane, ui: &Ui) -> Frame {
    match pane {
        Pane::Monitor => monitor::frame(),
        Pane::Timeline => Frame::central_panel(ui.style()),
        _ => style::side(),
    }
}

/// Le panneau `pane`, et ce qu'il demande.
fn content(pane: Pane, ui: &mut Ui, desk: &Desk, parts: &mut Parts<'_>) -> Option<Ask> {
    match pane {
        Pane::Monitor => {
            let feed = Feed {
                scene: parts.inside.scene().unwrap_or(desk.scene()),
                subtitles: desk.subtitles().filter(|_| parts.inside.scene().is_none()),
                tape: &parts.tape,
                chosen: parts.hand.selected(),
                playhead: parts.sight.playhead,
                free: !desk.busy() && !parts.hand.holding(),
                album: parts.album,
                listening: listening(parts),
                draft: parts.sheets.draft(ui.ctx()),
            };
            let asked = monitor::show(ui, desk, parts.screen, &feed);
            inside(parts, asked)
        }
        Pane::Timeline => {
            // Au centre ou dans sa fenêtre, la timeline a l'écran pour
            // elle : sous le moniteur, elle garde la hauteur du panneau.
            let mut view = view(desk, parts);
            view.fill = true;
            timeline::show(ui, view)
        }
        Pane::Sources => sources(ui, desk, parts),
        _ => inspect(ui, desk, parts),
    }
}

/// L'inspecteur de ce que la main a choisi, borné à la largeur maximale
/// de son panneau.
///
/// **Une carte plus large que le panneau ne le déplace plus** (SV-500).
/// Le panneau de droite d'egui, quand son contenu passe sa largeur
/// maximale, garde un rectangle de cette largeur calé sur le bord droit du
/// contenu, donc au-delà de la fenêtre ; le centre s'étend alors jusqu'à
/// son bord gauche et peint sur le début de l'inspecteur, son titre
/// compris. Le contenu annonce donc au panneau sa largeur, pour qu'il s'y
/// élargisse, mais jamais au-delà de [`INSPECTOR_MAX`] : ce qui la
/// passerait est coupé à droite, quelle que soit la carte.
fn inspect(ui: &mut Ui, desk: &Desk, parts: &mut Parts<'_>) -> Option<Ask> {
    let room = ui.available_rect_before_wrap();
    let widest = INSPECTOR_MAX - style::side().total_margin().sum().x;
    inspector::mark(ui.ctx(), room, widest);
    let mut inner = ui.new_child(UiBuilder::new().max_rect(room).layout(*ui.layout()));
    let asked = inspected(&mut inner, desk, parts);
    let width = inner.min_rect().width().min(widest).max(room.width());
    ui.advance_cursor_after_rect(Rect::from_min_size(room.min, vec2(width, room.height())));
    asked
}

/// L'inspecteur de ce que la main a choisi, dans `ui`.
fn inspected(ui: &mut Ui, desk: &Desk, parts: &mut Parts<'_>) -> Option<Ask> {
    let inspected = Inspected {
        scene: parts.inside.scene().unwrap_or(desk.scene()),
        selected: parts.hand.selected(),
        cue: cue(desk, parts.hand),
        free: !desk.busy() && !parts.hand.holding(),
        playhead: parts.sight.playhead,
        subtitles: desk.subtitles(),
        hushed: desk.hushed(),
        transition: parts.hand.transition(),
        followed: desk.followed(),
        said: desk.said(),
        offers: parts.offers,
    };
    let asked = inspector::show(ui, &inspected, parts.sheets);
    inside(parts, asked)
}

/// `asked` porté au bloc ouvert, s'il écrit (SV-551) : le réglage de
/// l'inspecteur ou le cadre tiré sur le moniteur écrivent son contenu, par
/// le même chemin que les gestes de la timeline.
fn inside(parts: &Parts<'_>, asked: Option<Ask>) -> Option<Ask> {
    match asked {
        Some(Ask::Write(edit)) => parts.inside.tagged(Some(edit)).map(Ask::Write),
        asked => asked,
    }
}

/// Les sources : les médias du projet, ou l'onglet ouvert au-dessus.
fn sources(ui: &mut Ui, desk: &Desk, parts: &mut Parts<'_>) -> Option<Ask> {
    let catalog = Catalog {
        desk,
        chosen: parts.chosen,
        album: parts.album,
    };
    let tabs = Tabs {
        library: parts
            .shelves
            .as_deref_mut()
            .map(|shelves| &mut shelves.open),
        forge: parts.forge.as_deref_mut().map(|forge| &mut forge.open),
        text: &mut *parts.lettered,
        shapes: &mut *parts.shaped,
        checks: &mut parts.checks.open,
        lab: parts.extensions.as_deref_mut().map(extensions::Lab::tabs),
    };
    tabs::show(ui, tabs);
    if *parts.lettered {
        return lettering::kept::panel(ui, desk, parts);
    }
    if *parts.shaped {
        shapes::show(ui, parts.offers);
        return None;
    }
    if parts.checks.open {
        let free = !desk.busy() && !parts.hand.holding();
        parts.checks.exported.clone_from(&parts.exporter.preset);
        return checks::show(ui, desk, parts.checks, free);
    }
    if let Some(forge) = parts.forge.as_deref_mut().filter(|forge| forge.open) {
        let titles = lettering::kept::titles(desk, parts.hand);
        return forge::show(ui, forge, (parts.shelves.as_deref_mut(), titles));
    }
    if parts.extensions.is_some() {
        return extensions::left(ui, &catalog, parts);
    }
    match parts.shelves.as_deref_mut() {
        Some(shelves) if shelves.open => shelves::show(ui, shelves),
        _ => library::untitled(ui, &catalog, parts.hand),
    }
}

/// Le centre de la principale quand chaque panneau a sa fenêtre.
fn empty(ui: &mut Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 3.0);
        ui.label(egui::RichText::new("Chaque panneau est dans sa fenêtre").size(style::TITLE));
        ui.add_space(16.0);
        if ui.add(style::primary("Tout rattacher")).clicked() {
            board::ask(ui.ctx(), Request::AttachAll);
        }
    });
}
