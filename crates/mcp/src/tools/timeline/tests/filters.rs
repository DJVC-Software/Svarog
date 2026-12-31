//! Ce que `track_id` et `range` retiennent.

use super::*;

/// L'identifiant de la piste de rang `rank`, tel que l'agent le lirait d'un
/// résumé.
fn track_id(page: &Value, rank: usize) -> Result<String, Box<dyn StdError>> {
    page["tracks"][rank]["track_id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("piste {rank} absente : {page}").into())
}

/// Une piste nommée, la réponse ne porte qu'elle. Les marqueurs
/// n'appartiennent à aucune piste : ils en sortent, plutôt que d'être
/// prêtés à celle qu'on lit.
#[test]
fn a_named_track_narrows_the_response_to_it_and_leaves_the_markers_out() -> TestResult {
    let timeline = annotated()?;
    let whole = page(&timeline, json!({}))?;
    let titles = track_id(&whole, 2)?;
    let page = page(&timeline, json!({ "track_id": titles }))?;
    assert_eq!(page["tracks"].as_array().map(Vec::len), Some(1));
    assert_eq!(page["tracks"][0]["name"], json!("Titres"));
    assert_eq!(clip_ids(&page), Vec::<String>::new());
    assert_eq!(page["layers"].as_array().map(Vec::len), Some(2));
    assert_eq!(page["markers"], json!([]));
    assert_eq!(whole["markers"].as_array().map(Vec::len), Some(2));
    Ok(())
}

/// Une piste lue par son nom (SV-430) est celle que son identifiant
/// désigne ; un nom qu'aucune ne porte est refusé.
#[test]
fn a_track_read_by_its_name_is_the_one_its_identifier_reads() -> TestResult {
    let timeline = annotated()?;
    let whole = page(&timeline, json!({}))?;
    let by_id = page(&timeline, json!({ "track_id": track_id(&whole, 2)? }))?;
    let by_name = page(&timeline, json!({ "track": "Titres" }))?;
    assert_eq!(by_name, by_id);
    let refused = refusal(&timeline, json!({ "track": "Sous-titres" }))?;
    assert_eq!(refused.code, "unknown_track_name", "{refused:?}");
    Ok(())
}

/// Un intervalle retient ce qui partage au moins un instant avec lui : le
/// clip à cheval sur une borne en est, celui qui finit à son début n'en est
/// pas.
#[test]
fn a_range_keeps_what_shares_an_instant_with_it() -> TestResult {
    let timeline = annotated()?;
    let whole = page(&timeline, json!({}))?;
    let all = clip_ids(&whole);
    let late = json!({ "range": { "start": "00:00:02.000", "duration": "3/1" } });
    let page = page(&timeline, late)?;
    let kept = clip_ids(&page);
    assert_eq!(kept.len(), 2, "le second clip vidéo et la voix : {page}");
    assert!(!kept.contains(&all[0]), "le clip qui finit en 2 s en sort");
    assert_eq!(page["tracks"][0]["clip_count"], json!(1));
    assert_eq!(page["markers"].as_array().map(Vec::len), Some(1));
    assert_eq!(page["markers"][0]["at"], json!("4/1"));
    Ok(())
}

/// Un calque suit la règle du domaine, celle des clips
/// (`TimeRange::overlaps`) : celui qui finit au premier instant lu en sort,
/// celui qui commence au dernier aussi. Le résumé compte ce que le filtre
/// retient, non ce que la piste porte.
#[test]
fn a_range_keeps_a_layer_that_shares_an_instant_with_it() -> TestResult {
    let timeline = annotated()?;
    let whole = page(&timeline, json!({}))?;
    let all = layer_ids(&whole);
    assert_eq!(all.len(), 2, "un titre en [0, 2), un tiers en [2, 5)");
    let late = page(
        &timeline,
        json!({ "range": { "start": "00:00:02.000", "duration": "3/1" } }),
    )?;
    assert_eq!(
        layer_ids(&late),
        all[1..],
        "le calque qui finit en 2 s en sort : {late}"
    );
    assert_eq!(late["tracks"][2]["layer_count"], json!(1));
    let early = page(
        &timeline,
        json!({ "range": { "start": "0/1", "duration": "2/1" } }),
    )?;
    assert_eq!(
        layer_ids(&early),
        all[..1],
        "le calque qui commence en 2 s en sort : {early}"
    );
    assert_eq!(early["tracks"][2]["layer_count"], json!(1));
    Ok(())
}

/// Une transition est retenue sur l'instant de sa coupe, non sur les
/// instants qu'elle mélange de part et d'autre : c'est la coupe que l'agent
/// recopie.
#[test]
fn a_range_keeps_a_transition_by_its_cut() -> TestResult {
    let timeline = fixtures::with_transition()?;
    let before = json!({ "range": { "start": "0/1", "duration": "2/1" } });
    assert_eq!(page(&timeline, before)?["transitions"], json!([]));
    let across = json!({ "range": { "start": "2/1", "duration": "1/1" } });
    let page = page(&timeline, across)?;
    assert_eq!(page["transitions"].as_array().map(Vec::len), Some(1));
    Ok(())
}
