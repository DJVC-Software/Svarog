//! L'import d'un texte OTIO, de bout en bout : le projet qu'il donne, et ce
//! qu'il ne donne pas.
//!
//! Le document est **forgé ici**, dans la forme de l'export (recopiée de
//! `otio/snapshots/`) mais sans lui. Une copie à la main est donc insensible à un
//! changement de l'export : ces épreuves continueraient de passer, et c'est
//! l'instantané et les aller-retours de `round_trip/` qui tombent. Ce qui est
//! éprouvé ici est la lecture d'une forme donnée ; l'accord des deux directions
//! et les quatre critères d'acceptation du ticket vivent dans `round_trip/`, sur
//! l'export lui-même.
//!
//! Tous les attendus sont recopiés à la main, identifiants compris.

use std::error::Error as StdError;
use std::path::PathBuf;

use svarog_media::MediaIndex;
use svarog_timeline::{ClipId, FrameRate, MarkerColor, Timecode, TrackKind, ViolationKind};

use super::*;
use crate::domain::CURRENT_SCHEMA;
use crate::fixtures::Resolutions;
use crate::port::Anywhere;

mod fades;
mod round_trip;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'instant de l'import, que l'appelant donne : le format ne porte pas de date.
const IMPORTED_AT: u64 = 1_700_000_000;

/// La version du logiciel qui importe, que l'appelant donne aussi.
const APP_VERSION: &str = "0.0.0";

/// Le répertoire du fichier OTIO lu, absolu.
fn otio_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\projets\p")
    } else {
        PathBuf::from("/projets/p")
    }
}

/// Un `RationalTime.1` de `count` images à 25 par seconde.
fn images(count: i64) -> String {
    format!(r#"{{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":{count}}}"#)
}

/// Un `TimeRange.1` de `duration` images depuis `start`.
fn range(start: i64, duration: i64) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"TimeRange.1","start_time":{},"duration":{}}}"#,
        images(start),
        images(duration)
    )
}

/// Un trou d'une seconde, son `start_time` au curseur absolu comme l'export
/// l'écrit.
fn gap() -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Gap.1","metadata":{{}},"name":"","source_range":{},
        "effects":[],"markers":[],"enabled":true}}"#,
        range(0, 25)
    )
}

/// Le clip du média 2, deux secondes de source, sans URL — l'index du montage
/// qui l'a écrit ne connaissait pas son média.
fn clip() -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Clip.1","metadata":{{"svarog":{{"id":1,"media":2,"speed":"1/1"}}}},
        "name":"média 2","source_range":{},"effects":[],"markers":[],"enabled":true,
        "media_reference":{{"OTIO_SCHEMA":"MissingReference.1","metadata":{{}},"name":"",
        "available_range":null}}}}"#,
        range(0, 50)
    )
}

/// Le calque « Titre », visible d'une à trois secondes, sur notre générateur.
fn layer() -> String {
    let metadata = concat!(
        r##"{"svarog":{"text":{"anchor":"Center","content":"Titre","id":4,"##,
        r##""position":["1/2","1/2"],"range":{"duration":"2/1","start":"1/1"},"##,
        r##""style":{"align":"Center","background":null,"color":"#ffffffff","##,
        r##""font_family":"DejaVu Sans","outline":null,"size_px":48}}}}"##
    );
    format!(
        r#"{{"OTIO_SCHEMA":"Clip.1","metadata":{metadata},"name":"Titre",
        "source_range":{},"effects":[],"markers":[],"enabled":true,
        "media_reference":{{"OTIO_SCHEMA":"GeneratorReference.1","metadata":{{}},
        "name":"Titre","available_range":null,"generator_kind":"svarog.text",
        "parameters":{{}}}}}}"#,
        range(0, 50)
    )
}

