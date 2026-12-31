//! Pourquoi le chemin rapide du ticket est **écarté**, mesuré plutôt
//! qu'écrit.
//!
//! L'étape 2 de SV-082 dit « si le segment ne contient qu'un clip sans
//! effet, déléguer à `FrameSource` du média ». Pris à la lettre, cela rend
//! d'autres pixels, pour deux raisons indépendantes que ces deux épreuves
//! tiennent :
//!
//! - **le cadrage** : le graphe réduit sans déformer dans le cadre de la
//!   timeline puis centre sur du noir (`compile/clip.rs`), quand
//!   `FrameSource` rend au format **du média**
//!   (`media/src/ffmpeg_frames/geometry.rs`) — une source 4:3 dans une
//!   timeline 16:9 sort avec ses bandes d'un côté et sans de l'autre, et
//!   les deux tampons n'ont même pas la même longueur ;
//! - **la grille** : à dimensions égales, une source d'une autre cadence
//!   ne donne pas la même trame, pour la raison que `compile/single.rs`
//!   mesure.
//!
//! Ces deux épreuves sont la seule chose qui empêche quelqu'un de
//! « rétablir l'étape 2 » : réintroduire le chemin rapide les fait
//! tomber toutes les deux.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{FfprobeProber, Frame, FrameSize, FrameSource};

use super::{FrameScale, Lab, StdError, TestResult, at, imported, one_clip, request};

/// Le cadre du projet ; les bandes noires y font 240 px de chaque côté
/// d'une source 4:3.
const PROJECT: (u32, u32) = (1_920, 1_080);

/// Le format de la source : 4:3, la résolution même d'un master SD
/// anamorphosé.
const SOURCE: (u32, u32) = (1_440, 1_080);

/// Largeur d'une bande noire : `(1920 − 1440) / 2`.
const BAR: u32 = 240;

/// Les pixels non noirs de la colonne `0..BAR` de `frame`.
fn ink_in_the_left_bar(frame: &Frame) -> usize {
    let stride = usize::try_from(frame.width).unwrap_or(usize::MAX) * 4;
    let bar = usize::try_from(BAR.min(frame.width)).unwrap_or(usize::MAX);
    frame
        .data
        .chunks_exact(stride)
        .flat_map(|row| row.as_chunks::<4>().0.iter().take(bar))
        .filter(|pixel| pixel[..3].iter().any(|channel| *channel != 0))
        .count()
}

/// La trame que `FrameSource` rend du **fichier** `media` à `at`.
fn from_media(
    lab: &Lab,
    media: &Path,
    at: svarog_timeline::Timecode,
    size: FrameSize,
) -> Result<Arc<Frame>, Box<dyn StdError>> {
    let prober = FfprobeProber::new(
        lab.binaries.ffprobe().to_path_buf(),
        Duration::from_secs(30),
    );
    let source = svarog_media::FfmpegFrameSource::new(
        lab.binaries.ffmpeg().to_path_buf(),
        prober,
        Duration::from_secs(30),
    );
    Ok(source.frame_at(media, at, size)?)
}

/// Le fichier du média `id`, que l'index a sondé.
fn file_of(
    index: &svarog_media::MediaIndex,
    id: svarog_timeline::MediaId,
) -> Result<PathBuf, Box<dyn StdError>> {
    let entry = index.entry(id).ok_or("média absent de l'index")?;
    Ok(entry.path.clone())
}

/// Le chemin rapide ne rend ni le cadre du projet ni ses bandes noires :
/// il rend le format de la source, et les deux tampons n'ont pas la même
/// longueur.
#[test]
fn the_fast_path_renders_the_source_frame_not_the_project_frame() -> TestResult {
    let Some(lab) = Lab::open("trame-cadrage")? else {
        return Ok(());
    };
    let (index, media) = imported(&lab.binaries, &lab.dir, "25", SOURCE)?;
    let timeline = one_clip(&index, media, PROJECT)?;
    let montage = lab.frame(request((&timeline, &index), at(10)?, FrameScale::Full))?;
    let native = from_media(&lab, &file_of(&index, media)?, at(10)?, FrameSize::Native)?;
    assert_eq!(
        (montage.width, montage.height, montage.data.len()),
        (PROJECT.0, PROJECT.1, 8_294_400),
        "le montage rend le cadre du projet"
    );
    assert_eq!(
        (native.width, native.height, native.data.len()),
        (SOURCE.0, SOURCE.1, 6_220_800),
        "`FrameSource` rend le format du média"
    );
    // Le témoin, sans quoi l'égalité des longueurs suffirait à passer :
    // la bande de gauche du montage est du noir, celle du chemin rapide
    // porte l'image.
    assert_eq!(ink_in_the_left_bar(&montage), 0, "les bandes du montage");
    assert!(
        ink_in_the_left_bar(&native) > 0,
        "le chemin rapide n'a pas de bande à cet endroit"
    );
    Ok(())
}

/// À dimensions égales, une source d'une autre cadence ne donne pas la
/// même trame par les deux voies : la grille de la source n'est pas celle
/// du montage.
#[test]
fn the_fast_path_reads_another_grid_even_at_equal_dimensions() -> TestResult {
    let Some(lab) = Lab::open("trame-grille")? else {
        return Ok(());
    };
    let (index, media) = imported(&lab.binaries, &lab.dir, "30", super::RESOLUTION)?;
    let timeline = one_clip(&index, media, super::RESOLUTION)?;
    let montage = lab.frame(request((&timeline, &index), at(11)?, FrameScale::Full))?;
    let native = from_media(&lab, &file_of(&index, media)?, at(11)?, FrameSize::Native)?;
    assert_eq!(
        montage.data.len(),
        native.data.len(),
        "mêmes dimensions : seule la grille les sépare"
    );
    assert!(
        montage.data != native.data,
        "trame 11 d'une source à 30 i/s : les deux voies donnent la même image"
    );
    // Et le montage, lui, est bien celui du rendu entier : c'est le
    // critère d'en face qui le tient, sur les six instants séparants.
    Ok(())
}
