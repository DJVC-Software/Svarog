//! Ce qu'un clip du fichier devient : un clip, un calque, ou rien.
//!
//! Tous les attendus sont recopiés à la main. Le clip est **posé ici**, hors du
//! curseur d'une piste : sa place et sa vitesse sont écrites dans l'épreuve, ce
//! qui rend visible ce que cette passe-ci en fait — un calque qui prendrait la
//! place du curseur au lieu de celle de sa métadonnée se verrait aussitôt.
//!
//! Les blocs `metadata.svarog` sont recopiés de l'instantané de l'export
//! (`otio/snapshots/`), non produits par lui. `layer` tient les clips sur un
//! générateur.

use std::error::Error as StdError;
use std::path::PathBuf;

use serde_json::json;
use svarog_timeline::{MediaId, TimeRange as Bounds};

use super::super::ids::Ids;
use super::super::media::Medias;
use super::*;
use crate::fixtures::Resolutions;

mod layer;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit du clip dans le document : le premier enfant de la première piste.
const AT: &str = "tracks.children[0].children[0]";

/// La place où l'épreuve pose le clip : quatre secondes, ce qu'aucune
/// métadonnée de calque ne dit.
const POSITION: i64 = 4;

/// Le bloc d'un clip qui joue le média 2, tel que l'instantané l'écrit.
const MEDIA: &str = r#"{"svarog":{"id":1,"media":2,"speed":"1/1"}}"#;

/// Le bloc d'un clip qui porte un calque, tel que l'instantané l'écrit, réduit
/// à ce qu'un `TextLayer` exige. Son intervalle commence à zéro et dure deux
/// secondes.
const TEXT: &str = r##"{"svarog":{"text":{"anchor":"Center","content":"Titre","id":9,
    "position":["1/2","1/2"],"range":{"duration":"2/1","start":"0/1"},
    "style":{"align":"Center","background":null,"color":"#ffffffff",
    "font_family":"DejaVu Sans","outline":null,"size_px":48}}}}"##;

/// Une référence qui ne nomme aucun média, celle que l'export écrit d'un média
/// que l'index ne connaît pas.
const MISSING: &str = r#"{"OTIO_SCHEMA":"MissingReference.1","available_range":null}"#;

/// Le répertoire du fichier OTIO lu, absolu.
fn otio_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\projets\p")
    } else {
        PathBuf::from("/projets/p")
    }
}

/// L'URL `file://` d'un média et le chemin qu'elle désigne, dans la forme de
/// l'OS courant.
fn source() -> (String, PathBuf) {
    if cfg!(windows) {
        (
            "file:///C:/m/plan.mp4".to_owned(),
            PathBuf::from(r"C:\m\plan.mp4"),
        )
    } else {
        (
            "file:///m/plan.mp4".to_owned(),
            PathBuf::from("/m/plan.mp4"),
        )
    }
}

/// Le média que `raw` écrit, tel qu'un `metadata.svarog.media` le porte.
fn media_id(raw: &str) -> Result<MediaId, Box<dyn StdError>> {
    Ok(serde_json::from_str(raw)?)
}

/// Une référence à un fichier, l'étendue que le média déclare donnée telle
/// qu'un `TimeRange.1` l'écrit, ou `null`.
fn external(available: &str) -> String {
    let (url, _) = source();
    format!(
        r#"{{"OTIO_SCHEMA":"ExternalReference.1","target_url":"{url}",
        "available_range":{available}}}"#
    )
}

/// Un `TimeRange.1` de `duration` images à 25 par seconde, commençant à
/// `start` images.
fn frame_range(start: i64, duration: i64) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"TimeRange.1",
        "start_time":{{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":{start}}},
        "duration":{{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":{duration}}}}}"#
    )
}

/// Le clip qu'écrit ce texte : ce que sa place n'a pas lu, et rien d'autre —
/// `source_range` et `effects` sont déjà lus (`child.rs`).
fn object(metadata: &str, reference: &str, enabled: bool) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(&format!(
        r#"{{"OTIO_SCHEMA":"Clip.1","metadata":{metadata},"name":"plan",
        "enabled":{enabled},"media_reference":{reference}}}"#
    ))?)
}

