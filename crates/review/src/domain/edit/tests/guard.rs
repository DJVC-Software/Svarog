//! La garde (`edit/guard.rs`) : ce que l'échange relit, une piste à la
//! fois, ce qu'un rognage relit ensuite entier, et quand la relecture la
//! tient pour vraie. Les pages sont celle du projet de test, retouchées à
//! la main comme le serveur les rendrait après l'écriture d'un autre.

use super::*;

/// La page du projet de test retouchée par `edit`.
fn page(edit: impl FnOnce(&mut Value)) -> Result<Page, Box<dyn StdError>> {
    let mut reply: Value = serde_json::from_str(TEST_100)?;
    edit(&mut reply);
    Ok(serde_json::from_value(reply)?)
}

/// Une coupe sur `guard` : la garde la juge comme tout geste qui n'est pas
/// un rognage, sur la piste et la place de chaque clip.
fn guarding(guard: Vec<Placed>) -> Result<Edit, Box<dyn StdError>> {
    Ok(Edit {
        op: Op::Split {
            track: track("4"),
            at: at(15, 2)?,
        },
        guard,
    })
}

/// Ce qu'un autre a écrit depuis la lecture, nommé, et la page retouchée
/// comme le serveur la rendrait.
type Change = (&'static str, fn(&mut Value));

/// Plan2 tel que la scène le place.
fn plan2() -> Result<Placed, Box<dyn StdError>> {
    placed("4", "7", at(3, 1)?, at(6, 1)?)
}

fn watch(on: &str, start: i64, end: i64) -> Result<Watch, Box<dyn StdError>> {
    Ok(Watch {
        track: track(on),
        range: TimeRange::new(at(start, 1)?, at(end - start, 1)?)?,
    })
}

/// Les mutations qu'il tue : une lecture par clip ; l'intervalle du
/// premier clip seul ; le second clip oublié.
#[test]
fn a_cut_is_watched_once_over_its_two_clips() -> TestResult {
    let cut = guarding(vec![plan2()?, plan3()?])?;
    assert_eq!(cut.watches()?, [watch("4", 3, 9)?]);
    Ok(())
}

/// Les mutations qu'il tue : les deux clips relus sur la seule piste du
/// premier ; le membre oublié.
#[test]
fn each_member_is_watched_on_its_own_track_in_guard_order() -> TestResult {
    let linked = guarding(vec![plan3()?, voice()?])?;
    assert_eq!(linked.watches()?, [watch("4", 6, 9)?, watch("5", 1, 11)?]);
    Ok(())
}

/// La mutation qu'il tue : une garde qui ne tient jamais, et aucune
/// écriture ne part.
#[test]
fn a_guard_holds_while_each_clip_is_where_the_scene_placed_it() -> TestResult {
    let linked = guarding(vec![plan3()?, voice()?])?;
    assert!(linked.holds(&[page(|_| {})?]));
    Ok(())
}

/// Plan3 décalé, rogné, passé sur Voix ou retiré, la voix décalée, ou
/// aucune page : la garde ne tient pas.
///
/// Les mutations qu'il tue, dans `edit/guard.rs` : la garde qui ne
/// compare que l'identifiant ; que le début ; qu'un clip sur tous
/// (`any` pour `all`) ; la piste ignorée.
#[test]
fn a_clip_moved_trimmed_rehomed_or_gone_breaks_the_guard() -> TestResult {
    let linked = guarding(vec![plan3()?, voice()?])?;
    let changes: [Change; 5] = [
        ("décalé", |reply| {
            reply["clips"][2]["position"] = Value::from("7/1");
        }),
        ("rogné", |reply| {
            reply["clips"][2]["duration"] = Value::from("2/1");
        }),
        ("sur Voix", |reply| {
            reply["clips"][2]["track_id"] = Value::from("5");
        }),
        ("retiré", |reply| {
            if let Some(clips) = reply["clips"].as_array_mut() {
                clips.remove(2);
            }
        }),
        ("voix décalée", |reply| {
            reply["clips"][3]["position"] = Value::from("2/1");
        }),
    ];
    for (change, edit) in changes {
        assert!(!linked.holds(&[page(edit)?]), "{change}");
    }
    assert!(!linked.holds(&[]));
    Ok(())
}

/// Le rognage du début de plan3, lié à la voix, tel que la scène l'a lu.
fn trimming() -> Result<Edit, Box<dyn StdError>> {
    Ok(Edit {
        op: Op::Trim {
            clip: clip("8"),
            edge: Edge::In,
            delta: at(7, 24)?,
            seen: seen_plan3(vec![voice_seen()?])?,
        },
        guard: vec![plan3()?, voice()?],
    })
}

/// La page du projet de test sans ses clips de rang `gone`, croissants :
/// ce que rendrait la relecture d'un intervalle qu'ils ont quitté.
fn without(gone: &[usize]) -> Result<Page, Box<dyn StdError>> {
    page(|reply| {
        if let Some(clips) = reply["clips"].as_array_mut() {
            for &clip in gone.iter().rev() {
                clips.remove(clip);
            }
        }
    })
}

/// Plan3 lié à la voix, rogné : la garde tient tant que chacun est sur sa
/// piste, décalé, rogné ou glissé, ce que `seen` dit au serveur ; plan3
/// passé sur Voix, ou retiré, la fait tomber, ce que `seen` ne dit pas.
///
/// Les mutations qu'il tue, dans `edit/guard.rs` : le rognage comparé à sa
/// place, comme une autre opération, que le serveur ne refuse alors jamais
/// en `stale_clip` ; la piste ignorée d'un rognage.
#[test]
fn a_trim_is_guarded_on_the_track_of_each_clip_only() -> TestResult {
    let trim = trimming()?;
    let kept: [Change; 3] = [
        ("décalé", |reply| {
            reply["clips"][2]["position"] = Value::from("7/1");
        }),
        ("rogné", |reply| {
            reply["clips"][2]["duration"] = Value::from("2/1");
        }),
        ("voix glissée", |reply| {
            reply["clips"][3]["source"]["start"] = Value::from("1/1");
        }),
    ];
    for (change, edit) in kept {
        assert!(trim.holds(&[page(edit)?]), "{change}");
    }
    let broken: [Change; 2] = [
        ("sur Voix", |reply| {
            reply["clips"][2]["track_id"] = Value::from("5");
        }),
        ("retiré", |reply| {
            if let Some(clips) = reply["clips"].as_array_mut() {
                clips.remove(2);
            }
        }),
    ];
    for (change, edit) in broken {
        assert!(!trim.holds(&[page(edit)?]), "{change}");
    }
    Ok(())
}

/// Le rognage de plan3, lié à la voix : plan3 et la voix absents de la
/// relecture, déplacés hors de l'intervalle relu, sur leur piste ou
/// ailleurs, V1 puis Voix se relisent entières ; plan3 seul absent, V1
/// seule ; tous deux là, aucune. Une coupe n'en relit aucune : elle ne
/// tient qu'à la place lue. Plan3 retrouvé en 12 s dans la relecture
/// entière de V1, la garde du rognage tient.
///
/// Les mutations qu'il tue, dans `edit/guard.rs` : aucune piste relue
/// entière, où la garde dit « projet modifié » d'un clip que l'agent a
/// déplacé sur sa piste ; une piste relue pour toute opération.
#[test]
fn a_trim_rereads_whole_the_track_of_a_clip_its_range_did_not_return() -> TestResult {
    let trim = trimming()?;
    let both = [track("4"), track("5")];
    assert_eq!(trim.strays(&[without(&[2, 3])?]), both);
    assert_eq!(trim.strays(&[without(&[2])?]), [track("4")]);
    assert_eq!(trim.strays(&[page(|_| {})?]), Vec::<TrackId>::new());
    let cut = guarding(vec![plan3()?, voice()?])?;
    assert_eq!(cut.strays(&[without(&[2])?]), Vec::<TrackId>::new());
    let along = page(|reply| reply["clips"][2]["position"] = Value::from("12/1"))?;
    assert!(trim.holds(&[without(&[2])?, along]));
    Ok(())
}
