//! `metadata.svarog` : ce qui s'y lit, ce qui s'y refuse, et ce que devient la
//! grille de temps d'un fichier qui n'en porte pas.
//!
//! Tous les attendus sont recopiés à la main, et les blocs aussi : ils viennent
//! de l'instantané de l'export (`otio/snapshots/`), **recopiés** et non produits
//! par lui. Une copie à la main ne tombe donc pas quand l'export change de
//! forme — c'est l'instantané qui tombe, et les aller-retours de
//! `read/tests/round_trip/` avec lui. Ce qui est éprouvé ici est la lecture
//! d'une forme donnée ; l'accord des deux directions se joue là-bas.

use std::error::Error as StdError;
use std::num::NonZeroU32;

use serde_json::json;
use svarog_timeline::FrameRate;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit d'un clip dans le document.
const CLIP: &str = "tracks.children[0].children[1]";

/// La `metadata` qu'écrit ce texte de bloc svarog.
fn metadata(block: &str) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(&format!(r#"{{"svarog":{block}}}"#))?)
}

/// Le bloc de la timeline, tel que l'instantané de l'export l'écrit.
const TIMELINE: &str = r#"{"schema_version":1,
    "settings":{"frame_rate":"25/1","resolution":[1920,1080],"time_base":48000}}"#;

/// Le bloc d'un clip qui joue un média, tel que l'instantané l'écrit.
const MEDIA_CLIP: &str = r#"{"id":1,"media":2,"speed":"1/1"}"#;

/// Le bloc d'un clip qui porte un calque, tel que l'instantané l'écrit, réduit
/// à ce qu'un `TextLayer` exige.
const TEXT_CLIP: &str = r##"{"text":{"anchor":"Center","content":"Titre","id":9,
    "position":["1/2","1/2"],"range":{"duration":"2/1","start":"0/1"},
    "style":{"align":"Center","background":null,"color":"#ffffffff",
    "font_family":"DejaVu Sans","outline":null,"size_px":48}}}"##;

/// Les réglages d'une grille donnée par l'appelant : 30 i/s en 1280 × 720,
/// aucun des trois nombres de l'instantané.
fn given() -> Result<TimelineSettings, Box<dyn StdError>> {
    let base = NonZeroU32::new(30).ok_or("base nulle")?;
    Ok(TimelineSettings::new(
        base,
        FrameRate::FPS_30,
        (1_280, 720),
    )?)
}

/// La grille que porte le bloc de la timeline : les trois nombres sont
/// recopiés de l'instantané, et une lecture qui échangerait largeur et hauteur
/// ou prendrait la cadence pour la base de temps ne les rendrait pas.
#[test]
fn the_timeline_block_gives_the_grid_the_file_carries() -> TestResult {
    let meta = timeline(&metadata(TIMELINE)?, "")?.ok_or("aucun bloc")?;
    assert_eq!(meta.schema_version, 1);
    let settings = grid(Some(meta), None, "")?;
    assert_eq!(settings.time_base().get(), 48_000);
    assert_eq!(settings.frame_rate(), FrameRate::FPS_25);
    assert_eq!(settings.resolution(), (1_920, 1_080));
    Ok(())
}

/// Les deux formes d'un clip sont disjointes : chacune se lit sous son type, et
/// **aucune** ne se lit sous l'autre. C'est l'épreuve du piège du ticket — un
/// seul type tolérant, ou un `untagged`, prendrait le calque pour un clip et
/// lui inventerait un identifiant, un média et une vitesse.
#[test]
fn the_two_forms_of_a_clip_do_not_read_as_each_other() -> TestResult {
    let media = metadata(MEDIA_CLIP)?;
    let text = metadata(TEXT_CLIP)?;
    let played = block::<ClipMeta>(&media, CLIP)?.ok_or("aucun bloc de clip")?;
    assert_eq!(serde_json::to_value(played.id)?, json!(1));
    assert_eq!(serde_json::to_value(played.media)?, json!(2));
    assert_eq!(serde_json::to_value(played.speed)?, json!("1/1"));
    let layer = block::<TextMeta>(&text, CLIP)?.ok_or("aucun bloc de calque")?;
    assert_eq!(layer.text.content(), "Titre");
    assert!(
        block::<TextMeta>(&media, CLIP).is_err(),
        "média lu en calque"
    );
    assert!(
        block::<ClipMeta>(&text, CLIP).is_err(),
        "calque lu en média"
    );
    Ok(())
}

