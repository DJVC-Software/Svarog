//! Une transition : sa durée, sa forme, et ce que la lecture refuse plutôt que
//! de le deviner.

use super::*;

/// La durée d'un fondu est la somme de ses deux décalages. Ils sont
/// dissymétriques dans l'épreuve — `1/4` et `3/4` — pour cette seule raison :
/// `2 × in_offset` rendrait `1/2` et resterait invisible sur toute fixture,
/// le domaine centrant l'emprise sur la coupe.
///
/// Et parce qu'ils sont dissymétriques, les deux sont **nommés** : le montage
/// n'en porte que la somme, centrée, donc `[coupe − 1/2 ; coupe + 1/2)` là où
/// le fichier disait `[coupe − 1/4 ; coupe + 3/4)`. Ce qui sort au rendu n'est
/// pas ce que le fichier décrivait, et le taire recentrerait le fondu en
/// silence.
#[test]
fn a_transition_lasts_its_two_offsets_added() -> TestResult {
    let json = r#"{"OTIO_SCHEMA":"Transition.1","metadata":{},"name":"",
        "transition_type":"SMPTE_Dissolve",
        "in_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":4,"value":1},
        "out_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":4,"value":3}}"#;
    let (place, dropped) = read(json)?;
    let fade = fade(&place)?;
    assert_eq!(fade.duration, Timecode::new(1, 1)?);
    assert_eq!(fade.kind, TransitionKind::CrossFade);
    assert_eq!(
        dropped.iter().map(ToString::to_string).collect::<Vec<_>>(),
        [
            "tracks.children[0].children[1] : champ « in_offset » non porté",
            "tracks.children[0].children[1] : champ « out_offset » non porté",
        ]
    );
    Ok(())
}

/// Deux décalages **égaux** ne sont pas une perte : la somme centrée rend
/// exactement l'emprise que le fichier décrivait, et c'est ce que notre export
/// écrit de chaque fondu. Sans cette épreuve, nommer la dissymétrie mettrait
/// deux entrées sur chaque fondu de nos propres fichiers, et l'aller-retour du
/// critère n'aurait plus un rapport vide.
#[test]
fn two_equal_offsets_are_not_a_loss() -> TestResult {
    let json = r#"{"OTIO_SCHEMA":"Transition.1","metadata":{},"name":"",
        "transition_type":"SMPTE_Dissolve",
        "in_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":4,"value":1},
        "out_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":4,"value":1}}"#;
    let (place, dropped) = read(json)?;
    assert_eq!(fade(&place)?.duration, Timecode::new(1, 2)?);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// La forme vient de la métadonnée, non du type : l'export écrit
/// `Custom_Transition` pour un passage par le noir comme par le blanc, et
/// `transition_type` ne les distingue pas.
#[test]
fn a_transition_shape_comes_from_the_metadata_not_from_the_type() -> TestResult {
    let json = r#"{"OTIO_SCHEMA":"Transition.1","metadata":{"svarog":{"kind":"DipToWhite"}},
        "name":"","transition_type":"Custom_Transition",
        "in_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":12},
        "out_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":13}}"#;
    let (place, dropped) = read(json)?;
    let fade = fade(&place)?;
    assert_eq!(fade.kind, TransitionKind::DipToWhite);
    assert_eq!(fade.duration, Timecode::new(1, 1)?);
    // `12/25` et `13/25` : dissymétriques eux aussi, et nommés pour cela.
    assert_eq!(dropped.len(), 2, "{dropped:?}");
    Ok(())
}

/// Une forme que ce logiciel a écrite et que cette lecture ne connaît pas est
/// un refus : retomber sur `transition_type` rendrait un fondu enchaîné là où
/// le montage en portait un autre.
#[test]
fn a_svarog_shape_this_reading_does_not_know_is_refused() -> TestResult {
    let json = r#"{"OTIO_SCHEMA":"Transition.1","metadata":{"svarog":{"kind":"Iris"}},
        "transition_type":"SMPTE_Dissolve",
        "in_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":12},
        "out_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":13}}"#;
    let error = refused(json)?;
    assert!(matches!(error, Error::OtioField { at, .. } if at.ends_with("metadata.svarog.kind")));
    Ok(())
}

/// D'un fichier étranger, une forme que le montage ne nomme pas n'est pas
/// portée : la coupe reste, sans fondu, et rien ne bouge — une transition ne
/// prend aucune place dans la suite. En deviner un fondu enchaîné changerait
/// ce qui sort au rendu.
#[test]
fn a_transition_shape_the_montage_cannot_name_takes_no_place() -> TestResult {
    let json = r#"{"OTIO_SCHEMA":"Transition.1","metadata":{},"transition_type":"Wipe",
        "in_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":12},
        "out_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":13}}"#;
    let (place, dropped) = read(json)?;
    assert_eq!(held(&place)?, Timecode::new(0, 1)?);
    assert_eq!(
        dropped,
        vec![Dropped::shape("tracks.children[0].children[1]", "Wipe")]
    );
    Ok(())
}

/// Les deux décalages sont exigés : sans eux la durée du fondu serait
/// inventée, et un fondu de durée inventée mange du matériau des deux clips.
#[test]
fn a_transition_without_its_offsets_is_refused() -> TestResult {
    let json = r#"{"OTIO_SCHEMA":"Transition.1","transition_type":"SMPTE_Dissolve",
        "out_offset":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":13}}"#;
    assert_eq!(
        refused(json)?.to_string(),
        "import OTIO : tracks.children[0].children[1] : champ « in_offset » manquant"
    );
    Ok(())
}
