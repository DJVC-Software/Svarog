//! Un clip sur un générateur `svarog.text` : le calque que sa métadonnée
//! porte.
//!
//! OTIO n'a pas de titre. L'export en fait un clip dont la référence est un
//! générateur nommé `svarog.text`, et met le calque entier — texte, style,
//! ancre, place — dans `metadata.svarog.text`, sous la forme du fichier
//! `.svarog` (`otio/text.rs`). Mesuré (SV-117, obstacle 5) : la bibliothèque de
//! référence préserve cette métadonnée verbatim, si bien qu'un calque revient
//! **intact** d'un aller-retour par un logiciel tiers, alors qu'aucun éditeur
//! du marché ne sait le rendre.
//!
//! **La place d'un calque vient de la métadonnée seule.** L'export écrit un
//! `source_range` qui part de zéro — un générateur n'a pas de début propre —, et
//! c'est mesuré : le calque « Tiers inférieur » a `source_range.start_time = 0`
//! et `metadata.svarog.text.range.start = "2/1"`. Le curseur de la piste pose
//! bien le clip au même endroit, les trous que l'export écrit devant lui l'y
//! menant, mais cette place-là est une redite. Le calque ne se lit qu'ici : une
//! durée sans son texte, son style et son ancre ne fait pas un calque, et rien
//! ne se prend à moitié dans la métadonnée et à moitié dans le fichier.
//!
//! Le nom du générateur est **recopié** ici plutôt que partagé avec l'export :
//! si l'un change, l'autre doit tomber, parce qu'un fichier déjà écrit porte
//! l'ancien nom.
//!
//! Un générateur qui n'est pas le nôtre — la mire ou l'aplat de couleur d'un
//! autre logiciel — et le nôtre sans son calque ne sont pas des refus : le clip
//! revient sans calque, le générateur est nommé dans `dropped`, et rien n'est
//! inventé. Un aplat n'a ni texte, ni police, ni ancre à supposer, et refuser
//! le fichier perdrait tout un montage pour un clip que le montage ne porte
//! pas.
//!
//! Ce que la métadonnée porte est en revanche jugé par le domaine : un texte
//! trop long, une position hors de l'image, un champ inconnu sont des refus
//! (`timeline/text_layer.rs`). Un texte OTIO est une entrée externe, et les
//! règles d'un calque ne s'assouplissent pas parce qu'il arrive par là.

use serde_json::Value;
use svarog_timeline::TextLayer;

use super::dropped::Dropped;
use super::meta::{self, TextMeta};
use crate::error::Error;

/// Le générateur dont l'export nomme un calque.
const GENERATOR: &str = "svarog.text";

/// Le calque du clip lu à `at`, dont la référence nomme le générateur
/// `generator` et dont `metadata` est la métadonnée.
///
/// `at` est la place du **clip** : c'est lui qui revient sans son calque, et
/// c'est sa métadonnée qui le portait.
///
/// # Errors
///
/// [`Error::OtioField`] si `metadata.svarog` porte un calque que le domaine
/// refuse — texte trop long, position hors de l'image, champ inconnu — ou si
/// elle n'est pas la métadonnée d'un calque.
pub(super) fn layer(
    generator: &str,
    metadata: &Value,
    at: &str,
    dropped: &mut Vec<Dropped>,
) -> Result<Option<TextLayer>, Error> {
    if generator == GENERATOR
        && let Some(meta) = meta::block::<TextMeta>(metadata, at)?
    {
        return Ok(Some(meta.text));
    }
    dropped.push(Dropped::generator(at, generator));
    Ok(None)
}

#[cfg(test)]
mod tests;
