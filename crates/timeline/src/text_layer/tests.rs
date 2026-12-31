//! Les règles du calque — le texte borné et sans caractère de commande, la
//! position dans l'image — tenues par le constructeur, les mutateurs et la
//! relecture.

use std::error::Error as StdError;

use crate::color::Rgba;
use crate::error::TextError;
use crate::ids::IdGen;
use crate::text_style::{Align, Outline};
use crate::timecode::Timecode;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Blanc contouré de noir, visible de 1 s à 4 s.
fn layer(content: &str) -> Result<TextLayer, Error> {
    let mut ids = IdGen::new();
    let white = Rgba {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    let black = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    let style = TextStyle {
        font_family: "DejaVu Sans".to_owned(),
        size_px: 48,
        color: white,
        outline: Some(Outline {
            color: black,
            width_px: 2,
        }),
        background: None,
        align: Align::Center,
        finish: crate::Finish::default(),
    };
    let range = TimeRange::new(Timecode::new(1, 1)?, Timecode::new(3, 1)?)?;
    TextLayer::new(ids.fresh()?, range, content, style)
}

#[test]
fn new_centres_the_layer_and_keeps_the_content() -> TestResult {
    let layer = layer("Bonjour")?;
    assert_eq!(layer.content(), "Bonjour");
    assert_eq!(layer.anchor, Anchor::Center);
    assert_eq!(layer.position(), (Ratio::new(1, 2)?, Ratio::new(1, 2)?));
    Ok(())
}

#[test]
fn set_position_accepts_both_edges_and_keeps_the_old_one_on_refusal() -> TestResult {
    let mut layer = layer("Bonjour")?;
    let (zero, one) = (Ratio::new(0, 1)?, Ratio::new(1, 1)?);
    layer.set_position(zero, one)?;
    assert_eq!(
        layer.position(),
        (zero, one),
        "les deux bords sont dans l'image"
    );
    let beyond = Ratio::new(1_001, 1_000)?;
    let refused = layer.set_position(Ratio::HALF, beyond);
    assert_eq!(
        refused,
        Err(Error::PositionOutOfImage {
            x: Ratio::HALF,
            y: beyond,
        })
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("position (1/2, 1001/1000) hors de l'image".to_owned())
    );
    assert!(layer.set_position(beyond, Ratio::HALF).is_err());
    assert_eq!(layer.position(), (zero, one), "le refus ne change rien");
    Ok(())
}

#[test]
fn new_counts_characters_not_bytes_up_to_the_limit() -> TestResult {
    // 2 000 caractères de deux octets : 4 000 octets, dans la limite.
    let longest = "é".repeat(2_000);
    assert_eq!(layer(&longest)?.content(), longest);
    let refused = layer(&"é".repeat(2_001));
    assert_eq!(refused, Err(TextError::TooLong { len: 2_001 }.into()));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("texte de 2001 caractères, au plus 2000".to_owned())
    );
    Ok(())
}

#[test]
fn set_content_replaces_the_text_and_keeps_the_old_one_on_refusal() -> TestResult {
    let mut layer = layer("Bonjour")?;
    layer.set_content("Здраво")?;
    assert_eq!(layer.content(), "Здраво");
    assert_eq!(
        layer.set_content("x".repeat(2_001)),
        Err(TextError::TooLong { len: 2_001 }.into())
    );
    assert_eq!(layer.content(), "Здраво", "le refus ne change rien");
    Ok(())
}

#[test]
fn json_form_is_stable_and_round_trips() -> TestResult {
    let mut layer = layer("Bonjour")?;
    layer.anchor = Anchor::BottomCenter;
    layer.set_position(Ratio::HALF, Ratio::new(9, 10)?)?;
    let json = serde_json::to_string(&layer)?;
    assert_eq!(
        json,
        concat!(
            r##"{"id":0,"range":{"start":"1/1","duration":"3/1"},"content":"Bonjour","##,
            r##""style":{"font_family":"DejaVu Sans","size_px":48,"color":"#ffffffff","##,
            r##""outline":{"color":"#000000ff","width_px":2},"background":null,"align":"Center"},"##,
            r##""anchor":"BottomCenter","position":["1/2","9/10"]}"##
        )
    );
    let read: TextLayer = serde_json::from_str(&json)?;
    assert_eq!(read, layer);
    assert_eq!(serde_json::to_string(&read)?, json, "réécrit à l'identique");
    Ok(())
}

