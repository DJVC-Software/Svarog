//! La forme écrite du montage relu : ce que le domaine en fait, et ce qu'il
//! refuse.
//!
//! Tous les attendus sont recopiés à la main. Rien n'est comparé à un montage
//! produit par le domaine : ce qui est vérifié est que **cette** forme écrite
//! rend **ces** valeurs-là, un champ mal nommé ou une clé de transition prise
//! ailleurs ne passant pas.

use std::error::Error as StdError;
use std::num::NonZeroU32;

use serde_json::json;
use svarog_timeline::{ClipId, FrameRate, TransitionKind, Volume};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// La grille du montage monté : base 48 000, 25 i/s, 1920 × 1080.
fn settings() -> Result<TimelineSettings, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    Ok(TimelineSettings::new(
        base,
        FrameRate::FPS_25,
        (1_920, 1_080),
    )?)
}

/// Un clip d'une seconde du média 9, posé à `position` secondes.
fn clip(id: u64, position: i64) -> Result<StoredClip, Box<dyn StdError>> {
    Ok(StoredClip {
        id: json!(id),
        media: json!(9),
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?,
        position: Timecode::new(position, 1)?,
        speed: Ratio::new(1, 1)?,
        enabled: true,
        volume: Volume::UNITY,
        fade_in: Timecode::ZERO,
        fade_out: Timecode::ZERO,
        pan: svarog_timeline::Pan::CENTER,
        effects: svarog_timeline::ClipEffects::NEUTRAL,
        transform: svarog_timeline::Transform::IDENTITY,
        color: svarog_timeline::ColorGrade::NEUTRAL,
        motion: svarog_timeline::Motion::STILL,
        video_effects: svarog_timeline::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: svarog_timeline::Stabilization::OFF,
    })
}

/// La piste verrouillée et coupée « V1 », ses clips donnés.
fn track(clips: Vec<StoredClip>) -> StoredTrack {
    StoredTrack {
        id: json!(4),
        kind: TrackKind::Video,
        name: "V1".to_owned(),
        muted: true,
        locked: true,
        volume: Volume::UNITY,
        solo: false,
        pan: svarog_timeline::Pan::CENTER,
        duck: None,
        clips,
        transitions: BTreeMap::new(),
        layers: Vec::new(),
    }
}

/// Le montage de ces épreuves : une piste de deux clips d'une seconde, un fondu
/// sur leur coupe, un marqueur violet à deux secondes, le générateur à 12.
fn montage() -> Result<Timeline, Box<dyn StdError>> {
    let mut written = track(vec![clip(5, 0)?, clip(6, 1)?]);
    let fade = Transition {
        kind: TransitionKind::DipToBlack,
        duration: Timecode::new(1, 2)?,
    };
    written.transitions.insert(Timecode::new(1, 1)?, fade);
    let marker = StoredMarker {
        id: json!(11),
        at: Timecode::new(2, 1)?,
        label: "Début".to_owned(),
        color: MarkerColor::Purple,
        note: None,
    };
    Ok(timeline(settings()?, vec![written], vec![marker], 12)?)
}

/// La piste que cette forme écrite rend : les valeurs sont celles écrites ici,
/// jamais celles qu'une opération du domaine aurait choisies — un identifiant
/// tiré du générateur au lieu d'être repris se verrait aussitôt.
#[test]
fn the_written_form_gives_the_track_it_writes() -> TestResult {
    let timeline = montage()?;
    let track = timeline.tracks().first().ok_or("aucune piste")?;
    assert_eq!(format!("{:?}", track.id()), "TrackId(4)");
    assert_eq!(track.name, "V1");
    assert!(track.muted && track.locked, "les deux sont portés");
    let written: Vec<String> = track
        .clips()
        .values()
        .map(|clip| format!("{:?} en {}", clip.id, clip.position))
        .collect();
    assert_eq!(
        written,
        ["ClipId(5) en 00:00:00.000", "ClipId(6) en 00:00:01.000"]
    );
    assert_eq!(
        track.transitions().keys().collect::<Vec<_>>(),
        [&Timecode::new(1, 1)?],
        "le fondu est posé sur la coupe, non sur une autre clé"
    );
    Ok(())
}

/// Ce que la timeline porte elle-même : sa grille, ses marqueurs, et son
/// générateur repris là où la forme écrite le dit.
#[test]
fn the_written_form_gives_the_grid_the_markers_and_the_generator() -> TestResult {
    let mut timeline = montage()?;
    assert_eq!(timeline.settings().time_base().get(), 48_000);
    let marker = timeline.markers().iter().next().ok_or("aucun marqueur")?;
    assert_eq!(format!("{:?}", marker.id), "MarkerId(11)");
    assert_eq!(
        (marker.label.as_str(), marker.color, marker.at),
        ("Début", MarkerColor::Purple, Timecode::new(2, 1)?)
    );
    assert_eq!(format!("{:?}", timeline.fresh::<ClipId>()?), "ClipId(12)");
    Ok(())
}

/// Ce que le domaine refuse, il le refuse ici : la porte est la même que celle
/// d'un fichier `.svarog`. La place nommée est la pile des pistes, ancêtre de
/// tout ce qu'un tel refus concerne, et le refus garde les mots du domaine.
#[test]
fn what_the_domain_refuses_names_the_pile_and_keeps_its_words() -> TestResult {
    let twins = track(vec![clip(5, 0)?, clip(6, 0)?]);
    let error = timeline(settings()?, vec![twins], Vec::new(), 7)
        .err()
        .ok_or("accepté")?;
    let message = error.to_string();
    assert!(
        message.starts_with("import OTIO : tracks : piste TrackId(4) : "),
        "{message}"
    );
    assert!(message.contains("se chevauchent"), "{message}");
    assert!(matches!(error, Error::OtioField { .. }), "{error:?}");
    Ok(())
}
