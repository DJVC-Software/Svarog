//! Ce qu'une rangée montre : les clips, les calques et les fondus que la
//! scène porte, et l'aperçu d'un geste à la place de ce qu'il touche
//! (SV-242).
//!
//! **L'aperçu remplace, il n'ajoute pas.** Un clip qu'un geste déplace ou
//! rogne se dessine là où l'opération le mettrait, sur sa piste d'arrivée,
//! et nulle part ailleurs : montré à sa place et à celle de l'aperçu, il
//! serait le fantôme que la relecture doit chasser. Un clip dont le
//! rognage ne laisserait rien ne se dessine pas. Ses membres de lien
//! bougent avec lui, chacun sur sa piste : l'aperçu les porte. Un fondu
//! proposé se dessine sur sa coupe à la place de celui qu'elle porte, que
//! `set_transition` remplace, et à côté des autres fondus de sa piste.
//! Rien d'autre ne bouge : ce que le serveur fera de plus, les fondus
//! qu'un déplacement retire ou un voisin qui bloque, ne paraît qu'à la
//! relecture (`domain/edit.rs`).
//!
//! **Un média porté de la liste se dessine là où son dépôt le poserait**
//! (SV-350), sous le nom de son média, par-dessus ce que la piste porte :
//! le clip que l'insertion couperait et ce qu'elle reculerait ne bougent
//! qu'à la relecture. Il ne prend pas le pointeur : rien de lui n'existe
//! encore au serveur.
//!
//! **Un clip ou un calque se prend à la souris** (`grip.rs`, SV-351). Son
//! nœud sent le clic et le glissé, et la rangée rend ce que le pointeur
//! lui a fait pendant l'image ([`Touch`]) sans rien en décider. Un fondu
//! ne prend rien. Ce qu'un clic a choisi porte un liseré, et son nœud le
//! dit (`selected`).
//!
//! **Les fondus du son d'un clip se dessinent sur son pavé** (SV-391), en
//! rampe aux coins, comme les logiciels de montage le font : on lit qu'une
//! musique entre ou sort en douceur sans ouvrir l'inspecteur.

use egui::WidgetType;
use egui::{Color32, Id, Rangef, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2};
use svarog_timeline::{TimeRange, Timecode};

use super::cuts;
use super::grip::{self, Touch};
use super::keyframes;
use super::lanes::Look;
use super::strip as film;
use super::tile;
use super::timeline::{Canvas, labeled, unlabeled};
use crate::domain::{Block, ItemId, Lane, Preview, Scene, TrackId};

/// Le retrait d'un pavé en haut et en bas de sa rangée.
pub(super) const INSET: f32 = 3.0;

/// Le bord d'une réplique des sous-titres (`captions.rs`).
pub(super) const EDGE: Stroke = Stroke {
    width: 1.0,
    color: Color32::from_black_alpha(110),
};

/// La bande où se posent les pavés d'une rangée, leur teinte et leur bord.
#[derive(Clone, Copy)]
struct Paving {
    band: Rangef,
    fill: Color32,
    edge: Stroke,
}

/// Une rangée à dessiner : où, ce que la bande montre, et sa piste.
pub(super) struct Strip<'a> {
    pub(super) canvas: &'a Canvas,
    pub(super) look: &'a Look<'a>,
    pub(super) lane: &'a Lane,
    /// La bande verticale de la rangée.
    pub(super) band: Rangef,
}

/// Ce que la rangée `strip` montre, et ce que le pointeur a fait à ses
/// clips ; rien sur une vue de largeur nulle.
pub(super) fn show(ui: &Ui, strip: &Strip<'_>) -> Touch {
    let Some(visible) = strip.canvas.visible else {
        return Touch::default();
    };
    let band = Rangef::new(strip.band.min + INSET, strip.band.max - INSET);
    let fill = tile::fill(strip.lane.kind);
    let paving = Paving {
        band,
        fill,
        edge: tile::rim(fill),
    };
    let preview = strip.look.preview;
    let track = &strip.lane.track_id;
    let mut touch = Touch::default();
    let lane = strip.lane;
    let kept = lane
        .clips
        .within(visible)
        .chain(lane.layers.within(visible));
    for block in kept.filter(|block| !moves(preview, &block.id)) {
        touch.merge(show_block(ui, strip, block, paving));
    }
    for block in placed_on(strip.look.scene, preview, track) {
        if block.span.overlaps(&visible) {
            touch.merge(show_block(ui, strip, &block, paving));
        }
    }
    if let Some((span, label)) = laid_on(preview, track)
        && span.overlaps(&visible)
    {
        let rect = pave(ui, strip.canvas, span, paving);
        let painter = ui.painter_at(rect.intersect(strip.canvas.area));
        tile::finish(&painter, (rect, strip.canvas.area), label, paving.edge);
        labeled(ui, ui.id().with("depot"), rect, label);
    }
    show_fades(ui, strip, visible, band);
    touch.merge(cuts::show(ui, strip, visible, band));
    touch
}

