//! Une piste ajoutée par `+ Piste` (SV-364) : la bande des pistes défile
//! jusqu'à elle, une fois, quand la scène relue la porte — en bas pour un
//! son, en haut pour une vidéo, qui passe devant les autres (SV-442).

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::lanes::tracks;
use super::{Drawn, NO_MEDIA, Sight, TestResult, drawn, node, scene};
use crate::domain::Scene;

/// Les pistes `P01` à `P{count}`, chacune portant un clip : vidéo
/// jusqu'à `P20`, son au-delà.
fn numbered(count: usize) -> Result<Scene, Box<dyn std::error::Error>> {
    let names: Vec<String> = (1..=count).map(|n| format!("P{n:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut page: serde_json::Value = serde_json::from_str(&tracks(&names))?;
    let listed = page["tracks"].as_array_mut().ok_or("aucune piste")?;
    for track in listed.iter_mut().skip(20) {
        track["kind"] = "audio".into();
    }
    scene(&page.to_string(), NO_MEDIA)
}

/// `+ Piste` puis « Audio » sur `harness`, jusqu'à l'image où l'ajout
/// part.
fn add_audio(harness: &mut Harness<'_, Drawn>) -> TestResult {
    add(harness, "Audio")
}

/// `+ Piste` puis la nature `kind` sur `harness`, jusqu'à l'image où
/// l'ajout part.
fn add(harness: &mut Harness<'_, Drawn>, kind: &str) -> TestResult {
    let before = harness.state().edits.len();
    harness.get_by_label("+ Piste").click();
    // Le menu ouvert se mesure à sa première image, sans rien y laisser
    // cliquer.
    harness.run_steps(2);
    harness.get_by_label(kind).click();
    // L'ajout part à l'une des images qui suivent le clic : l'épreuve s'y
    // arrête, la réponse du serveur arrivant à la suivante.
    for _ in 0..4 {
        harness.step();
        if harness.state().edits.len() > before {
            return Ok(());
        }
    }
    Err("aucun ajout".into())
}

/// Vingt pistes vidéo, dont la bande ne montre que les premières rangées,
/// P20 en haut : `+ Piste` puis « Audio », et la scène relue porte P21,
/// un son, sous toutes ; la bande défile jusqu'à elle, montrée entière. Un ajout que la
/// relecture ne montre pas, refusé, est oublié : la piste que l'agent pose
/// ensuite ne fait rien défiler.
///
/// Les mutations qu'il tue, dans `window/rack.rs` : l'ajout jamais suivi,
/// la nouvelle piste restant sous le bas de la bande ; un ajout refusé
/// jamais oublié, qui ferait défiler à la prochaine piste de l'agent.
#[test]
fn a_track_added_from_plus_track_scrolls_into_view_once() -> TestResult {
    let mut harness = drawn(numbered(20)?, Sight::default());
    add_audio(&mut harness)?;
    harness.state_mut().scene = numbered(21)?;
    harness.run_steps(2);
    let last = node(&harness, "P21")?.rect();
    assert!(last.bottom() <= 400.0, "P21 en {last:?}");
    assert!(
        harness.query_by_label("P20").is_none(),
        "P20 encore montrée"
    );
    harness.state_mut().sight.top = 0.0;
    add_audio(&mut harness)?;
    harness.run_steps(2);
    harness.state_mut().scene = numbered(22)?;
    harness.run_steps(2);
    assert!(harness.query_by_label("P22").is_none(), "P22 montrée");
    assert!(harness.query_by_label("P20").is_some(), "P20 cachée");
    Ok(())
}

/// LE CRITÈRE de SV-442 : vingt pistes vidéo, la bande défilée tout en
/// bas ; `+ Piste` puis « Vidéo », et la nouvelle piste passe devant les
/// autres : la bande remonte jusqu'à elle, en haut.
///
/// La mutation qu'elle tue, dans `window/rack.rs` : la bande menée en bas,
/// où se posait toute piste avant SV-442, loin de la vidéo ajoutée.
#[test]
fn a_video_track_added_is_shown_on_top() -> TestResult {
    let mut harness = drawn(numbered(20)?, Sight::default());
    harness.state_mut().sight.top = f32::INFINITY;
    harness.run_steps(2);
    add(&mut harness, "Vidéo")?;
    let mut page: serde_json::Value = serde_json::from_str(&tracks(&[
        "P01", "P02", "P03", "P04", "P05", "P06", "P07", "P08", "P09", "P10", "P11", "P12", "P13",
        "P14", "P15", "P16", "P17", "P18", "P19", "P20", "Neuve",
    ]))?;
    page["tracks"][20]["kind"] = "video".into();
    harness.state_mut().scene = scene(&page.to_string(), NO_MEDIA)?;
    harness.run_steps(2);
    assert!(
        harness.query_by_label("Neuve").is_some(),
        "la vidéo ajoutée cachée"
    );
    assert!(
        harness.query_by_label("P01").is_none(),
        "le bas encore montré"
    );
    Ok(())
}
