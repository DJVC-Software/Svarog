//! La bibliothèque (SV-390) : des sons et des images gardés hors de tout
//! projet, rangés par catégorie, que la fenêtre fait entrer au projet
//! ouvert puis pose à la tête de lecture.
//!
//! **Deux temps, deux appels** : le fichier part d'abord en `media_import`,
//! comme un dépôt (`import.rs`) ; le serveur seul lui donne son identifiant,
//! tiré de son contenu. La pose attend donc la scène relue après l'import,
//! où le média se retrouve par le nom de son fichier ([`Shelved::edit`]).
//! Un fichier du même nom déjà au projet est pris pour lui : c'est le
//! même s'il vient de la bibliothèque, son nom y étant unique.
//!
//! **Un fichier glissé se pose là où il est lâché** (SV-393) : sur la piste
//! sous le pointeur si elle le reçoit, à la trame sous lui. Lâché sur une
//! piste d'une autre nature, il va où la règle qui suit l'enverrait, à
//! l'instant du lâcher : le geste dit au moins quand.
//!
//! **La piste se choisit comme on l'attend d'un panneau de sons** : celle
//! du clip choisi si elle est de la nature de la catégorie, sinon la
//! première qui porte le nom de la catégorie (« Musique », « Voix »…),
//! sinon la première de cette nature. Une image va sur une piste d'images,
//! un son sur une piste de son. Une piste verrouillée ne reçoit rien, le
//! serveur la refusant (`track_locked`).
//!
//! Pur : ni egui, ni disque, ni serveur.

use svarog_timeline::{TimeRange, Timecode, TrackKind};

use super::edit::{Edit, Op};
use super::scene::{ItemId, Lane, Scene, TrackId};
use super::snap::nearest_frame;

/// Une catégorie de la bibliothèque, un dossier à son nom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shelf {
    /// Les musiques.
    #[default]
    Music,
    /// Les bruitages.
    Effects,
    /// Les voix.
    Voices,
    /// Les images.
    Images,
}

impl Shelf {
    /// Les catégories, dans l'ordre où le panneau les montre.
    pub const ALL: [Self; 4] = [Self::Music, Self::Effects, Self::Voices, Self::Images];

    /// Le nom de son dossier, qui est aussi celui que le panneau montre et
    /// celui d'une piste qui l'attend.
    #[must_use]
    pub const fn folder(self) -> &'static str {
        match self {
            Self::Music => "Musique",
            Self::Effects => "Bruitages",
            Self::Voices => "Voix",
            Self::Images => "Images",
        }
    }

    /// Vrai pour une catégorie de sons, qu'on écoute avant de les poser.
    #[must_use]
    pub const fn audible(self) -> bool {
        !matches!(self, Self::Images)
    }

    /// La nature de piste qui reçoit ce que la catégorie range.
    const fn kind(self) -> TrackKind {
        if self.audible() {
            TrackKind::Audio
        } else {
            TrackKind::Video
        }
    }
}

/// Un fichier de la bibliothèque parti à l'import, qui attend la scène
/// relue pour être posé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelved {
    /// Sa catégorie, qui choisit la piste.
    pub shelf: Shelf,
    /// Le nom de son fichier, que la liste des médias montrera.
    pub name: String,
    /// La tête de lecture au moment du geste, ou l'instant où le fichier
    /// glissé a été lâché.
    pub at: Timecode,
    /// La piste où il a été lâché ; `None` pour `Ajouter`.
    pub track: Option<TrackId>,
}

impl Shelved {
    /// L'insertion du média entier à la tête de lecture, sur la piste que
    /// la règle choisit, `selected` étant le clip choisi ; `None` si la
    /// scène ne porte pas le média, sans piste qui le reçoive, ou pour un
    /// média plus court qu'une trame.
    #[must_use]
    pub fn edit(&self, scene: &Scene, selected: Option<&ItemId>) -> Option<Edit> {
        let media = &scene.facts().media;
        let medium = media
            .iter()
            .rev()
            .find(|medium| medium.name.as_deref() == Some(self.name.as_str()))?;
        let dropped = self.track.as_ref().and_then(|id| {
            let open = receives(self.shelf);
            scene
                .lanes()
                .iter()
                .find(|lane| lane.track_id == *id)
                .filter(open)
        });
        let lane = dropped.or_else(|| target(scene, self.shelf, selected))?;
        let rate = scene.frame_rate();
        let at = nearest_frame(self.at, rate).ok()?;
        let length = medium.placed(rate)?;
        let op = Op::Insert {
            track: lane.track_id.clone(),
            at,
            media: medium.id.clone(),
            source: TimeRange::new(Timecode::ZERO, length).ok()?,
        };
        Some(Edit {
            op,
            guard: Vec::new(),
        })
    }
}

/// La piste qui reçoit ce que `shelf` range : celle du clip `selected` si
/// elle convient, puis la première au nom de la catégorie, puis la
/// première de sa nature.
fn target<'s>(scene: &'s Scene, shelf: Shelf, selected: Option<&ItemId>) -> Option<&'s Lane> {
    let open = receives(shelf);
    let lanes = scene.lanes();
    let chosen = selected.and_then(|id| {
        lanes
            .iter()
            .find(|lane| lane.clips.items().iter().any(|block| block.id == *id))
    });
    let named = |lane: &&Lane| lane.name.eq_ignore_ascii_case(shelf.folder());
    chosen
        .filter(open)
        .or_else(|| lanes.iter().filter(open).find(named))
        .or_else(|| lanes.iter().find(open))
}

/// Vrai pour une piste qui reçoit ce que `shelf` range : ouverte, et de sa
/// nature.
fn receives(shelf: Shelf) -> impl Fn(&&Lane) -> bool + Copy {
    move |lane| !lane.locked && lane.kind == shelf.kind()
}

#[cfg(test)]
mod tests;
