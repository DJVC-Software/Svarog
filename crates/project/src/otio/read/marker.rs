//! `Marker.2` relu : un instant du montage, son libellé, sa teinte, sa note.
//!
//! OTIO accroche un marqueur à n'importe quel item ; un marqueur svarog
//! appartient à la **timeline**, toutes pistes confondues. C'est donc la pile
//! racine qui les porte, là où l'export les met (`otio/marker.rs`) et là où
//! `otiotool` les dit « global » ; ceux d'un clip, d'un trou ou d'une piste ne
//! sont pas portés, et `child.rs` et `track.rs` les nomment déjà.
//!
//! **La version est 2, et c'est mesuré** (SV-117, obstacle 4) : la
//! bibliothèque de référence réécrit nos marqueurs en `Marker.2` avec
//! `"color": "PURPLE"`, une chaîne. Un `Marker.3` est refusé tant que personne
//! n'a dit ce qu'il porte de plus — une montée annoncée en amont range la
//! teinte dans un objet `Color.1`, et la lire comme un nom rendrait un
//! marqueur d'une autre couleur.
//!
//! Trois pertes, et pourquoi elles ne sont pas des refus :
//!
//! - **un marqueur du montage est un instant.** `marked_range.start_time` est
//!   cet instant ; une durée non nulle — ce qu'un marqueur étendu de Resolve
//!   porte — n'a pas d'équivalent et se nomme. Refuser le fichier pour cela
//!   perdrait le marqueur entier là où seule son étendue manque ;
//! - **une teinte que le montage ne nomme pas devient blanche**, nommée dans
//!   `dropped`. Les huit teintes svarog sont toutes des noms d'OTIO, mais OTIO
//!   en a d'autres — `PINK`, `MAGENTA`, `BLACK` — qu'aucune ne rend ; les
//!   rapprocher d'une voisine changerait ce que le marqueur signifie pour qui
//!   l'a posé, et un marqueur blanc vaut mieux qu'un marqueur perdu. Une teinte
//!   qui n'est même pas un nom ne fait pas exception : la couleur d'un marqueur
//!   ne vaut pas le refus d'un montage ;
//! - **une note vide n'est pas une note.** L'export écrit `comment: ""` du
//!   marqueur qui n'en a pas, et `Some("")` ne revient donc pas. C'est le seul
//!   écart que l'obstacle 1 prédise **sur les marqueurs** d'un montage qui porte
//!   tout ; l'aller-retour en a un second, ailleurs, que la livraison assume
//!   aussi — l'index des médias, que le format ne porte pas
//!   (`tests/round_trip/rich.rs`).
//!
//! L'identifiant vient de `metadata.svarog.id`, que le tiers préserve
//! (obstacle 5). Un fichier qui n'en a pas rend un marqueur **sans**
//! identifiant : en donner un ici demanderait de connaître tous ceux que le
//! fichier porte, ce que seul l'assemblage voit.
//!
//! Les marqueurs sont **parallèles**, comme les pistes d'une pile : en perdre
//! un n'en déplace aucun autre. Un objet qui n'est pas un marqueur est donc
//! nommé et laissé, sans refus — l'inverse de la règle d'une piste, où ce qui
//! n'est pas porté tient la place qu'il déclare (`child.rs`).

use serde::Deserialize;
use serde_json::Value;
use svarog_timeline::{MarkerColor, MarkerId, Timecode};

use super::dropped::{self, Dropped};
use super::meta;
use super::schema::Schema;
use super::time::TimeRange;
use crate::error::Error;

/// Le seul nom qu'un marqueur porte.
const NAME: &str = "Marker";

/// La plus haute version de marqueur que cette lecture lit.
const READ_VERSION: u32 = 2;

/// Un marqueur lu : ce que le fichier en porte, avant que l'assemblage ne lui
/// donne ce qu'il ne porte pas.
#[derive(Debug)]
pub(super) struct Marked {
    /// L'identifiant du montage qui l'a écrit, quand le fichier le porte.
    pub(super) id: Option<MarkerId>,
    /// L'instant marqué.
    pub(super) at: Timecode,
    /// Le libellé, vide si le fichier n'en donne pas.
    pub(super) label: String,
    /// La teinte, blanche par défaut.
    pub(super) color: MarkerColor,
    /// La note, absente quand le fichier n'en porte pas ou qu'elle est vide.
    pub(super) note: Option<String>,
}

/// Ce qu'OTIO ne porte pas d'un marqueur : son identifiant.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct MarkerMeta {
    /// L'identifiant du marqueur dans le montage qui l'a écrit.
    id: MarkerId,
}

