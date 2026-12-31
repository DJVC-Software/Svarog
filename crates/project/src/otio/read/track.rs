//! Une piste OTIO relue : son cadre, et ses enfants remis à leur place.
//!
//! **La règle de position, et cette lecture n'en suit qu'une.** OTIO n'écrit
//! aucune position : une piste est une suite d'items, et la place de chacun se
//! déduit de ce qui le précède. Deux règles disent ce que prend un clip, et
//! elles divergent — mesuré (SV-117, obstacle 7) :
//!
//! - **l'accumulation des durées écrites**, celle de la bibliothèque de
//!   référence : un clip prend `source_range.duration`, quels que soient ses
//!   effets de temps ;
//! - **l'emprise du clip sur sa piste**, celle du montage :
//!   `source_range.duration ÷ vitesse`, ce que rend
//!   [`svarog_timeline::Clip::timeline_range`].
//!
//! Sur le même fichier — un clip de 2 s de source à vitesse 2 posé à 1 s — la
//! première place le trou suivant à **3 s**, la seconde à **2 s**. Les deux
//! nombres, et le refus d'`otiostat` qui va avec, viennent du banc de mesure
//! d'avant l'implémentation (obstacle 7), sur un montage à **trois** pistes qui
//! n'est pas au dépôt ; **`otiostat` n'a pas été rejoué sur un montage riche
//! dans cette exécution**, et les deux montages riches livrés n'ont que deux
//! pistes. Ce que cette exécution mesure de l'écart est une épreuve de
//! `read/track/tests.rs`, qui écrit les deux places à la main.
//!
//! **Cette lecture suit la seconde**, celle du montage : c'est elle qui rend
//! la timeline dont le fichier est sorti, et suivre l'autre déplacerait chaque
//! item qui suit une vitesse. L'écart appartient à l'**export**, qui écrit des
//! durées qu'OTIO ne compose pas avec les effets de temps (`otio/track.rs` le
//! dit dans son en-tête) ; il lui faut son propre ticket, et rien ne se
//! corrige ici.
//!
//! Ce que le fichier ne porte pas d'une piste et que le montage exige —
//! l'identifiant, la nature svarog, le verrou — vient de `metadata.svarog`
//! quand le fichier l'a, et `opentimelineio` 0.18.1 la préserve verbatim
//! (obstacle 5). Sans elle, [`Laid::meta`] est vide et [`Laid::otio_kind`] ne
//! dit que `Video` ou `Audio` : trancher appartient à l'assemblage, qui tient
//! le générateur d'identifiants.
//!
//! Les clips ne sont pas montés ici : leur **place** est lue, ce qu'ils jouent
//! demande l'index des médias. Chacun sort avec l'objet dont il vient, pour
//! que la lecture des médias n'ait pas à relire ce que celle-ci a déjà lu.
//!
//! Un calque texte en est un : l'export l'écrit en clip sur un générateur, avec
//! un `source_range` qui part de zéro et aucun effet (`otio/text.rs`), et le
//! curseur le place donc comme n'importe quel item — sa place est aussi dans
//! `metadata.svarog.text.range`, qui la redit. Distinguer un calque d'un clip
//! appartient à la lecture de ce qu'un clip joue, pas à celle de sa place.

use serde::Deserialize;
use serde_json::Value;
use svarog_timeline::{Duck, Pan, Ratio, Timecode, TrackId, TrackKind, Transition, Volume};

use super::child::{self, Place};
use super::dropped::{self, Dropped};
use super::fade::{Fade, Fades};
use super::meta;
use super::schema::Schema;
use super::time;
use crate::error::Error;

/// Les noms d'une piste : `Sequence` est celui qu'OTIO lui donnait.
pub(super) const NAMES: [&str; 2] = ["Track", "Sequence"];

/// La plus haute version d'une piste que cette lecture lit.
const READ_VERSION: u32 = 1;

/// Ce qu'une piste porte une fois ses enfants remis en place.
type Sequence<'a> = (Vec<Placed<'a>>, Fades);

/// Une piste du fichier, et l'objet dont elle vient.
#[derive(Debug)]
pub(super) struct Track<'a> {
    /// L'objet lu : ses enfants s'y lisent sans les recopier, et un clip garde
    /// le sien.
    object: &'a Value,
    /// Les champs de la piste, ses enfants exceptés.
    fields: Fields,
}

