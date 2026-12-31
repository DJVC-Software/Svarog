//! `seen` : ce que le client a lu du clip dont il déplace une borne d'un
//! écart relatif, et des membres de son groupe de liens (SV-273).
//!
//! `trim`, `slip` et `slide` prennent un écart, que le client calcule
//! d'après sa lecture. Si une autre session a changé le clip entre-temps,
//! l'écart s'applique à une autre borne et l'écriture réussit sur une
//! valeur fausse. `seen` recopie de l'entrée du clip dans
//! `timeline_inspect` ses quatre valeurs de temps, et `timeline_edit` les
//! compare au clip sous le verrou de l'écriture (`edit/stale.rs`).
//!
//! Les quatre, et non la seule borne que l'opération déplace : une borne
//! par opération ferait trois grammaires d'un champ, et ce que le client
//! montre d'un clip, ce sont les quatre.
//!
//! **Les membres du groupe.** `trim` et `slip` déplacent chaque membre du
//! groupe de liens du même écart : `links` dit ce que le client en a lu,
//! chacun par son identifiant et ses quatre valeurs. Absent, il dit un clip
//! lu seul : un lien posé depuis la lecture est alors un groupe changé.
//!
//! **`"num/den"` seulement.** Chaque valeur recopie un champ `x` de
//! `timeline_inspect`. Sa forme à l'horloge est celle de `x_display`,
//! tronquée au millième, que l'ADR 0007 n'accepte jamais en entrée : à
//! 24 i/s, `1/24` s'y écrit `00:00:00.041`, relu `41/1000`, et la garde
//! dirait changé un clip intact à chaque nouvel essai. `invalid_time` la
//! refuse.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_timeline::{ClipId, Timecode};

use crate::error::adapter::INVALID_TIME;
use crate::error::{ToolError, tool_error};
use crate::tools::{ids, time};

/// Paramètre `seen` : le clip tel que le client l'a lu.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SeenParams {
    /// `position` du clip lue dans `timeline_inspect`, en `"num/den"`
    /// seulement : jamais `position_display`.
    position: String,
    /// `duration` du clip sur la piste, vitesse comprise, lue de même.
    duration: String,
    /// `source` du clip, lue de même : son `start` et sa `duration`.
    source: SeenSourceParams,
    /// Les autres clips du groupe de liens du clip, ceux qui portent son
    /// `link_group_id`, chacun lu de même. Absent ou vide si le clip
    /// n'était pas lié.
    #[serde(default)]
    links: Vec<SeenLinkParams>,
}

/// Un autre membre du groupe, tel que le client l'a lu.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SeenLinkParams {
    /// Le membre, forme décimale de son identifiant.
    clip_id: String,
    /// Sa `position`, en `"num/den"`.
    position: String,
    /// Sa `duration` sur la piste.
    duration: String,
    /// Sa `source` : son `start` et sa `duration`.
    source: SeenSourceParams,
}

/// La part de média que le client a lue d'un clip.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SeenSourceParams {
    /// `source.start` du clip.
    start: String,
    /// `source.duration` du clip.
    duration: String,
}

/// Les quatre valeurs de temps d'un clip, ses chaînes jugées.
///
/// Égales à d'autres si elles disent les mêmes instants, quelle que soit
/// leur base : `"2/1"` lu comme `"50/25"`, c'est l'égalité des
/// [`Timecode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tools::timeline::edit) struct Times {
    /// Où le clip commence sur sa piste.
    pub(in crate::tools::timeline::edit) position: Timecode,
    /// Ce qu'il dure sur sa piste.
    pub(in crate::tools::timeline::edit) duration: Timecode,
    /// Où la part jouée commence dans le média.
    pub(in crate::tools::timeline::edit) source_start: Timecode,
    /// Ce qu'elle dure dans le média.
    pub(in crate::tools::timeline::edit) source_duration: Timecode,
}

/// Ce que le client a lu : le clip, et les autres membres de son groupe
/// par identifiant croissant, aucun s'il était seul.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tools::timeline::edit) struct Seen {
    /// Le clip que l'opération nomme.
    pub(in crate::tools::timeline::edit) clip: Times,
    /// Les autres membres, tels que nommés : un membre nommé deux fois
    /// l'est deux fois, et ne décrit aucun groupe.
    pub(in crate::tools::timeline::edit) links: Vec<(ClipId, Times)>,
}

/// Les chemins sous lesquels un temps mal écrit est refusé.
struct Paths {
    position: &'static str,
    duration: &'static str,
    start: &'static str,
    source_duration: &'static str,
}

/// Les chemins du clip nommé.
const CLIP: Paths = Paths {
    position: "seen.position",
    duration: "seen.duration",
    start: "seen.source.start",
    source_duration: "seen.source.duration",
};

/// Les chemins d'un membre.
const LINK: Paths = Paths {
    position: "seen.links.position",
    duration: "seen.links.duration",
    start: "seen.links.source.start",
    source_duration: "seen.links.source.duration",
};

/// `seen` jugé, s'il est donné.
///
/// # Errors
///
/// `invalid_time` sur la première valeur mal écrite ou écrite à l'horloge,
/// nommée par son chemin (`seen.source.start`, `seen.links.position`) ;
/// `invalid_id` sur un membre mal nommé (`seen.links.clip_id`).
pub(in crate::tools::timeline::edit) fn read(
    seen: Option<SeenParams>,
) -> Result<Option<Seen>, ToolError> {
    let Some(seen) = seen else {
        return Ok(None);
    };
    let clip = times(&seen.position, &seen.duration, &seen.source, &CLIP)?;
    let mut links = seen
        .links
        .iter()
        .map(|link| {
            let member = ids::read(&link.clip_id, "seen.links.clip_id")?;
            Ok((
                member,
                times(&link.position, &link.duration, &link.source, &LINK)?,
            ))
        })
        .collect::<Result<Vec<_>, ToolError>>()?;
    links.sort_by_key(|&(member, _)| member);
    Ok(Some(Seen { clip, links }))
}

/// Les quatre valeurs d'un clip lu, chacune refusée sous son chemin.
fn times(
    position: &str,
    duration: &str,
    source: &SeenSourceParams,
    paths: &Paths,
) -> Result<Times, ToolError> {
    Ok(Times {
        position: exact(position, paths.position)?,
        duration: exact(duration, paths.duration)?,
        source_start: exact(&source.start, paths.start)?,
        source_duration: exact(&source.duration, paths.source_duration)?,
    })
}

/// L'instant qu'écrit `text` en `"num/den"`, la forme que
/// `timeline_inspect` écrit sans perte.
fn exact(text: &str, parameter: &'static str) -> Result<Timecode, ToolError> {
    // Seule la barre oblique est celle du rationnel, comme dans
    // `time::read` : l'horloge et les secondes décimales (ADR 0020) sont
    // des écritures que `timeline_inspect` ne rend pas.
    if !text.contains('/') {
        return Err(tool_error(
            INVALID_TIME,
            format!("temps « {text} » : seen n'admet que « num/den »"),
        )
        .with_details(json!({ "parameter": parameter })));
    }
    time::read(text, parameter)
}
