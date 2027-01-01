//! Ce qu'un clip du fichier devient : un clip du montage, un calque texte, ou
//! rien.
//!
//! La place du clip est déjà lue (`track.rs`) ; reste ce qu'il joue. **C'est sa
//! référence qui tranche**, jamais la forme de sa métadonnée : un générateur
//! `svarog.text` porte un calque (`text.rs`), un fichier ou une référence
//! absente portent un média (`media.rs`). Les deux blocs de `metadata.svarog`
//! sont disjoints — `{id, media, speed}` contre `{text}` (obstacle mesuré,
//! `meta.rs`) —, et essayer l'un puis l'autre prendrait un calque pour un clip
//! en lui inventant un identifiant.
//!
//! **Un clip sans média et sans calque n'est pas porté.** Un clip du montage
//! joue un média, toujours (`svarog_timeline::Clip`) : sans identité, il n'y a
//! rien à jouer, et lui en inventer une donnerait un montage qui ne sort pas.
//! Le clip part alors dans `dropped`, où deux entrées disent les deux faits —
//! ce que la référence nommait, et que l'item lui-même n'est pas porté. La
//! place qu'il prenait reste tenue par le curseur : rien de ce qui le suit ne
//! bouge.
//!
//! **La vitesse exacte est celle de la métadonnée**, non celle de l'effet : un
//! `time_scalar` est un `f64`, et le montage porte une fraction. Les deux
//! coïncident sous notre plume — l'export écrit l'une depuis l'autre, et la
//! lecture d'un flottant est exacte ou refusée (`number.rs`). Sous une autre
//! plume elles peuvent diverger, et le piège est là : le curseur a posé ce qui
//! suit d'après l'effet (`track.rs`), le clip porte la fraction, et un trou peut
//! donc apparaître là où le fichier n'en montrait pas. La divergence est nommée
//! dans `dropped` plutôt que tranchée en silence.
//!
//! `enabled` se lit ici et non à la descente : le montage le porte tel quel, et
//! il ne change pas la place que le clip prend.

use serde::Deserialize;
use serde_json::Value;
use svarog_timeline::{Ratio, TextLayer, Timecode};

use super::dropped::Dropped;
use super::ids;
use super::media::Wanted;
use super::meta::{self, ClipMeta};
use super::mount::Mount;
use super::played::Played;
use super::reference::Source;
use super::stored::StoredClip;
use super::text;
use super::time::TimeRange;
use super::track::Placed;
use crate::error::Error;

/// Ce qu'un clip du fichier apporte au montage.
#[derive(Debug)]
pub(super) enum Kept {
    /// Un clip, à la place que la piste lui a donnée ; en boîte, il
    /// pèse dix fois un calque depuis ses effets et ses images clés.
    Clip(Box<StoredClip>),
    /// Un calque texte, à la place que sa métadonnée porte — celle de la
    /// piste n'en est qu'une redite (`text.rs`) ; en boîte, lui aussi,
    /// depuis ses gestes et le contour de son fond (SV-427).
    Layer(Box<TextLayer>),
    /// Rien : ni média à jouer, ni calque à poser.
    Nothing,
}

/// Les champs d'un clip que sa place n'a pas lus.
#[derive(Debug, Deserialize)]
struct Fields {
    /// Le schéma déclaré, pour nommer le clip dans `dropped` sans le relire.
    #[serde(rename = "OTIO_SCHEMA")]
    schema: String,
    #[serde(default)]
    metadata: Value,
    /// Le montage le porte tel quel ; absent, le clip joue.
    enabled: Option<bool>,
}

/// Ce que le clip `placed` apporte au montage.
///
/// # Errors
///
/// [`Error::OtioField`] si un champ du clip n'a pas le type attendu, si sa
/// carte de références nomme une clé absente, ou si sa métadonnée n'est pas
/// celle de la référence qu'il porte ; [`Error::OtioSchemaTooNew`] si sa
/// référence se dit d'une version plus récente que celle qui est lue ;
/// [`Error::OtioInexactTime`] et [`Error::OtioImportTime`] pour les instants de
/// sa référence.
pub(super) fn kept(placed: &Placed<'_>, mount: &mut Mount<'_>) -> Result<Kept, Error> {
    let at = placed.place.as_str();
    let fields = Fields::deserialize(placed.object).map_err(|source| Error::OtioField {
        at: at.to_owned(),
        source,
    })?;
    let references = Played::deserialize(placed.object).map_err(|source| Error::OtioField {
        at: at.to_owned(),
        source,
    })?;
    match references.source(at, &mut mount.dropped)? {
        Source::Generator { kind } => layer(kind, &fields, at, mount),
        Source::File { url, available } => {
            frame(available, at, &mut mount.dropped)?;
            clip(Some(url), placed, &fields, mount)
        }
        Source::Nothing => clip(None, placed, &fields, mount),
    }
}

