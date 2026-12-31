//! Une piste désignée par l'appel : par son identifiant, ou par son nom
//! exact (SV-430).
//!
//! Un agent nomme ses pistes à la création — « Voix », « Musique » — et
//! les retrouve par ce nom plutôt que de relire la timeline. Les deux
//! désignations sont deux champs frères, `track_id` et `track` : un nom
//! n'est pas un identifiant, et `track_id` garde la grammaire de l'ADR
//! 0007, où tout ce qui n'est pas décimal est `invalid_id`.
//!
//! **Le nom se résout quand l'opération se joue**, sur l'état que les
//! précédentes ont laissé : dans un lot, une piste qu'`add_track` vient de
//! poser se nomme dès l'opération suivante. La règle — un nom, une piste —
//! est celle du domaine (`Timeline::track_named`).

use serde_json::json;
use svarog_timeline::{Error, Timeline, TrackId};

use crate::error::adapter::{EXCLUSIVE_PARAMS, MISSING_TRACK};
use crate::error::{ToolError, tool_error};
use crate::tools::ids;

/// Une piste que l'appel désigne, jugée dans sa forme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TrackRef {
    /// Par son identifiant.
    Id(TrackId),
    /// Par son nom exact.
    Name(String),
}

/// Les deux noms d'une paire de champs : celui de l'identifiant, celui du
/// nom, tels que l'appel les écrit (`"track_id"` et `"track"`).
pub(crate) type Fields = (&'static str, &'static str);

/// Les champs `track_id` et `track` de la plupart des opérations.
pub(crate) const TRACK: Fields = ("track_id", "track");

impl TrackRef {
    /// La piste que désignent `id` ou `name`, l'un des deux exactement.
    ///
    /// # Errors
    ///
    /// `invalid_id` si `id` n'est pas décimal ; `exclusive_params` si les
    /// deux sont écrits ; `missing_track` si aucun ne l'est.
    pub(crate) fn read(
        id: Option<&str>,
        name: Option<String>,
        fields: Fields,
    ) -> Result<Self, ToolError> {
        let (id_field, name_field) = fields;
        match (id, name) {
            (Some(id), None) => Ok(Self::Id(ids::read(id, id_field)?)),
            (None, Some(name)) => Ok(Self::Name(name)),
            (Some(_), Some(_)) => Err(tool_error(
                EXCLUSIVE_PARAMS,
                format!("{id_field} et {name_field} désignent la même piste : l'un ou l'autre"),
            )
            .with_details(json!({ "parameter": name_field }))),
            (None, None) => Err(tool_error(
                MISSING_TRACK,
                format!("piste manquante : {id_field} ou {name_field}"),
            )
            .with_details(json!({ "parameter": id_field }))),
        }
    }

    /// L'identifiant de la piste sur `timeline` : tel quel, ou celui de la
    /// seule piste qui porte le nom.
    ///
    /// # Errors
    ///
    /// `unknown_track_name` et `ambiguous_track_name` du domaine. Un
    /// identifiant passe sans être cherché : c'est l'opération qui dit
    /// `unknown_track`, comme avant SV-430.
    pub(crate) fn resolve(&self, timeline: &Timeline) -> Result<TrackId, Error> {
        match self {
            Self::Id(id) => Ok(*id),
            Self::Name(name) => timeline.track_named(name),
        }
    }
}

#[cfg(test)]
mod tests;
