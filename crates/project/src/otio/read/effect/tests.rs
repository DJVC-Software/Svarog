//! La vitesse d'un clip, et ce que la liste de ses effets laisse.
//!
//! Les deux écritures du même effet sont relevées sur des fichiers : la
//! nôtre, et la sienne après `otiotool`. Les fractions attendues sont
//! recopiées à la main — l'inverse d'une vitesse se lit encore, et joue le
//! plan à l'envers de ce que le fichier dit.

use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit dans le document, celui du second enfant de la première
/// piste.
const AT: &str = "tracks.children[0].children[1]";

/// Un effet tel que notre export l'écrit : deux fois la vitesse normale.
const OURS: &str = r#"{"OTIO_SCHEMA":"LinearTimeWarp.1","metadata":{},"name":"",
    "effect_name":"","time_scalar":2.0}"#;

/// Le même après `otiotool` : le champ `enabled` en plus, relevé sur
/// `tiers_rich.otio`.
const REWRITTEN: &str = r#"{"OTIO_SCHEMA":"LinearTimeWarp.1","metadata":{},"name":"",
    "effect_name":"","enabled":true,"time_scalar":2.0}"#;

/// La vitesse qu'écrit cette liste d'effets, et ce qu'elle laisse.
fn read(json: &str) -> Result<(Option<Ratio>, Vec<Dropped>), Box<dyn StdError>> {
    let effects: Vec<Effect> = serde_json::from_str(json)?;
    let mut dropped = Vec::new();
    let found = speed(&effects, AT, &mut dropped)?;
    Ok((found, dropped))
}

/// Le refus, pour les listes qui n'en portent pas un.
fn refused(json: &str) -> Result<Error, Box<dyn StdError>> {
    let effects: Vec<Effect> = serde_json::from_str(json)?;
    let mut dropped = Vec::new();
    match speed(&effects, AT, &mut dropped) {
        Ok(found) => Err(format!("{found:?} accepté").into()),
        Err(error) => Ok(error),
    }
}

