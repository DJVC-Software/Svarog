//! L'écart entre les sous-titres que la fenêtre dessine et ceux que libass
//! incruste (SV-479), mesuré sur une toile noire de 1920 × 1080 : le
//! rectangle de chaque encre à 2 pixels près, les mêmes lignes, la même
//! hauteur de capitale à 3 % près, et le même mot dit à chaque image.
//!
//! Le script est celui de l'export (`srt_to_ass_measured`), joué par le
//! filtre `subtitles` de ffmpeg ; la fenêtre dessine le plan du même
//! calcul.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use svarog_render::{FilterNode, FontIndex, Label, srt_to_ass_measured};
use svarog_timeline::{Entrance, GroupSize, Karaoke, Rgba, TextPreset, Timecode, WordScale};

use super::super::{Captioned, Overlay};
use super::canvas::{Bounds, Built, FRAME, Picture, dump, family, fonts, laid};
use crate::domain::{Height, Highlight, SubtitleMode, SubtitleStyle, SubtitleTrack, Subtitles};

type TestResult = Built<()>;

/// Les trames de `srt` sous `style` aux images `frames` (25 par seconde) :
/// la fenêtre, puis libass ; `None` sans ffmpeg ou sans la police.
fn both(
    srt: &str,
    style: &SubtitleStyle,
    frames: &[u32],
) -> Built<Option<Vec<(Picture, Picture)>>> {
    let Some(fonts) = fonts()? else {
        return Ok(None);
    };
    let Some(theirs) = burnt(srt, style, &fonts, frames)? else {
        return Ok(None);
    };
    let track = SubtitleTrack {
        mode: SubtitleMode::BurnIn,
        style: Some(style.clone()),
    };
    let subtitles = Subtitles::read("fr".to_owned(), track, srt.to_owned())?;
    let mut overlay = Overlay::new(fonts);
    let mut pairs = Vec::new();
    for (frame, theirs) in frames.iter().zip(theirs) {
        let captioned = Captioned {
            subtitles: &subtitles,
            at: Timecode::new(i64::from(*frame), 25)?,
            served: &[],
        };
        let mut rgb = vec![0_u8; FRAME.0 as usize * FRAME.1 as usize * 3];
        for drawn in overlay.captions(&captioned, FRAME) {
            laid(&mut rgb, &drawn.sprite, FRAME.0 as usize, FRAME.1 as usize);
        }
        pairs.push((Picture(rgb), theirs));
    }
    Ok(Some(pairs))
}

