//! Le générateur repris d'un document : ce qu'il relève, et ce qu'il ne relève
//! pas.
//!
//! Tous les attendus sont recopiés à la main, et les documents forgés ici ne
//! sont pas des timelines : ce relevé ne lit que les blocs `metadata.svarog`,
//! et lui donner un fichier entier cacherait ce qu'il regarde.

use std::error::Error as StdError;

use serde_json::json;
use svarog_timeline::{ClipId, IdGen};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un document qui nomme les identifiants d'une piste, d'un clip et d'un
/// marqueur, aux endroits où l'export les écrit — et, dans `settings`, deux
/// nombres qui n'en sont pas.
fn document() -> Value {
    json!({
        "OTIO_SCHEMA": "Timeline.1",
        "metadata": { "svarog": {
            "schema_version": 1,
            "settings": { "time_base": 48000, "frame_rate": "25/1", "resolution": [1920, 1080] }
        } },
        "tracks": {
            "OTIO_SCHEMA": "Stack.1",
            "markers": [{ "OTIO_SCHEMA": "Marker.2", "metadata": { "svarog": { "id": 2 } } }],
            "children": [{
                "OTIO_SCHEMA": "Track.1",
                "metadata": { "svarog": { "id": 3, "kind": "Video", "locked": false } },
                "children": [{
                    "OTIO_SCHEMA": "Clip.1",
                    "metadata": { "svarog": { "id": 7, "media": 12, "speed": "1/1" } }
                }]
            }]
        }
    })
}

/// Le plus grand identifiant que ce document nomme est celui du média, 12 : le
/// prochain vaut donc 13, écrit à la main. `time_base` à 48 000 et la
/// résolution ne sont pas des identifiants, et un relevé qui prendrait tout
/// entier d'un bloc rendrait 48 001.
#[test]
fn the_generator_resumes_past_every_identifier_the_document_names() {
    let mut ids = Ids::of(&document());
    assert_eq!(ids.next(), 13);
    assert_eq!(ids.mint(), 13);
    assert_eq!(ids.mint(), 14);
    assert_eq!(ids.next(), 15, "chaque neuf relève le prochain");
}

/// Un calque nomme le sien une clé plus bas, sous `text` : un relevé qui ne
/// lirait que `id` et `media` du bloc rendrait 0 ici.
#[test]
fn a_layer_names_its_identifier_one_key_deeper() {
    let document = json!({
        "OTIO_SCHEMA": "Clip.1",
        "metadata": { "svarog": { "text": {
            "id": 5,
            "range": { "start": "2/1", "duration": "3/1" }
        } } }
    });
    assert_eq!(Ids::of(&document).next(), 6);
}

/// Un fichier étranger n'en nomme aucun : le générateur part de zéro, comme
/// celui d'un montage neuf (`timeline/ids.rs`).
#[test]
fn a_document_that_names_no_identifier_starts_at_zero() {
    let mut ids = Ids::of(&json!({
        "OTIO_SCHEMA": "Timeline.1",
        "metadata": {},
        "tracks": { "OTIO_SCHEMA": "Stack.1", "children": [] }
    }));
    assert_eq!(ids.next(), 0);
    assert_eq!(ids.mint(), 0);
    assert_eq!(ids.mint(), 1);
}

/// Un identifiant du domaine s'écrit comme l'entier qu'il enveloppe, et c'est
/// par cette forme que la lecture le rend : le premier que `IdGen` sert vaut
/// zéro (`timeline/ids.rs`). Un identifiant porté ne prend rien au générateur ;
/// son absence lui en prend un.
#[test]
fn a_carried_identifier_is_written_as_the_integer_it_wraps() -> TestResult {
    let first: ClipId = IdGen::new().fresh()?;
    let mut ids = Ids::of(&json!({ "metadata": { "svarog": { "id": 4 } } }));
    assert_eq!(identifier(Some(first), &mut ids)?, json!(0));
    assert_eq!(ids.next(), 5);
    assert_eq!(identifier(None::<ClipId>, &mut ids)?, json!(5));
    assert_eq!(ids.next(), 6);
    Ok(())
}
