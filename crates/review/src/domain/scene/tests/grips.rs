//! Ce que la scène dit aux poignées (SV-268) : la cadence du projet, le
//! verrou de chaque piste, le groupe de liens de chaque clip, et les
//! membres d'un groupe ; et la source d'un clip, que son rognage redit au
//! serveur (SV-344). Le projet de test n'a ni verrou ni lien : ses pages
//! en reçoivent ici, à la main.

use svarog_timeline::FrameRate;

use super::*;

/// La scène de la page du projet de test retouchée par `edit`.
fn edited(edit: impl FnOnce(&mut Value)) -> Result<Scene, Box<dyn StdError>> {
    let mut reply: Value = serde_json::from_str(TEST_100)?;
    edit(&mut reply);
    let page = serde_json::from_value(reply)?;
    let media = serde_json::from_str(TEST_MEDIA)?;
    Ok(Scene::assemble(vec![page], vec![media])?)
}

/// La mutation qu'il tue, dans `domain/scene.rs` : la cadence écrite à
/// 24/1 au lieu d'être lue, qui la donne aussi au projet riche, à 25/1.
#[test]
fn the_scene_keeps_the_frame_rate_its_server_names() -> TestResult {
    assert_eq!(test_scene()?.frame_rate(), FrameRate::new(24, 1)?);
    let page = serde_json::from_str(RICHE_100)?;
    let media = serde_json::from_str(NO_MEDIA)?;
    let riche = Scene::assemble(vec![page], vec![media])?;
    assert_eq!(riche.frame_rate(), FrameRate::new(25, 1)?);
    Ok(())
}

/// V1 verrouillée dans la page, la voix non.
///
/// Les mutations qu'il tue, dans `domain/scene.rs` : le verrou jamais lu,
/// qui laisse V1 ouverte ; le verrou d'une piste donné à toutes.
#[test]
fn a_locked_track_reads_locked_and_the_other_does_not() -> TestResult {
    let scene = edited(|reply| reply["tracks"][0]["locked"] = Value::from(true))?;
    let locks: Vec<(&str, bool)> = scene
        .lanes()
        .iter()
        .map(|lane| (lane.name.as_str(), lane.locked))
        .collect();
    assert_eq!(locks, [("V1", true), ("Voix", false)]);
    Ok(())
}

/// Plan3, le clip 8 sur V1, et la voix, le clip 9 sur sa piste, liés dans
/// le groupe 17 ; plan1 et plan2 hors groupe, `null` comme le serveur
/// l'écrit.
///
/// Les mutations qu'il tue : un groupe nul lu comme une chaîne vide
/// (`unwrap_or_default`), qui lierait plan1 et plan2 entre eux, dans
/// `domain/scene/page.rs` ; l'index qui ne garde que le premier membre
/// d'un groupe, dans `domain/scene/links.rs`, qui perd la voix.
#[test]
fn linked_clips_name_their_group_and_the_group_names_them() -> TestResult {
    let scene = edited(|reply| {
        reply["clips"][2]["link_group_id"] = Value::from("17");
        reply["clips"][3]["link_group_id"] = Value::from("17");
    })?;
    let [video, voice] = scene.lanes() else {
        return Err(format!("{} pistes", scene.lanes().len()).into());
    };
    let group = Some(LinkId("17".to_owned()));
    let links: Vec<Option<LinkId>> = video
        .clips
        .items()
        .iter()
        .map(|clip| clip.link.clone())
        .collect();
    assert_eq!(links, [None, None, group.clone()]);
    let voice_link = voice.clips.items().first().map(|clip| clip.link.clone());
    assert_eq!(voice_link, Some(group));
    let members: Vec<(&str, &str)> = scene
        .linked(&LinkId("17".to_owned()))
        .map(|(lane, clip)| (lane.track_id.0.as_str(), clip.id.0.as_str()))
        .collect();
    assert_eq!(members, [("4", "8"), ("5", "9")]);
    assert_eq!(scene.linked(&LinkId(String::new())).count(), 0);
    Ok(())
}

/// Une page sans cadence, ou dont une piste ne dit pas son verrou, n'est
/// pas une page : lue par défaut, elle laisserait croire une piste
/// ouverte, ou une grille de trames que le projet n'a pas.
///
/// Les mutations qu'il tue, dans `domain/scene/page.rs` : un verrou absent
/// lu `false` (`#[serde(default)]`) ; une cadence absente lue 24/1.
#[test]
fn a_page_without_its_frame_rate_or_a_lock_does_not_decode() -> TestResult {
    let reply: Value = serde_json::from_str(TEST_100)?;
    let mut no_rate = reply.clone();
    no_rate.as_object_mut().ok_or("page")?.remove("frame_rate");
    let mut no_lock = reply.clone();
    no_lock["tracks"][1]
        .as_object_mut()
        .ok_or("piste")?
        .remove("locked");
    for broken in [no_rate, no_lock] {
        let decoded = serde_json::from_value::<Page>(broken);
        assert!(decoded.is_err(), "{decoded:?}");
    }
    serde_json::from_value::<Page>(reply)?;
    Ok(())
}

/// Un clip qui ne dit pas sa source n'est pas un clip lu : la fenêtre ne
/// pourrait pas redire au serveur ce qu'elle en a lu (`seen`), et un
/// rognage partirait sur un clip qu'il ne reconnaîtrait pas.
///
/// La mutation qu'il tue, dans `domain/scene/page.rs` : une source
/// facultative, absente admise.
#[test]
fn a_clip_without_its_source_does_not_decode() -> TestResult {
    let mut reply: Value = serde_json::from_str(TEST_100)?;
    reply["clips"][2]
        .as_object_mut()
        .ok_or("clip")?
        .remove("source");
    let decoded = serde_json::from_value::<Page>(reply);
    assert!(decoded.is_err(), "{decoded:?}");
    Ok(())
}
