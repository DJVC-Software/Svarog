//! Ce que **SV-283** a fermé : une suite dont une pièce ne vaut qu'une
//! trame rend désormais la somme des comptes de ses branches.
//!
//! **La mesure d'avant, ffmpeg 9.0.1, avec le graphe exact du
//! compilateur.** `concat` n'avalait rien — il émettait toujours le
//! compte juste, `showinfo` le montre — mais il n'avançait pas entre
//! deux segments quand le premier n'avait qu'une trame : la durée de la
//! dernière trame, qu'il estime sur la durée **moyenne** des trames du
//! segment, n'est pas définie à `n = 1`. La conversion à cadence
//! constante absorbait alors une trame de dérive et jetait les
//! suivantes : `rendu = émises − max(0, d − 1)`, `d` comptant les pièces
//! d'une trame qui ne terminent pas leur suite. Vérifié sur vingt
//! dispositions, sans contre-exemple.
//!
//! | suite                       | occupe | rendait | rend |
//! |-----------------------------|--------|---------|------|
//! | quatre paires `[1, 12]`     | 52     | **49**  | 52   |
//! | six trous d'une trame       | 6      | **2**   | 6    |
//! | six clips d'une trame       | 6      | **2**   | 6    |
//! | `[1, 1, 12, 12]`            | 26     | **25**  | 26   |
//! | `[12, 1, 12, 1]`            | 26     | 26      | 26   |
//!
//! Ce n'était ni `color=d=`, ni l'arrondi, ni `compile/pin.rs` : les six
//! clips d'une trame n'ont **aucun trou** entre eux. `compile/concat.rs`
//! dit ce qui le ferme et ce que ça déplace ; `frames/neutral.rs` garde
//! ce que ça ne déplace pas.
//!
//! **Ces tests portent la durée du flux vidéo, jamais celle du conteneur
//! seul.** Le conteneur vaut le `max` de ses flux et le son est exact
//! depuis SV-266 : sur six trous d'une trame il lisait déjà 0,240000 s
//! **quand l'image en portait deux**. Une assertion sur lui aurait été
//! verte des deux côtés du défaut.

use std::fs;

use svarog_media::MediaIndex;
use svarog_timeline::{FrameRate, MediaId, Timecode, Timeline};

use super::common;
use super::runs::{Shape, run_of, tiled};
use super::{TestResult, imported, rendered};

/// Les quatre trous, en trames : **une** chacune, la plus petite pièce
/// que la règle de SV-266 autorise.
const GAPS: [i64; 4] = [1; 4];

/// Les quatre morceaux, en trames.
const PIECES: [i64; 4] = [12; 4];

/// Combien de pièces d'une trame se suivent, dans les trois épreuves
/// d'une suite entièrement faite de pièces d'une trame.
const IN_A_ROW: i64 = 6;

/// Le centre de l'image, en pixels : les réglages de `frames.rs` rendent
/// en 640 × 360.
const CENTRE: (u32, u32) = (320, 180);

/// Une fixture montée, ou ce qui l'a empêchée.
type Built = Result<Timeline, Box<dyn std::error::Error>>;

/// Une piste vidéo de [`IN_A_ROW`] pièces contiguës d'**une trame**, à
/// la cadence `rate`, en trous quand `muted`.
fn one_frame_pieces(index: &MediaIndex, media: MediaId, rate: FrameRate, muted: bool) -> Built {
    let shape = Shape {
        rate,
        span: 1,
        count: IN_A_ROW,
        muted,
    };
    run_of(index, media, &shape)
}

/// Les quatre débuts de source de la fixture des paires, en secondes.
fn each_second() -> Result<[Timecode; 4], Box<dyn std::error::Error>> {
    let mut at = [Timecode::ZERO; 4];
    for (rank, slot) in at.iter_mut().enumerate() {
        *slot = Timecode::new(i64::try_from(rank)?, 1)?;
    }
    Ok(at)
}

/// Ce que la fixture des paires occupe, **compté sur elle** : écrire 52
/// à côté de `GAPS` et `PIECES` laisserait l'attendu immobile quand la
/// fixture bouge, et la prémisse tombe alors au lieu de l'assertion.
fn paired() -> Result<usize, Box<dyn std::error::Error>> {
    let total = usize::try_from(GAPS.iter().chain(PIECES.iter()).sum::<i64>())?;
    assert_eq!(total, 52, "prémisse perdue : la fixture a bougé");
    Ok(total)
}

