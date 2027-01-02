//! L'inspecteur, à droite de l'écran (SV-349) : ce que la scène sait de ce
//! qu'un clic a choisi sur la timeline, un clip ou un calque (SV-351), ou
//! ce que les sous-titres lus disent d'une réplique (SV-354). Rien choisi,
//! il dit comment choisir (SV-466), comme la timeline vide dit comment
//! la remplir (`timeline/hint.rs`).
//!
//! Tout vient de la dernière lecture : aucun appel ne part pour le
//! montrer. Une scène relue qui ne porte plus ce qui était choisi le tait,
//! des sous-titres d'une autre langue aussi ; ceux de sa langue, relus
//! changés ailleurs qu'en elle, font oublier la réplique choisie
//! (`grip/chosen.rs`). Un clip se montre et sa vitesse se change
//! (`clip.rs`, SV-364) ; un calque se montre et se change (`sheet.rs`),
//! une réplique aussi (`cue.rs`).
//!
//! **Les champs ne se tiennent que tant que ce qu'ils nomment est
//! montré** ([`Sheets`]) : gardés, ils montreraient au prochain choix une
//! scène ancienne, tant qu'un appel en vol empêche de les relire.

mod added;
mod caption;
mod clip;
mod color;
mod column;
mod control;
mod cue;
mod dial;
mod dropdown;
mod effects;
mod fold;
mod fusion;
mod gauge;
mod head;
mod hush;
mod keyer;
mod keying;
mod leveling;
mod lift;
mod made;
mod motion;
mod picture;
mod reach;
mod shape;
mod sheet;
mod steady;
mod subject;
pub(super) mod text;
mod timing;
mod transform;
mod veil;

use std::mem;

use egui::Ui;
use svarog_timeline::{TimeRange, Timecode};

use super::{Ask, style};
use crate::domain::{Block, Followed, Hushed, ItemId, Lane, Row, Said, Scene, Subtitles, TrackId};
use crate::extension::Offers;

#[cfg(test)]
pub(super) use subject::{FILE, FOLLOW};
#[cfg(all(test, unix))]
pub(super) use subject::{KEYS, OUTSIDE};

use clip::{Clip, ClipSheet};
use cue::{CueSheet, Picked};
pub(super) use dial::{clamped, rounded};
pub(super) use reach::mark;
use sheet::{Layer, Sheet};

/// Le titre du panneau.
const TITLE: &str = "Inspecteur";
/// Ce que l'inspecteur dit sans rien de choisi.
pub(super) const IDLE: &str = "Rien de choisi";
/// Comment choisir, sous [`IDLE`].
const IDLE_HOW: &str = "Clique un clip, un titre, une transition ou une réplique de la timeline \
                        pour le régler ici.";

/// Les champs de l'inspecteur, gardés d'une image à l'autre : ceux du
/// calque, de la réplique ou du clip montré, les autres vides.
#[derive(Debug, Default)]
pub(super) struct Sheets {
    layer: Sheet,
    cue: CueSheet,
    clip: ClipSheet,
    /// Le suivi du sujet (SV-502), gardé quoi qu'on choisisse : son
    /// sélecteur peut rendre un fichier après que le clip a été quitté.
    tracker: subject::Tracker,
    /// Le sélecteur d'un paramètre fichier de la recette (SV-513), gardé
    /// de même.
    made: made::MadeSheet,
}

impl Sheets {
    /// Le texte du calque que l'on tape, et ce calque (SV-470).
    pub(super) fn draft(&self, ctx: &egui::Context) -> Option<(&ItemId, &str)> {
        self.layer.draft(ctx)
    }
}

