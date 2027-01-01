//! La section « Transformation » de l'inspecteur d'un clip vidéo
//! (SV-396) : position, échelle, rotation, opacité et recadrage, réglés
//! comme toute section glissée (`dial.rs`), puis le mode de fusion
//! (SV-521, `fusion.rs`).
//!
//! **Les réglages se lisent à la tête de lecture** (SV-422) : un membre
//! animé montre sa valeur à cet instant, et le régler écrit l'image clé de
//! l'instant ; un membre fixe prend sa nouvelle valeur, comme avant. La
//! colonne ◀ ◆ ▶ (`keying.rs`) pose ou retire l'image clé de l'instant, et
//! mène la tête à l'image clé voisine. Hors du clip, la carte se lit et
//! s'écrit à sa borne la plus proche.

use svarog_timeline::{Animated, Error, Pose, Timecode, Transform};

use super::super::Ask;
use super::clip::Clip;
use super::dial::{Asked, Held, Member, Panel, body, clamped, member, typed};
use super::fold::fold;
use super::fusion;
use super::keying::{Gesture, Mark};
use super::subject::{self, Tracker};
use crate::domain::{Edit, ItemId, Scene};

/// Les neuf membres, dans l'ordre où l'inspecteur les montre et où
/// [`read`] et [`write`] les rangent.
const MEMBERS: [Member; 9] = [
    member("Position X", "px", 2.0),
    member("Position Y", "px", 2.0),
    member("Échelle", "%", 1.0),
    member("Rotation", "°", 1.0),
    typed("Opacité", "%", 1.0),
    member("Recadrage haut", "%", 0.5),
    member("Recadrage bas", "%", 0.5),
    member("Recadrage gauche", "%", 0.5),
    member("Recadrage droite", "%", 0.5),
];

/// La section, et comment elle lit et écrit une pose.
const PANEL: Panel<Pose> = Panel {
    title: "Transformation",
    members: &MEMBERS,
    neutral: Pose::IDENTITY,
    read,
    write,
    more: None,
};

/// Le clip dont la section montre la transformation.
pub(super) struct Keyed<'a> {
    pub(super) clip: &'a ItemId,
    pub(super) transform: &'a Transform,
    /// La tête de lecture depuis le début du clip, ramenée dans sa durée.
    pub(super) offset: Timecode,
    /// Le début du clip sur la piste, d'où une flèche mène la tête.
    pub(super) start: Timecode,
    pub(super) open: bool,
}

/// La section de `keyed`, du clip `clip`, puis le suivi de son sujet
/// (SV-502) tenu par `tracker` ; l'écriture ou le déplacement qu'un geste
/// fini demande.
pub(super) fn show(
    ui: &mut egui::Ui,
    clip: &Clip<'_>,
    keyed: &Keyed<'_>,
    tracker: &mut Tracker,
) -> Option<Ask> {
    let (transform, offset) = (keyed.transform, keyed.offset);
    let marks: Vec<Mark> = (0..MEMBERS.len())
        .map(|rank| mark(&instants(transform, rank), offset))
        .collect();
    let held = Held {
        clip: keyed.clip,
        value: transform.at(offset).unwrap_or_default(),
        open: keyed.open,
        marks: &marks,
    };
    fold(ui, PANEL.title, |ui| {
        let dialed = body(ui, &PANEL, &held);
        let fused = fusion::row(ui, clip.scene, keyed);
        let followed = subject::rows(ui, clip, tracker);
        dialed
            .and_then(|asked| wanted(clip.scene, keyed, asked))
            .or(fused)
            .or(followed)
    })
}

/// Ce que `asked`, un geste fini sur la section de `keyed`, demande.
fn wanted(scene: &Scene, keyed: &Keyed<'_>, asked: Asked<Pose>) -> Option<Ask> {
    let (transform, offset) = (keyed.transform, keyed.offset);
    let wanted = match asked {
        Asked::Value(pose) => transform.posed_at(offset, pose).ok()?,
        Asked::Key(rank, Gesture::Toggle) => toggled(transform, rank, offset).ok()?,
        Asked::Key(rank, gesture) => {
            let to = neighbour(&instants(transform, rank), offset, gesture)?;
            return keyed.start.checked_add(to).ok().map(Ask::Seek);
        }
    };
    Edit::transform(scene, keyed.clip, wanted).map(Ask::Write)
}

/// La marque d'un membre dont les images clés sont à `instants`, vu à
/// `offset` ; la carte Effets (SV-446) la lit aussi.
pub(super) fn mark(instants: &[Timecode], offset: Timecode) -> Mark {
    if instants.is_empty() {
        return Mark::Fixed;
    }
    Mark::Keyed {
        here: instants.contains(&offset),
        before: instants.iter().any(|at| *at < offset),
        after: instants.iter().any(|at| *at > offset),
    }
}