/// Une piste, sa métadonnée et ses enfants donnés.
fn track(metadata: &str, children: &[String]) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Track.1","metadata":{{"svarog":{metadata}}},"name":"V1",
        "source_range":null,"effects":[],"markers":[],"enabled":true,
        "children":[{}],"kind":"Video"}}"#,
        children.join(",")
    )
}

/// Le marqueur violet du montage, à trois secondes, sans note.
fn marker() -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Marker.2","metadata":{{"svarog":{{"id":6}}}},"name":"Repère",
        "color":"PURPLE","marked_range":{},"comment":""}}"#,
        range(75, 0)
    )
}

/// Le document entier, dans la forme de l'export : deux pistes, un trou, un
/// clip, un calque, un marqueur.
fn document() -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Timeline.1","metadata":{{"svarog":{{"schema_version":1,
        "settings":{{"frame_rate":"25/1","resolution":[1920,1080],"time_base":48000}}}}}},
        "name":"Référence","global_start_time":null,
        "tracks":{{"OTIO_SCHEMA":"Stack.1","metadata":{{}},"name":"tracks",
        "source_range":null,"effects":[],"markers":[{}],"enabled":true,"children":[{},{}]}}}}"#,
        marker(),
        track(
            r#"{"id":0,"kind":"Video","locked":false}"#,
            &[gap(), clip()]
        ),
        track(r#"{"id":3,"kind":"Text","locked":false}"#, &[layer()]),
    )
}

/// L'import de `json`, sur un index qui ne connaît aucun média.
fn imported(json: &str) -> Result<(ImportReport, Resolutions), Error> {
    let dir = otio_dir();
    let mut resolver = Resolutions::default();
    let report = from_otio(
        json,
        OtioDeps {
            otio_dir: &dir,
            bounds: &Anywhere,
            media: &mut resolver,
            defaults: None,
            imported_at: IMPORTED_AT,
            app_version: APP_VERSION,
        },
    )?;
    Ok((report, resolver))
}

/// Le projet qu'un texte de cet export donne : son nom vient du fichier, ses
/// deux dates et sa version de l'appelant, son index de médias est vide — l'
/// import n'y écrit pas —, et son générateur reprend au-delà du plus grand
/// identifiant que le texte nomme, 6.
#[test]
fn a_text_of_this_export_comes_back_as_a_project() -> TestResult {
    let (mut report, resolver) = imported(&document())?;
    assert_eq!(report.project.metadata.name, "Référence");
    assert_eq!(report.project.metadata.created_at, IMPORTED_AT);
    assert_eq!(report.project.metadata.modified_at, IMPORTED_AT);
    assert_eq!(report.project.metadata.app_version, APP_VERSION);
    assert_eq!(report.project.schema_version(), CURRENT_SCHEMA);
    assert_eq!(report.project.media, MediaIndex::default());
    assert_eq!(report.project.glossary, None);
    assert_eq!(report.dropped, Vec::new());
    assert_eq!(
        resolver.calls(),
        Vec::<PathBuf>::new(),
        "aucune URL : le port n'a rien à résoudre"
    );
    assert_eq!(
        format!("{:?}", report.project.timeline.fresh::<ClipId>()?),
        "ClipId(7)"
    );
    Ok(())
}

/// Le montage qu'il donne : le trou pose le clip à une seconde, le calque est à
/// la place que sa métadonnée dit, et les deux pistes gardent leur nature et
/// leur identifiant.
#[test]
fn the_montage_it_gives_is_the_one_the_text_describes() -> TestResult {
    let (report, _) = imported(&document())?;
    let tracks = report.project.timeline.tracks();
    assert_eq!(tracks.len(), 2);
    let video = tracks.first().ok_or("aucune piste vidéo")?;
    assert_eq!(format!("{:?}", video.id()), "TrackId(0)");
    assert_eq!(video.kind(), TrackKind::Video);
    let written: Vec<String> = video
        .clips()
        .values()
        .map(|clip| format!("{:?} de {:?} en {}", clip.id, clip.media, clip.position))
        .collect();
    assert_eq!(written, ["ClipId(1) de MediaId(2) en 00:00:01.000"]);
    let text = tracks.get(1).ok_or("aucune piste de titres")?;
    assert_eq!(format!("{:?}", text.id()), "TrackId(3)");
    assert_eq!(text.kind(), TrackKind::Text);
    let layers: Vec<String> = text
        .layers()
        .map(|layer| {
            format!(
                "{:?} « {} » en {}",
                layer.id,
                layer.content(),
                layer.range.start()
            )
        })
        .collect();
    assert_eq!(layers, ["LayerId(4) « Titre » en 00:00:01.000"]);
    Ok(())
}