/// Les champs d'un `Marker.2` dont la lecture dépend.
#[derive(Debug, Deserialize)]
struct Fields {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: String,
    #[serde(default)]
    metadata: Value,
    /// Le libellé : OTIO n'en fait pas un champ obligatoire.
    #[serde(default)]
    name: String,
    /// La teinte, lue en valeur libre : un nom sous les deux plumes mesurées,
    /// et ce qui n'en est pas un ne vaut pas le refus du montage.
    #[serde(default)]
    color: Value,
    marked_range: Option<TimeRange>,
    /// La note, vide sous notre plume quand le marqueur n'en a pas.
    #[serde(default)]
    comment: String,
}

/// Les marqueurs que porte la composition lue à `at`.
///
/// # Errors
///
/// [`Error::OtioField`] si `markers` n'est pas une liste, si un marqueur n'a
/// pas de `marked_range` ou si un de ses champs n'a pas le type attendu ;
/// [`Error::OtioSchemaTooNew`] si un marqueur se dit d'une version plus
/// récente que celle qui est lue ; [`Error::OtioInexactTime`] et
/// [`Error::OtioImportTime`] pour l'instant qu'il porte.
pub(super) fn markers(
    object: &Value,
    at: &str,
    dropped: &mut Vec<Dropped>,
) -> Result<Vec<Marked>, Error> {
    let written = match object.get("markers") {
        None => return Ok(Vec::new()),
        Some(Value::Array(markers)) => markers,
        Some(_) => {
            return Err(super::field_refusal(
                at,
                "champ « markers » n'est pas une liste",
            ));
        }
    };
    let mut read = Vec::with_capacity(written.len());
    for (index, object) in written.iter().enumerate() {
        let at = format!("{at}.markers[{index}]");
        if let Some(marker) = marker(object, &at, dropped)? {
            read.push(marker);
        }
    }
    Ok(read)
}

/// Le marqueur lu à `at`, ou `None` si cet objet n'en est pas un.
fn marker(object: &Value, at: &str, dropped: &mut Vec<Dropped>) -> Result<Option<Marked>, Error> {
    let fields = Fields::deserialize(object).map_err(|source| Error::OtioField {
        at: at.to_owned(),
        source,
    })?;
    let schema = Schema::read(&fields.schema, at)?;
    if schema.name != NAME {
        dropped.push(Dropped::item(at, &fields.schema));
        return Ok(None);
    }
    schema.at_most(READ_VERSION, at)?;
    fields.marked(at, dropped).map(Some)
}

impl Fields {
    /// Le marqueur que ces champs portent.
    fn marked(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Marked, Error> {
        let range = self
            .marked_range
            .as_ref()
            .ok_or_else(|| super::field_refusal(at, "champ « marked_range » manquant"))?;
        let place = format!("{at}.marked_range");
        if range.duration(&place)? != Timecode::ZERO {
            dropped.push(Dropped::field(at, "marked_range.duration"));
        }
        Ok(Marked {
            id: meta::block::<MarkerMeta>(&self.metadata, at)?.map(|meta| meta.id),
            at: range.start(&place)?,
            label: self.name.clone(),
            color: self.hue(at, dropped),
            note: self.note(),
        })
    }

    /// La teinte : l'un des huit noms communs au format et au montage, blanche
    /// sinon, et la perte nommée quand le champ portait quelque chose.
    fn hue(&self, at: &str, dropped: &mut Vec<Dropped>) -> MarkerColor {
        if let Some(named) = self.color.as_str()
            && let Some(hue) = hue_named(named)
        {
            return hue;
        }
        dropped::note_if_set(at, "color", &self.color, dropped);
        MarkerColor::White
    }

    /// La note, absente si elle est vide : c'est ce que l'export écrit d'un
    /// marqueur sans note, et rien ne distingue les deux dans le fichier.
    fn note(&self) -> Option<String> {
        if self.comment.is_empty() {
            return None;
        }
        Some(self.comment.clone())
    }
}

/// La teinte du montage que `named` nomme.
fn hue_named(named: &str) -> Option<MarkerColor> {
    match named {
        "RED" => Some(MarkerColor::Red),
        "ORANGE" => Some(MarkerColor::Orange),
        "YELLOW" => Some(MarkerColor::Yellow),
        "GREEN" => Some(MarkerColor::Green),
        "CYAN" => Some(MarkerColor::Cyan),
        "BLUE" => Some(MarkerColor::Blue),
        "PURPLE" => Some(MarkerColor::Purple),
        "WHITE" => Some(MarkerColor::White),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
