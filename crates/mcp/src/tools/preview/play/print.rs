//! Les deux empreintes d'une lecture (SV-412) : celle de l'image et celle
//! du son, tirées de la timeline écrite par une règle, pour qu'un geste
//! qui ne touche que le son ne réencode pas l'image, et réciproquement.
//!
//! **La règle retire, elle ne choisit pas.** Chaque empreinte part de
//! tout ce que le rendu lit, et n'en retire que ce que les tables
//! ci-dessous disent que son côté ne lit pas. Un champ que les tables ne
//! nomment pas — un champ ajouté au format demain — entre donc dans les
//! deux : une empreinte trop large coûte un rendu de trop, une empreinte
//! qui oublie un champ ferait lire un montage qui n'est plus le bon.
//!
//! Ce qui entre dans les deux, et pourquoi :
//! - la **durée** du montage : une piste audio plus longue que l'image
//!   la prolonge de noir, un calque texte tardif prolonge le son de
//!   silence ;
//! - les **réglages** : la cadence cale les pièces de son sur la trame ;
//! - la **position**, la **source**, la **vitesse**, l'état **actif** d'un
//!   clip, le **muet** d'une piste, les **transitions** (`xfade` sur
//!   l'image, `acrossfade` sur le son) ;
//! - les pistes de **sous-titres**, que le rendu refuse : leur refus vaut
//!   pour les deux.
//!
//! Un clip dont le média n'a pas de son ne sonne pas : il sort de
//! l'empreinte du son, sauf sur une piste qui porte une transition, où
//! un fondu croisé le mêle au son de son voisin.

use serde_json::{Map, Value};
use svarog_media::MediaIndex;
use svarog_timeline::{MediaId, Timecode};

pub(super) use self::piece::piece_print;

mod piece;

/// Ce qui distingue l'encodage de chaque côté dans son empreinte : le
/// changer doit changer le nom des fichiers déjà rendus (`take.rs`).
const FORMS: [(Side, &[u8]); 2] = [
    (Side::Picture, b"svarog-play/picture/h264-crf28-ultrafast/1"),
    (Side::Sound, b"svarog-play/sound/aac128/1"),
];

/// Ce qu'une empreinte lit du montage.
pub(super) struct Montage<'a> {
    /// La timeline écrite.
    pub(super) written: &'a Value,
    /// Sa durée.
    pub(super) duration: Timecode,
    /// L'index des médias.
    pub(super) media: &'a MediaIndex,
}

/// Le côté d'une lecture qu'une empreinte décrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    /// L'image montée, sans son.
    Picture,
    /// Le son mélangé, sans image.
    Sound,
}

/// Qui lit un champ ou une sorte de piste, quand ce n'est pas les deux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reader {
    /// L'image seule.
    Picture,
    /// Le son seul.
    Sound,
    /// Ni l'un ni l'autre : le rendu ne le lit pas.
    Neither,
}

/// Les champs d'une piste écrite que l'un des côtés ne lit pas.
const TRACK_FIELDS: [(&str, Reader); 7] = [
    ("name", Reader::Neither),
    ("locked", Reader::Neither),
    ("volume", Reader::Sound),
    // Le solo tait le son des autres pistes, il n'en cache pas l'image
    // (SV-413).
    ("solo", Reader::Sound),
    ("pan", Reader::Sound),
    ("duck", Reader::Sound),
    ("layers", Reader::Picture),
];

/// Les champs d'un clip écrit que l'un des côtés ne lit pas.
const CLIP_FIELDS: [(&str, Reader); 7] = [
    ("volume", Reader::Sound),
    ("pan", Reader::Sound),
    ("fade_in", Reader::Sound),
    ("fade_out", Reader::Sound),
    ("effects", Reader::Sound),
    ("transform", Reader::Picture),
    ("color", Reader::Picture),
];

/// Les sortes de piste qu'un seul côté lit.
const TRACK_KINDS: [(&str, Reader); 2] = [("Audio", Reader::Sound), ("Text", Reader::Picture)];

