//! La carte « Effets » de l'inspecteur d'un clip vidéo (SV-446) : flou,
//! netteté, vignette, grain, noir et blanc et la force de la LUT, réglés
//! comme toute section glissée (`dial.rs`), puis la LUT elle-même.
//!
//! **Chaque effet s'anime comme l'opacité** (SV-422) : il se lit à la
//! tête de lecture, le régler écrit l'image clé de l'instant s'il est
//! animé, et la colonne ◀ ◆ ▶ pose ou retire l'image clé, ou mène la tête
//! à la voisine (`transform.rs`). Un effet se retire d'un double-clic,
//! qui le rend à zéro ; « Réinitialiser » les retire tous, LUT comprise.
//!
//! **La LUT se nomme par son chemin**, tapé ou collé puis validé
//! d'Entrée : le serveur lit et juge le fichier, et un refus s'affiche
//! comme tout refus. « Retirer » l'ôte, en un pas.

use egui::Ui;
use svarog_timeline::{Amount, Error, Level, Lut, Timecode, VideoEffects};

use self::lut::{lut_row, remember, typed_path};
use super::super::Ask;
use super::clip::{Clip, inside};
use super::dial::{Asked, Held, Member, Panel, member, section};
use super::keying::{Gesture, Mark};
use super::transform::{mark, neighbour};
use crate::domain::{Edit, ItemId, Scene};

/// Les six forces, dans l'ordre où la carte les montre ; la dernière est
/// celle de la LUT.
const MEMBERS: [Member; 6] = [
    member("Flou", "%", 0.5),
    member("Netteté", "%", 0.5),
    member("Vignette", "%", 0.5),
    member("Grain", "%", 0.5),
    member("Noir et blanc", "%", 0.5),
    member("Force de la LUT", "%", 0.5),
];

/// Le rang de la force de la LUT.
const LUT: usize = 5;

/// Les forces à un instant, et ce qu'on fait de la LUT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Strengths {
    levels: [i32; 6],
    lut: Slot,
}

/// La LUT d'une valeur de la carte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// Aucune, ou retirée.
    Absent,
    /// Celle du clip, gardée.
    Kept,
    /// Celle dont le chemin vient d'être validé.
    Typed,
}

/// La carte, et comment elle lit et écrit des forces.
const PANEL: Panel<Strengths> = Panel {
    title: "Effets",
    members: &MEMBERS,
    neutral: Strengths {
        levels: [0, 0, 0, 0, 0, 100],
        lut: Slot::Absent,
    },
    read,
    write,
    more: Some(lut_row),
};

mod lut;

/// Le clip dont la carte montre les effets.
struct Looked<'a> {
    clip: &'a ItemId,
    effects: &'a VideoEffects,
    /// La tête de lecture depuis le début du clip, ramenée dans sa durée.
    offset: Timecode,
    /// Le début du clip sur la piste, d'où une flèche mène la tête.
    start: Timecode,
    open: bool,
}

/// La carte du clip vidéo `clip`, réglable si `open` ; ce qu'un geste y
/// demande.
pub(super) fn card(ui: &mut Ui, clip: &Clip<'_>, open: bool) -> Option<Ask> {
    let block = clip.block;
    let looked = Looked {
        clip: &block.id,
        effects: block.video_effects.as_ref()?,
        offset: inside(clip.playhead, block.span),
        start: block.span.start(),
        open,
    };
    show(ui, clip.scene, &looked)
}

/// La carte de `looked` ; l'écriture ou le déplacement qu'un geste fini
/// demande.
fn show(ui: &mut Ui, scene: &Scene, looked: &Looked<'_>) -> Option<Ask> {
    let (effects, offset) = (looked.effects, looked.offset);
    let marks: Vec<Mark> = (0..MEMBERS.len())
        .map(|rank| mark(&instants(effects, rank), offset))
        .collect();
    remember(
        ui,
        looked.clip,
        effects.lut.as_ref().map(|lut| lut.path.as_str()),
    );
    let held = Held {
        clip: looked.clip,
        value: sampled(effects, offset),
        open: looked.open,
        marks: &marks,
    };
    let wanted = match section(ui, &PANEL, &held)? {
        Asked::Value(strengths) => {
            let typed = (strengths.lut == Slot::Typed)
                .then(|| typed_path(ui, looked.clip))
                .flatten();
            adjusted(effects, offset, strengths, typed)
        }
        Asked::Key(rank, Gesture::Toggle) => toggled(effects, rank, offset).ok()?,
        Asked::Key(rank, gesture) => {
            let to = neighbour(&instants(effects, rank), offset, gesture)?;
            return looked.start.checked_add(to).ok().map(Ask::Seek);
        }
    };
    Edit::picture(scene, looked.clip, wanted).map(Ask::Write)
}

/// Les forces de `effects` à `offset`.
fn sampled(effects: &VideoEffects, offset: Timecode) -> Strengths {
    let mut levels = [0; 6];
    for (slot, amount) in levels.iter_mut().zip(effects.amounts()) {
        *slot = amount.at(offset).map_or(0, Level::value);
    }
    let lut = effects.lut.as_ref();
    levels[LUT] = lut.map_or(100, |lut| lut.strength.at(offset).map_or(100, Level::value));
    let lut = if lut.is_some() {
        Slot::Kept
    } else {
        Slot::Absent
    };
    Strengths { levels, lut }
}

