//! Le rendu d'un fondu, éprouvé sur un vrai ffmpeg (SV-075).
//!
//! Une timeline de 5 s : un clip en `[0, 2)`, un clip en `[2, 5)` qui lit
//! sa source depuis 1 s, un fondu sur la coupe de 2 s.
//!
//! **Le critère se prend sur la coupe, non « au milieu de la
//! transition ».** Les deux reviennent au même sous la convention
//! retenue — le milieu du mélange **est** la coupe —, mais l'un
//! discrimine et l'autre non : un pixel pris au milieu du mélange serait
//! un mélange sous les quatre conventions envisageables, tandis qu'en
//! `C` il vaut le rouge pur si le fondu tombait après la coupe, le vert
//! pur s'il tombait avant ou s'il n'y avait pas de fondu du tout.
//!
//! **Deux durées, et la seconde a sa moitié hors de la grille des
//! trames.** `D = 2/5` s vaut dix trames à 25 i/s, sa moitié cinq :
//! toutes les bornes que les poignées ajoutent tombent sur la grille, et
//! l'offset du `xfade` aussi — le calage de SV-284 y est un no-op.
//! `D = 1/2` s vaut 12,5 trames, sa moitié 6,25 : l'emprise du
//! **domaine** a ses bords entre deux trames, et c'est l'emprise
//! **calée** — `[1,72 ; 2,28)`, sept trames de chaque côté — qui se rend
//! (`compile/transitions/grid.rs`). Mesuré sur ffmpeg 9.0.1, les deux
//! durées rendent 125 trames, **le mélange reste exactement centré sur
//! la coupe** — `xfade` lit sa progression à l'horodatage de chaque
//! trame de sortie, non à un compte de trames — et les trois pixels
//! assertés plus bas **tiennent sous le calage sans changer d'un
//! chiffre** : les trames 43 et 57 deviennent les bords mêmes de
//! l'emprise rendue, et elles y restent pures, `xfade` étant à
//! progression nulle en `offset` et pleine à sa fin. Seules les
//! pondérations intermédiaires, qu'aucune assertion ne porte, se
//! redistribuent. Ce qui décentrerait, c'est une **coupe** hors grille,
//! que rien n'interdit et que la garde de trame vise.
//!
//! **Des aplats de couleur, non `testsrc`.** Le ticket parle des « deux
//! couleurs de `testsrc` » ; `testsrc` est une mire animée, et sur un
//! aplat la valeur lue au milieu est la moyenne arithmétique exacte des
//! deux. **Inversement, le test de fenêtre reste sur `testsrc`** :
//! mesuré, une comparaison d'empreintes sur des aplats ne trouve qu'un
//! écart sur cinquante pour une trame de décalage, et une comparaison
//! presque toujours vraie ne prouve rien. Les deux mesures veulent des
//! matières opposées ; l'écart est consigné au backlog.
//!
//! Ce que la **forme** du fondu change à l'image a son fichier (`dips`) :
//! le critère du ticket — « la trame au milieu est un mélange » — ne vaut
//! que pour `CrossFade`, et `DipToBlack` le montre. Le **son** a le sien
//! (`sound`), parce que sa place vient d'une tout autre formule.
//!
//! Sans ffmpeg utilisable, chaque test le dit sur stderr et rend
//! `Ok(())` — sauf si `SVAROG_REQUIRE_FFMPEG` est posée, auquel cas le
//! saut devient une erreur (`common::ffmpeg`).

// Les valeurs mesurées se disent au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::path::Path;

use svarog_media::FfmpegBinaries;
use svarog_timeline::{FrameRate, TimeRange, Timecode, Transition, TransitionKind};

mod common;
// Les fichiers sont dans `transitions/`, où `cargo test` ne cherche
// aucune cible : un `mod dips;` nu en ferait un binaire de test de plus.
#[path = "transitions/counts.rs"]
mod counts;
#[path = "transitions/dips.rs"]
mod dips;
#[path = "transitions/library.rs"]
mod library;
#[path = "transitions/package.rs"]
mod package;
#[path = "transitions/sound.rs"]
mod sound;

use common::faded::{COLOURS, PATTERNS, graph_of, media, timeline};
use common::probe;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le pixel central de la sortie, dans l'image mise à l'échelle et non
/// dans les bandes que `pad` ajoute.
const CENTRE: (u32, u32) = (320, 180);

