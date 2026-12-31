//! Un `OTIO_SCHEMA` lu : son nom, sa version, et le plafond qu'on lui oppose.

use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le refus, pour les chaînes qui n'en portent pas un.
fn refused(declared: &str) -> Result<Error, Box<dyn StdError>> {
    match Schema::read(declared, "tracks.children[0]") {
        Ok(schema) => Err(format!("{schema:?} accepté").into()),
        Err(error) => Ok(error),
    }
}

/// Le nom et la version se séparent au dernier point : les deux premiers
/// sont ceux que les fichiers portent, le troisième est ce qui distingue
/// « ce qui suit le dernier point » de « ce qui précède le premier ».
#[test]
fn a_schema_gives_its_name_and_its_version() -> TestResult {
    let clip = Schema::read("Clip.2", "tracks.children[0]")?;
    assert_eq!(clip.name, "Clip");
    assert_eq!(clip.version, 2);
    let time = Schema::read("RationalTime.1", "tracks.children[0]")?;
    assert_eq!(time.name, "RationalTime");
    assert_eq!(time.version, 1);
    let composed = Schema::read("studio.Retime.3", "tracks.children[0]")?;
    assert_eq!(composed.name, "studio.Retime");
    assert_eq!(composed.version, 3);
    Ok(())
}

/// Une chaîne qui ne porte pas de version est refusée, non lue au mieux :
/// sans version, rien ne dit quels champs l'objet porte. La place vient
/// avec le refus, le nom du champ aussi.
#[test]
fn a_schema_without_a_version_is_refused() -> TestResult {
    for declared in ["Clip", "Clip.", "Clip.x", "Clip.-1", "Clip.0", ".1", ""] {
        let error = refused(declared)?;
        assert!(
            matches!(error, Error::OtioField { .. }),
            "{declared} : {error:?}"
        );
    }
    assert_eq!(
        refused("Clip")?.to_string(),
        "import OTIO : tracks.children[0] : « OTIO_SCHEMA » vaut « Clip », attendu « Nom.version »"
    );
    Ok(())
}

/// Le plafond est une borne haute incluse : la version lue passe, la
/// suivante est refusée et nomme les deux nombres. `Clip.2` est le cas
/// mesuré — la bibliothèque de référence l'écrit de nos `Clip.1`.
#[test]
fn a_version_past_the_ceiling_is_refused() -> TestResult {
    let at = "tracks.children[0].children[1]";
    Schema::read("Clip.1", at)?.at_most(2, at)?;
    Schema::read("Clip.2", at)?.at_most(2, at)?;
    let error = Schema::read("Clip.3", at)?.at_most(2, at).err();
    assert!(
        matches!(
            error,
            Some(Error::OtioSchemaTooNew {
                found: 3,
                supported: 2,
                ..
            })
        ),
        "{error:?}"
    );
    Ok(())
}