/// L'empreinte de `side` de `montage`, en hexadécimal : le nom de son
/// fichier.
///
/// # Errors
///
/// Ce que `serde_json` refuse d'écrire.
pub(super) fn fingerprint(montage: &Montage<'_>, side: Side) -> Result<String, serde_json::Error> {
    let mut hasher = blake3::Hasher::new();
    for (form_side, form) in FORMS {
        if form_side == side {
            hasher.update(form);
        }
    }
    let parts = [
        serde_json::to_vec(&montage.written["settings"])?,
        serde_json::to_vec(&montage.duration)?,
        serde_json::to_vec(&projected(&montage.written["tracks"], side, montage.media))?,
        serde_json::to_vec(montage.media)?,
    ];
    for part in parts {
        hasher.update(&part);
    }
    // Le master change le son et lui seul (SV-475) ; absent, il ne
    // change pas l'empreinte des montages d'avant lui.
    if side == Side::Sound
        && let Some(master) = montage.written.get("master")
    {
        hasher.update(&serde_json::to_vec(master)?);
    }
    Ok(hasher.finalize().to_hex()[..32].to_owned())
}

/// Ce que `side` lit de `tracks`, les pistes de la timeline écrite.
fn projected(tracks: &Value, side: Side, media: &MediaIndex) -> Value {
    let Some(tracks) = tracks.as_array() else {
        return tracks.clone();
    };
    let kept = tracks
        .iter()
        .filter(|track| reads(side, lookup(&TRACK_KINDS, &track["kind"])))
        .map(|track| projected_track(track, side, media))
        .collect();
    Value::Array(kept)
}

/// `track` sans ce que `side` ne lit pas, ses clips compris.
fn projected_track(track: &Value, side: Side, media: &MediaIndex) -> Value {
    let Some(fields) = track.as_object() else {
        return track.clone();
    };
    let mut kept = without(fields, &TRACK_FIELDS, side);
    let fading = fields
        .get("transitions")
        .and_then(Value::as_object)
        .is_some_and(|transitions| !transitions.is_empty());
    if let Some(clips) = fields.get("clips").and_then(Value::as_array) {
        let clips = clips
            .iter()
            .filter(|clip| side == Side::Picture || fading || sounds(clip, media))
            .map(|clip| {
                clip.as_object().map_or_else(
                    || clip.clone(),
                    |c| Value::Object(without(c, &CLIP_FIELDS, side)),
                )
            })
            .collect();
        kept.insert("clips".to_owned(), Value::Array(clips));
    }
    Value::Object(kept)
}

/// `fields` sans ceux que `table` dit que `side` ne lit pas.
fn without(
    fields: &Map<String, Value>,
    table: &[(&str, Reader)],
    side: Side,
) -> Map<String, Value> {
    fields
        .iter()
        .filter(|(name, _)| reads(side, lookup(table, &Value::String((*name).clone()))))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// Le lecteur que `table` donne à `name` ; `None` : les deux.
fn lookup(table: &[(&str, Reader)], name: &Value) -> Option<Reader> {
    let name = name.as_str()?;
    table
        .iter()
        .find_map(|(field, reader)| (*field == name).then_some(*reader))
}

/// `side` lit-il ce que `reader` lit ?
fn reads(side: Side, reader: Option<Reader>) -> bool {
    match reader {
        None => true,
        Some(Reader::Picture) => side == Side::Picture,
        Some(Reader::Sound) => side == Side::Sound,
        Some(Reader::Neither) => false,
    }
}

/// Le média du clip écrit `clip` a-t-il du son ? Un média que l'index ne
/// connaît pas compte comme sonore : le rendu le refusera, et l'empreinte
/// n'a pas à en juger.
fn sounds(clip: &Value, media: &MediaIndex) -> bool {
    serde_json::from_value::<MediaId>(clip["media"].clone())
        .ok()
        .and_then(|id| media.media_ref(id))
        .is_none_or(|known| known.audio_channels > 0)
}

#[cfg(test)]
pub(super) mod tests;
