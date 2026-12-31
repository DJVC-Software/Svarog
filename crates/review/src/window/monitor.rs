//! Le moniteur, au centre de l'écran large (SV-357) : l'image composée de
//! la timeline à la tête de lecture, que le serveur a rendue, au rapport de
//! son cadre, sur fond noir ; dessous, la barre de transport (SV-410,
//! `transport.rs`). Tant qu'aucune image n'est arrivée, le fond seul.
//!
//! **La texture ne se recharge qu'à une image nouvelle** : le moniteur du
//! modèle compte les images reçues (`domain/monitor.rs`), et la fenêtre
//! garde la texture de la dernière avec son rang. Rechargée à chaque image
//! d'egui, une trame de 960 pixels repartirait vers la carte soixante fois
//! par seconde.
//!
//! **Pendant la lecture** (SV-366), le moniteur montre l'image que le
//! lecteur décode (`deck.rs`), et l'image fixe tant que la première n'est
//! pas arrivée ; la barre le dit (`lecture` au lieu de `composé`), et où
//! en est le rendu qui la précède, ou ce qui l'a empêchée.
//!
//! **La barre lit, arrête et mène la tête de lecture** (`transport.rs`),
//! comme le clavier (`keys.rs`).
//!
//! **Le clip choisi se prend sur l'image** (SV-402, `rig.rs`) : sous la
//! tête de lecture, hors lecture, son cadre transformé se dessine avec
//! ses poignées, et se déplace, se met à l'échelle et tourne à la souris.
//!
//! **Le clic droit enregistre l'image ou copie les chapitres** (SV-448,
//! `menu.rs`).

mod aside;
mod block;
mod captions;
mod handles;
mod lettered;
mod menu;
mod outline;
mod pick;
mod pull;
mod rig;
mod shown;
mod shuttle;
mod sketch;
mod stage;
mod status;
mod titles;
mod transport;
mod veil;

use std::fmt;

use egui::{Color32, ColorImage, Frame, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2};
use svarog_timeline::{Timecode, TrackKind};

use super::{Ask, keys, meter};
use crate::album::Album;
use crate::domain::{Block, Desk, Edit, ItemId, Reading, Shot, Shuttle};
use lettered::Lettering;
#[cfg(test)]
pub(in crate::window) use lettered::{BODY, CORNER};
#[cfg(test)]
pub(in crate::window) use menu::{CHAPTERS, SAVE, SCREEN};
use rig::{Framed, Rig};
use stage::{Stage, fit};
use status::status;
use transport::{Clock, Press};
use veil::Veil;

/// Ce que le moniteur dit montrer : la trame composée de la timeline,
/// calques et fondus compris, et non l'image d'un média seul.
const COMPOSED: &str = "composé";
/// Ce que le moniteur dit montrer pendant une lecture.
const PLAYING: &str = "lecture";

/// L'écart entre l'image et le bord de l'aire du moniteur, en points :
/// en haut, la poignée de rotation d'un clip neutre au-dessus de l'image
/// (SV-402) ; ailleurs, de quoi prendre un coin posé au bord.
const AROUND: (f32, f32) = (34.0, 10.0);

/// La texture de la dernière image reçue, et son rang parmi les images du
/// moniteur.
#[derive(Default)]
pub(super) struct Screen {
    /// Vrai en premier pour une image du lecteur : ses rangs ne sont pas
    /// ceux du moniteur.
    texture: Option<((bool, u64), TextureHandle)>,
    /// Le geste du cadre du clip choisi (SV-402).
    rig: Rig,
    /// Le glissé du centre du masque (SV-447).
    veil: Veil,
    /// Le geste du texte choisi (SV-426).
    lettering: Lettering,
    /// Les titres que la lecture dessine elle-même (SV-470).
    titles: titles::Titles,
}

