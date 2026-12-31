//! Ce qui se relit d'une timeline : ses champs sans l'index par identifiant,
//! reconstruit depuis les pistes.
//!
//! La timeline s'écrit champ à champ, l'index en moins : il ne dit rien que
//! les pistes ne disent déjà, et écrit à part il pourrait les contredire. Le
//! générateur s'écrit par son prochain identifiant (`ids.rs`). À la relecture,
//! chaque piste, les marqueurs, les régions et les groupes de liens ont déjà
//! passé leurs propres règles ; reste à reconstruire l'index, qui refuse un
//! clip posé deux fois comme `add_clip` le ferait, puis à prouver l'état
//! entier — dont ce qu'un groupe exige des pistes, chaque membre posé sur
//! une piste à lui : un fichier n'a pas plus de droits qu'une opération.
//!
//! La même forme se relit aussi sans ces règles ([`Unvalidated`]) : un
//! fichier qui les viole entre alors tel quel, et
//! [`Timeline::validate`] les nomme toutes au lieu d'arrêter sur la
//! première — un rapport, pas un refus.

use serde::Deserialize;

use crate::error::Error;
use crate::ids::IdGen;
use crate::marker::Markers;
use crate::master::Master;
use crate::region::Regions;
use crate::timeline::index::ClipIndex;
use crate::timeline::links::Links;
use crate::timeline::{Timeline, TimelineSettings};
use crate::track::{StoredTrack, Track};

/// Ce qui se lit d'une [`Timeline`], sous le nom du type : ses champs écrits,
/// dans le même ordre.
#[derive(Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename = "Timeline", deny_unknown_fields)]
pub(super) struct Stored {
    settings: TimelineSettings,
    tracks: Vec<Track>,
    markers: Markers,
    regions: Regions,
    links: Links,
    #[serde(default)]
    master: Master,
    ids: IdGen,
}

impl TryFrom<Stored> for Timeline {
    type Error = Error;

    /// Reconstruit l'index depuis les pistes, puis rejoue
    /// [`Timeline::check_invariants`] pour de bon : c'est la seule porte par
    /// laquelle un état non produit par les opérations entre dans le domaine.
    fn try_from(stored: Stored) -> Result<Self, Error> {
        let index = ClipIndex::of(&stored.tracks)?;
        let timeline = Self {
            settings: stored.settings,
            tracks: stored.tracks,
            markers: stored.markers,
            regions: stored.regions,
            links: stored.links,
            master: stored.master,
            ids: stored.ids,
            index,
        };
        timeline.check_invariants()?;
        Ok(timeline)
    }
}

/// Une timeline lue telle qu'écrite, sans les règles que
/// [`Timeline::validate`] rapporte.
///
/// La même forme que [`Timeline`] — mêmes champs, mêmes noms, aucun de
/// plus —, relue sans rejouer les écritures : un fichier qui viole une
/// règle entre tel quel par `Timeline::try_from`, et `validate` nomme
/// tout ce qu'il viole, [`Timeline::repair`] le rogne au plus court. Ne
/// s'écrit pas : c'est la timeline qui s'écrit.
#[derive(Deserialize)]
#[serde(rename = "Timeline", deny_unknown_fields)]
pub struct Unvalidated {
    settings: TimelineSettings,
    tracks: Vec<StoredTrack>,
    markers: Markers,
    regions: Regions,
    links: Links,
    #[serde(default)]
    master: Master,
    ids: IdGen,
}

impl TryFrom<Unvalidated> for Timeline {
    type Error = Error;

