//! Un calque texte en `Clip.1` sur un `GeneratorReference.1` : une perte
//! partielle, documentée.
//!
//! OTIO n'a pas de titre. Ce qu'il a de plus proche est un clip dont la
//! référence n'est pas un fichier mais un générateur, nommé par
//! `generator_kind` — ici `svarog.text` — qu'aucun éditeur du marché ne
//! sait rendre : Resolve, Kdenlive et Premiere y voient un clip à la
//! bonne place, de la bonne durée, nommé par son texte, et sans image. Ce
//! qui fait le calque — texte, police, corps, couleurs, contour, fond,
//! alignement, ancre, position — est dans `metadata.svarog.text`, tel que
//! le fichier `.svarog` l'écrit : rien n'est perdu pour qui relit (SV-117),
//! tout l'est pour qui rend. `source_range` part de zéro, un générateur n'a
//! pas de début propre.

use serde_json::Value;
use svarog_timeline::TextLayer;

use super::item::{Clip, Item, MediaReference};
use super::time::TimeRange;
use super::track::Placed;
use super::{Context, metadata};
use crate::error::Error;

/// Ce qu'OTIO ne porte pas d'un calque : le calque entier.
#[derive(serde::Serialize)]
struct TextMeta<'a> {
    text: &'a TextLayer,
}

/// Le calque `layer`, à sa place sur la piste.
///
/// # Errors
///
/// [`Error::OtioTime`] si sa durée ne tient pas sur la grille.
pub(super) fn clip(layer: &TextLayer, ctx: &Context<'_>) -> Result<Placed, Error> {
    let source_range = TimeRange::from_zero(layer.range.duration(), ctx.grid)
        .map_err(|source| Error::OtioTime { source })?;
    let item = Item::Clip(Box::new(Clip {
        schema: Clip::SCHEMA,
        metadata: metadata(TextMeta { text: layer })?,
        name: layer.content().to_owned(),
        source_range,
        effects: Vec::new(),
        markers: Vec::new(),
        enabled: true,
        media_reference: MediaReference::Generator {
            schema: MediaReference::GENERATOR,
            metadata: Value::Object(serde_json::Map::new()),
            name: layer.content().to_owned(),
            available_range: None,
            generator_kind: "svarog.text",
            parameters: Value::Object(serde_json::Map::new()),
        },
    }));
    Ok(Placed {
        range: layer.range,
        transition: None,
        item,
    })
}
