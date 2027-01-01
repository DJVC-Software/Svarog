//! Le montage que `fixtures::multitrack()` laisse mort : un trou de tête, un
//! trou de queue, une transition, une vitesse, un marqueur noté, et un clip qui
//! joue un fichier de l'index.
//!
//! Mesuré avant toute implémentation (obstacle 3) : l'export de `multitrack()`
//! écrit 80 chemins de champs, celui d'un montage portant tout ce que l'export
//! sait écrire en écrit 132. Les **52 chemins** de l'écart sont tout `Gap.1`,
//! tout `Transition.1`, tout `LinearTimeWarp.1`, tout `Marker.2` et
//! `ExternalReference.1` en entier — l'index média de la fixture étant vide. Un
//! critère d'acceptation qui s'arrête à `multitrack()` n'exerce donc ni trou,
//! ni transition, ni vitesse, ni marqueur, ni un seul appel au port : exactement
//! les deux étapes du ticket. Ce montage-ci les porte tous.
//!
//! Il vient en deux exemplaires, et l'écart entre les deux est ce que
//! l'aller-retour perd : [`montage`] porte l'entrée d'index qui donne une URL à
//! son premier clip, [`unindexed`] non. L'import ne tient pas l'index — il
//! appartient à qui tient le port —, donc le projet relu n'en a aucun et son
//! ré-export écrit un `MissingReference.1` là où le départ écrivait une
//! `ExternalReference.1`. C'est [`unindexed`] qui donne le texte attendu du
//! ré-export, et `rich.rs` qui le dit.
//!
//! Aucun média n'existe sur le disque : l'entrée d'index est posée par le
//! fichier, et le double du port répond d'une table.

use std::num::NonZeroU32;
use std::path::PathBuf;

use svarog_timeline::{
    Clip, FrameRate, Marker, MediaId, Ratio, TimeRange, TimelineSettings, Transition,
    TransitionKind,
};

use super::*;

/// Une entrée d'index telle que `media` l'écrit : `clip.mp4`, 10 s, vidéo
/// 25 i/s sans son, l'empreinte du vecteur vide de BLAKE3. Recopiée des
/// épreuves de l'export : un index ne se construit pas sans fichier sur le
/// disque, et l'aller-retour doit se jouer sans disque.
const MEDIA_ENTRY: &str = concat!(
    r#"{"path":"clip.mp4","fingerprint":{"size":3,"#,
    r#""head":"af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262","#,
    r#""tail":"af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262","#,
    r#""duration":"10/1"},"info":{"container":"mov,mp4","duration":"10/1","streams":["#,
    r#"{"Video":{"codec":"h264","width":1280,"height":720,"frame_rate":"25/1","#,
    r#""pixel_format":"yuv420p","color":null}}]},"proxy":null,"imported_at":0}"#
);

/// L'identité du média que l'index porte, recopiée à la main : le port la
/// reçoit de là, et le montage vérifie qu'il l'a bien tirée de son générateur.
pub(super) fn source_media() -> Result<MediaId, Box<dyn StdError>> {
    Ok(serde_json::from_str("2")?)
}

/// Le chemin que l'URL de ce média désigne, tel que l'index le porte : relatif
/// dans le fichier, résolu contre le répertoire du projet à l'export.
pub(super) fn source_path() -> PathBuf {
    otio_dir().join("clip.mp4")
}

/// Une timeline vide en 1080p à 25 i/s sur une base de 48 kHz, comme les
/// fixtures.
fn grid() -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (1_920, 1_080))?;
    Ok(Timeline::new(settings))
}