/// La vitesse de notre export revient exacte, sous ses deux écritures :
/// `2.0` est deux fois la normale, `0.5` la moitié. Les deux fractions
/// sont recopiées à la main — l'inverse se lirait encore, et jouerait le
/// plan à l'envers de ce que le fichier dit.
#[test]
fn the_speed_of_a_time_warp_reads_back_exact() -> TestResult {
    let (double, dropped) = read(&format!("[{OURS}]"))?;
    assert_eq!(double, Some(Ratio::new(2, 1)?));
    assert_eq!(dropped, Vec::new());
    let (rewritten, dropped) = read(&format!("[{REWRITTEN}]"))?;
    assert_eq!(rewritten, Some(Ratio::new(2, 1)?));
    assert_eq!(dropped, Vec::new());
    let half = OURS.replace("2.0", "0.5");
    let (slow, dropped) = read(&format!("[{half}]"))?;
    assert_eq!(slow, Some(Ratio::new(1, 2)?));
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Aucun effet : aucune vitesse à lire, et rien de perdu. C'est le cas des cinq
/// `Clip.1` de `fixtures::multitrack()` — trois clips-média et deux calques
/// texte —, dont l'export écrit `"effects": []` à chacun.
#[test]
fn a_clip_without_effects_carries_no_speed() -> TestResult {
    let (found, dropped) = read("[]")?;
    assert_eq!(found, None);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Un effet que le fichier désactive n'est pas une vitesse, et il est
/// nommé : l'appliquer jouerait un plan à une vitesse que son fichier dit
/// de ne pas appliquer.
#[test]
fn an_effect_the_file_disables_is_not_a_speed() -> TestResult {
    let disabled = REWRITTEN.replace("\"enabled\":true", "\"enabled\":false");
    let (found, dropped) = read(&format!("[{disabled}]"))?;
    assert_eq!(found, None);
    assert_eq!(
        dropped,
        vec![Dropped::effect(
            "tracks.children[0].children[1].effects[0]",
            "LinearTimeWarp.1"
        )]
    );
    Ok(())
}

/// Un effet d'un autre schéma est nommé et laissé, `time_scalar` ou non :
/// un `FreezeFrame.1` en porte un, à zéro, et le lire comme une vitesse
/// donnerait un clip que le domaine n'accepte qu'au calcul de sa place.
#[test]
fn an_effect_that_is_not_a_time_warp_is_named_not_read() -> TestResult {
    let freeze = r#"{"OTIO_SCHEMA":"FreezeFrame.1","metadata":{},"name":"",
        "effect_name":"","time_scalar":0.0}"#;
    let (found, dropped) = read(&format!("[{freeze}]"))?;
    assert_eq!(found, None);
    assert_eq!(
        dropped,
        vec![Dropped::effect(
            "tracks.children[0].children[1].effects[0]",
            "FreezeFrame.1"
        )]
    );
    Ok(())
}

/// Deux vitesses sur un clip : la première est lue, la seconde nommée. Les
/// composer rendrait `1/1` de `2` et `1/2`, et la dernière seule `1/2` :
/// les deux se distinguent de `2/1` sur ce texte-là.
#[test]
fn a_second_time_warp_is_named_not_composed() -> TestResult {
    let half = OURS.replace("2.0", "0.5");
    let (found, dropped) = read(&format!("[{OURS},{half}]"))?;
    assert_eq!(found, Some(Ratio::new(2, 1)?));
    assert_eq!(
        dropped,
        vec![Dropped::effect(
            "tracks.children[0].children[1].effects[1]",
            "LinearTimeWarp.1"
        )]
    );
    Ok(())
}

/// Une vitesse nulle ou négative est refusée à la lecture de l'effet, une
/// couche avant le domaine : le zéro, qu'il admet comme proportion, ne
/// tomberait qu'au calcul de la place du clip.
#[test]
fn a_zero_or_negative_speed_is_refused_where_it_is_read() -> TestResult {
    let zero = refused(&format!("[{}]", OURS.replace("2.0", "0.0")))?;
    assert!(
        matches!(
            zero,
            Error::OtioImportTime {
                source: TimelineError::ZeroSpeed,
                ..
            }
        ),
        "{zero:?}"
    );
    // L'endroit nomme le champ fautif — le `time_scalar` du premier effet —,
    // recopié à la main : « vitesse nulle » seul ne dit pas quel nombre corriger.
    assert_eq!(
        zero.to_string(),
        concat!(
            "import OTIO : tracks.children[0].children[1].effects[0].time_scalar : ",
            "vitesse nulle"
        )
    );
    let negative = refused(&format!("[{}]", OURS.replace("2.0", "-2.0")))?;
    assert!(
        matches!(
            negative,
            Error::OtioImportTime {
                source: TimelineError::NegativeRatio { num: -2, .. },
                ..
            }
        ),
        "{negative:?}"
    );
    Ok(())
}

/// Une vitesse absente, qu'aucune fraction n'écrit, ou d'un schéma plus
/// récent : trois refus, jamais une vitesse normale d'office — un plan
/// joué à la mauvaise vitesse déplace tout ce qui suit.
#[test]
fn a_time_warp_this_reading_cannot_read_is_refused() -> TestResult {
    let bare = r#"{"OTIO_SCHEMA":"LinearTimeWarp.1","metadata":{},"name":""}"#;
    let missing = refused(&format!("[{bare}]"))?;
    assert!(matches!(missing, Error::OtioField { .. }), "{missing:?}");
    assert_eq!(
        missing.to_string(),
        "import OTIO : tracks.children[0].children[1].effects[0] : \
         champ « time_scalar » manquant"
    );
    let odd = refused(&format!("[{}]", OURS.replace("2.0", "0.8545454551724138")))?;
    assert!(matches!(odd, Error::OtioInexactTime { .. }), "{odd:?}");
    let ahead = refused(&format!("[{}]", OURS.replace("TimeWarp.1", "TimeWarp.2")))?;
    assert!(
        matches!(
            ahead,
            Error::OtioSchemaTooNew {
                found: 2,
                supported: 1,
                ..
            }
        ),
        "{ahead:?}"
    );
    Ok(())
}