/// ffmpeg sur quatre secondes de noir à 25 images par seconde, sous
/// `filter`, les trames brutes écrites dans `raw`.
fn played(filter: &str, raw: &Path) -> std::io::Result<std::process::ExitStatus> {
    let lavfi = format!("color=c=black:s={}x{}:r=25:d=4", FRAME.0, FRAME.1);
    Command::new("ffmpeg")
        .args(["-hide_banner", "-nostdin", "-v", "error", "-y"])
        .args(["-f", "lavfi", "-i"])
        .arg(&lavfi)
        .args(["-vf", filter, "-fps_mode", "passthrough"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24"])
        .arg(raw)
        .stdin(Stdio::null())
        .status()
}

/// Le filtre `subtitles` de l'export sur `script`, ses polices dans
/// `fonts` : écrit par le graphe, qui échappe le chemin à ses deux niveaux.
/// Écrit à la main, `C:\\…\\12.ass` perdait sous Windows le `:` du lecteur
/// et ses `\\`, et ffmpeg refusait le graphe (SV-520, `0xffffffea`).
fn subtitles(script: &Path, fonts: &Path) -> Built<String> {
    let utf8 = |path: &Path| path.to_str().map(str::to_owned).ok_or("chemin hors UTF-8");
    let node = FilterNode::new(
        "subtitles",
        [("filename", utf8(script)?), ("fontsdir", utf8(fonts)?)],
        Vec::<Label>::new(),
        Vec::<Label>::new(),
    );
    Ok(node.to_string())
}

/// Les trames `frames` de `srt` incrustés par libass sur du noir.
fn burnt(
    srt: &str,
    style: &SubtitleStyle,
    fonts: &FontIndex,
    frames: &[u32],
) -> Built<Option<Vec<Picture>>> {
    let ass = super::super::caption::ass_style(style).ok_or("style illisible")?;
    let face = fonts.caption_face(&ass.font, srt);
    let script = srt_to_ass_measured(srt, &ass, FRAME, &face)?;
    let dir = std::env::temp_dir().join(format!("svarog-captions-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let (file, raw) = (
        dir.join(format!("{}.ass", frames[0])),
        dir.join("trames.rgb"),
    );
    fs::write(&file, script)?;
    let staged = fonts.stage(&ass.font, &file)?;
    let picked: Vec<String> = frames
        .iter()
        .map(|frame| format!("eq(n\\,{frame})"))
        .collect();
    let filter = format!(
        "{},select='{}'",
        subtitles(&file, &staged)?,
        picked.join("+")
    );
    let status = played(&filter, &raw);
    let status = match status {
        Ok(status) => status,
        Err(_) if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_none() => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !status.success() {
        return Err(format!("ffmpeg : {status}").into());
    }
    let bytes = fs::read(&raw)?;
    let _ = fs::remove_dir_all(&dir);
    let size = FRAME.0 as usize * FRAME.1 as usize * 3;
    Ok(Some(
        bytes.chunks(size).map(|it| Picture(it.to_vec())).collect(),
    ))
}

/// L'écart le plus grand entre deux rectangles, bord par bord.
fn gap(ours: Bounds, theirs: Bounds) -> usize {
    [
        ours.0.abs_diff(theirs.0),
        ours.1.abs_diff(theirs.1),
        ours.2.abs_diff(theirs.2),
        ours.3.abs_diff(theirs.3),
    ]
    .into_iter()
    .max()
    .unwrap_or(0)
}

/// Compare l'encre que `keep` retient : rectangle à 2 pixels, mêmes
/// bandes de lignes, hauteur de la première à 3 %.
fn same(
    (ours, theirs): (&Picture, &Picture),
    keep: impl Fn([u8; 3]) -> bool + Copy,
    what: &str,
) -> TestResult {
    let (Some(mine), Some(them)) = (ours.bounds(keep), theirs.bounds(keep)) else {
        return Err(format!("{what} : encre absente d'un côté").into());
    };
    let off = gap(mine, them);
    assert!(
        off <= 2,
        "{what} : fenêtre {mine:?}, libass {them:?}, écart {off}"
    );
    let (lines, their_lines) = (ours.bands(keep), theirs.bands(keep));
    assert_eq!(
        lines.len(),
        their_lines.len(),
        "{what} : {lines:?} / {their_lines:?}"
    );
    #[expect(clippy::cast_precision_loss, reason = "une hauteur de quelques pixels")]
    let height = |band: (usize, usize)| (band.1 - band.0 + 1) as f64;
    let (a, b) = (height(lines[0]), height(their_lines[0]));
    assert!((a - b).abs() <= b * 0.03, "{what} : capitales {a} / {b}");
    Ok(())
}

fn white(rgb: [u8; 3]) -> bool {
    rgb.iter().all(|channel| *channel > 200)
}

fn yellow(rgb: [u8; 3]) -> bool {
    rgb[0] > 200 && rgb[1] > 160 && rgb[2] < 90
}

/// Le style des sous-titres sans modèle, au corps de `size`.
fn plain(size: u32) -> SubtitleStyle {
    SubtitleStyle {
        positions: Vec::new(),
        font: family().to_owned(),
        size,
        margin: 60,
        preset: None,
        karaoke: None,
    }
}

#[test]
fn a_plain_cue_lands_where_libass_draws_it() -> TestResult {
    let srt = "1\n00:00:00,000 --> 00:00:02,000\nHEH, une réplique simple\n";
    let Some(pairs) = both(srt, &plain(64), &[12])? else {
        return Ok(());
    };
    let (ours, theirs) = &pairs[0];
    dump(ours, "simple-fenetre")?;
    dump(theirs, "simple-libass")?;
    same((ours, theirs), white, "texte")
}

#[test]
fn a_lifted_cue_lands_where_libass_draws_it() -> TestResult {
    let srt = "1\n00:00:00,000 --> 00:00:02,000\nHEH, une réplique levée\n";
    let mut style = plain(64);
    style.positions = vec![Height {
        from: "0".to_owned(),
        to: "2".to_owned(),
        y: 40,
    }];
    let Some(pairs) = both(srt, &style, &[12])? else {
        return Ok(());
    };
    let (ours, theirs) = &pairs[0];
    dump(ours, "levee-fenetre")?;
    dump(theirs, "levee-libass")?;
    let bottom = theirs.bounds(white).ok_or("encre absente")?.3;
    // Le bas de la ligne à 40 % des 1 080 pixels, ses jambages en dessous.
    assert!((420..=450).contains(&bottom), "bas de l'encre à {bottom}");
    same((ours, theirs), white, "texte")
}

#[test]
fn a_cue_too_wide_breaks_where_libass_breaks_it() -> TestResult {
    let srt = "1\n00:00:00,000 --> 00:00:02,000\n\
               Ayez confiance, la lave ne déteste que ceux qui doutent de leur pas\n";
    let Some(pairs) = both(srt, &plain(80), &[12])? else {
        return Ok(());
    };
    let (ours, theirs) = &pairs[0];
    dump(ours, "deux-lignes-fenetre")?;
    dump(theirs, "deux-lignes-libass")?;
    assert_eq!(
        theirs.bands(white).len(),
        2,
        "la réplique tient sur deux lignes"
    );
    same((ours, theirs), white, "texte")
}

/// Trois mots dits l'un après l'autre, chacun sa réplique, comme une
/// transcription au mot : « HATES » commence à 0,40 s, « CONFIDENCE » à
/// 0,86 s, entre deux images.
const SAID: &str = "1\n00:00:00,000 --> 00:00:00,400\nLava\n\n\
                    2\n00:00:00,400 --> 00:00:00,860\nhates\n\n\
                    3\n00:00:00,860 --> 00:00:01,600\nconfidence.\n";

/// Le karaoké d'une vidéo verticale : `TikTok`, trois mots, jaune, grossi,
/// en capitales, entré d'un coup.
fn karaoke() -> Built<SubtitleStyle> {
    let accent = Rgba {
        r: 255,
        g: 212,
        b: 0,
        a: 255,
    };
    let karaoke = Karaoke {
        words_per_group: GroupSize::new(3)?,
        accent,
        scale_percent: WordScale::new(125)?,
        entrance: Entrance::Cut,
        uppercase: true,
        word_pop: false,
        max_width_percent: None,
    };
    Ok(SubtitleStyle {
        positions: Vec::new(),
        preset: Some(super::super::super::domain::preset_name(TextPreset::Tiktok).to_owned()),
        karaoke: Some(Highlight {
            words_per_group: karaoke.words_per_group.value(),
            accent: karaoke.accent.to_string(),
            scale_percent: karaoke.scale_percent.value(),
            entrance: "none".to_owned(),
            uppercase: true,
            word_pop: false,
            max_width_percent: None,
        }),
        ..plain(72)
    })
}

#[test]
fn a_karaoke_line_and_its_spoken_word_land_where_libass_draws_them() -> TestResult {
    let Some(pairs) = both(SAID, &karaoke()?, &[15])? else {
        return Ok(());
    };
    let (ours, theirs) = &pairs[0];
    dump(ours, "karaoke-fenetre")?;
    dump(theirs, "karaoke-libass")?;
    same((ours, theirs), white, "mots")?;
    same((ours, theirs), yellow, "mot dit")
}

#[test]
fn the_spoken_word_changes_on_the_same_frame_as_libass() -> TestResult {
    let frames: Vec<u32> = (7..=24).collect();
    let Some(pairs) = both(SAID, &karaoke()?, &frames)? else {
        return Ok(());
    };
    let spoken = |picture: &Picture| picture.bounds(yellow).map(|it| usize::midpoint(it.0, it.2));
    let mut changes = Vec::new();
    for ((ours, theirs), frame) in pairs.iter().zip(&frames) {
        let (mine, them) = (spoken(ours), spoken(theirs));
        let (Some(mine), Some(them)) = (mine, them) else {
            return Err(format!("image {frame} : mot dit absent d'un côté").into());
        };
        assert!(
            mine.abs_diff(them) <= 2,
            "image {frame} : mot dit à {mine} dans la fenêtre, à {them} chez libass"
        );
        changes.push(them);
    }
    changes.dedup_by(|a, b| a.abs_diff(*b) <= 2);
    assert_eq!(
        changes.len(),
        3,
        "trois mots dits sur ces images : {changes:?}"
    );
    Ok(())
}