/// Un clip de `seconds` secondes de source prises à `from`, posé à `at`, à
/// vitesse normale. La vitesse se pose après : quatre paramètres suffisent.
fn tile(
    timeline: &mut Timeline,
    at: i64,
    from: i64,
    seconds: i64,
) -> Result<Clip, Box<dyn StdError>> {
    Ok(Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: TimeRange::new(Timecode::new(from, 1)?, Timecode::new(seconds, 1)?)?,
        position: Timecode::new(at, 1)?,
        speed: Ratio::default(),
        enabled: true,
        volume: svarog_timeline::Volume::UNITY,
        fade_in: svarog_timeline::Timecode::ZERO,
        fade_out: svarog_timeline::Timecode::ZERO,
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

/// La piste vidéo de tête : deux clips, un fondu enchaîné d'une demi-seconde
/// sur leur coupe en 2 s, et le premier joue le fichier de l'index.
///
/// Le clip entrant lit sa source depuis 1 s, comme `fixtures::with_transition` :
/// le mélange prend un quart de seconde de source avant le point d'entrée, et
/// une source qui commence à zéro n'en a pas.
fn cut(timeline: &mut Timeline) -> Result<(), Box<dyn StdError>> {
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let opening = tile(timeline, 0, 0, 2)?;
    // Un décalage du générateur doit se voir ici, non dans une résolution qui
    // échouerait en silence et laisserait l'aller-retour passer.
    assert_eq!(opening.media, source_media()?);
    timeline.add_clip(video, opening)?;
    let closing = tile(timeline, 2, 1, 3)?;
    timeline.add_clip(video, closing)?;
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    timeline
        .track_mut(video)
        .ok_or("piste absente")?
        .set_transition(Timecode::new(2, 1)?, fade)?;
    Ok(())
}

/// La seconde piste vidéo : un trou d'une seconde, un clip de 2 s de source joué
/// deux fois plus vite — donc une seconde de piste —, **un clip derrière lui**,
/// et le trou de queue que la durée du montage impose.
///
/// Le clip qui suit est ce qui départage les deux règles de position
/// (obstacle 7) : il est à 2 s par l'emprise du clip rapide, à 3 s par
/// accumulation des durées écrites. Mesuré : sans lui, remplacer l'emprise par
/// la durée écrite ne fait tomber aucune épreuve — le trou de queue n'est pas un
/// item, et l'erreur du curseur n'a alors rien derrière elle pour se voir.
fn speeded(timeline: &mut Timeline) -> Result<(), Box<dyn StdError>> {
    let track = timeline.add_track(TrackKind::Video, "V2")?;
    let mut fast = tile(timeline, 1, 0, 2)?;
    fast.speed = Ratio::new(2, 1)?;
    timeline.add_clip(track, fast)?;
    let behind = tile(timeline, 2, 0, 1)?;
    timeline.add_clip(track, behind)?;
    Ok(())
}

/// Le marqueur du montage : à 3 s, cyan, noté. La note n'est pas vide — une
/// note vide ne revient pas, et c'est l'objet d'une épreuve à part.
fn annotated(timeline: &mut Timeline) -> Result<(), Box<dyn StdError>> {
    let id = timeline.fresh()?;
    timeline.markers_mut().insert(Marker {
        id,
        at: Timecode::new(3, 1)?,
        label: "Relire".to_owned(),
        color: MarkerColor::Cyan,
        note: Some("voix à refaire".to_owned()),
    })?;
    Ok(())
}

/// `project` portant l'entrée d'index du média `media`, posée par le fichier.
fn indexed(project: &Project, media: MediaId) -> Result<Project, Box<dyn StdError>> {
    let key = serde_json::to_string(&media)?;
    let json = project.to_json()?;
    let carried = json.replacen(
        r#""entries": {}"#,
        &format!(r#""entries": {{"{key}": {MEDIA_ENTRY}}}"#),
        1,
    );
    assert_ne!(carried, json);
    Ok(Project::from_json(&carried)?)
}

/// Le montage riche, sans index : aucun clip n'a d'URL, et c'est le texte que
/// le ré-export d'un aller-retour rend.
pub(super) fn unindexed() -> Result<Project, Box<dyn StdError>> {
    let mut timeline = grid()?;
    cut(&mut timeline)?;
    speeded(&mut timeline)?;
    annotated(&mut timeline)?;
    timeline.check_invariants()?;
    Ok(project(timeline))
}

/// Le montage riche et l'index qui donne une URL à son premier clip.
pub(super) fn montage() -> Result<Project, Box<dyn StdError>> {
    indexed(&unindexed()?, source_media()?)
}

/// Le même projet, la note de son marqueur remplacée par `note`.
pub(super) fn noted(
    mut project: Project,
    note: Option<String>,
) -> Result<Project, Box<dyn StdError>> {
    let marker = project
        .timeline
        .markers()
        .iter()
        .next()
        .cloned()
        .ok_or("aucun marqueur")?;
    project.timeline.markers_mut().remove(marker.id);
    project
        .timeline
        .markers_mut()
        .insert(Marker { note, ..marker })?;
    Ok(project)
}
