//! La montée d'une piste et d'un marqueur : ce que la métadonnée gouverne, ce
//! que le générateur donne, et où vont les enfants.
//!
//! Tous les attendus sont recopiés à la main. Les pistes sont forgées avec leur
//! `kind` OTIO **en désaccord** avec leur métadonnée quand c'est possible :
//! sinon, rien ne dirait laquelle des deux la montée lit.

use std::error::Error as StdError;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use svarog_timeline::{MarkerColor, MarkerId, Timecode};

use super::super::ids::Ids;
use super::super::track::Track;
use super::*;
use crate::fixtures::Resolutions;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit de la piste dans le document.
const AT: &str = "tracks.children[0]";

/// Le bloc d'une piste de titres verrouillée, sous l'identifiant 2.
const TEXT_TRACK: &str = r#"{"svarog":{"id":2,"kind":"Text","locked":true}}"#;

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

/// Un clip d'une seconde jouant le média 3, sa métadonnée donnée, sur une
/// référence absente : le port n'a alors rien à résoudre.
fn clip(metadata: &str) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Clip.1","metadata":{metadata},"name":"plan",
        "source_range":{{"OTIO_SCHEMA":"TimeRange.1","start_time":{},"duration":{}}},
        "effects":[],"markers":[],"enabled":true,
        "media_reference":{{"OTIO_SCHEMA":"MissingReference.1","available_range":null}}}}"#,
        images(0),
        images(25)
    )
}

/// Un calque d'une seconde sur notre générateur, son calque dans sa métadonnée.
fn layer() -> String {
    let metadata = concat!(
        r##"{"svarog":{"text":{"anchor":"Center","content":"Titre","id":9,"##,
        r##""position":["1/2","1/2"],"range":{"duration":"1/1","start":"1/1"},"##,
        r##""style":{"align":"Center","background":null,"color":"#ffffffff","##,
        r##""font_family":"DejaVu Sans","outline":null,"size_px":48}}}}"##
    );
    format!(
        r#"{{"OTIO_SCHEMA":"Clip.1","metadata":{metadata},"name":"Titre",
        "source_range":{{"OTIO_SCHEMA":"TimeRange.1","start_time":{},"duration":{}}},
        "effects":[],"markers":[],"enabled":true,
        "media_reference":{{"OTIO_SCHEMA":"GeneratorReference.1",
        "generator_kind":"svarog.text","parameters":{{}},"available_range":null}}}}"#,
        images(0),
        images(25)
    )
}

/// La piste qu'écrit ce texte : `kind` est donné tel qu'il s'écrit dans le
/// document — `"Audio"` avec ses guillemets, ou `null` pour une piste qui n'en
/// déclare pas.
fn object(metadata: &str, kind: &str, children: &[String]) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(&format!(
        r#"{{"OTIO_SCHEMA":"Track.1","metadata":{metadata},"name":"V1",
        "source_range":null,"effects":[],"markers":[],"enabled":true,
        "children":[{}],"kind":{kind}}}"#,
        children.join(",")
    ))?)
}

/// La montée sur le générateur que `document` impose, et sur un index vide.
fn mount<'a>(dir: &'a Path, resolver: &'a mut Resolutions, document: &Value) -> Mount<'a> {
    Mount::new(Ids::of(document), Medias::new(dir, resolver))
}

/// La piste montée, et ce que la montée laisse dit.
fn mounted(object: &Value) -> Result<(StoredTrack, Vec<String>), Box<dyn StdError>> {
    let dir = otio_dir();
    let mut resolver = Resolutions::default();
    let mut mount = mount(&dir, &mut resolver, object);
    let laid = Track::read(object, AT)?.lay(AT, &mut mount.dropped)?;
    let track = mount.track(&laid)?;
    let left = mount.dropped.iter().map(ToString::to_string).collect();
    Ok((track, left))
}

/// Le marqueur que `raw` écrit.
fn marker_id(raw: &str) -> Result<MarkerId, Box<dyn StdError>> {
    Ok(serde_json::from_str(raw)?)
}