/// Ce que l'écran donne au moniteur, à côté du bureau.
pub(super) struct Feed<'a> {
    pub(super) tape: &'a Tape<'a>,
    /// Le clip ou le calque choisi.
    pub(super) chosen: Option<&'a ItemId>,
    pub(super) playhead: Timecode,
    /// Vrai si une écriture peut partir : aucun appel en vol, aucun geste
    /// tenu sur la timeline.
    pub(super) free: bool,
    /// Les pics que le vumètre général lit (SV-413), et la tête de lecture
    /// pendant une lecture, `None` à l'arrêt.
    pub(super) album: &'a Album,
    pub(super) listening: Option<Timecode>,
    /// Le texte du calque que l'on tape, que les titres montrent (SV-470).
    pub(super) draft: Option<(&'a ItemId, &'a str)>,
}

/// Ce que la lecture donne au moniteur.
pub(super) struct Tape<'a> {
    /// L'image que le lecteur montre, et son rang.
    pub(super) still: Option<(&'a Shot, u64)>,
    /// Où en est la lecture du modèle.
    pub(super) reading: &'a Reading,
    /// Ce que le dernier lancement du lecteur laisse à dire.
    pub(super) trouble: Option<&'static str>,
    /// Le sens et la vitesse de la lecture qui défile (SV-481).
    pub(super) shuttle: Option<Shuttle>,
    /// La boucle entre l'entrée et la sortie est mise.
    pub(super) looping: bool,
    /// L'instant du morceau en rendu que la lecture attend.
    pub(super) waiting: Option<Timecode>,
}

// À la main : la texture d'egui n'écrit rien d'elle-même ; son rang suffit.
impl fmt::Debug for Screen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rank = self.texture.as_ref().map(|(rank, _)| rank);
        f.debug_struct("Screen")
            .field("rank", &rank)
            .field("rig", &self.rig)
            .field("veil", &self.veil)
            .field("lettering", &self.lettering)
            .field("titles", &self.titles)
            .finish()
    }
}

/// Le cadre du moniteur : le noir d'un écran éteint.
pub(super) fn frame() -> Frame {
    Frame::new().fill(Color32::from_gray(10)).inner_margin(12)
}

#[cfg(test)]
pub(super) use transport::{BACK, END, FORWARD, PLAY, START, STOP};

/// Le moniteur de `desk`, et la lecture et le choix que `feed` donne,
/// dans toute la place qui reste à `ui` ; ce que sa barre ou le cadre du
/// clip choisi demande.
pub(super) fn show(ui: &mut Ui, desk: &Desk, screen: &mut Screen, feed: &Feed<'_>) -> Option<Ask> {
    let area = ui.available_rect_before_wrap();
    let tape = feed.tape;
    let on = matches!(
        tape.reading,
        Reading::Preparing(_) | Reading::Rolling { .. }
    );
    let strip = Rect::from_min_max(
        pos2(area.left(), area.bottom() - transport::HEIGHT),
        area.max,
    );
    let rolling = tape.still.map(|(shot, rank)| (shot, (true, rank)));
    let fixed = desk
        .monitor()
        .shot()
        .map(|(shot, rank)| (shot, (false, rank)));
    let pressed = transport::show(ui, strip, &clock(desk, feed, rolling.is_some()));
    let whole = Rect::from_min_max(area.min, pos2(area.right(), strip.top()));
    let (room, gauge) = whole.split_left_right_at_x(whole.right() - meter::MASTER_WIDTH);
    show_master(ui, desk, gauge.shrink2(vec2(0.0, AROUND.1)), feed);
    let inner = Rect::from_min_max(
        room.min + vec2(AROUND.1, AROUND.0),
        room.max - vec2(AROUND.1, AROUND.1),
    );
    if let Some(seen) = rolling.or(fixed) {
        titles::pictured(ui, desk, screen, (inner, feed, seen));
    }
    let menu = menu::offered(ui, inner);
    if let Some(press) = pressed {
        return asked(desk, feed, press);
    }
    let armed = super::dropper::armed(ui.ctx());
    let edit = if let (Some(clip), Some((shot, _))) = (armed.as_ref(), rolling.or(fixed)) {
        pick::show(ui, desk.scene(), (inner, shot), clip)
    } else if on {
        None
    } else {
        framed(ui, desk, screen, ((room, inner), feed))
            .or_else(|| lettered::found(ui, desk, screen, (inner, feed)))
    };
    edit.map(Ask::Write).or(menu)
}

