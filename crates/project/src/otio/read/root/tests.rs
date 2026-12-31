//! La racine du document : ce qu'elle doit être, ce qu'elle donne au projet, et
//! ce qu'elle laisse.
//!
//! Tous les attendus sont recopiés à la main. La grille donnée par l'appelant
//! n'a **aucun** de ses trois nombres en commun avec celle du fichier : sinon,
//! rien ne dirait laquelle des deux la lecture prend.

use std::error::Error as StdError;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use svarog_timeline::FrameRate;

use super::super::ids::Ids;
use super::super::media::Medias;
use super::*;
use crate::fixtures::Resolutions;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le bloc de la timeline, tel que l'instantané de l'export l'écrit : base
/// 48 000, 25 i/s, 1920 × 1080.
const TIMELINE: &str = r#"{"svarog":{"schema_version":1,
    "settings":{"frame_rate":"25/1","resolution":[1920,1080],"time_base":48000}}}"#;

/// Le répertoire du fichier OTIO lu, absolu.
fn otio_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\projets\p")
    } else {
        PathBuf::from("/projets/p")
    }
}

/// La grille d'un appelant : 30 i/s en 1280 × 720, aucun des trois nombres du
/// bloc de la timeline.
fn given() -> Result<TimelineSettings, Box<dyn StdError>> {
    let base = NonZeroU32::new(30).ok_or("base nulle")?;
    Ok(TimelineSettings::new(
        base,
        FrameRate::FPS_30,
        (1_280, 720),
    )?)
}

/// Le document qu'écrit ce texte : une pile vide, le schéma de la racine, sa
/// métadonnée et son `global_start_time` donnés.
fn document(schema: &str, metadata: &str, start: &str) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(&format!(
        r#"{{"OTIO_SCHEMA":"{schema}","metadata":{metadata},"name":"Référence",
        "global_start_time":{start},
        "tracks":{{"OTIO_SCHEMA":"Stack.1","metadata":{{}},"name":"tracks",
        "source_range":null,"effects":[],"markers":[],"enabled":true,"children":[]}}}}"#
    ))?)
}

/// La montée sur un index vide et le générateur de `document`.
fn mount<'a>(dir: &'a Path, resolver: &'a mut Resolutions, document: &Value) -> Mount<'a> {
    Mount::new(Ids::of(document), Medias::new(dir, resolver))
}

/// Le montage que ce document donne, et ce que la lecture laisse dit.
fn read(
    document: &Value,
    defaults: Option<TimelineSettings>,
) -> Result<(Montage, Vec<String>), Error> {
    let dir = otio_dir();
    let mut resolver = Resolutions::default();
    let mut mount = mount(&dir, &mut resolver, document);
    let montage = montage(document, defaults, &mut mount)?;
    let left = mount.dropped.iter().map(ToString::to_string).collect();
    Ok((montage, left))
}

/// Le nom du projet est celui que la racine écrit, et la grille celle que sa
/// métadonnée porte.
#[test]
fn the_root_gives_the_name_of_the_project_and_the_grid_of_its_metadata() -> TestResult {
    let document = document("Timeline.1", TIMELINE, "null")?;
    let (montage, left) = read(&document, Some(given()?))?;
    assert_eq!(montage.name, "Référence");
    let settings = montage.timeline.settings();
    assert_eq!(settings.time_base().get(), 48_000);
    assert_eq!(settings.frame_rate(), FrameRate::FPS_25);
    assert_eq!(settings.resolution(), (1_920, 1_080));
    assert_eq!(montage.timeline.tracks().len(), 0);
    assert_eq!(left, Vec::<String>::new());
    Ok(())
}

