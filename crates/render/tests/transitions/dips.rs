//! `DipToBlack` rendu pour de vrai : où le noir tombe, et pourquoi ce
//! n'est pas sur la coupe.
//!
//! **L'emprise est centrée ; le point remarquable, non.** Le domaine
//! garantit que le mélange occupe `[C − D/2, C + D/2)`, et c'est vrai des
//! trois formes. Mais un `fadeblack` n'est pas un fondu enchaîné
//! ralenti : il descend au noir, y passe, puis remonte — et le fond de sa
//! courbe tombe au **premier cinquième** de l'emprise, non au milieu.
//! Sur la coupe, l'image est déjà en train de remonter.
//!
//! Le ticket demande `xfade=fadeblack`, et c'est ce qui est écrit : cet
//! écart n'est pas un défaut à corriger, c'est une propriété de ffmpeg
//! que ce fichier **garde**, pour qu'elle cesse d'être une ligne de
//! backlog. Le corriger — deux `fade` composés à la main — demanderait
//! `2·D` de matériau et changerait la durée rendue ; c'est un autre
//! ticket.

use svarog_timeline::{FrameRate, Transition, TransitionKind};

use super::common;
use super::common::faded::{COLOURS, graph_of, media, timeline};
use super::{CENTRE, GREEN, RED, TOLERANCE, TestResult, at, centre, close};

/// L'emprise du fondu de `2/5` s sur la coupe de 2 s : `[1,8 ; 2,2)`,
/// soit les trames 45 à 54 à 25 i/s. La coupe est la trame 50.
const FOOTPRINT: std::ops::RangeInclusive<usize> = 45..=54;

/// La trame de la coupe.
const CUT: usize = 50;

/// Le noir plein, et l'écart admis sur chaque canal : mesuré `(0, 0, 0)`,
/// mais l'aller-retour par le 4:2:0 laisse dériver de quelques niveaux.
const BLACK: [u8; 3] = [0, 0, 0];

#[test]
fn a_dip_to_black_bottoms_out_before_the_cut_not_on_it() -> TestResult {
    let Some(binaries) = common::ffmpeg("fondu au noir")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-dip")?;
    let (index, first, second) = media(&binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    let dip = Transition {
        kind: TransitionKind::DipToBlack,
        duration: at(2, 5)?,
    };
    let timeline = timeline(&index, (first, second), dip)?;
    let graph = graph_of(&timeline, &index, None)?;
    let file = common::render_lossless(&binaries, &graph, &dir, "dip")?;

    // L'emprise, elle, est bien celle du domaine : purs de part et
    // d'autre. C'est ce que `footprint` promet, et c'est tenu.
    assert!(
        close(centre(&binaries, &file, 44)?, RED, TOLERANCE),
        "avant"
    );
    assert!(
        close(centre(&binaries, &file, 55)?, GREEN, TOLERANCE),
        "après"
    );
    // Le fond de la courbe : il tombe au premier cinquième de l'emprise,
    // et **pas** sur la coupe. Mesuré sur ffmpeg 9.0.1 : noir plein en
    // trame 47, soit `p = 0,2`.
    let bottom = darkest(&binaries, &file)?;
    assert_eq!(bottom, 47, "le creux n'est pas là où il a été mesuré");
    assert!(
        close(centre(&binaries, &file, bottom)?, BLACK, TOLERANCE),
        "le creux n'est pas noir plein"
    );
    // Et sur la coupe, l'image remonte déjà : ni noire, ni le mélange
    // qu'un `CrossFade` y montrerait. Mesuré `(0, 75, 0)`.
    let on_the_cut = centre(&binaries, &file, CUT)?;
    assert!(
        !close(on_the_cut, BLACK, TOLERANCE),
        "sur la coupe : {on_the_cut:?} — le noir y tomberait si la courbe était centrée"
    );
    assert_eq!(on_the_cut[0], 0, "le sortant a disparu : {on_the_cut:?}");
    assert!(
        (40..=110).contains(&on_the_cut[1]),
        "sur la coupe : {on_the_cut:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// La trame la plus sombre de l'emprise, par la somme de ses trois
/// canaux : le creux de la courbe, cherché et non supposé.
fn darkest(
    binaries: &svarog_media::FfmpegBinaries,
    file: &std::path::Path,
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut bottom = (*FOOTPRINT.start(), u32::MAX);
    for frame in FOOTPRINT {
        let pixel = common::probe::pixel(binaries, file, frame, CENTRE)?;
        let level: u32 = pixel.iter().map(|&channel| u32::from(channel)).sum();
        if level < bottom.1 {
            bottom = (frame, level);
        }
    }
    Ok(bottom.0)
}