/// La métadonnée gouverne : cette piste-ci est une piste de titres verrouillée,
/// là où OTIO la déclare `Video` — les quatre natures du montage se projettent
/// sur deux, et lire `kind` mettrait ses calques sur une piste qui ne les porte
/// pas.
#[test]
fn a_track_takes_its_nature_and_its_lock_from_its_metadata() -> TestResult {
    let object = object(TEXT_TRACK, r#""Video""#, &[])?;
    let (track, left) = mounted(&object)?;
    assert_eq!(track.id, json!(2));
    assert_eq!(track.kind, TrackKind::Text);
    assert!(track.locked);
    assert!(!track.muted, "la piste est active");
    assert_eq!(track.name, "V1");
    assert_eq!(left, Vec::<String>::new());
    Ok(())
}

/// Une piste étrangère n'a pas de métadonnée : sa nature est celle qu'OTIO
/// déclare, son verrou est ouvert, et son identifiant vient du générateur.
#[test]
fn a_foreign_track_is_of_the_nature_otio_declares() -> TestResult {
    let (audio, left) = mounted(&object("{}", r#""Audio""#, &[])?)?;
    assert_eq!(audio.kind, TrackKind::Audio);
    assert_eq!(audio.id, json!(0), "le premier que le générateur sert");
    assert!(!audio.locked);
    assert_eq!(left, Vec::<String>::new());
    let (silent, _) = mounted(&object("{}", "null", &[])?)?;
    assert_eq!(
        silent.kind,
        TrackKind::Video,
        "une piste qui ne déclare rien est de l'image"
    );
    Ok(())
}

/// Un `kind` qu'aucun des deux noms d'OTIO ne nomme laisse une piste d'image, et
/// le rapport le nomme : rien dans le document ne dit ce que ce mot-là voulait
/// dire, et le deviner mettrait des calques là où le domaine les refuse.
#[test]
fn an_otio_kind_that_neither_name_names_is_video_and_is_said() -> TestResult {
    let (track, left) = mounted(&object("{}", r#""Caption""#, &[])?)?;
    assert_eq!(track.kind, TrackKind::Video);
    assert_eq!(left, ["tracks.children[0] : champ « kind » non porté"]);
    Ok(())
}

/// Les enfants se répartissent : un clip d'un côté, un calque de l'autre. Un
/// calque rangé en clip donnerait un clip sans média, et un clip rangé en calque
/// ne compilerait pas — c'est la répartition qui est ici vérifiée, et les places
/// qui disent lequel est lequel.
#[test]
fn a_track_splits_its_children_into_clips_and_layers() -> TestResult {
    let children = [
        clip(r#"{"svarog":{"id":1,"media":3,"speed":"1/1"}}"#),
        layer(),
    ];
    let object = object(TEXT_TRACK, r#""Video""#, &children)?;
    let (track, left) = mounted(&object)?;
    assert_eq!(track.clips.len(), 1);
    assert_eq!(track.layers.len(), 1);
    let carried = track.clips.first().ok_or("aucun clip")?;
    assert_eq!(carried.id, json!(1));
    assert_eq!(
        carried.position,
        Timecode::new(0, 1)?,
        "le premier enfant de la suite"
    );
    let layer = track.layers.first().ok_or("aucun calque")?;
    assert_eq!(
        layer.range.start(),
        Timecode::new(1, 1)?,
        "la place d'un calque vient de sa métadonnée, non du curseur"
    );
    assert_eq!(left, Vec::<String>::new());
    Ok(())
}

/// Le marqueur garde l'identifiant que sa métadonnée portait, et tout ce
/// qu'OTIO porte de lui.
#[test]
fn a_marker_keeps_the_identifier_its_metadata_carried() -> TestResult {
    let dir = otio_dir();
    let mut resolver = Resolutions::default();
    let mut mount = mount(
        &dir,
        &mut resolver,
        &json!({"metadata": {"svarog": {"id": 5}}}),
    );
    let marked = Marked {
        id: Some(marker_id("5")?),
        at: Timecode::new(3, 1)?,
        label: "Point".to_owned(),
        color: MarkerColor::Cyan,
        note: Some("à revoir".to_owned()),
    };
    let stored = mount.marker(marked)?;
    assert_eq!(stored.id, json!(5));
    assert_eq!(stored.at, Timecode::new(3, 1)?);
    assert_eq!(stored.label, "Point");
    assert_eq!(stored.color, MarkerColor::Cyan);
    assert_eq!(stored.note.as_deref(), Some("à revoir"));
    Ok(())
}

/// Un marqueur d'un fichier étranger n'en porte pas : le générateur lui en
/// donne un, et le montage ne peut pas en avoir deux sous le même.
#[test]
fn a_marker_without_metadata_takes_one_from_the_generator() -> TestResult {
    let dir = otio_dir();
    let mut resolver = Resolutions::default();
    let mut mount = mount(&dir, &mut resolver, &Value::Null);
    let marked = |at| {
        Ok::<Marked, svarog_timeline::Error>(Marked {
            id: None,
            at: Timecode::new(at, 1)?,
            label: String::new(),
            color: MarkerColor::White,
            note: None,
        })
    };
    assert_eq!(mount.marker(marked(1)?)?.id, json!(0));
    assert_eq!(mount.marker(marked(2)?)?.id, json!(1));
    Ok(())
}
