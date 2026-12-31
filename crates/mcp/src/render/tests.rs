//! Les deux refus du port : le poste sans ffmpeg, sous le code de
//! l'adaptateur et la cause en détails, et la file qui n'a pas ses fils,
//! sous le code que la table du domaine lui donne déjà.

use std::collections::BTreeSet;
use std::io;

use super::*;

/// Les cinq causes, écrites en clair : ce sont des valeurs publiées, que
/// l'agent lit dans `details.reason`, et un `match` sans joker ne tient
/// pas leur orthographe.
#[test]
fn the_five_causes_are_named_in_snake_case_and_each_once() {
    let named = [
        (Unavailable::NotFound, "not_found"),
        (Unavailable::TooOld, "too_old"),
        (Unavailable::MissingFilter, "missing_filter"),
        (Unavailable::Unparseable, "unparseable"),
        (Unavailable::Launch, "launch"),
    ];
    let mut seen = BTreeSet::new();
    for (cause, reason) in named {
        assert_eq!(cause.reason(), reason);
        assert!(crate::testing::is_snake_case(reason), "« {reason} »");
        assert!(seen.insert(reason), "« {reason} » en double");
    }
}

/// Un poste sans ffmpeg est un refus de l'adaptateur : le domaine du
/// rendu nomme ce qui empêche de mener un rendu à son terme, pas ce qui
/// empêche d'en lancer un faute d'outil.
#[test]
fn a_station_without_ffmpeg_is_refused_by_the_adapter_code_with_its_cause() {
    let refusal = ToolError::from(EngineError::NoFfmpeg(Unavailable::TooOld));
    assert_eq!(refusal.code, "no_ffmpeg");
    assert_eq!(
        refusal.message,
        "ffmpeg inutilisable sur ce poste : le ffmpeg trouvé est trop ancien"
    );
    assert_eq!(refusal.details, Some(json!({ "reason": "too_old" })));
}

/// Une file qui n'obtient pas ses fils est une erreur du domaine, et
/// garde le code que la table lui a donné : l'adaptateur n'en invente pas
/// un second pour la même cause.
#[test]
fn a_queue_that_never_started_keeps_the_domain_code() {
    let refused = svarog_render::Error::Worker {
        kind: io::ErrorKind::OutOfMemory,
    };
    let message = refused.to_string();
    let refusal = ToolError::from(EngineError::from(refused));
    assert_eq!(refusal.code, "worker");
    assert_eq!(refusal.message, message);
}
