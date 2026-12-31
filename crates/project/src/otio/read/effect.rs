//! Les effets d'un clip : la vitesse, et tout ce qui n'en est pas.
//!
//! Le montage ne porte qu'un effet, la vitesse de lecture d'un clip
//! (`Clip::speed`), et OTIO l'écrit en `LinearTimeWarp.1` — `time_scalar` fois
//! la normale. Tout autre effet est nommé dans `dropped` et laissé : un
//! `FreezeFrame.1`, un effet maison d'un autre logiciel, tout ce qu'un
//! adaptateur propriétaire écrit sous un schéma à lui ne se devine pas, et en
//! tirer une vitesse au hasard d'un `time_scalar` changerait le montage sans le
//! dire. Combien un logiciel donné en écrit n'est pas mesuré ici, et aucun
//! fichier produit par Resolve, Premiere ou Kdenlive n'est passé par cette
//! exécution.
//!
//! Quatre décisions, chacune sur une mesure ou une règle :
//!
//! - la bibliothèque de référence ajoute `enabled` aux effets — mesuré,
//!   `"enabled": true` sur le `LinearTimeWarp.1` de notre export réécrit. Un
//!   effet que le fichier **désactive** n'est pas une vitesse : il est nommé,
//!   et le clip garde la sienne ;
//! - un **second** `LinearTimeWarp.1` est nommé, jamais composé avec le
//!   premier. Le montage a une vitesse par clip ; les multiplier ici mettrait
//!   dans un adaptateur une règle du domaine, que `Ratio` n'offre pas ;
//! - un `time_scalar` nul est refusé **ici**. Mesuré : `Ratio::new(0, 1)` est
//!   accepté par le domaine, qui admet le zéro comme proportion, et seule la
//!   division le refuse (`Timecode::checked_div` → `ZeroSpeed`). Un clip bâti
//!   dessus ne tomberait qu'au calcul de sa place, loin de sa cause. Le
//!   négatif, lui, est refusé par la construction du rapport ;
//! - un `time_scalar` qu'aucune fraction raisonnable n'écrit est refusé, non
//!   arrondi (`number.rs`, ADR 0003).
//!
//! **Limite connue, et c'est la seule de ce module.** `time_scalar` est le
//! seul flottant que l'export écrit, et il tient la fraction exacte à côté,
//! dans `metadata.svarog.speed` (`otio/track.rs`). Une vitesse dont le
//! dénominateur passe 1001 s'écrit donc en flottant qu'aucune fraction de
//! cette borne ne rend, et cette lecture la refuse au lieu de l'arrondir.
//! Aucune fixture n'en porte, et aucune commande de montage ne pose de
//! vitesse aujourd'hui — `Clip::speed` est un champ public. La lecture d'un
//! clip, qui vient après, lit la métadonnée : c'est là que l'exactitude de
//! nos propres fichiers se joue, pas ici.

use serde::Deserialize;
use serde_json::Number;
use svarog_timeline::{Error as TimelineError, Ratio};

use super::dropped::Dropped;
use super::number;
use super::schema::Schema;
use crate::error::Error;

/// Le seul effet que le montage porte.
const TIME_WARP: &str = "LinearTimeWarp";

/// La plus haute version de cet effet que cette lecture lit.
const READ_VERSION: u32 = 1;

/// Un effet d'un clip : son schéma, et les deux champs dont une vitesse
/// dépend.
#[derive(Debug, Deserialize)]
pub(super) struct Effect {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: String,
    /// Ajouté par `opentimelineio` 0.18.1 ; absent de notre export, qui
    /// n'écrit que des effets actifs.
    enabled: Option<bool>,
    /// La vitesse, `1` étant la normale.
    time_scalar: Option<Number>,
}

impl Effect {
    /// Le schéma déclaré, pour le nommer dans `dropped` sans le relire : un
    /// objet qui ne joue rien — un trou — n'a pas de vitesse à tirer de ses
    /// effets, et les nomme tous (`child.rs`).
    pub(super) fn schema(&self) -> &str {
        &self.schema
    }

    /// La vitesse que cet effet porte, `None` s'il n'en porte pas — un autre
    /// schéma, ou un effet que le fichier désactive.
    ///
    /// # Errors
    ///
    /// [`Error::OtioField`] si l'`OTIO_SCHEMA` n'est pas `Nom.version` ou si
    /// un `LinearTimeWarp.1` n'a pas de `time_scalar` ;
    /// [`Error::OtioSchemaTooNew`] si cet effet-là se dit d'une version plus
    /// récente ; [`Error::OtioInexactTime`] si son `time_scalar` n'est la
    /// fraction exacte d'aucun dénominateur raisonnable ;
    /// [`Error::OtioImportTime`] si la vitesse est nulle ou négative.
    fn warp(&self, at: &str) -> Result<Option<Ratio>, Error> {
        let schema = Schema::read(&self.schema, at)?;
        if schema.name != TIME_WARP {
            return Ok(None);
        }
        schema.at_most(READ_VERSION, at)?;
        if self.enabled == Some(false) {
            return Ok(None);
        }
        let scalar = self
            .time_scalar
            .as_ref()
            .ok_or_else(|| super::field_refusal(at, "champ « time_scalar » manquant"))?;
        let place = format!("{at}.time_scalar");
        let (num, den) = number::fraction(scalar, &place)?;
        let speed = Ratio::new(num, den).map_err(super::time::refusal(&place))?;
        if speed.num() == 0 {
            return Err(Error::OtioImportTime {
                at: place,
                source: TimelineError::ZeroSpeed,
            });
        }
        Ok(Some(speed))
    }
}

/// La vitesse que porte la liste des effets de l'objet lu à `at`, `None` si
/// aucun ne la porte — la vitesse du clip est alors celle du montage par
/// défaut. Tout effet qui n'est pas la vitesse retenue part dans `dropped`.
///
/// # Errors
///
/// Celles de [`Effect::warp`].
pub(super) fn speed(
    effects: &[Effect],
    at: &str,
    dropped: &mut Vec<Dropped>,
) -> Result<Option<Ratio>, Error> {
    let mut speed = None;
    for (index, effect) in effects.iter().enumerate() {
        let at = format!("{at}.effects[{index}]");
        match effect.warp(&at)? {
            Some(found) if speed.is_none() => speed = Some(found),
            _ => dropped.push(Dropped::effect(&at, &effect.schema)),
        }
    }
    Ok(speed)
}

#[cfg(test)]
mod tests;