/// `n / den` secondes.
fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Un `CrossFade` de `num / den` secondes.
fn cross(num: i64, den: u32) -> Result<Transition, Box<dyn StdError>> {
    Ok(Transition {
        kind: TransitionKind::CrossFade,
        duration: at(num, den)?,
    })
}

/// Le rouge, le vert et leur moyenne, **mesurés** sur ffmpeg 9.0.1 : la
/// valeur lue au centre d'un aplat après `scale`, `pad`, `fps` et
/// l'aller-retour par le 4:2:0 de la sortie sans perte.
const RED: [u8; 3] = [253, 0, 0];
/// Voir [`RED`].
const GREEN: [u8; 3] = [0, 254, 0];
/// Voir [`RED`] : la moyenne arithmétique des deux, à l'arrondi YUV
/// près.
const BLEND: [u8; 3] = [126, 125, 0];

/// L'écart admis sur chaque canal, large exprès : ce qui sépare les
/// conventions vaut plus de cent-vingt niveaux — sur la coupe, `126`
/// contre `0` ou `253` —, quand la dérive d'une construction de ffmpeg à
/// l'autre se compte en unités. Serrer davantage rendrait le test
/// fragile sans le rendre plus discriminant.
const TOLERANCE: i16 = 6;

/// Le pixel central de la trame `frame`, dit au journal de test.
fn centre(
    binaries: &FfmpegBinaries,
    file: &Path,
    frame: usize,
) -> Result<[u8; 3], Box<dyn StdError>> {
    let pixel = probe::pixel(binaries, file, frame, CENTRE)?;
    eprintln!("trame {frame} : pixel central {pixel:?}");
    Ok(pixel)
}

/// Les deux valeurs sont-elles égales à `tolerance` près sur chaque
/// canal ?
fn close(measured: [u8; 3], expected: [u8; 3], tolerance: i16) -> bool {
    measured.iter().zip(expected).all(|(&here, there)| {
        i16::from(here).abs_diff(i16::from(there)) <= tolerance.unsigned_abs()
    })
}

/// Une géométrie de fondu à rendre : sa durée en fraction de seconde, et
/// les deux trames qui **bordent** son emprise — la dernière pure avant,
/// la première pure après. Elles ne se déduisent pas l'une de l'autre :
/// une demi-durée hors grille écarte les bords sans déplacer le milieu.
struct Geometry {
    /// Durée du mélange, `num / den` secondes.
    fade: (i64, u32),
    /// Dernière trame entièrement au sortant.
    before: usize,
    /// Première trame entièrement à l'entrant.
    after: usize,
}

#[test]
fn the_frame_on_the_cut_is_a_blend_of_the_two_colours() -> TestResult {
    let Some(binaries) = common::ffmpeg("fondu")? else {
        return Ok(());
    };
    // `2/5` s : demi-durée de cinq trames pleines. `1/2` s : demi-durée
    // de 6,25 trames, donc des bords d'emprise **entre** deux trames — et
    // c'est la géométrie de l'instantané du compilateur, qui jusqu'ici
    // n'était jamais rendue.
    for geometry in [
        Geometry {
            fade: (2, 5),
            before: 45,
            after: 55,
        },
        Geometry {
            fade: (1, 2),
            before: 43,
            after: 57,
        },
    ] {
        blended(&binaries, &geometry)?;
    }
    Ok(())
}