/// Message de refus du JSON, ou le JSON lui-même s'il passe.
fn refused(json: &str) -> String {
    match serde_json::from_str::<TextLayer>(json) {
        Ok(_) => format!("{json} accepté"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn json_refuses_a_content_beyond_the_limit_and_an_unknown_field() -> TestResult {
    let json = serde_json::to_string(&layer("Bonjour")?)?;
    let too_long = json.replace("\"Bonjour\"", &format!("\"{}\"", "x".repeat(2_001)));
    let message = refused(&too_long);
    assert!(
        message.starts_with("texte de 2001 caractères, au plus 2000"),
        "{message}"
    );
    let unknown = json.replace("\"anchor\"", "\"rotation\":0,\"anchor\"");
    let message = refused(&unknown);
    assert!(message.starts_with("unknown field `rotation`"), "{message}");
    Ok(())
}

#[test]
fn json_refuses_a_position_outside_the_image() -> TestResult {
    let json = serde_json::to_string(&layer("Bonjour")?)?;
    let outside = json.replace(r#"["1/2","1/2"]"#, r#"["1/2","3/2"]"#);
    assert_ne!(outside, json, "la position est bien dans le JSON");
    let message = refused(&outside);
    assert!(
        message.starts_with("position (1/2, 3/2) hors de l'image"),
        "{message}"
    );
    let negative = json.replace(r#"["1/2","1/2"]"#, r#"["-1/2","1/2"]"#);
    assert!(refused(&negative).starts_with("rapport -1/2 négatif"));
    Ok(())
}

/// Le contenu exact qui amputait le script de filtres que ffmpeg lit : un
/// NUL entre deux mots (SV-212).
const WITH_NUL: &str = "avant\u{0}apres";

#[test]
fn new_refuses_a_control_character_and_names_its_rank() {
    let refused = layer(WITH_NUL);
    assert_eq!(
        refused,
        Err(TextError::ControlChar { code: 0, index: 6 }.into())
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("texte : caractère de commande U+0000 au caractère 6".to_owned())
    );
    // Le retour chariot déplace le texte dessiné sans se voir : refusé
    // lui aussi, et nommé par son rang.
    assert_eq!(
        layer("haut\rbas").map_err(|error| error.to_string()),
        Err("texte : caractère de commande U+000D au caractère 5".to_owned())
    );
}

#[test]
fn a_line_break_and_a_tab_stay_text() -> TestResult {
    // Les deux seuls caractères de commande qu'un titre porte : le saut de
    // ligne est mesuré sans danger dans un `drawtext`, la tabulation est un
    // blanc que l'échappement du graphe protège.
    assert_eq!(layer("haut\nbas")?.content(), "haut\nbas");
    assert_eq!(layer("a\tb")?.content(), "a\tb");
    Ok(())
}

#[test]
fn set_content_refuses_a_control_character_and_keeps_the_old_text() -> TestResult {
    let mut layer = layer("Bonjour")?;
    assert_eq!(
        layer.set_content(WITH_NUL),
        Err(TextError::ControlChar { code: 0, index: 6 }.into())
    );
    assert_eq!(layer.content(), "Bonjour", "le refus ne change rien");
    Ok(())
}

#[test]
fn json_refuses_a_content_carrying_a_nul_escape() -> TestResult {
    // La porte réellement atteignable : un fichier de projet portant
    // `\u0000` dans le contenu d'un calque. `serde_json` le relit sans
    // broncher — c'est `Content::try_from` qui refuse.
    let json = serde_json::to_string(&layer("Bonjour")?)?;
    let with_nul = json.replace("\"Bonjour\"", r#""avant\u0000apres""#);
    assert_ne!(with_nul, json, "le contenu est bien dans le JSON");
    let message = refused(&with_nul);
    assert!(
        message.starts_with("texte : caractère de commande U+0000 au caractère 6"),
        "{message}"
    );
    Ok(())
}
