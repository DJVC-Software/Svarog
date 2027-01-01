//! La forme écrite du montage relu, et la porte du domaine.
//!
//! Un montage lu d'un fichier n'entre dans le domaine que par une porte
//! ([`Timeline`] relue de sa forme écrite), et cette lecture-ci ne s'en donne
//! pas une autre : elle **monte la forme écrite** d'une timeline — les champs
//! de son `Stored`, sous leurs noms, avec les types publics du domaine — puis
//! la relit. Tout ce qu'une timeline exige est alors vérifié par le domaine
//! lui-même, une fois : les chevauchements, un calque sur une piste qui n'en
//! porte pas, un identifiant porté deux fois, l'index des clips reconstruit.
//! **La trame en est exceptée** (SV-266) : le domaine ne la juge qu'à l'entrée
//! de ses opérations, une borne hors trame passe la porte telle que le fichier
//! l'écrit, et seul `Timeline::validate` la nomme — ni `dropped`, ni un refus
//! (`tests.rs`, `a_cut_off_the_frame_enters_as_written_and_only_validate_names_it`).
//!
//! **Les écritures du domaine ne servent pas** — une seule exceptée. `add_track`
//! tire l'identifiant de la piste du générateur qu'elle possède, `add_clip`
//! celui du clip : passer par elles donnerait un montage aux identifiants
//! neufs, et l'aller-retour perdrait ceux du fichier — ce que `metadata.svarog`
//! porte précisément pour qu'ils reviennent. `Track::set_transition` n'en tire
//! aucun, et les fondus passent donc par elle, **après** cette porte et un par
//! un : montés avec la piste, un seul fondu hors coupe ferait refuser tout le
//! fichier (`fade.rs`).
//!
//! **Cette forme est recopiée à la main, et rien ne la tient à celle du
//! domaine.** Les champs de `Stored` et de `StoredTrack` reproduisent ceux de
//! `timeline/serialize.rs` et de `track/serialize.rs`, qui portent tous deux
//! `deny_unknown_fields` : un champ ajouté là-bas ne fait pas tomber la
//! compilation d'ici, il fait tomber l'import à l'exécution, sur un refus de
//! `serde` nommé « unknown field ». C'est le prix de la porte, et il est payé à
//! l'endroit où un ticket qui ajoute un champ au montage passera de toute façon.
//!
//! **Les identifiants sont des entiers ici.** Le domaine les scelle, sa forme
//! écrite les publie (`ids.rs`) : un identifiant que le fichier portait est
//! recopié tel qu'il est écrit, un objet qui n'en portait pas en reçoit un du
//! générateur relevé.
//!
//! Ce que le format ne porte pas et que la timeline exige — les régions, les
//! groupes de liens — sort vide, jamais devinée : deux listes que rien ne
//! remplit (obstacle 1).

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;
use svarog_timeline::{
    ClipEffects, ColorGrade, Duck, ExtensionEffect, MarkerColor, Motion, Pan, Ratio, Stabilization,
    TextLayer, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind, Transform, Transition,
    VideoEffects, Volume,
};

use crate::error::Error;

/// L'endroit du document que tout refus du domaine concerne : la pile des
/// pistes, ancêtre commun des pistes, des clips, des calques et des marqueurs.
const AT: &str = "tracks";

/// La forme écrite d'une timeline : les champs de son `Stored`, sous les mêmes
/// noms.
#[derive(Serialize)]
struct Stored {
    /// La grille de temps : celle du fichier, ou celle de l'appelant.
    settings: TimelineSettings,
    /// Les pistes, dans l'ordre d'empilement de la pile.
    tracks: Vec<StoredTrack>,
    /// Les marqueurs du montage, ceux que la pile portait.
    markers: Vec<StoredMarker>,
    /// Les régions : OTIO n'en porte pas.
    regions: [Value; 0],
    /// Les groupes de clips liés : OTIO n'en porte pas.
    links: [Value; 0],
    /// Le générateur, par son prochain identifiant.
    ids: Generator,
}

/// La forme écrite du générateur d'identifiants.
#[derive(Serialize)]
struct Generator {
    /// Le prochain identifiant, au-delà de tout ce que le document nommait.
    next: u64,
}

