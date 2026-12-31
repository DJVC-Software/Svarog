//! Les marqueurs d'une pile : ce qui revient d'un `Marker.2`, ce qui s'y perd,
//! et ce qui n'y est pas un marqueur.
//!
//! Tous les attendus sont recopiés à la main, et les textes aussi : ils sont
//! **écrits ici**, non produits par l'export. Une copie à la main est par
//! construction insensible à un changement de l'export — ces épreuves
//! continueraient de passer, et c'est l'instantané de `otio/snapshots/` plus les
//! aller-retours de `read/tests/round_trip/` qui tombent. Ce qui est éprouvé
//! ici, c'est donc la **lecture** d'une forme donnée, pas l'accord entre les
//! deux directions.

use std::error::Error as StdError;

use serde_json::json;
use svarog_timeline::Timecode;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit de la pile dans le document.
const AT: &str = "tracks";

/// Un instant de `value` vingt-cinquièmes de seconde, tel qu'un
/// `RationalTime.1` l'écrit.
fn instant(value: i64) -> String {
    format!(r#"{{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":{value}}}"#)
}

/// Un `marked_range` de `start` à `start + span`, en vingt-cinquièmes.
fn range(start: i64, span: i64) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"TimeRange.1","start_time":{},"duration":{}}}"#,
        instant(start),
        instant(span)
    )
}

/// Le marqueur qu'écrit l'export : un instant, un identifiant en métadonnée,
/// une teinte nommée, une note.
fn marker(color: &str, comment: &str) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Marker.2","metadata":{{"svarog":{{"id":4}}}},
        "name":"Vérifier la voix","color":{color},"marked_range":{},
        "comment":"{comment}"}}"#,
        range(50, 0)
    )
}

/// La pile qu'écrit l'export, ses marqueurs donnés.
fn stack(markers: &[String]) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(&format!(
        r#"{{"OTIO_SCHEMA":"Stack.1","metadata":{{}},"name":"tracks","markers":[{}],
        "children":[]}}"#,
        markers.join(",")
    ))?)
}

/// Les marqueurs de cette pile, et ce qu'elle laisse.
fn read(object: &Value) -> Result<(Vec<Marked>, Vec<Dropped>), Box<dyn StdError>> {
    let mut dropped = Vec::new();
    let read = markers(object, AT, &mut dropped)?;
    Ok((read, dropped))
}

/// Le refus, pour les textes qui n'en portent pas un.
fn refused(object: &Value) -> Result<Error, Box<dyn StdError>> {
    let mut dropped = Vec::new();
    match markers(object, AT, &mut dropped) {
        Ok(read) => Err(format!("{read:?} accepté").into()),
        Err(error) => Ok(error),
    }
}

/// Le seul marqueur de la pile.
fn only(read: &[Marked]) -> Result<&Marked, Box<dyn StdError>> {
    match read {
        [marker] => Ok(marker),
        other => Err(format!("{} marqueurs au lieu d'un", other.len()).into()),
    }
}

