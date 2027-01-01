//! Ce que les trois outils rendent d'un média : la page de `media_list`,
//! la ligne d'un média dans cette page, et la description sondée que
//! `media_import` et `media_info` portent sous `info`.
//!
//! **Un temps s'écrit deux fois** (ADR 0007) : `duration` dans la forme
//! que le domaine sérialise, `"num/den"`, que l'agent recopie sans
//! conversion, et `duration_display` en `HH:MM:SS.mmm`, qu'il lit pour
//! raisonner. Une cadence, elle, ne s'écrit qu'en `"num/den"`.
//!
//! **L'identifiant d'une ligne se nomme `id`** : c'est l'identifiant
//! propre d'un objet rendu dans une liste (ADR 0007), et le nom du
//! paramètre de `media_info` dit la famille. `media_import` et
//! `project_open` (SV-141), eux, rendent un rapport *sur* un média, pas le
//! média : leur champ se nomme `media_id`.
//!
//! **Aucun chemin ne sort d'ici**, et SV-164 n'y change rien. Les racines
//! sont déclarées désormais, et la forme relative que l'ADR 0007 appelle
//! (« un chemin rendu est relatif à la racine qui le contient ») s'écrit
//! par `Roots::relative` depuis SV-148, qui ne la publie que pour la voix
//! de `speech_synthesize` — mais une ligne d'index vient du fichier de
//! projet, dont rien ne garantit que les chemins tombent sous une racine.
//! D'un média ne sort donc que le nom de son fichier, ce qu'il faut pour le
//! reconnaître ; SV-262 décide du reste.

use serde_json::{Value, json};
use svarog_media::{MediaEntry, MediaInfo};
use svarog_timeline::{MediaId, Timecode};

use crate::error::text;

use super::params::{Page, cursor};
use super::stream::streams;

/// La page demandée, et le curseur qui reprendra après elle — `null` sur
/// la dernière page.
///
/// `rows` arrive par identifiant croissant (`catalog.rs`), et la page
/// commence après celui que le curseur nomme : une insertion ou un
/// retrait entre deux appels ne fait ni sauter ni répéter une ligne, ce
/// qu'un décalage ferait (ADR 0007).
pub(super) fn listing(rows: impl Iterator<Item = (MediaId, Value)>, page: &Page) -> Value {
    let mut rest = rows.filter(|(id, _)| page.after.is_none_or(|last| *id > last));
    let mut last = None;
    let media: Vec<Value> = rest
        .by_ref()
        .take(page.limit)
        .map(|(id, row)| {
            last = Some(id);
            row
        })
        .collect();
    // Un média de plus derrière la page : il y a une page suivante, et
    // elle reprend après la dernière ligne rendue.
    let next = rest.next().and(last).map(cursor);
    json!({ "media": media, "next_cursor": next })
}

/// La ligne d'un média généré qui n'a pas encore de fichier : sans nom,
/// à la durée de sa recette (SV-513).
pub(super) fn promised(id: MediaId, duration: Timecode) -> Value {
    let (duration, display) = time(duration);
    json!({
        "id": text(id),
        "file_name": null,
        "duration": duration,
        "duration_display": display,
        "has_proxy": false,
    })
}

/// Une ligne de la liste : de quoi reconnaître un média et le demander,
/// pas de quoi le décrire — `media_info` le décrit.
pub(super) fn listed(id: MediaId, entry: &MediaEntry) -> Value {
    let (duration, display) = time(entry.info.duration);
    json!({
        "id": text(id),
        "file_name": file_name(entry),
        "duration": duration,
        "duration_display": display,
        "has_proxy": entry.proxy.is_some(),
    })
}

/// La description sondée, telle que les deux outils qui la portent
/// l'écrivent : une seule forme d'`info` sur tout le serveur.
pub(super) fn described(info: &MediaInfo) -> Value {
    let (duration, display) = time(info.duration);
    json!({
        "container": info.container,
        "duration": duration,
        "duration_display": display,
        "streams": streams(info),
    })
}

/// Le nom du fichier où le média a été vu pour la dernière fois ; `null`
/// pour un chemin qui n'en a pas.
pub(super) fn file_name(entry: &MediaEntry) -> Value {
    entry
        .path
        .file_name()
        .map_or(Value::Null, |name| json!(name.to_string_lossy()))
}

/// Un instant sous ses deux écritures : celle qui se recopie, celle qui se
/// lit.
fn time(t: Timecode) -> (Value, Value) {
    (json!(t), json!(t.to_string()))
}