/// Les fondus de la rangée `strip` que `visible` montre, dans la bande
/// `band`, et celui que l'aperçu pose à la place de celui de sa coupe.
fn show_fades(ui: &Ui, strip: &Strip<'_>, visible: TimeRange, band: Rangef) {
    let (preview, track) = (strip.look.preview, &strip.lane.track_id);
    let fades = strip.lane.fades.within(visible);
    let kept = fades.filter(|fade| !replaced(preview, track, fade.at));
    let chosen = |at: Timecode| strip.look.cut == Some((track, at));
    let footprints = kept.map(|fade| (fade.footprint, chosen(fade.at)));
    let proposed = fade_on(preview, track).map(|footprint| (footprint, false));
    for (nth, (fade, chosen)) in footprints.chain(proposed).enumerate() {
        show_fade(
            ui,
            strip.canvas,
            (strip.canvas.over(fade, band), chosen),
            ui.id().with(("fade", nth)),
        );
    }
}

/// Un clip ou un calque : son pavé, son nœud qui sent le clic et le
/// glissé, et ce que le pointeur lui a fait.
fn show_block(ui: &Ui, strip: &Strip<'_>, block: &Block, paving: Paving) -> Touch {
    let chosen = strip.look.selected.contains(&block.id);
    let edge = if chosen { tile::CHOSEN } else { paving.edge };
    let rect = pave(ui, strip.canvas, block.span, paving);
    film::show(ui, strip, block, rect);
    show_ramps(ui, strip.canvas, block, rect);
    let painter = ui.painter_at(rect.intersect(strip.canvas.area));
    keyframes::show(&painter, strip.canvas, block, rect);
    let footprints = strip
        .lane
        .fades
        .within(block.span)
        .map(|fade| fade.footprint);
    let named = strip
        .canvas
        .x(tile::named_from(footprints, block.span.start()));
    let shown = strip.canvas.area;
    let shown = shown.with_min_x(shown.left().max(named));
    tile::finish(&painter, (rect, shown), &block.label, edge);
    let id = ui.id().with(("block", &block.id));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::selected(WidgetType::Label, true, chosen, &block.label));
    grip::hint(&response, strip.look.scene, strip.lane, block);
    let nested = crate::domain::nested(strip.look.scene, block);
    Touch::of(&response, strip.lane, block, nested)
}

/// Le fond d'un pavé sur `span`, posé selon `paving` : rend son rectangle.
/// Son nom et son bord se posent après ce qu'il montre de son média
/// (`tile.rs`).
fn pave(ui: &Ui, canvas: &Canvas, span: TimeRange, paving: Paving) -> Rect {
    let rect = canvas.over(span, paving.band);
    tile::body(
        &ui.painter_at(rect.intersect(canvas.area)),
        rect,
        paving.fill,
    );
    rect
}

/// Les fondus du son d'un clip (SV-391), aux coins de son pavé `rect` :
/// une rampe qui monte du coin bas gauche, une qui descend au coin bas
/// droit, la part qu'elles taisent voilée.
fn show_ramps(ui: &Ui, canvas: &Canvas, block: &Block, rect: Rect) {
    let Some(sound) = block.sound else {
        return;
    };
    let width = |fade: Timecode| {
        TimeRange::new(block.span.start(), fade)
            .map_or(0.0, |span| canvas.over(span, rect.y_range()).width())
    };
    let painter = ui.painter_at(rect.intersect(canvas.area));
    let line = Stroke::new(1.5, Color32::from_white_alpha(200));
    let veil = Color32::from_black_alpha(90);
    let (rise, fall) = (width(sound.fade_in), width(sound.fade_out));
    if rise > 0.0 {
        let top = pos2(rect.left() + rise, rect.top());
        let corner = [rect.left_top(), rect.left_bottom(), top];
        painter.add(egui::Shape::convex_polygon(
            corner.to_vec(),
            veil,
            Stroke::NONE,
        ));
        painter.line_segment([rect.left_bottom(), top], line);
    }
    if fall > 0.0 {
        let top = pos2(rect.right() - fall, rect.top());
        let corner = [top, rect.right_bottom(), rect.right_top()];
        painter.add(egui::Shape::convex_polygon(
            corner.to_vec(),
            veil,
            Stroke::NONE,
        ));
        painter.line_segment([top, rect.right_bottom()], line);
    }
}