/// Le calque que le générateur `kind` du clip lu à `at` porte, ou rien : un
/// générateur d'un autre logiciel, et le nôtre sans son calque, ne laissent pas
/// un clip derrière eux.
fn layer(kind: &str, fields: &Fields, at: &str, mount: &mut Mount<'_>) -> Result<Kept, Error> {
    let Some(layer) = text::layer(kind, &fields.metadata, at, &mut mount.dropped)? else {
        mount.dropped.push(Dropped::item(at, &fields.schema));
        return Ok(Kept::Nothing);
    };
    Ok(Kept::Layer(Box::new(layer)))
}

/// Le clip que `placed` porte, son média résolu depuis `url` et depuis ce que
/// sa métadonnée nomme.
fn clip(
    url: Option<&str>,
    placed: &Placed<'_>,
    fields: &Fields,
    mount: &mut Mount<'_>,
) -> Result<Kept, Error> {
    let at = placed.place.as_str();
    let meta = meta::block::<ClipMeta>(&fields.metadata, at)?;
    let wanted = Wanted {
        url,
        named: meta.as_ref().map(|meta| meta.media),
    };
    let Some(media) = mount.medias.identity(wanted, at, &mut mount.dropped) else {
        mount.dropped.push(Dropped::item(at, &fields.schema));
        return Ok(Kept::Nothing);
    };
    Ok(Kept::Clip(Box::new(StoredClip {
        id: ids::identifier(meta.as_ref().map(|meta| meta.id), &mut mount.ids)?,
        media: ids::written(media)?,
        source: placed.source,
        position: placed.at,
        speed: speed(meta.as_ref(), placed, &mut mount.dropped),
        enabled: fields.enabled.unwrap_or(true),
        volume: meta.as_ref().map(|meta| meta.volume).unwrap_or_default(),
        fade_in: meta.as_ref().map_or(Timecode::ZERO, |meta| meta.fade_in),
        fade_out: meta.as_ref().map_or(Timecode::ZERO, |meta| meta.fade_out),
        pan: meta.as_ref().map(|meta| meta.pan).unwrap_or_default(),
        effects: meta.as_ref().map(|meta| meta.effects).unwrap_or_default(),
        color: meta.as_ref().map(|meta| meta.color).unwrap_or_default(),
        motion: carried(meta.as_ref(), |meta| &meta.motion),
        video_effects: carried(meta.as_ref(), |meta| &meta.video_effects),
        reverse: meta.as_ref().is_some_and(|meta| meta.reverse),
        freeze: meta.as_ref().is_some_and(|meta| meta.freeze),
        extension_effects: carried(meta.as_ref(), |meta| &meta.extension_effects),
        stabilization: carried(meta.as_ref(), |meta| &meta.stabilization),
        transform: meta.map(|meta| meta.transform).unwrap_or_default(),
    })))
}

/// Ce que la métadonnée `meta` porte sous `pick`, ou sa valeur neutre
/// d'un clip qui n'en a pas.
fn carried<T: Clone + Default>(meta: Option<&ClipMeta>, pick: impl Fn(&ClipMeta) -> &T) -> T {
    meta.map(pick).cloned().unwrap_or_default()
}

/// La vitesse du clip : la fraction de sa métadonnée quand le fichier la porte,
/// celle que ses effets disent sinon.
///
/// Les deux divergent sous une autre plume que la nôtre, et la divergence est
/// nommée : le curseur a posé ce qui suit d'après l'effet, non d'après cette
/// fraction (en-tête de ce module).
fn speed(meta: Option<&ClipMeta>, placed: &Placed<'_>, dropped: &mut Vec<Dropped>) -> Ratio {
    let Some(meta) = meta else {
        return placed.speed;
    };
    if meta.speed != placed.speed {
        // Ce n'est pas le champ `effects` qui est perdu : il a été porté, et
        // c'est même lui qui a posé tout ce qui suit le clip. Ce qui est perdu
        // est la vitesse qu'il nommait, que la fraction de la métadonnée
        // remplace.
        dropped.push(Dropped::speed(&placed.place, placed.speed));
    }
    meta.speed
}

/// Nomme le repère du média quand il ne part pas de zéro.
///
/// `available_range.start_time` dit où commence ce que le média offre, et le
/// `source_range` d'un clip est dans ce repère-là. Notre export écrit toujours
/// un repère qui part de zéro (`otio/track.rs`), et cette lecture prend donc le
/// `source_range` pour du temps média depuis le début du fichier. Un repère
/// décalé — Premiere en écrit — déplacerait ce que le clip joue ; le dire est
/// tout ce que cette lecture peut faire, le porter appartient à SV-332.
///
/// # Errors
///
/// [`Error::OtioInexactTime`] et [`Error::OtioImportTime`] pour l'instant lu.
fn frame(available: Option<&TimeRange>, at: &str, dropped: &mut Vec<Dropped>) -> Result<(), Error> {
    let Some(range) = available else {
        return Ok(());
    };
    if range.start(&format!("{at}.available_range"))? != Timecode::ZERO {
        dropped.push(Dropped::field(at, "available_range.start_time"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