/// Rend `geometry` et mesure : le compte de trames, la durée, les deux
/// bords de l'emprise et la coupe elle-même.
fn blended(binaries: &FfmpegBinaries, geometry: &Geometry) -> TestResult {
    let (num, den) = geometry.fade;
    let dir = common::temp_dir(&format!("transitions-{num}-{den}"))?;
    let (index, first, second) = media(binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    let timeline = timeline(&index, (first, second), cross(num, den)?)?;
    assert_eq!(timeline.duration(), at(5, 1)?);
    let graph = graph_of(&timeline, &index, None)?;
    // Deux rendus, chacun pour ce qu'il sait dire. La durée se lit sur
    // le MP4, comme le critère de SV-081 : dans un Matroska, `ffprobe`
    // rend « N/A » pour la durée du flux vidéo, et `check_duration` n'a
    // plus qu'un conteneur à juger. Les pixels se lisent sur le rendu
    // **sans perte** : un encodeur avec pertes entre la valeur et
    // l'assertion rendrait la tolérance illisible.
    let encoded = common::render(binaries, &graph, &dir, "fade")?;
    let file = common::render_lossless(binaries, &graph, &dir, "fade-raw")?;

    // 1. Le compte de trames, avant toute mesure de contenu : un rendu
    //    raccourci du fondu en rendrait moins. Les deux durées rendent
    //    125 trames, la demi-durée hors grille comprise.
    assert_eq!(probe::frame_count(binaries, &file)?, 125, "{num}/{den}");
    // 2. La durée : celle que le domaine annonce, à une trame près.
    probe::check_duration(binaries, &encoded, at(5, 1)?)?;
    // 3. Les bords de l'emprise : purs de part et d'autre. C'est ce qui
    //    fixe la largeur du mélange.
    let before = centre(binaries, &file, geometry.before)?;
    assert!(
        close(before, RED, TOLERANCE),
        "avant l'emprise : {before:?}"
    );
    let after = centre(binaries, &file, geometry.after)?;
    assert!(
        close(after, GREEN, TOLERANCE),
        "après l'emprise : {after:?}"
    );
    // 4. La coupe elle-même : la moyenne des deux, et rien d'autre. Ce
    //    pixel-ci, et lui seul, sépare le centrage des trois autres
    //    conventions — et il ne bouge pas d'une durée à l'autre.
    let blend = centre(binaries, &file, 50)?;
    assert!(close(blend, BLEND, TOLERANCE), "sur la coupe : {blend:?}");

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Combien de trames la fenêtre `[1, 3)` doit rendre à 25 i/s.
const WINDOWED: usize = 50;

#[test]
fn a_window_over_a_transition_renders_the_frames_of_the_whole_render() -> TestResult {
    // La fenêtre `[1, 3)` contient l'emprise `[1,8 ; 2,2)` : elle se
    // rend, et ses cinquante trames doivent être celles du rendu entier
    // prises au même endroit. Sur `testsrc`, non sur des aplats : mesuré,
    // un décalage d'une trame sur des aplats ne change qu'**une**
    // empreinte sur cinquante.
    let Some(binaries) = common::ffmpeg("fenêtre sur un fondu")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-window")?;
    let (index, first, second) = media(&binaries, &dir, PATTERNS, FrameRate::FPS_25)?;
    let timeline = timeline(&index, (first, second), cross(2, 5)?)?;
    let window = TimeRange::new(at(1, 1)?, at(2, 1)?)?;
    let whole = graph_of(&timeline, &index, None)?;
    let part = graph_of(&timeline, &index, Some(window))?;
    let whole_file = common::render_lossless(&binaries, &whole, &dir, "whole")?;
    let part_file = common::render_lossless(&binaries, &part, &dir, "part")?;

    assert_eq!(probe::frame_count(&binaries, &whole_file)?, 125, "entier");
    assert_eq!(
        probe::frame_count(&binaries, &part_file)?,
        WINDOWED,
        "[1, 3)"
    );
    let cut = "trim=start=1:end=3,setpts=PTS-STARTPTS";
    let expected = probe::frame_hashes(&binaries, &whole_file, Some(cut))?;
    let rendered = probe::frame_hashes(&binaries, &part_file, None)?;
    // Les longueurs d'abord : `drift` compare par `zip`, qui s'arrête à
    // la plus courte des deux suites. Une suite vide rendrait « zéro
    // écart » sans avoir rien comparé.
    assert_eq!(expected.len(), WINDOWED, "empreintes du rendu entier");
    assert_eq!(rendered.len(), WINDOWED, "empreintes de la fenêtre");
    assert_eq!(drift(&expected, &rendered), 0, "trames différentes sur 50");
    // L'étalonnage : la même comparaison décalée d'une trame doit
    // trouver des écarts, sans quoi l'assertion ci-dessus serait vide.
    let off = "trim=start=1.04:end=3.04,setpts=PTS-STARTPTS";
    let drifted = probe::frame_hashes(&binaries, &whole_file, Some(off))?;
    assert_eq!(drifted.len(), WINDOWED, "empreintes du rendu décalé");
    let differing = drift(&drifted, &rendered);
    eprintln!("décalage d'une trame : {differing} empreintes sur 50 diffèrent");
    assert!(differing > 25, "une trame de décalage : {differing} écarts");

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Combien d'empreintes diffèrent, position par position — jamais par
/// `diff`, qui réaligne deux suites et masque le décalage cherché.
fn drift(expected: &[String], rendered: &[String]) -> usize {
    expected
        .iter()
        .zip(rendered)
        .filter(|(here, there)| here != there)
        .count()
}