/// Ce que la montée fait du clip `object`, posé à [`POSITION`] secondes sur
/// deux secondes de source à la vitesse `speed`, et ce qu'elle laisse dit.
fn mounted(
    object: &Value,
    speed: Ratio,
    resolver: &mut Resolutions,
) -> Result<(Kept, Vec<String>), Box<dyn StdError>> {
    let dir = otio_dir();
    let medias = Medias::new(&dir, resolver);
    let mut mount = Mount::new(Ids::of(&Value::Null), medias);
    let placed = Placed {
        place: AT.to_owned(),
        at: Timecode::new(POSITION, 1)?,
        source: Bounds::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?,
        speed,
        object,
    };
    let kept = kept(&placed, &mut mount)?;
    let left = mount.dropped.iter().map(ToString::to_string).collect();
    Ok((kept, left))
}

/// Le clip gardé, ou ce que la montée a fait d'autre.
fn carried(kept: Kept) -> Result<StoredClip, Box<dyn StdError>> {
    match kept {
        Kept::Clip(clip) => Ok(*clip),
        other => Err(format!("{other:?} n'est pas un clip").into()),
    }
}

/// La vitesse normale.
fn normal() -> Result<Ratio, Box<dyn StdError>> {
    Ok(Ratio::new(1, 1)?)
}

/// Un clip de nos fichiers dont le média n'est pas dans l'index sort en
/// `MissingReference.1`, sans URL : son identité est celle que sa métadonnée
/// nomme, et le port n'est appelé pour rien. C'est le cas des **trois**
/// clips-média de `fixtures::multitrack()` ; ses deux calques texte sortent,
/// eux, en `GeneratorReference.1` et n'ont pas d'identité de média — relevé sur
/// `otio/snapshots/…multitrack.snap`, 3 et 2.
#[test]
fn a_clip_that_names_its_media_in_its_metadata_needs_no_resolver() -> TestResult {
    let object = object(MEDIA, MISSING, true)?;
    let mut resolver = Resolutions::default();
    let (kept, left) = mounted(&object, normal()?, &mut resolver)?;
    let clip = carried(kept)?;
    assert_eq!(clip.id, json!(1));
    assert_eq!(clip.media, json!(2));
    assert_eq!(clip.position, Timecode::new(4, 1)?);
    assert_eq!(clip.source.duration(), Timecode::new(2, 1)?);
    assert_eq!(clip.speed, normal()?);
    assert!(clip.enabled);
    assert_eq!(left, Vec::<String>::new());
    assert_eq!(resolver.calls(), Vec::<PathBuf>::new());
    Ok(())
}

/// Un clip qu'aucune identité ne nomme n'est pas porté : un clip du montage
/// joue un média, toujours. Deux entrées le disent — la référence, puis l'item.
#[test]
fn a_clip_that_names_no_media_at_all_is_not_carried() -> TestResult {
    let object = object("{}", MISSING, true)?;
    let (kept, left) = mounted(&object, normal()?, &mut Resolutions::default())?;
    assert!(matches!(kept, Kept::Nothing), "{kept:?}");
    assert_eq!(
        left,
        ["tracks.children[0].children[0] : item Clip.1 non porté"]
    );
    Ok(())
}

/// L'URL gouverne, l'identité écrite est de dernier recours : le clip joue ce
/// que l'index porte à ce chemin, et l'identité que le fichier lui donnait est
/// nommée perdue. Une montée qui ne passerait pas l'identité écrite au port ne
/// pourrait pas nommer cette perte.
#[test]
fn the_index_governs_and_the_identity_the_file_gave_is_named() -> TestResult {
    let object = object(MEDIA, &external("null"), true)?;
    let (_, path) = source();
    let seven = media_id("7")?;
    let mut resolver = Resolutions::default().knows(path.clone(), seven);
    let (kept, left) = mounted(&object, normal()?, &mut resolver)?;
    assert_eq!(carried(kept)?.media, json!(7));
    assert_eq!(
        left,
        ["tracks.children[0].children[0] : identité de média MediaId(2) non portée"]
    );
    assert_eq!(resolver.calls(), [path]);
    Ok(())
}