/// Les champs d'un `Track.1` dont la lecture dépend.
#[derive(Debug, Deserialize)]
struct Fields {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: String,
    #[serde(default)]
    metadata: Value,
    #[serde(default)]
    name: String,
    /// L'inverse de `muted` ; absent, la piste est active.
    enabled: Option<bool>,
    /// `Video` ou `Audio`, les deux seules natures qu'OTIO connaisse.
    kind: Option<String>,
    /// Rogne la piste entière : le montage ne le porte pas.
    #[serde(default)]
    source_range: Value,
    /// Étire la piste entière : le montage ne porte de vitesse que par clip.
    #[serde(default)]
    effects: Value,
    /// Le montage annote la timeline, pas ses pistes.
    #[serde(default)]
    markers: Value,
    /// La teinte de la piste dans l'interface de qui l'a écrite : le montage
    /// n'en porte que sur un marqueur. Mesuré, la bibliothèque de référence
    /// l'ajoute en `null` à chaque piste, et un `null` n'est pas une perte.
    #[serde(default)]
    color: Value,
}

/// Une piste lue : ce que le fichier en porte, avant que l'assemblage ne lui
/// donne ce qu'il ne porte pas.
#[derive(Debug)]
pub(super) struct Laid<'a> {
    /// L'endroit de la piste dans le document, tel que la pile l'a nommé :
    /// l'assemblage y nomme ce qu'il laisse, et l'index de la piste ne se
    /// retrouve pas après coup — la pile saute les enfants qui ne sont pas des
    /// pistes.
    pub(super) place: String,
    /// `metadata.svarog` de la piste, quand le fichier la porte.
    pub(super) meta: Option<TrackMeta>,
    /// `kind` du `Track.1`, pour la piste dont la métadonnée ne dit rien.
    pub(super) otio_kind: Option<String>,
    /// Le nom de la piste, vide si le fichier n'en donne pas.
    pub(super) name: String,
    /// L'inverse d'`enabled`.
    pub(super) muted: bool,
    /// Les clips, chacun à sa place, dans l'ordre de la suite.
    pub(super) clips: Vec<Placed<'a>>,
    /// Les fondus, par la coupe où le curseur les pose : le domaine dira
    /// lesquels il porte, une fois le montage monté (`fade.rs`).
    pub(super) transitions: Fades,
}

/// Ce qu'OTIO ne porte pas d'une piste svarog, tel que l'export l'y range.
#[derive(Debug, Clone, Copy, Deserialize)]
pub(super) struct TrackMeta {
    /// L'identifiant de la piste dans le montage qui l'a écrite.
    pub(super) id: TrackId,
    /// La nature svarog : OTIO ne distingue ni les sous-titres ni les titres.
    pub(super) kind: TrackKind,
    /// Le verrou, qu'OTIO n'a pas.
    pub(super) locked: bool,
    /// Le volume, qu'OTIO n'a pas ; absent d'un export d'avant lui.
    #[serde(default)]
    pub(super) volume: Volume,
    /// Le solo et le panoramique (SV-413) ; absents d'un export d'avant
    /// eux, hors solo ou au centre.
    #[serde(default)]
    pub(super) solo: bool,
    #[serde(default)]
    pub(super) pan: Pan,
    /// Le ducking (SV-414) ; absent sans lui.
    #[serde(default)]
    pub(super) duck: Option<Duck>,
}

/// Un clip à sa place sur la piste : ce qu'il joue reste à lire.
#[derive(Debug)]
pub(super) struct Placed<'a> {
    /// L'endroit du clip dans le document : l'index de la suite d'OTIO, que
    /// les trous et les transitions rendent différent du rang du clip sur la
    /// piste. Retenu à la descente, seul moment où il est connu.
    pub(super) place: String,
    /// L'instant de la piste où il commence, tel que le curseur l'a posé : le
    /// fichier ne l'écrit nulle part.
    pub(super) at: Timecode,
    /// La partie du média qu'il joue, en temps média.
    pub(super) source: svarog_timeline::TimeRange,
    /// Sa vitesse de lecture.
    pub(super) speed: Ratio,
    /// L'objet dont il vient : son identité et son média s'y lisent encore.
    pub(super) object: &'a Value,
}

impl<'a> Track<'a> {
    /// La piste que `object` porte, lue à `at`.
    ///
    /// # Errors
    ///
    /// [`Error::OtioField`] si un champ n'a pas le type attendu, si
    /// l'`OTIO_SCHEMA` n'est pas `Nom.version`, ou si l'objet n'est pas une
    /// piste ; [`Error::OtioSchemaTooNew`] si la piste se dit d'une version
    /// plus récente que celle qui est lue.
    pub(super) fn read(object: &'a Value, at: &str) -> Result<Self, Error> {
        let fields = Fields::deserialize(object).map_err(|source| Error::OtioField {
            at: at.to_owned(),
            source,
        })?;
        let schema = Schema::read(&fields.schema, at)?;
        if !NAMES.contains(&schema.name) {
            let detail = format!("« {} » n'est pas une piste", fields.schema);
            return Err(super::field_refusal(at, &detail));
        }
        schema.at_most(READ_VERSION, at)?;
        Ok(Self { object, fields })
    }