/// Un fichier étranger n'a pas de métadonnée : la grille est celle de
/// l'appelant. OTIO ne porte ni résolution ni base de temps, il n'y a rien à en
/// déduire.
#[test]
fn a_foreign_document_takes_the_grid_from_the_caller() -> TestResult {
    let document = document("Timeline.1", "{}", "null")?;
    let (montage, _) = read(&document, Some(given()?))?;
    let settings = montage.timeline.settings();
    assert_eq!(settings.time_base().get(), 30);
    assert_eq!(settings.frame_rate(), FrameRate::FPS_30);
    assert_eq!(settings.resolution(), (1_280, 720));
    Ok(())
}

/// Et sans grille donnée, c'est un refus : un montage rebâti sur une cadence
/// devinée sort au rendu à une autre vitesse, sans que personne en soit averti.
#[test]
fn a_foreign_document_without_a_given_grid_is_refused() -> TestResult {
    let document = document("Timeline.1", "{}", "null")?;
    let error = read(&document, None).err().ok_or("accepté")?;
    assert_eq!(
        error.to_string(),
        "import OTIO : metadata.svarog : champ « settings » manquant, \
         et aucune grille de temps donnée"
    );
    Ok(())
}

/// Ce qui n'est pas une timeline est refusé, et le refus dit ce que c'était : la
/// cadence, la base de temps et la résolution vivent dans la timeline, et en
/// bâtir une autour d'un morceau de montage rendrait un projet que personne n'a
/// monté.
#[test]
fn a_root_that_is_not_a_timeline_is_refused() -> TestResult {
    let document = document("Stack.1", TIMELINE, "null")?;
    let error = read(&document, None).err().ok_or("accepté")?;
    assert_eq!(
        error.to_string(),
        "import OTIO : la racine est un Stack.1, pas une timeline"
    );
    assert!(
        matches!(&error, Error::OtioNotATimeline { found } if found == "Stack.1"),
        "{error:?}"
    );
    Ok(())
}

/// Une timeline d'une version que cette lecture ne connaît pas est refusée : la
/// lire comme la version connue perdrait ce qu'elle porte de plus sans le dire.
#[test]
fn a_timeline_of_a_newer_schema_is_refused() -> TestResult {
    let document = document("Timeline.2", TIMELINE, "null")?;
    let error = read(&document, None).err().ok_or("accepté")?;
    let Error::OtioSchemaTooNew {
        at,
        schema,
        found,
        supported,
    } = &error
    else {
        return Err(format!("{error:?} n'est pas un refus de version").into());
    };
    assert_eq!((at.as_str(), schema.as_str()), ("", "Timeline"));
    assert_eq!((*found, *supported), (2, 1));
    Ok(())
}

/// Un document sans pile est un refus, non une timeline vide : une pile absente
/// n'est pas un montage sans piste, c'est un texte qui n'en parle pas.
#[test]
fn a_document_without_a_pile_is_refused() -> TestResult {
    let written = format!(
        r#"{{"OTIO_SCHEMA":"Timeline.1","metadata":{TIMELINE},"name":"Référence",
        "global_start_time":null}}"#
    );
    let document: Value = serde_json::from_str(&written)?;
    let error = read(&document, None).err().ok_or("accepté")?;
    assert_eq!(
        error.to_string(),
        "import OTIO : tracks : pile des pistes absente"
    );
    Ok(())
}

/// L'instant d'où le montage compte n'est pas porté : le montage compte depuis
/// zéro, et décaler tous ses items changerait ce que chaque piste joue. Nommé
/// quand le fichier en écrit un, et **pas** quand il écrit `null` — notre export
/// en écrit toujours un, et une entrée par fichier rendrait le rapport illisible.
#[test]
fn a_global_start_time_is_named_and_a_null_one_is_not() -> TestResult {
    let start = r#"{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":25}"#;
    let (_, left) = read(&document("Timeline.1", TIMELINE, start)?, None)?;
    assert_eq!(left, ["la racine : champ « global_start_time » non porté"]);
    let (_, none) = read(&document("Timeline.1", TIMELINE, "null")?, None)?;
    assert_eq!(none, Vec::<String>::new());
    Ok(())
}