/// Un champ qu'un bloc à nous ne connaît pas est un refus, et le refus dit où :
/// l'objet, puis `metadata.svarog`. Ce que la bibliothèque de référence ajoute,
/// elle l'ajoute aux objets OTIO, jamais ici (obstacle 5) ; un champ inconnu
/// dans un bloc à nous vient d'un svarog plus récent, et le lire au mieux
/// perdrait ce qu'il a ajouté sans le dire.
#[test]
fn an_unknown_field_in_one_of_our_blocks_is_refused() -> TestResult {
    let written = metadata(r#"{"id":1,"media":2,"speed":"1/1","gain":"3/2"}"#)?;
    let error = block::<ClipMeta>(&written, CLIP).err().ok_or("accepté")?;
    assert!(matches!(error, Error::OtioField { .. }), "{error:?}");
    assert_eq!(
        error.to_string(),
        "import OTIO : tracks.children[0].children[1].metadata.svarog : \
         unknown field `gain`, expected one of `id`, `media`, `speed`, `volume`, `fade_in`, `fade_out`, `pan`, \
         `effects`, `transform`, `color`, `motion`, `video_effects`, `reverse`, `freeze`, \
         `extension_effects`, `stabilization`"
    );
    Ok(())
}

/// Un bloc présent et incomplet est un refus, non une lecture au mieux : c'est
/// de là que viennent des valeurs que rien d'autre dans le fichier ne porte.
#[test]
fn a_block_that_lacks_a_field_is_refused() -> TestResult {
    let written = metadata(r#"{"id":1,"speed":"1/1"}"#)?;
    let error = block::<ClipMeta>(&written, CLIP).err().ok_or("accepté")?;
    assert_eq!(
        error.to_string(),
        "import OTIO : tracks.children[0].children[1].metadata.svarog : \
         missing field `media`"
    );
    Ok(())
}

/// Un fichier tiers n'a pas de coin `svarog`, et ce n'est pas un refus : il n'a
/// rien perdu, il n'a jamais rien écrit là. Le `metadata` d'un autre logiciel
/// n'est pas le nôtre non plus.
#[test]
fn a_file_without_our_corner_carries_no_block() -> TestResult {
    for other in [
        "{}",
        r#"{"fcp_xml":{"uuid":"c0ffee"}}"#,
        r#"{"Resolve":{}}"#,
    ] {
        let written: Value = serde_json::from_str(other)?;
        assert!(svarog(&written).is_none(), "{other}");
        assert!(block::<ClipMeta>(&written, CLIP)?.is_none(), "{other}");
        assert!(timeline(&written, "")?.is_none(), "{other}");
    }
    Ok(())
}

/// La grille d'un fichier qui n'en porte pas est celle de l'appelant, et celle
/// du fichier passe devant : un fichier de ce logiciel n'est pas relu sur la
/// grille d'un autre montage. Les deux jeux de nombres sont disjoints, pour
/// qu'échanger les deux branches se voie.
#[test]
fn a_grid_the_file_does_not_carry_is_the_one_the_caller_gives() -> TestResult {
    let carried = timeline(&metadata(TIMELINE)?, "")?;
    assert_eq!(grid(None, Some(given()?), "")?, given()?);
    assert_eq!(
        grid(carried, Some(given()?), "")?.resolution(),
        (1_920, 1_080)
    );
    Ok(())
}

/// Sans bloc et sans grille donnée, c'est un refus : OTIO ne porte ni
/// résolution ni base de temps, et le `rate` d'un instant n'est pas la cadence
/// du montage. En deviner une ferait sortir le rendu à une autre vitesse sans
/// que personne ne l'apprenne. La racine n'a pas de nom : son bloc se nomme
/// `metadata.svarog`, sans préfixe.
#[test]
fn without_a_block_and_without_a_given_grid_there_is_no_grid() -> TestResult {
    let error = grid(None, None, "").err().ok_or("accepté")?;
    assert!(matches!(error, Error::OtioField { .. }), "{error:?}");
    assert_eq!(
        error.to_string(),
        "import OTIO : metadata.svarog : champ « settings » manquant, \
         et aucune grille de temps donnée"
    );
    Ok(())
}

/// La version de schéma d'un bloc est celle du fichier projet, et le refus est
/// le sien : un fichier OTIO écrit par un svarog plus récent porte des blocs
/// d'une forme que cette lecture ne connaît pas, et les lire comme les siens
/// les déformerait. 999 est écrit à la main : aucune montée de schéma ne le
/// rendra lisible.
#[test]
fn a_svarog_schema_past_this_software_is_refused() -> TestResult {
    let written = metadata(
        r#"{"schema_version":999,"settings":{"frame_rate":"25/1",
        "resolution":[1920,1080],"time_base":48000}}"#,
    )?;
    let error = timeline(&written, "").err().ok_or("accepté")?;
    assert!(
        matches!(error, Error::SchemaTooNew { found: 999, .. }),
        "{error:?}"
    );
    let first = metadata(
        r#"{"schema_version":0,"settings":{"frame_rate":"25/1",
        "resolution":[1920,1080],"time_base":48000}}"#,
    )?;
    let error = timeline(&first, "").err().ok_or("accepté")?;
    assert!(
        matches!(error, Error::SchemaBeforeFirst { found: 0 }),
        "{error:?}"
    );
    Ok(())
}
