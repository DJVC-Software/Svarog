//! Un nombre JSON en fraction : les deux chemins, entier et flottant, et la
//! frontière où le second est refusé plutôt qu'arrondi.

use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit du document que ces épreuves donnent : le refus le recopie.
const AT: &str = "tracks.children[0].children[1].source_range.duration.rate";

/// La fraction du nombre qu'écrit ce texte, comme un fichier le donne.
fn read(json: &str) -> Result<(i64, u32), Box<dyn StdError>> {
    Ok(fraction(&serde_json::from_str::<Number>(json)?, AT)?)
}

/// Le refus, pour les textes qui n'en portent pas un.
fn refused(json: &str) -> Result<Error, Box<dyn StdError>> {
    match fraction(&serde_json::from_str::<Number>(json)?, AT) {
        Ok(fraction) => Err(format!("{fraction:?} accepté").into()),
        Err(error) => Ok(error),
    }
}

/// Un entier est son propre numérateur, sans détour : 2⁵³ + 1 n'a pas
/// d'écriture en `f64`, où il devient 2⁵³, et c'est lui qui distingue
/// les deux chemins.
#[test]
fn an_integer_is_its_own_numerator_over_one() -> TestResult {
    assert_eq!(read("50")?, (50, 1));
    assert_eq!(read("0")?, (0, 1));
    assert_eq!(read("-25")?, (-25, 1));
    assert_eq!(read("9007199254740993")?, (9_007_199_254_740_993, 1));
    Ok(())
}

/// Le flottant qui vaut un entier donne la même fraction que lui : un
/// fichier sorti d'`otiotool` écrit `25.0` là où le nôtre écrit `25`.
#[test]
fn a_double_that_is_a_whole_number_gives_the_same_fraction() -> TestResult {
    assert_eq!(read("25.0")?, (25, 1));
    assert_eq!(read("48000.0")?, (48_000, 1));
    assert_eq!(read("0.0")?, (0, 1));
    assert_eq!(read("-25.0")?, (-25, 1));
    Ok(())
}

/// Un flottant fractionnaire garde son signe et sa base.
#[test]
fn a_fractional_double_keeps_its_sign() -> TestResult {
    assert_eq!(read("0.5")?, (1, 2));
    assert_eq!(read("-1.5")?, (-3, 2));
    Ok(())
}

/// Les quatre cadences NTSC, telles qu'un fichier tiers les écrit, et
/// les fractions recopiées à la main : `n/1001` trames par seconde.
#[test]
fn the_four_ntsc_frame_rates_come_back_as_n_over_1001() -> TestResult {
    assert_eq!(read("23.976023976023978")?, (24_000, 1_001));
    assert_eq!(read("29.97002997002997")?, (30_000, 1_001));
    assert_eq!(read("59.94005994005994")?, (60_000, 1_001));
    assert_eq!(read("47.952047952047955")?, (48_000, 1_001));
    Ok(())
}

/// La meilleure fraction de dénominateur ≤ 1001 de
/// `0.8545454551724138` est `47/55`, qui s'écrit `0.8545454545454545` —
/// un autre nombre. Sans le contrôle d'aller-retour, la lecture
/// arrondirait à `47/55` et déplacerait tout ce qui suit.
#[test]
fn a_double_that_no_fraction_writes_is_refused_not_rounded() -> TestResult {
    let error = refused("0.8545454551724138")?;
    assert!(matches!(error, Error::OtioInexactTime { .. }), "{error:?}");
    // Le message nomme l'endroit du document : sur un fichier à cinquante
    // clips, le nombre seul ne dit pas lequel corriger.
    assert_eq!(
        error.to_string(),
        concat!(
            "import OTIO : tracks.children[0].children[1].source_range.duration.rate : ",
            "0.8545454551724138 n'est pas un temps rationnel exact"
        )
    );
    Ok(())
}

/// Passé 2⁵³, un flottant ne nomme plus un entier : il est refusé, là
/// où l'entier de même ordre est lu exact. Un entier de 256 bits, que
/// `serde_json` rend en flottant, tombe sous la même règle au lieu de
/// passer pour une valeur exacte.
#[test]
fn beyond_the_exact_integers_a_double_is_refused() -> TestResult {
    let beyond = refused("9007199254740994.0")?;
    assert!(
        matches!(beyond, Error::OtioInexactTime { .. }),
        "{beyond:?}"
    );
    let huge = refused(&"1".repeat(78))?;
    assert!(matches!(huge, Error::OtioInexactTime { .. }), "{huge:?}");
    // Juste sous la borne, un flottant entier se lit encore. Le nombre
    // rendu n'est pas celui que le texte écrit : de ce décimal de
    // dix-sept chiffres, `serde_json` 1.0.151 ne rend pas le flottant le
    // plus proche mais son voisin, à une unité près — relevé ici même.
    // La lecture ne juge pas cet écart, qui est fait avant elle ; elle
    // rend la fraction exacte du nombre qu'on lui donne, et la borne de
    // 2⁵³ est ce qui tient cet écart à l'unité.
    let parsed = serde_json::from_str::<Number>("9007199254740991.0")?;
    assert_eq!(parsed.to_string(), "9007199254740990.0");
    assert_eq!(fraction(&parsed, AT)?, (9_007_199_254_740_990, 1));
    Ok(())
}