/// Ce que l'inspecteur lit de l'écran.
pub(super) struct Inspected<'a> {
    pub(super) scene: &'a Scene,
    /// Ce qu'un clic a choisi.
    pub(super) selected: Option<&'a ItemId>,
    /// La réplique qu'un clic a choisie, son rang dans les sous-titres lus
    /// qui la portent.
    pub(super) cue: Option<(&'a Subtitles, usize)>,
    /// Vrai si une écriture peut partir : aucun appel en vol, aucun geste
    /// tenu.
    pub(super) free: bool,
    /// La tête de lecture, où la carte Transformation se lit (SV-422).
    pub(super) playhead: Timecode,
    /// Les derniers sous-titres lus, où « Couper les silences » trouve les
    /// mots parasites (SV-429).
    pub(super) subtitles: Option<&'a Subtitles>,
    /// Les silences du dernier clip demandé (SV-429).
    pub(super) hushed: Option<&'a Hushed>,
    /// La transition qu'un clic a choisie : sa piste et sa coupe (SV-444).
    pub(super) transition: Option<(&'a TrackId, Timecode)>,
    /// Ce que le dernier suivi a posé (SV-502).
    pub(super) followed: Option<&'a Followed>,
    /// Ce que le dernier appel laisse à dire.
    pub(super) said: Option<&'a Said>,
    /// Les effets que les extensions actives offrent (SV-510).
    pub(super) offers: &'a Offers,
}

/// L'inspecteur de ce que `inspected` a choisi, ses champs tenus par
/// `sheets` ; et l'écriture qu'un calque, une réplique ou un clip changés
/// demandent.
pub(super) fn show(ui: &mut Ui, inspected: &Inspected<'_>, sheets: &mut Sheets) -> Option<Ask> {
    style::heading(ui, TITLE);
    let mut kept = mem::take(sheets);
    sheets.tracker = mem::take(&mut kept.tracker);
    sheets.made = mem::take(&mut kept.made);
    if let Some(picked) = picked(inspected) {
        sheets.cue = kept.cue;
        return cue::show(ui, &picked, &mut sheets.cue);
    }
    let (scene, free) = (inspected.scene, inspected.free);
    if let Some(shaped) = shaped(inspected) {
        return shape::show(ui, &shaped).map(Ask::Write);
    }
    let chosen =
        |row: fn(&Lane) -> &Row<Block>| inspected.selected.and_then(|id| find(scene, id, row));
    if let Some((lane, block)) = chosen(|lane| &lane.layers) {
        sheets.layer = kept.layer;
        let layer = Layer {
            scene,
            lane,
            block,
            free,
        };
        return sheet::show(ui, &layer, &mut sheets.layer);
    }
    let Some((lane, block)) = chosen(|lane| &lane.clips) else {
        idle(ui);
        return None;
    };
    sheets.clip = kept.clip;
    let clip = clip_of(inspected, lane, block);
    clip::show(ui, &clip, sheets)
}

/// Le clip `block` de la piste `lane`, tel que l'inspecteur le montre.
fn clip_of<'a>(inspected: &Inspected<'a>, lane: &'a Lane, block: &'a Block) -> Clip<'a> {
    Clip {
        scene: inspected.scene,
        lane,
        block,
        free: inspected.free,
        playhead: inspected.playhead,
        subtitles: inspected.subtitles,
        hushed: inspected.hushed,
        followed: inspected.followed,
        said: inspected.said,
        offers: inspected.offers,
    }
}

/// L'inspecteur sans rien de choisi : ce qu'il montrerait, et comment.
fn idle(ui: &mut Ui) {
    ui.add_space(8.0);
    ui.label(egui::RichText::new(IDLE).strong());
    ui.add_space(4.0);
    ui.label(egui::RichText::new(IDLE_HOW).color(style::MUTED));
}

/// La transition choisie, si la scène la porte encore.
fn shaped<'a>(inspected: &Inspected<'a>) -> Option<shape::Shaped<'a>> {
    let (track, at) = inspected.transition?;
    let scene = inspected.scene;
    let lane = scene.lanes().iter().find(|lane| lane.track_id == *track)?;
    Some(shape::Shaped {
        scene,
        lane,
        fade: lane.fade(at)?,
        free: inspected.free,
        offers: inspected.offers,
    })
}

/// La réplique choisie, si les sous-titres lus la portent.
fn picked<'a>(inspected: &Inspected<'a>) -> Option<Picked<'a>> {
    let (subtitles, index) = inspected.cue?;
    Some(Picked {
        subtitles,
        index,
        cue: subtitles.cues().get(index)?,
        free: inspected.free,
    })
}

/// La piste et le pavé de `id`, cherché dans la rangée que `row` prend de
/// chaque piste.
fn find<'s>(
    scene: &'s Scene,
    id: &ItemId,
    row: fn(&Lane) -> &Row<Block>,
) -> Option<(&'s Lane, &'s Block)> {
    scene.lanes().iter().find_map(|lane| {
        let block = row(lane).items().iter().find(|block| &block.id == id)?;
        Some((lane, block))
    })
}

/// Le nom de la piste, et si elle est muette ou verrouillée.
pub(super) fn track(lane: &Lane) -> String {
    let flags = [(lane.muted, "muette"), (lane.locked, "verrouillée")];
    let mut shown = lane.name.clone();
    for (_, flag) in flags.iter().filter(|(on, _)| *on) {
        shown.push_str(" · ");
        shown.push_str(flag);
    }
    shown
}

/// Un intervalle de la source, de son début à sa fin.
pub(super) fn range(range: TimeRange) -> String {
    format!("{} – {}", range.start(), range.end())
}

#[cfg(all(test, unix))]
impl super::Window {
    /// Le sélecteur du fichier de suivi remplacé par `program`, qu'une
    /// épreuve fait répondre à la place de zenity.
    pub(super) fn track_with(&mut self, program: std::path::PathBuf) {
        self.sheets.tracker.picking_with(program);
    }
}