/// La force de rang `rank` de `effects`, celle de la LUT comprise.
fn amount(effects: &VideoEffects, rank: usize) -> Option<&Amount> {
    if rank == LUT {
        return effects.lut.as_ref().map(|lut| &lut.strength);
    }
    effects.amounts().get(rank).copied()
}

/// Les instants des images clés de la force de rang `rank`.
fn instants(effects: &VideoEffects, rank: usize) -> Vec<Timecode> {
    amount(effects, rank).map_or_else(Vec::new, |amount| {
        amount.keys().iter().map(|key| key.at).collect()
    })
}

/// `effects` dont chaque force que `wanted` change est écrite à `offset`,
/// image clé de l'instant pour une force animée ; la LUT gardée, retirée
/// ou remplacée par `typed`. Les forces neutres sans LUT, celles de
/// « Réinitialiser », rendent l'image telle quelle, animations comprises.
fn adjusted(
    effects: &VideoEffects,
    offset: Timecode,
    wanted: Strengths,
    typed: Option<String>,
) -> VideoEffects {
    if wanted == PANEL.neutral {
        return VideoEffects::NEUTRAL;
    }
    let now = sampled(effects, offset);
    let mut changed = effects.clone();
    changed.lut = match (wanted.lut, typed) {
        (Slot::Absent, _) => None,
        (Slot::Typed, Some(path)) => Some(Lut::full(path)),
        (Slot::Kept | Slot::Typed, _) => effects.lut.clone(),
    };
    for rank in 0..MEMBERS.len() {
        if wanted.levels[rank] == now.levels[rank] {
            continue;
        }
        let level = Level::new(wanted.levels[rank]).ok();
        if let (Some(level), Some(slot)) = (level, slot_mut(&mut changed, rank)) {
            *slot = slot.set_at(offset, level);
        }
    }
    changed
}

/// La force de rang `rank` de `effects`, à écrire ; aucune pour la LUT
/// absente.
fn slot_mut(effects: &mut VideoEffects, rank: usize) -> Option<&mut Amount> {
    match rank {
        0 => Some(&mut effects.blur),
        1 => Some(&mut effects.sharpen),
        2 => Some(&mut effects.vignette),
        3 => Some(&mut effects.grain),
        4 => Some(&mut effects.monochrome),
        _ => effects.lut.as_mut().map(|lut| &mut lut.strength),
    }
}

/// `effects`, l'image clé de la force de rang `rank` posée ou retirée à
/// `offset`.
fn toggled(effects: &VideoEffects, rank: usize, offset: Timecode) -> Result<VideoEffects, Error> {
    let mut changed = effects.clone();
    if let Some(slot) = slot_mut(&mut changed, rank) {
        *slot = slot.toggled_at(offset)?;
    }
    Ok(changed)
}

/// La force de rang `rank` de `strengths`.
fn read(strengths: Strengths, rank: usize) -> i32 {
    strengths.levels.get(rank).copied().unwrap_or_default()
}

/// `strengths` dont la force de rang `rank` vaut `value`, bornée.
fn write(strengths: Strengths, rank: usize, value: i32) -> Strengths {
    let mut changed = strengths;
    if let Some(slot) = changed.levels.get_mut(rank) {
        *slot = value.clamp(0, 100);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_force_beyond_its_bounds_stops_at_the_bound() {
        assert_eq!(write(PANEL.neutral, 0, 140).levels[0], 100);
        assert_eq!(write(PANEL.neutral, 3, -3).levels[3], 0);
    }

    #[test]
    fn each_force_is_toggled_where_its_keys_are_read() -> TestResult {
        let at = Timecode::new(1, 1)?;
        let looked = VideoEffects {
            lut: Some(Lut::full("a.cube".to_owned())),
            ..VideoEffects::NEUTRAL
        };
        for rank in 0..MEMBERS.len() {
            let keyed = toggled(&looked, rank, at)?;
            assert_eq!(instants(&keyed, rank), [at], "{rank}");
        }
        Ok(())
    }

    #[test]
    fn a_dial_writes_its_force_and_keeps_the_lut() {
        let looked = VideoEffects {
            lut: Some(Lut::full("a.cube".to_owned())),
            ..VideoEffects::NEUTRAL
        };
        let mut wanted = sampled(&looked, Timecode::ZERO);
        wanted.levels[0] = 30;
        let changed = adjusted(&looked, Timecode::ZERO, wanted, None);
        assert_eq!(changed.blur.fixed().map(Level::value), Some(30));
        assert_eq!(changed.lut, looked.lut);
    }

    #[test]
    fn a_typed_path_replaces_the_lut_and_reset_removes_it() {
        let at = Timecode::ZERO;
        let wanted = Strengths {
            lut: Slot::Typed,
            ..PANEL.neutral
        };
        let typed = adjusted(&VideoEffects::NEUTRAL, at, wanted, Some("/b.cube".into()));
        assert_eq!(
            typed.lut.as_ref().map(|lut| lut.path.as_str()),
            Some("/b.cube")
        );
        assert_eq!(
            adjusted(&typed, at, PANEL.neutral, None),
            VideoEffects::NEUTRAL
        );
    }
}
