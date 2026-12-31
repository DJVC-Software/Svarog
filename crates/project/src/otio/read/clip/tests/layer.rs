//! Un clip sur un générateur : le calque qu'il donne, ou rien.
//!
//! Tous les attendus sont recopiés à la main, et la place du calque est celle de
//! sa métadonnée — l'épreuve pose le clip ailleurs exprès.

use super::*;

/// Une référence à un générateur nommé `kind`.
fn generator(kind: &str) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"GeneratorReference.1","generator_kind":"{kind}",
        "parameters":{{}},"available_range":null}}"#
    )
}

/// Un clip sur notre générateur donne son calque, et **pas** de clip : sa place
/// est celle de sa métadonnée — zéro à deux secondes —, non celle où le curseur
/// l'a posé, quatre secondes.
#[test]
fn a_generator_clip_gives_its_layer_and_never_a_clip() -> TestResult {
    let object = object(TEXT, &generator("svarog.text"), true)?;
    let (kept, left) = mounted(&object, normal()?, &mut Resolutions::default())?;
    let Kept::Layer(layer) = kept else {
        return Err(format!("{kept:?} n'est pas un calque").into());
    };
    assert_eq!(layer.content(), "Titre");
    assert_eq!(layer.range.start(), Timecode::new(0, 1)?);
    assert_eq!(layer.range.duration(), Timecode::new(2, 1)?);
    assert_eq!(format!("{:?}", layer.id), "LayerId(9)");
    assert_eq!(left, Vec::<String>::new());
    Ok(())
}

/// Le générateur d'un autre logiciel ne laisse ni clip ni calque : un aplat n'a
/// ni texte, ni police, ni ancre à supposer, et il ne joue aucun média. Deux
/// entrées le disent.
#[test]
fn a_generator_that_is_not_ours_leaves_neither_clip_nor_layer() -> TestResult {
    let object = object("{}", &generator("SMPTEBars"), true)?;
    let (kept, left) = mounted(&object, normal()?, &mut Resolutions::default())?;
    assert!(matches!(kept, Kept::Nothing), "{kept:?}");
    assert_eq!(
        left,
        [
            "tracks.children[0].children[0] : générateur « SMPTEBars » non porté",
            "tracks.children[0].children[0] : item Clip.1 non porté",
        ]
    );
    Ok(())
}

/// Notre générateur sans le calque que sa métadonnée devait porter ne laisse rien
/// non plus : le calque ne se prend pas à moitié.
#[test]
fn our_generator_without_its_metadata_leaves_neither() -> TestResult {
    let object = object("{}", &generator("svarog.text"), true)?;
    let (kept, left) = mounted(&object, normal()?, &mut Resolutions::default())?;
    assert!(matches!(kept, Kept::Nothing), "{kept:?}");
    assert_eq!(
        left,
        [
            "tracks.children[0].children[0] : générateur « svarog.text » non porté",
            "tracks.children[0].children[0] : item Clip.1 non porté",
        ]
    );
    Ok(())
}