/// L'horloge de la barre : la tête de lecture, la durée, et ce que la
/// lecture fait ; `rolling` si une image de lecture est montrée.
fn clock<'a>(desk: &Desk, feed: &'a Feed<'_>, rolling: bool) -> Clock<'a> {
    let tape = feed.tape;
    Clock {
        playhead: feed.playhead,
        duration: desk.scene().facts().duration,
        on: matches!(
            tape.reading,
            Reading::Preparing(_) | Reading::Rolling { .. }
        ),
        kind: if rolling { PLAYING } else { COMPOSED },
        status: status(desk, tape),
        shuttle: tape.shuttle,
        looping: tape.looping,
    }
}

/// Le vumètre général dans `gauge` : le mélange des pistes qu'on entend,
/// à la tête de lecture pendant une lecture (SV-413).
fn show_master(ui: &Ui, desk: &Desk, gauge: Rect, feed: &Feed<'_>) {
    let scene = desk.scene();
    let sides = feed.listening.map(|at| {
        let lanes = scene.lanes().iter();
        let heard: Vec<_> = lanes
            .filter_map(|lane| meter::sounding(ui, (scene, feed.album), lane, at))
            .collect();
        meter::mixed(&heard)
    });
    meter::master(ui, gauge, sides);
}

/// Ce qu'un bouton de la barre demande : la lecture, ou la tête de
/// lecture menée où sa touche la mènerait.
fn asked(desk: &Desk, feed: &Feed<'_>, press: Press) -> Option<Ask> {
    match press {
        Press::Toggle => Some(Ask::Play),
        Press::Loop => Some(Ask::Loop),
        Press::Leap(leap) => keys::jump(desk.scene(), feed.playhead, leap).map(Ask::Seek),
    }
}

/// L'image `shot`, de rang `key`, au rapport de son cadre dans `room`.
fn picture(ui: &Ui, screen: &mut Screen, room: Rect, (shot, key): (&Shot, (bool, u64))) {
    let Some(texture) = screen.texture_of(ui, shot, key) else {
        return;
    };
    ui.painter().image(
        texture.id(),
        fit(room, shot),
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// Le cadre du clip choisi, s'il est d'une piste vidéo et sous la tête de
/// lecture, posé dans `inner` et pris dans `room` ; l'écriture que son
/// geste demande.
fn framed(
    ui: &Ui,
    desk: &Desk,
    screen: &mut Screen,
    ((room, inner), feed): ((Rect, Rect), &Feed<'_>),
) -> Option<Edit> {
    let scene = desk.scene();
    let (locked, block) = scene
        .lanes()
        .iter()
        .filter(|lane| lane.kind == TrackKind::Video)
        .find_map(|lane| Some((lane.locked, chosen(lane.clips.items(), feed)?)))?;
    let stage = Stage::fitted(inner, scene.facts().resolution);
    let framed = Framed {
        scene,
        block,
        open: feed.free && !locked,
        busy: desk.busy(),
        offset: feed.playhead.checked_sub(block.span.start()).ok()?,
    };
    let moved = screen.rig.show(ui, (room, &stage), &framed);
    moved.or_else(|| screen.veil.show(ui, &stage, &framed))
}

/// Le clip choisi parmi `blocks`, s'il est sous la tête de lecture.
pub(super) fn chosen<'a>(blocks: &'a [Block], feed: &Feed<'_>) -> Option<&'a Block> {
    let clip = feed.chosen?;
    blocks
        .iter()
        .find(|block| block.id == *clip)
        .filter(|block| block.span.contains(feed.playhead))
}

impl Screen {
    /// La texture de `shot`, chargée si son rang n'est pas celui de la
    /// texture gardée.
    fn texture_of(&mut self, ui: &Ui, shot: &Shot, rank: (bool, u64)) -> Option<&TextureHandle> {
        let stale = self.texture.as_ref().is_none_or(|(kept, _)| *kept != rank);
        if stale {
            let size = [shot.width as usize, shot.height as usize];
            let image = ColorImage::from_rgba_unmultiplied(size, &shot.rgba);
            let texture = ui
                .ctx()
                .load_texture("moniteur", image, TextureOptions::LINEAR);
            self.texture = Some((rank, texture));
        }
        self.texture.as_ref().map(|(_, texture)| texture)
    }
}
