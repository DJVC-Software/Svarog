use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Les trois formes que `null` prend dans un fichier réécrit — mesuré sur
/// `otiotool --input <notre export> --output tiers.otio` : `color: null`
/// sur les items, `available_image_bounds: null` sur les références —, et
/// les deux vides que notre export écrit. Aucune n'est une perte ; les
/// noter donnerait une entrée par clip sur un fichier intact.
#[test]
fn a_field_the_file_left_empty_is_not_a_loss() -> TestResult {
    let mut dropped = Vec::new();
    for empty in ["null", "{}", "[]"] {
        let value: Value = serde_json::from_str(empty)?;
        note_if_set("tracks.children[0]", "color", &value, &mut dropped);
    }
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Un champ qui porte quelque chose est noté, avec sa place et son nom.
/// Les deux valeurs sont celles qu'un fichier tiers y met : une teinte
/// nommée, et le cadre d'image d'une référence.
#[test]
fn a_field_that_carries_something_is_named_where_it_was_read() -> TestResult {
    let mut dropped = Vec::new();
    let colour: Value = serde_json::from_str(r#""BLUE""#)?;
    note_if_set("tracks.children[0]", "color", &colour, &mut dropped);
    let bounds: Value = serde_json::from_str(r#"{"OTIO_SCHEMA":"Box2d.1"}"#)?;
    note_if_set(
        "tracks.children[0].children[0].media_reference",
        "available_image_bounds",
        &bounds,
        &mut dropped,
    );
    assert_eq!(
        dropped,
        vec![
            Dropped {
                at: "tracks.children[0]".to_owned(),
                kind: DroppedKind::Field {
                    name: "color".to_owned()
                },
            },
            Dropped {
                at: "tracks.children[0].children[0].media_reference".to_owned(),
                kind: DroppedKind::Field {
                    name: "available_image_bounds".to_owned()
                },
            },
        ]
    );
    Ok(())
}

/// Une perte se lit « où : quoi ». Les trois attendus sont recopiés à la
/// main : un message qui échangerait la place et le nom se lirait encore,
/// et ne dirait plus quoi corriger.
#[test]
fn a_loss_says_where_before_what() {
    let field = Dropped::field("tracks.children[2]", "color");
    assert_eq!(
        field.to_string(),
        "tracks.children[2] : champ « color » non porté"
    );
    let effect = Dropped::effect("tracks.children[0].children[1].effects[0]", "FreezeFrame.1");
    assert_eq!(
        effect.to_string(),
        "tracks.children[0].children[1].effects[0] : effet FreezeFrame.1 non porté"
    );
    let reference = Dropped::reference(
        "tracks.children[0].children[0].media_references[PROXY]",
        "ImageSequenceReference.1",
    );
    assert_eq!(
        reference.to_string(),
        "tracks.children[0].children[0].media_references[PROXY] : référence média ImageSequenceReference.1 laissée"
    );
    let item = Dropped::item("tracks.children[1].children[0]", "Stack.1");
    assert_eq!(
        item.to_string(),
        "tracks.children[1].children[0] : item Stack.1 non porté"
    );
    let generator = Dropped::generator("tracks.children[2].children[0]", "SMPTEBars");
    assert_eq!(
        generator.to_string(),
        "tracks.children[2].children[0] : générateur « SMPTEBars » non porté"
    );
    let shape = Dropped::shape("tracks.children[1].children[1]", "Wipe");
    assert_eq!(
        shape.to_string(),
        "tracks.children[1].children[1] : transition de forme « Wipe » non portée"
    );
}

/// Les deux pertes de la résolution des médias, recopiées à la main : l'URL
/// entre guillemets, l'identité dans la forme du domaine. Une entrée qui dirait
/// *pourquoi* un média n'est pas résolu ne se lirait plus de la même façon.
#[test]
fn an_unresolved_media_says_the_url_and_nothing_else() -> TestResult {
    let media = Dropped::media(
        "tracks.children[0].children[0]",
        "file:///C:/m/plan%201.mp4",
    );
    assert_eq!(
        media.to_string(),
        "tracks.children[0].children[0] : média « file:///C:/m/plan%201.mp4 » non résolu"
    );
    let identity = Dropped::identity("tracks.children[1].children[2]", serde_json::from_str("7")?);
    assert_eq!(
        identity.to_string(),
        "tracks.children[1].children[2] : identité de média MediaId(7) non portée"
    );
    Ok(())
}