/// Les marqueurs du montage sont ceux de la pile : leur identifiant, leur
/// instant, leur teinte et leur libellé reviennent, et une note vide ne revient
/// pas — rien dans le fichier ne la distingue de son absence.
#[test]
fn the_markers_of_the_pile_are_those_of_the_montage() -> TestResult {
    let (report, _) = imported(&document())?;
    let markers = report.project.timeline.markers();
    let marker = markers.iter().next().ok_or("aucun marqueur")?;
    assert_eq!(markers.iter().count(), 1);
    assert_eq!(format!("{:?}", marker.id), "MarkerId(6)");
    assert_eq!(marker.at, Timecode::new(3, 1)?);
    assert_eq!(marker.label, "Repère");
    assert_eq!(marker.color, MarkerColor::Purple);
    assert_eq!(marker.note, None);
    Ok(())
}

/// Une coupe hors de la trame du montage entre telle que le texte l'écrit, et
/// l'import ne la nomme pas : la forme écrite relue ne juge pas la trame
/// (SV-266), `dropped` ne dit que ce que le montage ne porte pas, et ce rapport
/// n'a pas la liste de violations de celui d'une ouverture. Seul
/// `Timeline::validate` la nomme. Le jour où l'import la nomme ou la refuse,
/// c'est cette épreuve qui change.
#[test]
fn a_cut_off_the_frame_enters_as_written_and_only_validate_names_it() -> TestResult {
    // 51 images à 50 par seconde : le trou finit une demi-trame de 25 i/s
    // au-delà d'une seconde.
    let half = r#"{"OTIO_SCHEMA":"RationalTime.1","rate":50,"value":51}"#;
    let json = document().replacen(&range(0, 25), &range(0, 25).replace(&images(25), half), 1);
    assert_ne!(json, document(), "le trou n'a pas été remplacé");
    let (report, _) = imported(&json)?;
    let video = report
        .project
        .timeline
        .tracks()
        .first()
        .ok_or("aucune piste")?;
    let clip = video.clips().values().next().ok_or("aucun clip")?;
    assert_eq!(clip.position, Timecode::new(51, 50)?);
    assert_eq!(report.dropped, Vec::new());
    let rate = FrameRate::new(25, 1)?;
    let named: Vec<ViolationKind> = report
        .project
        .timeline
        .validate()
        .into_iter()
        .map(|violation| violation.kind)
        .collect();
    let off_frame = |at: Timecode, frame: Timecode| ViolationKind::OffFrame {
        at,
        frame,
        rate,
        layer: None,
    };
    assert_eq!(
        named,
        [
            off_frame(Timecode::new(51, 50)?, Timecode::new(1, 1)?),
            off_frame(Timecode::new(151, 50)?, Timecode::new(3, 1)?),
        ]
    );
    Ok(())
}

/// Un texte qui n'est pas du JSON est refusé avant toute lecture : un texte OTIO
/// est une entrée externe, jugée à la frontière.
#[test]
fn a_text_that_is_not_json_is_refused() -> TestResult {
    let error = imported("{\"OTIO_SCHEMA\":").err().ok_or("accepté")?;
    assert!(matches!(error, Error::Json { .. }), "{error:?}");
    Ok(())
}
