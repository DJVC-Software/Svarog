//! Ce qu'une réponse porte : le résumé en tête, puis chaque nature
//! d'élément dans la forme de l'ADR 0007.

use super::paired::unpaired_times;
use super::*;

#[test]
fn the_summary_heads_the_response_with_the_duration_and_what_each_track_holds() -> TestResult {
    let timeline = fixtures::multitrack()?;
    let page = page(&timeline, json!({}))?;
    assert_eq!(page["duration"], json!("5/1"));
    assert_eq!(page["duration_display"], json!("00:00:05.000"));
    let tracks: Vec<Value> = page["tracks"]
        .as_array()
        .ok_or("résumé des pistes absent")?
        .iter()
        .map(|track| {
            json!([
                track["kind"],
                track["name"],
                track["clip_count"],
                track["layer_count"]
            ])
        })
        .collect();
    assert_eq!(
        tracks,
        [
            json!(["video", "V1", 2, 0]),
            json!(["audio", "A1", 1, 0]),
            json!(["text", "Titres", 0, 2]),
        ]
    );
    Ok(())
}

#[test]
fn a_clip_carries_its_media_its_source_and_the_place_it_holds_on_the_track() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let page = page(&timeline, json!({}))?;
    let second = &page["clips"][1];
    assert_eq!(second["source"]["start"], json!("0/1"));
    assert_eq!(second["source"]["duration"], json!("3/1"));
    assert_eq!(second["source"]["end"], json!("3/1"));
    assert_eq!(second["position"], json!("2/1"));
    assert_eq!(second["duration"], json!("3/1"));
    assert_eq!(second["end"], json!("5/1"));
    // Les trois identifiants sont des chaînes décimales, et le média du
    // second clip n'est pas celui du premier.
    let media = second["media_id"].as_str().ok_or("média absent")?;
    assert!(media.bytes().all(|byte| byte.is_ascii_digit()), "{media}");
    assert_ne!(page["clips"][0]["media_id"], second["media_id"]);
    assert_eq!(second["track_id"], page["tracks"][0]["track_id"]);
    Ok(())
}

/// L'ADR 0007 veut chaque champ de temps deux fois : le rationnel se
/// recopie dans un paramètre, l'horloge se lit. Un seul des deux serait
/// soit illisible, soit irrecopiable.
#[test]
fn every_time_of_a_response_is_written_as_a_fraction_and_as_a_clock() -> TestResult {
    let timeline = annotated()?;
    let page = page(&timeline, json!({}))?;
    assert_eq!(unpaired_times(&page), Vec::<String>::new(), "{page}");
    assert_eq!(page["markers"][0]["at_display"], json!("00:00:01.000"));
    Ok(())
}

#[test]
fn a_text_layer_carries_the_interval_it_shows_on_and_its_text() -> TestResult {
    let timeline = fixtures::with_text_layers()?;
    let page = page(&timeline, json!({}))?;
    let layers = page["layers"].as_array().ok_or("calques absents")?;
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[1]["range"]["start"], json!("2/1"));
    assert_eq!(layers[1]["range"]["duration"], json!("3/1"));
    assert_eq!(layers[1]["range"]["end"], json!("5/1"));
    assert_eq!(layers[1]["track_id"], page["tracks"][1]["track_id"]);
    let content = layers[0]["content"].as_str().ok_or("texte absent")?;
    assert!(!content.is_empty(), "un calque porte son texte");
    Ok(())
}

/// Le style, l'ancre et la position d'un calque, dans les mots de
/// `text_layer_edit` (SV-423) : l'agent les recopie dans un `update`.
#[test]
fn a_text_layer_carries_its_style_its_anchor_and_its_position() -> TestResult {
    let timeline = fixtures::with_text_layers()?;
    let page = page(&timeline, json!({}))?;
    let lower = &page["layers"][1];
    assert_eq!(lower["anchor"], json!("bottom_center"), "{lower}");
    assert_eq!(lower["position"], json!({ "x": "1/2", "y": "9/10" }));
    assert_eq!(
        lower["style"],
        json!({
            "font_family": "DejaVu Sans", "size_px": 48, "color": "#ffffffff",
            "outline": { "color": "#000000ff", "width_px": 2 }, "background": null,
            "align": "center", "bold": false, "shadow": null, "line_spacing_px": 0,
            "box_padding_px": 0, "box_radius_px": 0, "box_outline": null,
        })
    );
    Ok(())
}

/// L'entrée et la sortie d'un calque, dans les mots de `text_layer_edit`
/// (SV-427), `null` sans geste.
#[test]
fn a_text_layer_carries_its_entrance_and_its_exit() -> TestResult {
    let mut timeline = fixtures::with_text_layers()?;
    let still = page(&timeline, json!({}))?;
    assert_eq!(still["layers"][1]["entrance"], Value::Null);
    let (_, lower) = timeline
        .tracks()
        .iter()
        .flat_map(|track| track.layers().map(move |layer| (track, layer)))
        .nth(1)
        .ok_or("calque absent")?;
    let mut moving = lower.clone();
    let kind = svarog_timeline::AnimationKind::SlideUp;
    let duration = svarog_timeline::Timecode::new(1, 2)?;
    moving.motion.entrance = Some(svarog_timeline::Animation::new(kind, duration)?);
    timeline.replace_layer(moving)?;
    let page = page(&timeline, json!({}))?;
    let lower = &page["layers"][1];
    assert_eq!(
        lower["entrance"],
        json!({ "kind": "slide_up", "duration": "1/2" })
    );
    assert_eq!(lower["exit"], Value::Null);
    Ok(())
}

/// Une transition n'a pas d'identifiant : c'est sa coupe qui la nomme, et
/// c'est cet instant que l'agent recopiera pour la retirer (SV-144).
#[test]
fn a_transition_is_named_by_its_cut_and_its_kind_reads_in_snake_case() -> TestResult {
    let timeline = fixtures::with_transition()?;
    let page = page(&timeline, json!({}))?;
    let transitions = page["transitions"]
        .as_array()
        .ok_or("transitions absentes")?;
    assert_eq!(transitions.len(), 1);
    assert_eq!(transitions[0]["at"], json!("2/1"));
    assert_eq!(transitions[0]["at_display"], json!("00:00:02.000"));
    assert_eq!(transitions[0]["kind"], json!("cross_fade"));
    assert_eq!(transitions[0]["duration"], json!("1/2"));
    assert_eq!(transitions[0]["duration_display"], json!("00:00:00.500"));
    assert!(transitions[0].get("id").is_none(), "{page}");
    Ok(())
}

#[test]
fn a_marker_carries_its_instant_its_label_its_colour_and_its_note() -> TestResult {
    let timeline = annotated()?;
    let page = page(&timeline, json!({}))?;
    let markers = page["markers"].as_array().ok_or("marqueurs absents")?;
    assert_eq!(markers.len(), 2);
    assert_eq!(markers[0]["at"], json!("1/1"));
    assert_eq!(markers[0]["label"], json!("Voix à revoir"));
    assert_eq!(markers[0]["color"], json!("red"));
    assert_eq!(markers[0]["note"], json!("Souffle"));
    assert_eq!(markers[1]["color"], json!("white"));
    assert_eq!(
        markers[1]["note"],
        Value::Null,
        "une note absente est nulle"
    );
    Ok(())
}
