//! L'empreinte d'un morceau de l'image (SV-449) : ce que l'image lit de
//! la timeline, réduit à ce qui touche l'intervalle du morceau.
//!
//! **La même règle que l'image entière, puis un filtre par intervalle.**
//! L'image d'un morceau part de l'empreinte de l'image (`print.rs`), qui
//! retire ce que l'image ne lit pas, puis ne garde, de chaque piste, que
//! les clips, les calques et les fondus qui partagent un instant avec le
//! morceau. Le reste de la piste — muet, sorte, tout champ futur — entre
//! tel quel : une empreinte trop large coûte un rendu de trop.
//!
//! Ce qui en sort, et pourquoi c'est sans risque :
//! - un clip hors du morceau : le rendu d'un intervalle n'en compile
//!   aucune pièce (`render/compile/window.rs`). Les poignées qu'un fondu
//!   prend aux clips voisins ne débordent pas : aucune borne de morceau
//!   ne traverse un fondu (`cuts.rs`), si bien qu'un fondu qui touche le
//!   morceau y est entier, et ses deux clips avec lui ;
//! - la **durée** du montage : le rendu d'un intervalle n'en lit que la
//!   borne. Un plan ajouté à la fin ne refait pas les morceaux d'avant ;
//! - les médias que le morceau ne montre pas, et le **proxy** de ceux
//!   qu'il montre : le rendu ouvre la source, jamais un proxy (SV-056).
//!   Un proxy fini, une importation ne refont aucun morceau.
//!
//! L'intervalle, lui, entre : deux morceaux identiques à deux instants ne
//! se confondent pas.

use std::collections::{BTreeSet, HashSet};

use serde_json::{Map, Value};
use svarog_timeline::{MediaId, TimeRange, Timeline};

use super::{Montage, Side, projected};

/// Ce qui distingue l'encodage d'un morceau : le changer doit changer le
/// nom des morceaux déjà rendus.
const FORM: &[u8] = b"svarog-play/piece/h264-crf28-ultrafast/1";

/// Ce qui touche un morceau, sous la forme écrite de chacun.
#[derive(Debug, Default)]
struct Touching {
    clips: HashSet<Value>,
    layers: HashSet<Value>,
    cuts: HashSet<String>,
    media: BTreeSet<MediaId>,
}

/// L'empreinte du morceau `range` de l'image de `montage`, dont
/// `timeline` est la forme relue, en hexadécimal : le nom de son fichier.
///
/// # Errors
///
/// Ce que `serde_json` refuse d'écrire.
pub(in super::super) fn piece_print(
    montage: &Montage<'_>,
    timeline: &Timeline,
    range: TimeRange,
) -> Result<String, serde_json::Error> {
    let touching = Touching::of(timeline, range)?;
    let tracks = projected(&montage.written["tracks"], Side::Picture, montage.media);
    let tracks: Vec<Value> = tracks
        .as_array()
        .map(|tracks| tracks.iter().map(|track| touching.kept(track)).collect())
        .unwrap_or_default();
    let mut hasher = blake3::Hasher::new();
    hasher.update(FORM);
    let parts = [
        serde_json::to_vec(&montage.written["settings"])?,
        serde_json::to_vec(&range)?,
        serde_json::to_vec(&tracks)?,
        serde_json::to_vec(&touching.shown(montage)?)?,
    ];
    for part in parts {
        hasher.update(&part);
    }
    Ok(hasher.finalize().to_hex()[..32].to_owned())
}

impl Touching {
    /// Ce que `timeline` montre dans `range`.
    fn of(timeline: &Timeline, range: TimeRange) -> Result<Self, serde_json::Error> {
        let mut touching = Self::default();
        for track in timeline.tracks() {
            for clip in track.clips_in(range) {
                touching.clips.insert(serde_json::to_value(clip.id)?);
                touching.media.insert(clip.media);
            }
            for layer in track.layers().filter(|layer| layer.range.overlaps(&range)) {
                touching.layers.insert(serde_json::to_value(layer.id)?);
            }
            let fades = track.transitions().iter().filter(|(cut, transition)| {
                // Une emprise qui ne se calcule pas entre : le rendu la
                // refusera, et l'empreinte n'a pas à en juger.
                transition
                    .footprint(**cut)
                    .map_or(true, |reach| reach.overlaps(&range))
            });
            for (cut, _) in fades {
                if let Value::String(key) = serde_json::to_value(cut)? {
                    touching.cuts.insert(key);
                }
            }
        }
        Ok(touching)
    }

    /// La piste écrite `track`, ses clips, calques et fondus réduits à
    /// ceux qui touchent le morceau.
    fn kept(&self, track: &Value) -> Value {
        let Some(fields) = track.as_object() else {
            return track.clone();
        };
        let mut kept = fields.clone();
        for (name, ids) in [("clips", &self.clips), ("layers", &self.layers)] {
            if let Some(items) = fields.get(name).and_then(Value::as_array) {
                let touching = items.iter().filter(|item| ids.contains(&item["id"]));
                kept.insert(name.to_owned(), Value::Array(touching.cloned().collect()));
            }
        }
        if let Some(cuts) = fields.get("transitions").and_then(Value::as_object) {
            let touching: Map<String, Value> = cuts
                .iter()
                .filter(|(cut, _)| self.cuts.contains(*cut))
                .map(|(cut, transition)| (cut.clone(), transition.clone()))
                .collect();
            kept.insert("transitions".to_owned(), Value::Object(touching));
        }
        Value::Object(kept)
    }

    /// Les médias que le morceau montre, sans leur proxy.
    fn shown(&self, montage: &Montage<'_>) -> Result<Vec<Value>, serde_json::Error> {
        let mut shown = Vec::new();
        for id in &self.media {
            let mut entry = serde_json::to_value(montage.media.entry(*id))?;
            if let Some(fields) = entry.as_object_mut() {
                fields.remove("proxy");
                // Une analyse finie change l'image d'un clip stabilisé
                // (SV-522) : le morceau rendu avant elle ne sert plus.
                let steadied: Vec<i32> = (1..=10)
                    .filter(|shakiness| montage.media.steadied(*id, *shakiness).is_some())
                    .collect();
                if !steadied.is_empty() {
                    fields.insert("steadied".to_owned(), serde_json::json!(steadied));
                }
            }
            shown.push(serde_json::json!([id, entry]));
        }
        Ok(shown)
    }
}

#[cfg(test)]
mod tests;
