//! Ce que l'outil refuse, et sous quel code : ce à quoi l'agent réagit.

use svarog_timeline::{Align, Rgba, TextLayer, TextStyle, TimeRange, TrackId, TrackKind};

use super::*;

/// Un identifiant qu'aucune piste ne porte vient du générateur de la
/// timeline : c'est celui que l'agent recopierait d'un résumé d'avant un
/// retrait.
#[test]
fn an_unknown_track_is_refused_by_the_code_of_the_domain() -> TestResult {
    let mut timeline = fixtures::simple_cut()?;
    let absent: TrackId = timeline.fresh()?;
    let named = serde_json::to_value(absent)?.to_string();
    let refusal = refusal(&timeline, json!({ "track_id": named }))?;
    assert_eq!(refusal.code, "unknown_track");
    Ok(())
}

/// Un identifiant est la forme décimale d'un `u64`, et elle seule : `+12`,
/// `012` et `12 ` sont trois écritures d'une même valeur, dont le domaine
/// n'écrit qu'une.
#[test]
fn a_track_identifier_outside_the_decimal_form_is_refused() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    for written in ["abc", "+12", "012", " 12", "12 ", "", "-1", "1.0"] {
        let refusal = refusal(&timeline, json!({ "track_id": written }))?;
        assert_eq!(refusal.code, "invalid_id", "« {written} »");
        assert_eq!(refusal.details, Some(json!({ "parameter": "track_id" })));
    }
    Ok(())
}

/// L'ADR 0007 veut le maximum en détails, et aucun rabattement en silence :
/// l'agent corrige son appel, il ne devine pas la page qu'il a reçue.
#[test]
fn a_limit_outside_the_published_bounds_is_refused_with_them_in_the_details() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    for asked in [0, 101, 10_000] {
        let refusal = refusal(&timeline, json!({ "limit": asked }))?;
        assert_eq!(refusal.code, "invalid_limit", "limit {asked}");
        assert_eq!(
            refusal.details,
            Some(json!({ "parameter": "limit", "minimum": 1, "maximum": 100 }))
        );
    }
    Ok(())
}

#[test]
fn a_cursor_that_this_state_never_issued_is_refused() -> TestResult {
    let timeline = fixtures::large(7)?;
    let page = page(&timeline, json!({ "limit": 3 }))?;
    let issued = page["next_cursor"].as_str().ok_or("curseur attendu")?;
    for forged in [
        "",
        "3",
        "abc.3",
        "0000000000000000.3",
        &format!("{issued}0"),
    ] {
        let refusal = refusal(&timeline, json!({ "limit": 3, "cursor": forged }))?;
        assert_eq!(refusal.code, "invalid_cursor", "« {forged} »");
    }
    Ok(())
}

/// L'état changé, le rang du curseur ne désigne plus le même élément :
/// rendre la page d'après ferait sauter ou répéter ce que l'agent lit.
#[test]
fn a_cursor_of_a_state_that_has_changed_since_is_refused() -> TestResult {
    let mut timeline = fixtures::large(7)?;
    let page = page(&timeline, json!({ "limit": 3 }))?;
    let cursor = page["next_cursor"]
        .as_str()
        .map(str::to_owned)
        .ok_or("curseur attendu")?;
    let doomed = timeline.tracks()[0]
        .clips()
        .values()
        .next()
        .ok_or("clip attendu")?
        .id;
    assert!(timeline.remove_clip(doomed).is_some());
    let refusal = refusal(&timeline, json!({ "limit": 3, "cursor": cursor }))?;
    assert_eq!(refusal.code, "invalid_cursor");
    assert_eq!(refusal.details, Some(json!({ "parameter": "cursor" })));
    Ok(())
}

/// Le schéma dit « chaîne » d'un temps ; sa forme se juge ici, et le refus
/// nomme la borne fautive pour que l'agent corrige celle-là.
#[test]
fn a_range_bound_written_in_neither_admitted_form_is_refused() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let decimal = json!({ "range": { "start": "2,5", "duration": "1/1" } });
    let written = refusal(&timeline, decimal)?;
    assert_eq!(written.code, "invalid_time");
    assert_eq!(written.details, Some(json!({ "parameter": "range.start" })));
    let frames = json!({ "range": { "start": "0/1", "duration": "00:00:02:12" } });
    let counted = refusal(&timeline, frames)?;
    assert_eq!(counted.code, "invalid_time");
    assert_eq!(
        counted.details,
        Some(json!({ "parameter": "range.duration" }))
    );
    Ok(())
}

/// Un intervalle vide n'est pas une affaire de la frontière : le domaine
/// le refuse, et son code est celui que l'agent lira partout ailleurs.
#[test]
fn an_empty_range_is_refused_by_the_domain() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let empty = json!({ "range": { "start": "0/1", "duration": "0/1" } });
    assert_eq!(refusal(&timeline, empty)?.code, "empty_range");
    Ok(())
}

/// Ce qu'aucune borne de `limit` ne prévoit — cent calques de deux mille
/// caractères — est refusé, jamais tronqué : une réponse tronquée est une
/// réponse fausse que l'agent lit comme complète.
#[test]
fn a_page_beyond_the_budget_is_refused_rather_than_truncated() -> TestResult {
    let timeline = wordy(100)?;
    let refusal = refusal(&timeline, json!({ "limit": 100 }))?;
    assert_eq!(refusal.code, "response_too_large");
    let bytes = refusal
        .details
        .as_ref()
        .and_then(|details| details["bytes"].as_u64());
    assert!(bytes.is_some_and(|bytes| bytes > 65_536), "{refusal:?}");
    // Une page plus courte passe : le refus se corrige par l'appel.
    let shorter = page(&timeline, json!({ "limit": 10 }))?;
    assert_eq!(shorter["layers"].as_array().map(Vec::len), Some(10));
    Ok(())
}

/// `n` calques d'une seconde, chacun de deux mille caractères — le plus
/// long texte qu'un calque admet —, sur une timeline sans clip.
fn wordy(n: i64) -> Result<Timeline, Error> {
    let mut timeline = fixtures::large(0)?;
    let text = timeline.add_track(TrackKind::Text, "Bavard")?;
    let style = TextStyle {
        font_family: "DejaVu Sans".to_owned(),
        size_px: 48,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: svarog_timeline::Finish::default(),
    };
    let content = "x".repeat(TextLayer::MAX_CONTENT_CHARS);
    for at in 0..n {
        let start = Timecode::new(at, 1)?;
        let range = TimeRange::new(start, Timecode::new(1, 1)?)?;
        let layer = TextLayer::new(timeline.fresh()?, range, &content, style.clone())?;
        timeline.add_layer(text, layer)?;
    }
    Ok(timeline)
}