/// Un fondu, sur l'emprise de son mélange : un voile barré, sans texte ;
/// cerné de l'accent s'il est choisi (SV-444).
fn show_fade(ui: &Ui, canvas: &Canvas, (rect, chosen): (Rect, bool), id: Id) {
    let painter = ui.painter_at(canvas.area);
    let line = Stroke::new(1.0, Color32::from_white_alpha(170));
    let rim = if chosen { tile::CHOSEN } else { line };
    painter.rect(
        rect,
        0.0,
        Color32::from_white_alpha(40),
        rim,
        StrokeKind::Inside,
    );
    painter.line_segment([rect.left_top(), rect.right_bottom()], line);
    painter.line_segment([rect.left_bottom(), rect.right_top()], line);
    unlabeled(ui, id, rect, WidgetType::Other);
}

/// Vrai si l'aperçu montre `clip` ailleurs que là où la scène le place, ou
/// ne le montre plus.
fn moves(preview: Option<&Preview>, clip: &ItemId) -> bool {
    match preview {
        Some(Preview::Clips { placed, emptied }) => {
            placed.iter().any(|shown| shown.clip == *clip) || emptied.contains(clip)
        }
        Some(Preview::Fade { .. } | Preview::Medium { .. }) | None => false,
    }
}

/// Les clips, ou le calque, que l'aperçu pose sur la piste `track`, nommés
/// comme la scène les nomme.
///
/// Le nom se cherche dans toute la scène, le clip pouvant venir d'une autre
/// piste ; seulement pendant un geste, et pour les deux ou trois éléments
/// qu'il touche.
fn placed_on<'a>(
    scene: &'a Scene,
    preview: Option<&'a Preview>,
    track: &'a TrackId,
) -> impl Iterator<Item = Block> + 'a {
    let clips = match preview {
        Some(Preview::Clips { placed, .. }) => placed.as_slice(),
        Some(Preview::Fade { .. } | Preview::Medium { .. }) | None => &[],
    };
    clips
        .iter()
        .filter(move |placed| placed.track == *track)
        .filter_map(move |placed| {
            let lanes = scene.lanes().iter();
            let block = lanes
                .flat_map(|lane| lane.clips.items().iter().chain(lane.layers.items()))
                .find(|block| block.id == placed.clip)?;
            Some(Block {
                span: placed.span,
                ..block.clone()
            })
        })
}

/// L'emprise du fondu que l'aperçu pose sur la piste `track`.
fn fade_on(preview: Option<&Preview>, track: &TrackId) -> Option<TimeRange> {
    match preview {
        Some(Preview::Fade {
            track: on,
            footprint,
            ..
        }) if on == track => Some(*footprint),
        Some(Preview::Clips { .. } | Preview::Fade { .. } | Preview::Medium { .. }) | None => None,
    }
}

/// Le clip que l'aperçu d'un dépôt pose sur la piste `track` : son
/// intervalle, et le nom de son média.
fn laid_on<'a>(preview: Option<&'a Preview>, track: &TrackId) -> Option<(TimeRange, &'a str)> {
    match preview {
        Some(Preview::Medium {
            track: on,
            span,
            label,
        }) if on == track => Some((*span, label.as_str())),
        Some(Preview::Clips { .. } | Preview::Fade { .. } | Preview::Medium { .. }) | None => None,
    }
}

/// Vrai si l'aperçu pose un fondu sur la coupe `cut` de la piste `track`,
/// à la place de celui que la scène y porte.
fn replaced(preview: Option<&Preview>, track: &TrackId, cut: Timecode) -> bool {
    matches!(preview, Some(Preview::Fade { track: on, at, .. }) if on == track && *at == cut)
}