    /// Pose chaque piste sans ses règles, reconstruit l'index, et ne
    /// refuse que ce que `validate` ne rapporterait pas parce que la
    /// structure ne peut pas le porter : les réglages, les marqueurs, les
    /// régions et les groupes ont passé les leurs à la lecture de leur
    /// champ ; restent deux pistes sous un identifiant, un clip posé deux
    /// fois, et ce qu'une piste ne porte pas (`track/unvalidated.rs`) —
    /// un clip sans intervalle, deux clips ou deux calques au même instant
    /// de début, une transition sans durée, un calque hors d'une piste
    /// `Text`.
    ///
    /// # Errors
    ///
    /// Piste par piste, [`Error::ZeroSpeed`], [`Error::Overflow`],
    /// [`Error::Overlap`], [`Error::EmptyRange`], [`Error::WrongTrackKind`],
    /// [`LayerError::LayerOverlap`](crate::LayerError::LayerOverlap) ; puis
    /// [`Error::DuplicateClip`] et [`Error::DuplicateTrack`].
    fn try_from(unvalidated: Unvalidated) -> Result<Self, Error> {
        let tracks = unvalidated
            .tracks
            .into_iter()
            .map(Track::unvalidated)
            .collect::<Result<Vec<_>, _>>()?;
        let index = ClipIndex::of(&tracks)?;
        let timeline = Self {
            settings: unvalidated.settings,
            tracks,
            markers: unvalidated.markers,
            regions: unvalidated.regions,
            links: unvalidated.links,
            master: unvalidated.master,
            ids: unvalidated.ids,
            index,
        };
        timeline.check_tracks_distinct()?;
        Ok(timeline)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use crate::ids::ClipId;
    use crate::timeline::reference::reference;
    use crate::timeline::tests::{placed, timeline};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_reference_timeline_round_trips_through_json_with_its_index_rebuilt() -> TestResult {
        let (mut timeline, fast) = reference()?;
        let json = serde_json::to_string(&timeline)?;
        let mut read: Timeline = serde_json::from_str(&json)?;
        read.check_invariants()?;
        assert_eq!(read.settings(), timeline.settings());
        assert_eq!(read.tracks(), timeline.tracks());
        assert_eq!(read.markers(), timeline.markers());
        assert_eq!(read.regions(), timeline.regions());
        assert_eq!(
            read.link_groups().collect::<Vec<_>>(),
            timeline.link_groups().collect::<Vec<_>>()
        );
        assert_eq!(serde_json::to_string(&read)?, json, "réécrit à l'identique");
        assert_eq!(
            read.fresh::<ClipId>()?,
            timeline.fresh::<ClipId>()?,
            "le générateur reprend où il s'était arrêté"
        );
        assert_eq!(
            read.remove_clip(fast.id),
            Some(fast),
            "l'index reconstruit retrouve un clip par son identifiant"
        );
        assert_eq!(
            read.link_groups().count(),
            0,
            "l'index des liens reconstruit dissout le groupe qu'il quitte"
        );
        read.check_invariants()?;
        Ok(())
    }

    #[test]
    fn json_refuses_a_link_whose_member_is_absent_or_shares_a_track() -> TestResult {
        let (timeline, _) = reference()?;
        let json = serde_json::to_string(&timeline)?;
        let link = r#""links":[{"id":9,"members":[3,8]}]"#;
        assert!(json.contains(link), "{json}");
        let absent = json.replace(link, r#""links":[{"id":9,"members":[3,99]}]"#);
        assert_eq!(refused(&absent), "clip ClipId(99) inconnu");
        let same_track = json.replace(link, r#""links":[{"id":9,"members":[3,5]}]"#);
        assert_eq!(
            refused(&same_track),
            "piste TrackId(0) : les clips liés ClipId(3) et ClipId(5) la partagent",
            "le clip accéléré et le clip ralenti sont tous deux sur la piste vidéo"
        );
        Ok(())
    }

    /// La forme écrite est un contrat : un instantané qui change est un
    /// changement de version du schéma (SV-111), jamais une mise à jour
    /// silencieuse.
    #[test]
    fn the_reference_timeline_json_is_the_snapshot() -> TestResult {
        let (timeline, _) = reference()?;
        let json = serde_json::to_string_pretty(&timeline)?;
        insta::assert_snapshot!("reference_timeline", json);
        Ok(())
    }

    /// Message de refus du JSON, ou le JSON lui-même s'il passe.
    fn refused(json: &str) -> String {
        match serde_json::from_str::<Timeline>(json) {
            Ok(_) => format!("{json} accepté"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn json_refuses_a_clip_or_a_track_identifier_carried_twice() -> TestResult {
        let mut timeline = timeline()?;
        placed(&mut timeline, 0, 1)?;
        placed(&mut timeline, 0, 1)?;
        let json = serde_json::to_string(&timeline)?;
        let twin_clip = json.replace(r#"{"id":4,"media":5"#, r#"{"id":1,"media":5"#);
        assert_ne!(twin_clip, json);
        assert_eq!(
            refused(&twin_clip),
            "clip ClipId(1) déjà présent",
            "même sur une autre piste"
        );
        let twin_track = json.replace(r#"{"id":3,"kind":"Video""#, r#"{"id":0,"kind":"Video""#);
        assert_ne!(twin_track, json);
        assert_eq!(refused(&twin_track), "piste TrackId(0) déjà présente");
        Ok(())
    }

    #[test]
    fn json_refuses_an_index_and_any_unknown_field() -> TestResult {
        let json = serde_json::to_string(&timeline()?)?;
        assert!(
            json.ends_with(r#""ids":{"next":0}}"#),
            "l'index ne s'écrit pas : {json}"
        );
        let indexed = json.replace(r#""ids":{"next":0}}"#, r#""ids":{"next":0},"index":{}}"#);
        assert!(refused(&indexed).starts_with("unknown field `index`"));
        let versioned = json.replace(r#"{"settings""#, r#"{"schema_version":1,"settings""#);
        assert!(
            refused(&versioned).starts_with("unknown field `schema_version`"),
            "la version du schéma appartient au fichier projet, pas au domaine"
        );
        Ok(())
    }
}
