//! Les enfants d'une piste : la transition entre ses deux clips, un
//! passage par le noir, les trous, un titre sur son générateur, un clip
//! qui n'a pas de place, la vitesse.

use serde_json::json;
use svarog_timeline::{Ratio, Timecode, TrackKind, Transition, TransitionKind, fixtures};

use super::{clip, exported, layer, project, project_dir, schemas, timeline};
use crate::error::Error;
use crate::otio::to_otio;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Un instant tel qu'une `RationalTime.1` l'écrit.
fn rational(time: Timecode) -> serde_json::Value {
    json!({
        "OTIO_SCHEMA": "RationalTime.1",
        "rate": time.den().get(),
        "value": time.num(),
    })
}

/// Les deux décalages d'une `Transition.1` **sont** les deux moitiés de
/// l'emprise que le domaine écrit (`Transition::footprint`), et non un
/// `D/2` recalculé ici.
///
/// Les deux moitiés du test ne tiennent pas le même cas, et il faut le
/// dire exactement. La moitié **dérivée** — comparer l'écrit à ce que
/// `footprint` rend — tombe sur la divergence que le test vise :
/// l'emprise décentrée dans le domaine **et** un `D/2` resté dans
/// l'adaptateur, c'est-à-dire un export qui ne montrerait plus ce que le
/// rendu montre. La moitié **littérale** — le quart de seconde écrit en
/// clair — fixe la valeur, pour qu'un changement concerté des deux
/// écritures ne passe pas en silence. Aucune des deux ne distingue le
/// cas où les deux écritures coïncident, et ce n'est pas un manque :
/// quand elles coïncident, il n'y a rien à distinguer.
///
/// **Ce qu'il ne tient pas, et l'écart de SV-075 le lui prêtait** : la
/// divergence entre l'export et le **rendu**. Ses deux moitiés lisent
/// `footprint`, donc la même source que l'adaptateur ; le compilateur,
/// lui, cale l'emprise rendue sur la trame depuis SV-284
/// (`render/src/compile/transitions/grid.rs`) et ne passe plus par là.
/// Sur cette fixture même — coupe en 2 s, `D = 1/2` s, 25 i/s — ce test
/// fixe `1/4` s de chaque côté quand le graphe rendu pose `7/25` s :
/// `3/100` s d'écart par côté, et ce test reste vert. **SV-296**
/// tranche, et lui donnera une prise qui ne soit pas sa propre source.
#[test]
fn the_otio_offsets_are_the_two_halves_of_the_footprint() -> TestResult {
    let timeline = fixtures::with_transition()?;
    let cut = Timecode::new(2, 1)?;
    let fade = timeline.tracks()[0]
        .transition_at(cut)
        .ok_or("aucune transition sur la coupe")?;
    let reach = fade.footprint(cut)?;
    let otio = exported(&project(timeline))?;
    assert_eq!(schemas(&otio, 0), ["Clip.1", "Transition.1", "Clip.1"]);
    let written = &otio["tracks"]["children"][0]["children"][1];
    assert_eq!(written["transition_type"], json!("SMPTE_Dissolve"));
    let before = cut.checked_sub(reach.start())?;
    let after = reach.end().checked_sub(cut)?;
    assert_eq!(written["in_offset"], rational(before));
    assert_eq!(written["out_offset"], rational(after));
    // Et la valeur elle-même : un quart de seconde de chaque côté, hors de
    // la grille des trames à 25 i/s, donc la fraction telle quelle.
    let quarter = json!({"OTIO_SCHEMA": "RationalTime.1", "rate": 4, "value": 1});
    assert_eq!(written["in_offset"], quarter);
    assert_eq!(written["out_offset"], quarter);
    assert_eq!(
        written["metadata"],
        json!({"svarog": {"kind": "CrossFade"}})
    );
    Ok(())
}

#[test]
fn every_shape_but_the_cross_fade_is_a_custom_transition_named_in_the_metadata() -> TestResult {
    // Les passages par le noir ou le blanc, et la bibliothèque (SV-444) :
    // OTIO n'a de nom que pour le fondu enchaîné.
    for kind in TransitionKind::ALL {
        if kind == TransitionKind::CrossFade {
            continue;
        }
        let mut timeline = fixtures::simple_cut()?;
        let video = timeline.tracks()[0].id();
        let shaped = Transition {
            kind: kind.clone(),
            duration: Timecode::new(2, 25)?,
        };
        timeline
            .track_mut(video)
            .ok_or("pas de piste")?
            .set_transition(Timecode::new(2, 1)?, shaped)?;
        let otio = exported(&project(timeline))?;
        let fade = &otio["tracks"]["children"][0]["children"][1];
        assert_eq!(fade["transition_type"], json!("Custom_Transition"));
        assert_eq!(
            fade["in_offset"],
            json!({"OTIO_SCHEMA": "RationalTime.1", "rate": 25, "value": 1})
        );
        assert_eq!(
            fade["metadata"]["svarog"]["kind"],
            serde_json::to_value(kind)?
        );
    }
    Ok(())
}

