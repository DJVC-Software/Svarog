//! Le critère du ticket : sur `fixtures::large(10_000)`, chaque page tient
//! sous 64 Kio.
//!
//! La taille est pesée sur le JSON rendu, octet par octet, et non déduite
//! d'un compte de champs : c'est ce JSON que le client transporte, et
//! l'ADR 0007 compte en octets UTF-8 de `structured_content`.

use serde_json::Map;
use svarog_timeline::EditKind;

use super::super::render::measured;
use super::*;

/// Les 65 536 octets de l'ADR 0007, écrits ici et non lus de l'outil : un
/// budget vérifié contre la constante que le code lit ne garde rien.
const BUDGET: usize = 65_536;

/// Le plus grand `limit` que le schéma publie : une page pleine de clips
/// est la plus lourde que l'outil puisse rendre.
const MOST: u32 = 100;

/// Un rang plus lourd qu'aucun que le binaire publie (SV-269) : cent de
/// chaque côté, quand la profondeur du binaire (cent,
/// `cmd/svarog-mcp/src/project.rs`) borne leur somme, et des deux côtés un
/// nom de dix-neuf caractères, `ripple_delete_clips` (SV-274), la plus
/// grande longueur de la table des noms. Pesée sous ce rang, une page ne
/// pèse jamais moins que servie.
const HEAVIEST: Rank = Rank {
    position: 100,
    redo_position: 100,
    undo: Some(EditKind::RippleDeleteClips),
    redo: Some(EditKind::RippleDeleteClips),
};

/// Toutes les pages d'une timeline, et le poids de chacune.
fn weighed(timeline: &Timeline, limit: u32) -> Result<Vec<usize>, Box<dyn StdError>> {
    let mut weights = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let arguments = match &cursor {
            Some(cursor) => json!({ "limit": limit, "cursor": cursor }),
            None => json!({ "limit": limit }),
        };
        let page = inspect(timeline, &HEAVIEST, &query(arguments)?)?;
        weights.push(serde_json::to_vec(&page)?.len());
        cursor = page["next_cursor"].as_str().map(str::to_owned);
        if cursor.is_none() {
            return Ok(weights);
        }
    }
}

/// Le critère d'acceptation de SV-143.
///
/// Ignoré en débogage pour la même raison que
/// `fixtures::tests::large_ten_thousand_builds_within_a_second` : chaque
/// pose y rejoue `check_invariants` sur l'état entier, et dix mille poses
/// sont quadratiques — 146 s sur le poste de mesure, là où le profil `ci`
/// de nextest tue un test à 120 s. Se joue par
/// `cargo nextest run -p svarog-mcp --release --run-ignored all -E
/// 'test(reference_timeline)'`, et `--no-capture` imprime le poids de la
/// page la plus lourde, que le ticket qui ajoute un champ consigne
/// (SV-268).
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "chaque pose rejoue check_invariants sur l'état entier : quadratique en débogage"
)]
#[expect(
    clippy::print_stdout,
    reason = "le poids s'imprime vert comme rouge : c'est la mesure qu'un ticket consigne"
)]
fn every_page_of_the_reference_timeline_fits_the_response_budget() -> TestResult {
    let timeline = fixtures::large(10_000)?;
    let weights = weighed(&timeline, MOST)?;
    assert_eq!(weights.len(), 100, "dix mille clips par pages de cent");
    let heaviest = weights.iter().copied().max().unwrap_or_default();
    println!("fixtures::large(10_000), page la plus lourde : {heaviest} octets");
    assert!(heaviest < BUDGET, "page la plus lourde : {heaviest} octets");
    Ok(())
}

/// La même mesure à portée d'un `cargo nextest run` ordinaire : ce que la
/// pagination garantit ne dépend pas du nombre de clips, mais de la borne
/// du `limit` et de la taille de ce qu'un clip écrit.
#[test]
fn a_full_page_of_clips_fits_the_response_budget() -> TestResult {
    let timeline = fixtures::large(250)?;
    let weights = weighed(&timeline, MOST)?;
    assert_eq!(weights.len(), 3);
    let heaviest = weights.iter().copied().max().unwrap_or_default();
    assert!(heaviest < BUDGET, "page la plus lourde : {heaviest} octets");
    Ok(())
}

/// Le plafond à l'octet près : une réponse de 65 536 octets est servie,
/// une de 65 537 refusée, et le refus porte les deux nombres. Seule, la
/// page refusée de `refusals.rs`, qui pèse 219 287 octets, laissait le
/// plafond monter jusque-là sans que rien ne tombe.
///
/// Tue : un plafond relevé ou abaissé, fût-ce d'un octet ; `>=` au lieu de
/// `>` ; un maximum faux dans les détails.
#[test]
fn a_response_of_65_536_bytes_is_served_and_one_byte_more_is_refused() -> TestResult {
    let served = measured(weighing(65_536))?;
    assert_eq!(serde_json::to_vec(&served)?.len(), 65_536, "la sonde");
    let Err(refusal) = measured(weighing(65_537)) else {
        return Err("65 537 octets servis".into());
    };
    assert_eq!(refusal.code, "response_too_large");
    let expected = json!({ "bytes": 65_537, "maximum": 65_536 });
    assert_eq!(refusal.details, Some(expected));
    Ok(())
}

/// Une réponse `{"x":"x…x"}` de `bytes` octets en JSON compact : huit
/// octets autour d'une chaîne qui n'échappe rien.
fn weighing(bytes: usize) -> Map<String, Value> {
    let filler = "x".repeat(bytes.saturating_sub(8));
    Map::from_iter([("x".to_owned(), Value::String(filler))])
}
