//! Les messages des refus que l'import OTIO prononce (SV-117).
//!
//! Chaque attendu est recopié à la main, caractère par caractère : un attendu
//! bâti par le même `format!` que la variante passerait sur des champs
//! échangés, et c'est précisément l'échange que ces épreuves cherchent —
//! `found` contre `supported` dit à l'appelant de mettre son fichier à jour
//! quand c'est le logiciel qui est en retard.
//!
//! Les trois refus nomment un endroit dans le document, et c'est leur message
//! qui le porte : la table des codes du serveur n'admet dans ses détails ni
//! chemin ni chaîne libre (ADR 0007).

use serde::de::Error as _;

use super::Error;

/// Le refus de `serde_json` d'un champ absent, construit sans analyseur : la
/// voie que `serde` laisse à qui n'a pas de texte fautif sous la main, la même
/// que celle des exemplaires de `fixtures.rs`.
fn missing(field: &str) -> serde_json::Error {
    serde_json::Error::custom(format!("champ « {field} » manquant"))
}

/// Une racine qui n'est pas une timeline dit ce qu'elle est : `otiotool`
/// écrit un `Stack.1` d'une composition seule, et sans ce mot l'appelant ne
/// sait pas s'il a donné le mauvais fichier ou le mauvais logiciel.
#[test]
fn a_root_that_is_not_a_timeline_names_what_it_is() {
    let refusal = Error::OtioNotATimeline {
        found: "Stack.1".to_owned(),
    };
    assert_eq!(
        refusal.to_string(),
        "import OTIO : la racine est un Stack.1, pas une timeline"
    );
}

/// Un objet d'un schéma trop récent nomme sa place, son schéma, la version
/// qu'il déclare puis celle qui est lue — dans cet ordre. Le nom du schéma
/// est répété devant chacune : « Clip.3 » et « Clip.2 » se comparent d'un
/// coup d'œil, deux nombres nus non.
#[test]
fn a_schema_from_the_future_names_the_place_and_both_versions_in_order() {
    let refusal = Error::OtioSchemaTooNew {
        at: "tracks.children[0]".to_owned(),
        schema: "Clip".to_owned(),
        found: 3,
        supported: 2,
    };
    assert_eq!(
        refusal.to_string(),
        "import OTIO : tracks.children[0], schéma Clip.3, lu jusqu'au Clip.2"
    );
}

/// Un champ absent dit d'abord où, ensuite quoi. `serde_json` ne connaît pas
/// la place : il ne voit que la valeur qu'on lui a passée, et sur un fichier
/// à cinquante clips le nom du champ seul ne dit pas lequel corriger.
#[test]
fn a_missing_field_names_the_place_before_the_detail() {
    let refusal = Error::OtioField {
        at: "tracks.children[0].children[1]".to_owned(),
        source: missing("source_range"),
    };
    assert_eq!(
        refusal.to_string(),
        "import OTIO : tracks.children[0].children[1] : champ « source_range » manquant"
    );
}