    /// La piste remise en place, et ce qu'elle laisse.
    ///
    /// # Errors
    ///
    /// Celles de [`child::place`] pour chaque enfant ; [`Error::OtioField`] si
    /// `children` n'est pas une liste, si deux transitions tombent sur une
    /// même coupe, ou si `metadata.svarog` n'est pas celle d'une piste ;
    /// [`Error::OtioImportTime`] si le curseur déborde.
    pub(super) fn lay(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Laid<'a>, Error> {
        dropped::note_if_set(at, "source_range", &self.fields.source_range, dropped);
        dropped::note_if_set(at, "effects", &self.fields.effects, dropped);
        dropped::note_if_set(at, "markers", &self.fields.markers, dropped);
        dropped::note_if_set(at, "color", &self.fields.color, dropped);
        let (clips, transitions) = self.sequence(at, dropped)?;
        Ok(Laid {
            place: at.to_owned(),
            meta: self.meta(at)?,
            otio_kind: self.fields.kind.clone(),
            name: self.fields.name.clone(),
            muted: !self.fields.enabled.unwrap_or(true),
            clips,
            transitions,
        })
    }

    /// Les enfants, chacun à la place que le curseur lui donne : un trou et ce
    /// qui n'est pas porté avancent le curseur de leur durée, un clip de son
    /// emprise, une transition se pose sur la coupe où le curseur se trouve —
    /// celle du clip qui la suit, le précédent y finissant **quand il y en a
    /// un** : si la coupe visée n'en est pas une, c'est le domaine qui le dira
    /// (`fade.rs`), rien ici ne le suppose.
    fn sequence(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Sequence<'a>, Error> {
        let mut cursor = Timecode::ZERO;
        let mut clips = Vec::new();
        let mut transitions = Fades::new();
        for (index, object) in super::children(self.object, at)?.iter().enumerate() {
            let at = format!("{at}.children[{index}]");
            match child::place(object, &at, dropped)? {
                Place::Gap { duration } | Place::Held { duration } => {
                    cursor = cursor.checked_add(duration).map_err(time::refusal(&at))?;
                }
                Place::Transition(fade) => cut(&mut transitions, cursor, fade, &at)?,
                Place::Clip { source, speed } => {
                    let taken = occupied(source, speed, &at)?;
                    let next = cursor.checked_add(taken).map_err(time::refusal(&at))?;
                    clips.push(Placed {
                        place: at,
                        at: cursor,
                        source,
                        speed,
                        object,
                    });
                    cursor = next;
                }
            }
        }
        Ok((clips, transitions))
    }

    /// `metadata.svarog` de la piste, absente d'un fichier qui n'est pas passé
    /// par ce logiciel. Présente et incomplète, elle est un refus : la lire au
    /// mieux rendrait une piste dont l'identifiant ou la nature seraient
    /// inventés.
    fn meta(&self, at: &str) -> Result<Option<TrackMeta>, Error> {
        meta::block(&self.fields.metadata, at)
    }
}

/// L'emprise d'un clip sur sa piste : `source.duration ÷ vitesse`, la règle de
/// [`svarog_timeline::Clip::timeline_range`].
///
/// Elle est écrite ici parce qu'un clip dont l'identifiant et le média ne sont
/// pas encore lus ne peut pas la demander au domaine — les deux champs n'ont
/// pas de valeur d'attente. Une épreuve tient les deux écritures ensemble.
fn occupied(source: svarog_timeline::TimeRange, speed: Ratio, at: &str) -> Result<Timecode, Error> {
    source
        .duration()
        .checked_div(speed)
        .map_err(time::refusal(at))
}

/// Retient `fade` pour la coupe `at`, avec la place `place` qu'il occupe dans le
/// document — c'est là, et là seulement, qu'elle est connue.
///
/// # Errors
///
/// [`Error::OtioField`] si un fondu est déjà retenu pour cette coupe : une piste
/// du montage n'en porte qu'un par coupe, et garder le dernier en perdrait un
/// sans le dire.
fn cut(transitions: &mut Fades, at: Timecode, fade: Transition, place: &str) -> Result<(), Error> {
    let carried = Fade {
        fade,
        place: place.to_owned(),
    };
    if transitions.insert(at, carried).is_some() {
        return Err(super::field_refusal(
            place,
            "deux transitions sur une même coupe",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