#[test]
fn gaps_fill_what_a_track_leaves_empty_up_to_the_timeline_duration() -> TestResult {
    let mut timeline = timeline()?;
    let holed = timeline.add_track(TrackKind::Video, "V1")?;
    let middle = clip(&mut timeline, 1, 1)?;
    timeline.add_clip(holed, middle)?;
    let full = timeline.add_track(TrackKind::Audio, "A1")?;
    let voice = clip(&mut timeline, 0, 5)?;
    timeline.add_clip(full, voice)?;
    let otio = exported(&project(timeline))?;
    assert_eq!(schemas(&otio, 0), ["Gap.1", "Clip.1", "Gap.1"]);
    assert_eq!(schemas(&otio, 1), ["Clip.1"]);
    let trailing = &otio["tracks"]["children"][0]["children"][2]["source_range"];
    assert_eq!(
        trailing["start_time"],
        json!({"OTIO_SCHEMA": "RationalTime.1", "rate": 25, "value": 50})
    );
    assert_eq!(
        trailing["duration"],
        json!({"OTIO_SCHEMA": "RationalTime.1", "rate": 25, "value": 75})
    );
    assert_eq!(otio["tracks"]["children"][1]["kind"], json!("Audio"));
    Ok(())
}

#[test]
fn a_text_layer_is_a_clip_on_a_generator_carrying_the_whole_layer() -> TestResult {
    let otio = exported(&project(fixtures::with_text_layers()?))?;
    assert_eq!(schemas(&otio, 1), ["Clip.1", "Clip.1"]);
    let title = &otio["tracks"]["children"][1]["children"][0];
    assert_eq!(title["name"], json!("Titre"));
    assert_eq!(
        title["source_range"]["start_time"],
        json!({"OTIO_SCHEMA": "RationalTime.1", "rate": 25, "value": 0})
    );
    assert_eq!(
        title["media_reference"]["OTIO_SCHEMA"],
        json!("GeneratorReference.1")
    );
    assert_eq!(
        title["media_reference"]["generator_kind"],
        json!("svarog.text")
    );
    let text = &title["metadata"]["svarog"]["text"];
    assert_eq!(text["content"], json!("Titre"));
    assert_eq!(text["style"]["font_family"], json!("DejaVu Sans"));
    assert_eq!(text["position"], json!(["1/2", "1/2"]));
    assert_eq!(otio["tracks"]["children"][1]["kind"], json!("Video"));
    assert_eq!(
        otio["tracks"]["children"][1]["metadata"]["svarog"]["kind"],
        json!("Text")
    );
    Ok(())
}

#[test]
fn a_clip_over_a_layer_of_the_same_track_has_no_place_in_a_sequence() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "T1")?;
    let title = layer(&mut timeline, 0, 2, "Titre")?;
    timeline.add_layer(text, title)?;
    let over = clip(&mut timeline, 1, 1)?;
    timeline.add_clip(text, over)?;
    let error = to_otio(&project(timeline), project_dir())
        .err()
        .ok_or("accepté")?;
    assert!(
        matches!(&error, Error::OtioMisplaced { track, at } if *track == text && *at == Timecode::new(1, 1)?),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "export OTIO : piste TrackId(0), l'item en 1/1 chevauche le précédent"
    );
    Ok(())
}

#[test]
fn a_retimed_clip_carries_a_time_warp_and_its_exact_speed() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let mut fast = clip(&mut timeline, 0, 3)?;
    fast.speed = Ratio::new(3, 2)?;
    fast.enabled = false;
    timeline.add_clip(video, fast)?;
    let otio = exported(&project(timeline))?;
    let written = &otio["tracks"]["children"][0]["children"][0];
    // La plage écrite est celle du média — trois secondes —, pas les deux
    // secondes que le clip occupe sur la piste à 3/2 : c'est elle qu'un
    // lecteur ouvre, et qu'`otiotool --verify-ranges` juge contre
    // l'intervalle du média.
    assert_eq!(
        written["source_range"]["duration"],
        json!({"OTIO_SCHEMA": "RationalTime.1", "rate": 25, "value": 75})
    );
    assert_eq!(
        written["effects"][0]["OTIO_SCHEMA"],
        json!("LinearTimeWarp.1")
    );
    assert_eq!(written["effects"][0]["time_scalar"], json!(1.5));
    assert_eq!(written["metadata"]["svarog"]["speed"], json!("3/2"));
    assert_eq!(written["enabled"], json!(false));
    Ok(())
}