/// L'image clé voisine de `offset` parmi `instants` du côté que `gesture`
/// dit : la dernière avant, la première après.
pub(super) fn neighbour(
    instants: &[Timecode],
    offset: Timecode,
    gesture: Gesture,
) -> Option<Timecode> {
    match gesture {
        Gesture::Back => instants.iter().rev().find(|at| **at < offset).copied(),
        Gesture::Forth => instants.iter().find(|at| **at > offset).copied(),
        Gesture::Toggle => None,
    }
}

/// Les instants des images clés du membre de rang `rank`.
fn instants(transform: &Transform, rank: usize) -> Vec<Timecode> {
    match rank {
        0 => times(&transform.x),
        1 => times(&transform.y),
        2 => times(&transform.scale),
        3 => times(&transform.rotation),
        4 => times(&transform.opacity),
        5 => times(&transform.crop_top),
        6 => times(&transform.crop_bottom),
        7 => times(&transform.crop_left),
        _ => times(&transform.crop_right),
    }
}

/// Les instants des images clés de `member`.
fn times<const MIN: i32, const MAX: i32>(member: &Animated<MIN, MAX>) -> Vec<Timecode> {
    member.keys().iter().map(|key| key.at).collect()
}

/// `transform`, l'image clé du membre de rang `rank` posée ou retirée à
/// `offset`.
fn toggled(transform: &Transform, rank: usize, offset: Timecode) -> Result<Transform, Error> {
    let mut changed = transform.clone();
    match rank {
        0 => changed.x = transform.x.toggled_at(offset)?,
        1 => changed.y = transform.y.toggled_at(offset)?,
        2 => changed.scale = transform.scale.toggled_at(offset)?,
        3 => changed.rotation = transform.rotation.toggled_at(offset)?,
        4 => changed.opacity = transform.opacity.toggled_at(offset)?,
        5 => changed.crop_top = transform.crop_top.toggled_at(offset)?,
        6 => changed.crop_bottom = transform.crop_bottom.toggled_at(offset)?,
        7 => changed.crop_left = transform.crop_left.toggled_at(offset)?,
        _ => changed.crop_right = transform.crop_right.toggled_at(offset)?,
    }
    Ok(changed)
}

/// Le membre de rang `rank` de `pose`.
fn read(pose: Pose, rank: usize) -> i32 {
    match rank {
        0 => pose.x.value(),
        1 => pose.y.value(),
        2 => pose.scale.value(),
        3 => pose.rotation.value(),
        4 => pose.opacity.value(),
        5 => pose.crop_top.value(),
        6 => pose.crop_bottom.value(),
        7 => pose.crop_left.value(),
        _ => pose.crop_right.value(),
    }
}

/// `pose` dont le membre de rang `rank` vaut `value`, borné.
fn write(pose: Pose, rank: usize, value: i32) -> Pose {
    let mut changed = pose;
    match rank {
        0 => changed.x = clamped(value),
        1 => changed.y = clamped(value),
        2 => changed.scale = clamped(value),
        3 => changed.rotation = clamped(value),
        4 => changed.opacity = clamped(value),
        5 => changed.crop_top = clamped(value),
        6 => changed.crop_bottom = clamped(value),
        7 => changed.crop_left = clamped(value),
        _ => changed.crop_right = clamped(value),
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_member_beyond_its_bounds_stops_at_the_bound() {
        assert_eq!(write(Pose::IDENTITY, 2, 4_000).scale.value(), 1000);
        assert_eq!(write(Pose::IDENTITY, 4, -3).opacity.value(), 0);
    }

    #[test]
    fn each_member_is_read_where_it_is_written() {
        for rank in 0..MEMBERS.len() {
            let written = write(Pose::IDENTITY, rank, 7);
            assert_eq!(read(written, rank), 7, "{rank}");
        }
    }

    #[test]
    fn each_member_is_toggled_where_its_keys_are_read() -> TestResult {
        let at = Timecode::new(1, 1)?;
        for rank in 0..MEMBERS.len() {
            let keyed = toggled(&Transform::IDENTITY, rank, at)?;
            assert_eq!(instants(&keyed, rank), [at], "{rank}");
        }
        Ok(())
    }

    #[test]
    fn a_member_is_marked_by_its_keys_around_the_instant() -> TestResult {
        let (one, two, three) = (
            Timecode::new(1, 1)?,
            Timecode::new(2, 1)?,
            Timecode::new(3, 1)?,
        );
        let keys = [one, three];
        assert_eq!(mark(&[], two), Mark::Fixed);
        let between = Mark::Keyed {
            here: false,
            before: true,
            after: true,
        };
        assert_eq!(mark(&keys, two), between);
        assert_eq!(neighbour(&keys, two, Gesture::Back), Some(one));
        assert_eq!(neighbour(&keys, three, Gesture::Forth), None);
        Ok(())
    }
}