/// Un clip étranger — aucune métadonnée — prend son identifiant du générateur,
/// et son média de l'index. Sans cela, il n'entrerait pas dans le montage.
#[test]
fn a_foreign_clip_takes_its_identifier_from_the_generator() -> TestResult {
    let object = object("{}", &external("null"), true)?;
    let (_, path) = source();
    let three = media_id("3")?;
    let mut resolver = Resolutions::default().knows(path, three);
    let (kept, left) = mounted(&object, normal()?, &mut resolver)?;
    let clip = carried(kept)?;
    assert_eq!(clip.id, json!(0), "le premier que le générateur sert");
    assert_eq!(clip.media, json!(3));
    assert_eq!(left, Vec::<String>::new());
    Ok(())
}

/// Un clip désactivé revient désactivé : le montage porte `enabled` tel quel.
#[test]
fn a_disabled_clip_comes_back_disabled() -> TestResult {
    let object = object(MEDIA, MISSING, false)?;
    let (kept, _) = mounted(&object, normal()?, &mut Resolutions::default())?;
    assert!(!carried(kept)?.enabled);
    Ok(())
}

/// La vitesse du clip est la fraction de sa métadonnée, non le flottant de son
/// effet : ici 3/1 contre le 2/1 que le curseur a lu. La divergence est nommée,
/// parce que le curseur a posé ce qui suit d'après l'effet.
///
/// Ce que le rapport nomme est la **vitesse** de l'effet, `2/1`, et non « le
/// champ `effects` non porté » : l'effet a bien été porté — c'est lui qui a posé
/// tout ce qui suit le clip —, et dire l'inverse enverrait chercher un champ
/// perdu là où deux nombres se contredisent.
#[test]
fn the_exact_speed_governs_and_a_divergent_effect_is_named() -> TestResult {
    let object = object(
        r#"{"svarog":{"id":1,"media":2,"speed":"3/1"}}"#,
        MISSING,
        true,
    )?;
    let (kept, left) = mounted(&object, Ratio::new(2, 1)?, &mut Resolutions::default())?;
    assert_eq!(carried(kept)?.speed, Ratio::new(3, 1)?);
    assert_eq!(
        left,
        ["tracks.children[0].children[0] : vitesse 2/1 de l'effet non portée"]
    );
    Ok(())
}

/// Un média dont le repère ne part pas de zéro est nommé : le `source_range` du
/// clip est alors dans ce repère-là, et cette lecture le prend pour du temps
/// média depuis le début du fichier (SV-332). Notre export écrit toujours un
/// repère qui part de zéro, et une lecture qui ignorerait ce champ déplacerait
/// ce que le clip joue sans le dire.
#[test]
fn a_media_frame_that_does_not_start_at_zero_is_named() -> TestResult {
    let object = object(MEDIA, &external(&frame_range(25, 250)), true)?;
    let (_, path) = source();
    let two = media_id("2")?;
    let mut resolver = Resolutions::default().knows(path, two);
    let (kept, left) = mounted(&object, normal()?, &mut resolver)?;
    assert_eq!(carried(kept)?.media, json!(2));
    assert_eq!(
        left,
        ["tracks.children[0].children[0] : champ « available_range.start_time » non porté"]
    );
    Ok(())
}

/// Le même repère parti de zéro ne laisse rien : ce qui n'est pas perdu n'entre
/// pas au rapport, sans quoi un aller-retour de nos propres fichiers en
/// donnerait une entrée par clip.
#[test]
fn a_media_frame_that_starts_at_zero_leaves_nothing() -> TestResult {
    let object = object(MEDIA, &external(&frame_range(0, 250)), true)?;
    let (_, path) = source();
    let two = media_id("2")?;
    let mut resolver = Resolutions::default().knows(path, two);
    let (kept, left) = mounted(&object, normal()?, &mut resolver)?;
    assert_eq!(carried(kept)?.media, json!(2));
    assert_eq!(left, Vec::<String>::new());
    Ok(())
}