/// Le compte des trois suites entièrement faites de pièces d'une trame,
/// compté sur la fixture pour la même raison.
///
/// Les durées, elles, restent écrites en littéral dans chaque test :
/// 6/25 s et 1001/5000 s ne dépendent d'aucun code sous test, et c'est
/// cette prémisse-ci qui tombe si la fixture bouge.
fn in_a_row() -> Result<usize, Box<dyn std::error::Error>> {
    let count = usize::try_from(IN_A_ROW)?;
    assert_eq!(count, 6, "prémisse perdue : la fixture a bougé");
    Ok(count)
}

/// Le critère : quatre paires « trou d'une trame + pièce de douze »
/// rendent **52** trames et 2,080000 s d'image.
///
/// **C'est le retournement de
/// `four_one_frame_gaps_lose_three_frames_in_concat`**, que SV-266 avait
/// posé pour épingler le défaut : il en mesurait **49**, les trois
/// derniers trous étant perdus. La mesure d'avant reste écrite ici pour
/// qu'un retour en arrière se lise.
#[test]
fn four_one_frame_gaps_and_twelve_frame_pieces_render_fifty_two() -> TestResult {
    let Some(binaries) = common::ffmpeg("résidu d'une trame")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-residue")?;
    let (index, media) = imported(&binaries, &dir, "25")?;
    let timeline = tiled(&index, media, &each_second()?, (&GAPS, &PIECES))?;
    let expected = paired()?;
    let measured = rendered(&binaries, &timeline, &index, (&dir, "residu"))?;
    assert_eq!(measured.frames, expected, "49 rendues avant SV-283");
    assert_eq!(
        measured.video,
        Timecode::new(52, 25)?,
        "2,080000 s d'image ; 1,960000 avant SV-283"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Et les trames rendues sont **les mêmes**, à leur rang : les quatre
/// trames noires tombent en 0, 13, 26 et 39, elles sont identiques entre
/// elles, et aucune des 48 trames de clip ne leur ressemble.
///
/// C'est la garantie que le nœud ne remplace pas du noir par de l'image
/// ni l'inverse : il rend à la suite les trames que la conversion jetait,
/// il n'en fabrique aucune. Mesuré en FFV1 sans perte, où deux trames se
/// comparent à l'empreinte — avant SV-283, le rendu était **exactement**
/// celui-ci privé de ses trames 14, 27 et 40, les 49 autres retrouvées
/// dans l'ordre et à l'octet : les trames perdues n'étaient pas les
/// noires, mais la **première de la pièce suivante**, et le noir tombait
/// alors en 0, 13, 25 et 37.
#[test]
fn the_black_frames_keep_their_rank_and_nothing_else_looks_like_them() -> TestResult {
    let Some(binaries) = common::ffmpeg("rangs des trames noires")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-residue-ranks")?;
    let (index, media) = imported(&binaries, &dir, "25")?;
    let timeline = tiled(&index, media, &each_second()?, (&GAPS, &PIECES))?;
    let fonts = svarog_render::FontIndex::default();
    let graph = svarog_render::compile(&timeline, common::assets(&index, &fonts), None, None)?;
    let file = common::render_lossless(&binaries, &graph, &dir, "rangs")?;
    let hashes = common::probe::frame_hashes(&binaries, &file, None)?;
    assert_eq!(hashes.len(), paired()?, "49 avant SV-283");
    // Les rangs se dérivent de la fixture : un trou d'une trame, puis
    // douze de clip, quatre fois.
    let step = usize::try_from(GAPS[0] + PIECES[0])?;
    let black: Vec<usize> = (0..GAPS.len()).map(|pair| pair * step).collect();
    assert_eq!(
        black,
        [0, 13, 26, 39],
        "prémisse perdue : la fixture a bougé"
    );
    // « Noir » est une valeur **lue**, et non le rang 0 comparé à
    // lui-même : sans cette ancre, quatre trous identiquement *non*
    // noirs passeraient la boucle entière.
    let first = *black.first().ok_or("aucun trou à mesurer")?;
    let seen = common::probe::pixel(&binaries, &file, first, CENTRE)?;
    assert_eq!(seen, [0, 0, 0], "trame {first} : le trou n'est pas noir");
    for rank in black.iter().skip(1) {
        assert_eq!(hashes[*rank], hashes[first], "trame {rank} : le trou");
    }
    let strays = hashes
        .iter()
        .enumerate()
        .filter(|(rank, hash)| **hash == hashes[first] && !black.contains(rank))
        .count();
    assert_eq!(strays, 0, "une trame de clip a l'empreinte du noir");
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Six trous d'une trame qui se suivent rendent **six** trames, et
/// l'image sort à la longueur du son.
///
/// **Le conteneur ne garde rien ici** : il lisait 0,240000 s quand
/// l'image en portait deux, le son étant déjà exact. C'est la durée du
/// flux vidéo, 0,080000 s avant SV-283, qui fait tomber la mutation.
#[test]
fn six_one_frame_gaps_render_six_frames() -> TestResult {
    let Some(binaries) = common::ffmpeg("six trous d'une trame")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-row-gaps")?;
    let (index, media) = imported(&binaries, &dir, "25")?;
    let timeline = one_frame_pieces(&index, media, FrameRate::FPS_25, true)?;
    let measured = rendered(&binaries, &timeline, &index, (&dir, "trous"))?;
    assert_eq!(measured.frames, in_a_row()?, "2 rendues avant SV-283");
    // Deux assertions, et chacune tombe seule : le son bouge, la
    // première ; l'image bouge, la seconde. Les deux écrites contre le
    // littéral auraient rendu muette celle qui les relie.
    assert_eq!(
        measured.audio,
        Timecode::new(6, 25)?,
        "le son, exact des deux côtés"
    );
    assert_eq!(
        measured.video, measured.audio,
        "l'image à la longueur du son : 0,240000 s ; 0,080000 avant SV-283"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Six **clips** d'une trame qui se suivent, sans aucun trou, rendent
/// six trames.
///
/// C'est ce test qui interdit de réparer le symptôme du trou : allonger
/// le noir de `gap.rs`, ou l'absorber dans un voisin, laisserait cette
/// suite-là à 2 trames.
#[test]
fn a_run_of_one_frame_clips_renders_every_frame() -> TestResult {
    let Some(binaries) = common::ffmpeg("six clips d'une trame")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-row-clips")?;
    let (index, media) = imported(&binaries, &dir, "25")?;
    let timeline = one_frame_pieces(&index, media, FrameRate::FPS_25, false)?;
    let measured = rendered(&binaries, &timeline, &index, (&dir, "clips"))?;
    assert_eq!(measured.frames, in_a_row()?, "2 rendues avant SV-283");
    assert_eq!(
        measured.video,
        Timecode::new(6, 25)?,
        "0,240000 s ; 0,080000 avant SV-283"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// La suite est reposée sur la grille de **la timeline**, et non sur une
/// trame supposée.
///
/// Une trame écrite en dur `1/25` rend six trames elle aussi, mais
/// **0,233567 s** pour 0,200200 ; `num/den` au lieu de `den/num` en rend
/// six sur 149,883067 s. Les deux mutations rejouées par la commande de
/// rendu du dépôt, et non par un montage `lavfi` nu : le compte reste
/// juste des deux côtés, seule la durée les sépare. `frames/neutral.rs`
/// mesure la même expression sur cent vingt trames de pièces ordinaires,
/// où l'erreur de durée passe de 33 à 800 ms.
#[test]
fn the_run_is_put_back_on_the_timelines_own_grid() -> TestResult {
    let Some(binaries) = common::ffmpeg("grille de la timeline")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-row-ntsc")?;
    let (index, media) = imported(&binaries, &dir, "25")?;
    let timeline = one_frame_pieces(&index, media, FrameRate::FPS_29_97, true)?;
    let measured = rendered(&binaries, &timeline, &index, (&dir, "ntsc"))?;
    assert_eq!(measured.frames, in_a_row()?, "2 rendues avant SV-283");
    assert_eq!(
        measured.video,
        // 6 × 1001/30000 s, écrit plutôt que dérivé de la cadence.
        Timecode::new(1_001, 5_000)?,
        "0,200200 s"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
