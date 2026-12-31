//! Le calque d'un clip sur un générateur : ce qui revient, ce qui est laissé,
//! ce qui est refusé.
//!
//! Tous les attendus sont recopiés à la main. Le bloc est recopié de
//! l'instantané de l'export (`otio/snapshots/`), non produit par lui.

use std::error::Error as StdError;

use serde_json::json;
use svarog_timeline::{Anchor, Ratio, Timecode};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit du clip dans le document : le premier de la piste des titres.
const AT: &str = "tracks.children[2].children[1]";

/// La métadonnée d'un clip-calque, telle que l'instantané l'écrit : le tiers
/// inférieur, visible de 2 s à 5 s, ancré par le bas aux 9/10 de la hauteur.
const LOWER_THIRD: &str = r##"{"svarog":{"text":{"anchor":"BottomCenter",
    "content":"Tiers inférieur","id":10,"position":["1/2","9/10"],
    "range":{"duration":"3/1","start":"2/1"},
    "style":{"align":"Center","background":null,"color":"#ffffffff",
    "font_family":"DejaVu Sans","outline":null,"size_px":48}}}}"##;

/// La `metadata` qu'écrit ce texte.
fn metadata(written: &str) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(written)?)
}

/// Le calque du clip, et ce qu'il laisse.
fn read(
    generator: &str,
    metadata: &Value,
) -> Result<(Option<TextLayer>, Vec<Dropped>), Box<dyn StdError>> {
    let mut dropped = Vec::new();
    let layer = layer(generator, metadata, AT, &mut dropped)?;
    Ok((layer, dropped))
}

/// Le calque entier revient de la métadonnée, **place comprise** : le
/// `source_range` d'un clip-calque part de zéro, et une lecture qui y prendrait
/// la place poserait ce tiers inférieur au début du montage. Les cinq attendus
/// sont écrits à la main.
#[test]
fn our_generator_gives_back_the_whole_layer() -> TestResult {
    let (layer, dropped) = read("svarog.text", &metadata(LOWER_THIRD)?)?;
    let layer = layer.ok_or("aucun calque")?;
    assert_eq!(layer.content(), "Tiers inférieur");
    assert_eq!(layer.range.start(), Timecode::new(2, 1)?);
    assert_eq!(layer.range.duration(), Timecode::new(3, 1)?);
    assert_eq!(layer.anchor, Anchor::BottomCenter);
    assert_eq!(layer.position(), (Ratio::new(1, 2)?, Ratio::new(9, 10)?));
    assert_eq!(serde_json::to_value(layer.id)?, json!(10));
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Le générateur d'un autre logiciel est nommé et laissé : le clip revient sans
/// calque. Un aplat de couleur n'a ni texte, ni police, ni ancre à supposer, et
/// refuser le fichier perdrait tout le montage pour un clip que le montage ne
/// porte pas.
#[test]
fn a_generator_that_is_not_ours_leaves_no_layer() -> TestResult {
    for generator in ["SMPTEBars", "AVID_10_Step", "svarog.texte", ""] {
        let (layer, dropped) = read(generator, &metadata(LOWER_THIRD)?)?;
        assert!(layer.is_none(), "{generator}");
        assert_eq!(dropped, vec![Dropped::generator(AT, generator)]);
    }
    Ok(())
}

/// Notre générateur sans notre métadonnée — un tiers qui ne l'aurait pas
/// préservée — est nommé et laissé aussi : la durée du clip seule ne fait pas un
/// calque, et il n'y a ni texte ni style à inventer.
#[test]
fn our_generator_without_its_metadata_leaves_no_layer() -> TestResult {
    for written in ["{}", r#"{"Resolve_OTIO":{"Effects":{}}}"#] {
        let (layer, dropped) = read("svarog.text", &metadata(written)?)?;
        assert!(layer.is_none(), "{written}");
        assert_eq!(
            dropped,
            vec![Dropped::generator(AT, "svarog.text")],
            "{written}"
        );
    }
    Ok(())
}

/// Les règles d'un calque ne s'assouplissent pas parce qu'il arrive par un
/// fichier OTIO : une position hors de l'image est refusée par le domaine, et le
/// refus dit où dans le document. Le message est celui du domaine, recopié.
#[test]
fn a_layer_the_domain_refuses_is_refused_here() -> TestResult {
    let outside = LOWER_THIRD.replace(r#"["1/2","9/10"]"#, r#"["3/2","1/2"]"#);
    let mut dropped = Vec::new();
    let error = layer("svarog.text", &metadata(&outside)?, AT, &mut dropped)
        .err()
        .ok_or("accepté")?;
    assert!(matches!(error, Error::OtioField { .. }), "{error:?}");
    assert_eq!(
        error.to_string(),
        "import OTIO : tracks.children[2].children[1].metadata.svarog : \
         position (3/2, 1/2) hors de l'image"
    );
    Ok(())
}

/// Un bloc de calque incomplet est un refus : le style d'un titre ne se devine
/// pas, et lui en donner un d'office rendrait un carton que personne n'a
/// composé.
#[test]
fn a_layer_block_that_lacks_a_field_is_refused() -> TestResult {
    let bare = r#"{"svarog":{"text":{"id":10,"content":"Titre"}}}"#;
    let mut dropped = Vec::new();
    let error = layer("svarog.text", &metadata(bare)?, AT, &mut dropped)
        .err()
        .ok_or("accepté")?;
    assert!(matches!(error, Error::OtioField { .. }), "{error:?}");
    assert_eq!(dropped, Vec::new());
    Ok(())
}