/// Un marqueur est l'instant que son `marked_range` commence, son `name` en
/// libellé et son `comment` en note. Les quatre attendus sont écrits à la
/// main : `50/25` fait deux secondes, et une lecture qui prendrait la durée
/// pour l'instant, ou le commentaire pour le libellé, les rendrait autrement.
#[test]
fn a_marker_is_the_instant_its_range_starts() -> TestResult {
    let (read, dropped) = read(&stack(&[marker(r#""RED""#, "trop vite")])?)?;
    let marker = only(&read)?;
    assert_eq!(marker.at, Timecode::new(2, 1)?);
    assert_eq!(marker.label, "Vérifier la voix");
    assert_eq!(marker.color, MarkerColor::Red);
    assert_eq!(marker.note.as_deref(), Some("trop vite"));
    assert_eq!(
        serde_json::to_value(marker.id.ok_or("aucun identifiant")?)?,
        json!(4)
    );
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Une note vide n'est pas une note : l'export écrit `comment: ""` du marqueur
/// qui n'en a pas, et rien dans le fichier ne distingue les deux. C'est le seul
/// écart de l'aller-retour **sur les marqueurs** d'un montage qui porte tout ;
/// l'index des médias en est un second, ailleurs
/// (`tests/round_trip/rich.rs`).
#[test]
fn an_empty_comment_is_not_a_note() -> TestResult {
    let (read, dropped) = read(&stack(&[marker(r#""RED""#, "")])?)?;
    assert_eq!(only(&read)?.note, None);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Les huit teintes communes au format et au montage, chacune écrite à la
/// main : échanger deux lignes de la table, ou en perdre une, se voit ici.
#[test]
fn the_eight_hues_both_sides_name_come_back() -> TestResult {
    let table = [
        ("RED", MarkerColor::Red),
        ("ORANGE", MarkerColor::Orange),
        ("YELLOW", MarkerColor::Yellow),
        ("GREEN", MarkerColor::Green),
        ("CYAN", MarkerColor::Cyan),
        ("BLUE", MarkerColor::Blue),
        ("PURPLE", MarkerColor::Purple),
        ("WHITE", MarkerColor::White),
    ];
    for (named, hue) in table {
        let (read, dropped) = read(&stack(&[marker(&format!("\"{named}\""), "")])?)?;
        assert_eq!(only(&read)?.color, hue, "{named}");
        assert_eq!(dropped, Vec::new(), "{named}");
    }
    Ok(())
}

/// Une teinte qu'OTIO a et que le montage n'a pas : le marqueur reste, en
/// blanc, et la perte est nommée. La rapprocher d'une voisine — `MAGENTA` en
/// violet — changerait ce que le marqueur signifie pour qui l'a posé ; refuser
/// le fichier perdrait le marqueur entier pour sa couleur.
#[test]
fn a_hue_the_timeline_does_not_have_leaves_a_white_marker() -> TestResult {
    for named in [r#""MAGENTA""#, r#""PINK""#, r#""BLACK""#, r#""rouge""#] {
        let (read, dropped) = read(&stack(&[marker(named, "")])?)?;
        assert_eq!(only(&read)?.color, MarkerColor::White, "{named}");
        assert_eq!(dropped, vec![Dropped::field("tracks.markers[0]", "color")]);
    }
    Ok(())
}

/// Un champ `color` qui ne porte rien n'est pas une perte : le fichier n'y a
/// rien mis, et le noter donnerait une entrée par marqueur sur un fichier
/// intact.
#[test]
fn a_marker_without_a_hue_is_white_and_loses_nothing() -> TestResult {
    let (read, dropped) = read(&stack(&[marker("null", "")])?)?;
    assert_eq!(only(&read)?.color, MarkerColor::White);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Un marqueur étendu — ce que Resolve écrit — garde son premier instant, et
/// dit ce qu'il perd. Le taire laisserait croire que l'étendue est revenue ;
/// refuser le fichier perdrait le marqueur pour son étendue.
#[test]
fn a_marker_that_spans_time_keeps_its_first_instant_and_says_so() -> TestResult {
    let spanning = format!(
        r#"{{"OTIO_SCHEMA":"Marker.2","metadata":{{}},"name":"Séquence",
        "color":"BLUE","marked_range":{},"comment":""}}"#,
        range(75, 50)
    );
    let (read, dropped) = read(&stack(&[spanning])?)?;
    assert_eq!(only(&read)?.at, Timecode::new(3, 1)?);
    assert_eq!(
        dropped,
        vec![Dropped::field("tracks.markers[0]", "marked_range.duration")]
    );
    Ok(())
}

/// Un marqueur d'un fichier tiers n'a pas notre métadonnée : il revient **sans**
/// identifiant, et c'est l'assemblage qui lui en donnera un. En inventer un ici
/// demanderait de connaître tous ceux que le fichier porte.
#[test]
fn a_marker_without_our_metadata_comes_back_without_an_identifier() -> TestResult {
    let foreign = format!(
        r#"{{"OTIO_SCHEMA":"Marker.2","metadata":{{"Resolve_OTIO":{{"Note":"x"}}}},
        "name":"Repère","color":"GREEN","marked_range":{},"comment":"à revoir"}}"#,
        range(25, 0)
    );
    let (read, dropped) = read(&stack(&[foreign])?)?;
    let marker = only(&read)?;
    assert!(marker.id.is_none(), "{:?}", marker.id);
    assert_eq!(marker.at, Timecode::new(1, 1)?);
    assert_eq!(marker.note.as_deref(), Some("à revoir"));
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Ce qui n'est pas un marqueur est nommé et laissé, sans refus : les marqueurs
/// sont parallèles, et en perdre un n'en déplace aucun autre. Le second est lu,
/// ce qu'une lecture qui s'arrête au premier objet étranger ne ferait pas.
#[test]
fn an_object_that_is_not_a_marker_is_named_and_left() -> TestResult {
    let intruder = r#"{"OTIO_SCHEMA":"Clip.1","metadata":{},"name":"plan"}"#.to_owned();
    let (read, dropped) = read(&stack(&[intruder, marker(r#""CYAN""#, "")])?)?;
    assert_eq!(only(&read)?.color, MarkerColor::Cyan);
    assert_eq!(dropped, vec![Dropped::item("tracks.markers[0]", "Clip.1")]);
    Ok(())
}

/// Une version plus récente est un refus, non une perte : une montée annoncée
/// range la teinte dans un objet, et lire un `Marker.3` comme un `Marker.2`
/// rendrait un marqueur d'une autre couleur.
#[test]
fn a_marker_of_a_newer_version_is_refused() -> TestResult {
    let newer = marker(r#""RED""#, "").replace("Marker.2", "Marker.3");
    let error = refused(&stack(&[newer])?)?;
    assert!(
        matches!(
            error,
            Error::OtioSchemaTooNew {
                found: 3,
                supported: 2,
                ..
            }
        ),
        "{error:?}"
    );
    Ok(())
}

/// Un marqueur sans `marked_range` est un refus : son instant ne se devine pas,
/// et le poser à zéro le mettrait ailleurs que là où il a été posé.
#[test]
fn a_marker_without_a_range_is_refused() -> TestResult {
    let placeless =
        r#"{"OTIO_SCHEMA":"Marker.2","metadata":{},"name":"x","color":"RED"}"#.to_owned();
    let error = refused(&stack(&[placeless])?)?;
    assert_eq!(
        error.to_string(),
        "import OTIO : tracks.markers[0] : champ « marked_range » manquant"
    );
    Ok(())
}

/// Une pile sans `markers` n'en porte aucun ; un `markers` qui n'est pas une
/// liste est un refus, comme `children`.
#[test]
fn a_stack_without_markers_carries_none() -> TestResult {
    let bare: Value = serde_json::from_str(r#"{"OTIO_SCHEMA":"Stack.1","children":[]}"#)?;
    let (read, dropped) = read(&bare)?;
    assert!(read.is_empty(), "{read:?}");
    assert_eq!(dropped, Vec::new());
    let wrong: Value = serde_json::from_str(r#"{"OTIO_SCHEMA":"Stack.1","markers":{}}"#)?;
    assert_eq!(
        refused(&wrong)?.to_string(),
        "import OTIO : tracks : champ « markers » n'est pas une liste"
    );
    Ok(())
}