/// La forme écrite d'une piste.
#[derive(Debug, Serialize)]
pub(super) struct StoredTrack {
    /// Celui du fichier, ou un neuf.
    pub(super) id: Value,
    /// La nature svarog, que la métadonnée seule distingue.
    pub(super) kind: TrackKind,
    pub(super) name: String,
    pub(super) muted: bool,
    /// Le verrou, qu'OTIO n'a pas : faux sans métadonnée.
    pub(super) locked: bool,
    /// Le volume, qu'OTIO n'a pas : plein sans métadonnée.
    pub(super) volume: Volume,
    /// Le solo et le panoramique (SV-413), que seule la métadonnée porte.
    pub(super) solo: bool,
    pub(super) pan: Pan,
    /// Le ducking (SV-414), que seule la métadonnée porte.
    pub(super) duck: Option<Duck>,
    /// Les clips, dans l'ordre de la suite du fichier.
    pub(super) clips: Vec<StoredClip>,
    /// **Toujours vide** : les fondus se posent après cette porte, un par un,
    /// par l'écriture du domaine qui les juge (`fade.rs`). Le champ reste parce
    /// que la forme écrite d'une piste l'exige.
    pub(super) transitions: BTreeMap<Timecode, Transition>,
    /// Les calques, tels que leur métadonnée les porte.
    pub(super) layers: Vec<TextLayer>,
}

/// La forme écrite d'un clip.
#[derive(Debug, Serialize)]
pub(super) struct StoredClip {
    /// Celui du fichier, ou un neuf.
    pub(super) id: Value,
    /// L'identité que le port a donnée au média, ou celle que le fichier
    /// nommait.
    pub(super) media: Value,
    /// La partie du média jouée, en temps média.
    pub(super) source: TimeRange,
    /// La place sur la piste, telle que le curseur l'a posée.
    pub(super) position: Timecode,
    /// La vitesse exacte.
    pub(super) speed: Ratio,
    pub(super) enabled: bool,
    /// Le volume, que seule la métadonnée porte.
    pub(super) volume: Volume,
    /// Les fondus, que seule la métadonnée porte.
    pub(super) fade_in: Timecode,
    pub(super) fade_out: Timecode,
    /// Le panoramique (SV-413), que seule la métadonnée porte.
    pub(super) pan: Pan,
    /// Les effets du son (SV-414), que seule la métadonnée porte.
    pub(super) effects: ClipEffects,
    /// La transformation de l'image (SV-396), que seule la métadonnée porte.
    pub(super) transform: Transform,
    /// La correction de couleur (SV-397), que seule la métadonnée porte.
    pub(super) color: ColorGrade,
    /// Les mouvements de caméra (SV-431), que seule la métadonnée porte.
    pub(super) motion: Motion,
    /// Les effets de l'image (SV-446), que seule la métadonnée porte ;
    /// absents, comme le clip les écrit.
    #[serde(skip_serializing_if = "VideoEffects::is_neutral")]
    pub(super) video_effects: VideoEffects,
    /// Le sens et l'arrêt sur image (SV-428), que seule la métadonnée
    /// porte ; absents, comme le clip les écrit.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(super) reverse: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(super) freeze: bool,
    /// Les effets d'extension (SV-510), que seule la métadonnée porte ;
    /// absents, comme le clip les écrit.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) extension_effects: Vec<ExtensionEffect>,
    /// Sa stabilisation (SV-522), que seule la métadonnée porte ;
    /// absente, comme le clip l'écrit.
    #[serde(skip_serializing_if = "Stabilization::is_off")]
    pub(super) stabilization: Stabilization,
}

/// La forme écrite d'un marqueur.
#[derive(Debug, Serialize)]
pub(super) struct StoredMarker {
    /// Celui du fichier, ou un neuf.
    pub(super) id: Value,
    pub(super) at: Timecode,
    pub(super) label: String,
    pub(super) color: MarkerColor,
    /// Absente quand le fichier n'en portait pas, ou qu'elle était vide.
    pub(super) note: Option<String>,
}

/// Le montage que ces pistes et ces marqueurs font, sur `settings`, son
/// générateur repris à `next`.
///
/// # Errors
///
/// [`Error::Json`] si la forme écrite ne s'écrit pas, ce qu'aucune valeur du
/// domaine ne fait ; [`Error::OtioField`] si le domaine refuse le montage — des
/// clips qui se chevauchent, une transition hors coupe, un calque sur une piste
/// qui n'en porte pas, un identifiant porté deux fois —, la place nommant la
/// pile, ancêtre de tout ce qu'un tel refus concerne.
pub(super) fn timeline(
    settings: TimelineSettings,
    tracks: Vec<StoredTrack>,
    markers: Vec<StoredMarker>,
    next: u64,
) -> Result<Timeline, Error> {
    let stored = Stored {
        settings,
        tracks,
        markers,
        regions: [],
        links: [],
        ids: Generator { next },
    };
    let written = serde_json::to_value(stored).map_err(|source| Error::Json { source })?;
    serde_json::from_value(written).map_err(|source| Error::OtioField {
        at: AT.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests;
