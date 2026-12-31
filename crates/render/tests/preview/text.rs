//! LE CRITÈRE D'ACCEPTATION : une trame prise à l'instant d'un calque
//! texte contient le texte.
//!
//! **Il se mesure sans lire aucune constante que le code lit aussi.**
//! L'encre est l'ensemble des pixels où la trame **avec** le calque
//! diffère de la trame dont la piste texte est **muette** — deux produits
//! du code sous test, sur le même média noir, au même instant. Rien n'est
//! jugé à l'œil, et rien n'est comparé à une valeur écrite à côté du
//! filtre.
//!
//! **Ce que les assertions tiennent, et ce que chacune fait tomber** :
//!
//! | assertion                          | mutation qui la fait tomber      |
//! |------------------------------------|----------------------------------|
//! | encre(`A`) > 0                     | retirer `drawtext` du graphe     |
//! | encre(`AAAAAAAA`)/encre(`A`) ≈ 8   | dessiner un rectangle fixe       |
//! | même hauteur, centres à un pixel   | poser le calque ailleurs         |
//! | image(`A`) ≠ image(`B`)            | ignorer le contenu du calque     |
//!
//! La dernière sépare deux **images**, non deux comptes de pixels : un
//! compte d'antialiasing dépend de la police du poste, et rien ne fixe
//! laquelle des six familles admises sera prise — deux glyphes distincts
//! peuvent y peser pareil sans qu'il y ait de défaut.
//!
//! **Et la mutation qui compte vraiment** : laisser le calque à ses
//! instants absolus au lieu de les rebaser sur l'origine de la fenêtre
//! (`compile/text/stack.rs`) rend l'encre **nulle**. Une fenêtre d'un
//! segment est l'épreuve la plus dure de ce rebasage, et rien d'autre
//! dans le dépôt ne la joue.
//!
//! **Ce qu'il ne prouve pas, et il faut l'écrire** : que les glyphes
//! épellent le mot. Il faudrait une OCR que le dépôt n'a pas ; ce qui est
//! tenu, c'est qu'il y a de l'encre, qu'elle croît avec le nombre de
//! caractères, qu'elle est à sa place et qu'elle dépend du glyphe.

use std::num::NonZeroU32;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfprobeProber, Frame, MediaIndex};
use svarog_timeline::{
    Align, Anchor, Clip, FrameRate, IdGen, LayerId, Ratio, Rgba, TextLayer, TextStyle, TimeRange,
    Timecode, Timeline, TimelineSettings, TrackKind,
};

use super::common::run;
use super::{FrameScale, Lab, RESOLUTION, StdError, TestResult, at, request};

/// Corps du calque, en pixels : assez grand pour que huit caractères
/// portent une encre franche, assez petit pour tenir dans la largeur.
const SIZE_PX: u16 = 48;

/// L'étendue de l'encre — `(x, y, largeur, hauteur)` — et son centre.
struct Extent {
    width: u32,
    height: u32,
    centre: (u32, u32),
}

/// Un index de pixel en coordonnée ; une image plus large que `u32` ne
/// se décode pas de toute façon.
fn narrow(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

/// Les pixels où `drawn` diffère de `blank`, et ce qu'ils occupent.
///
/// `None` s'il n'y en a aucun : c'est le cas du témoin muet, et c'est
/// aussi ce qu'un calque disparu du graphe donnerait.
fn ink(blank: &Frame, drawn: &Frame) -> Option<(usize, Extent)> {
    let stride = usize::try_from(drawn.width).unwrap_or(usize::MAX) * 4;
    let (mut count, mut bounds) = (0_usize, None::<(u32, u32, u32, u32)>);
    for (y, rows) in blank
        .data
        .chunks_exact(stride)
        .zip(drawn.data.chunks_exact(stride))
        .enumerate()
    {
        let (blank_row, drawn_row) = (rows.0.as_chunks::<4>().0, rows.1.as_chunks::<4>().0);
        for (x, pixels) in blank_row.iter().zip(drawn_row).enumerate() {
            if pixels.0 == pixels.1 {
                continue;
            }
            count += 1;
            let (x, y) = (narrow(x), narrow(y));
            bounds = Some(match bounds {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    let (x0, y0, x1, y1) = bounds?;
    let extent = Extent {
        width: x1 - x0 + 1,
        height: y1 - y0 + 1,
        centre: (u32::midpoint(x0, x1), u32::midpoint(y0, y1)),
    };
    Some((count, extent))
}

/// Écrit en `path` quatre secondes de noir à 25 i/s : tout pixel non noir
/// de la sortie vient du calque et de rien d'autre.
fn black(lab: &Lab, path: &Path) -> TestResult {
    let (width, height) = RESOLUTION;
    let mut command = Command::new(lab.binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!("color=c=black:size={width}x{height}:rate=25"));
    command.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"]);
    command.args(["-t", "4", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
    command.arg(path);
    run(command, "média noir")
}

/// Le média noir sondé dans un index.
pub(super) fn blackness(
    lab: &Lab,
) -> Result<(MediaIndex, svarog_timeline::MediaId), Box<dyn StdError>> {
    let file = lab.dir.join("black.mp4");
    if !file.exists() {
        black(lab, &file)?;
    }
    let prober = FfprobeProber::new(
        lab.binaries.ffprobe().to_path_buf(),
        Duration::from_secs(30),
    );
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let media = index.import(&prober, &mut ids, &file)?;
    Ok((index, media))
}

/// Le style du calque : blanc plein, sans contour ni fond, dans `family`.
pub(super) fn style(family: &str) -> TextStyle {
    TextStyle {
        font_family: family.to_owned(),
        size_px: SIZE_PX,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: svarog_timeline::Finish::default(),
    }
}

/// Une timeline de deux secondes de noir **coupée en une seconde**, avec
/// un calque centré portant `content` sur la **seconde** moitié ; la
/// piste texte est muette quand `content` est vide.
///
/// La coupe et le calque tardif ne sont pas décoratifs : c'est par eux
/// que la fenêtre d'aperçu ne commence plus à zéro, et donc que le
/// rebasage des instants du calque (`compile/text/stack.rs`) est mis à
/// l'épreuve. Sur une timeline d'un seul segment, un calque laissé à ses
/// instants absolus se dessinerait quand même.
pub(super) fn titled(
    index: &MediaIndex,
    media: svarog_timeline::MediaId,
    content: &str,
    family: &str,
) -> Result<Timeline, Box<dyn StdError>> {
    let settings = TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or("base nulle")?,
        FrameRate::FPS_25,
        RESOLUTION,
    )?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let reference = index.media_ref(media).ok_or("média absent de l'index")?;
    let second = Timecode::new(1, 1)?;
    for rank in [0, 1] {
        let start = Timecode::new(rank, 1)?;
        let source = TimeRange::new(start, second)?;
        let clip = Clip::new(timeline.fresh()?, &reference, source, start)?;
        timeline.add_clip(track, clip)?;
    }
    let titles = timeline.add_track(TrackKind::Text, "Titres")?;
    let id: LayerId = timeline.fresh()?;
    let visible = TimeRange::new(second, second)?;
    let written = if content.is_empty() { "A" } else { content };
    let mut layer = TextLayer::new(id, visible, written, style(family))?;
    layer.anchor = Anchor::Center;
    layer.set_position(Ratio::HALF, Ratio::HALF)?;
    timeline.add_layer(titles, layer)?;
    // Une piste muette ne sort aucun calque (`compile/text/stack.rs`) :
    // c'est le témoin, et il passe par le même code que l'autre.
    timeline.track_mut(titles).ok_or("piste absente")?.muted = content.is_empty();
    timeline.check_invariants()?;
    Ok(timeline)
}

#[test]
fn a_frame_at_a_text_layer_carries_its_glyphs() -> TestResult {
    let Some(lab) = Lab::open("trame-texte")? else {
        return Ok(());
    };
    let Some(family) = super::common::multitrack::installed_family()? else {
        eprintln!("trame-texte : aucune police connue sur ce poste, non joué");
        return Ok(());
    };
    let (index, media) = blackness(&lab)?;
    // La trame 30 est à 1,2 s : dans le **second** segment, et au milieu
    // du calque. La fenêtre s'ouvre donc à 1 s, et le calque doit y être
    // ramené à l'origine pour se dessiner.
    let instant = at(30)?;
    let blank = {
        let timeline = titled(&index, media, "", &family)?;
        lab.frame(request((&timeline, &index), instant, FrameScale::Full))?
    };
    let mut drawn = Vec::new();
    for content in ["A", "B", "AAAAAAAA"] {
        let timeline = titled(&index, media, content, &family)?;
        drawn.push((
            content,
            lab.frame(request((&timeline, &index), instant, FrameScale::Full))?,
        ));
    }
    // Le contenu du calque est **lu** : deux glyphes distincts ne donnent
    // pas la même image. Ce sont les images entières qu'on sépare, et non
    // deux comptes de pixels antialiasés — un compte dépend de la police
    // du poste, et deux glyphes peuvent peser pareil dans l'une des six
    // familles admises, quand deux dessins ne coïncident que si la police
    // dessine `A` et `B` pareil.
    let [(_, a), (_, b), ..] = &drawn[..] else {
        return Err("trois rendus attendus".into());
    };
    assert!(a.data != b.data, "« A » et « B » donnent la même image");
    let measured: Vec<(&str, Option<(usize, Extent)>)> = drawn
        .iter()
        .map(|(content, frame)| (*content, ink(&blank, frame)))
        .collect();
    check(&measured, RESOLUTION)
}

/// Les trois assertions de mesure du critère, sur les trois encres.
fn check(measured: &[(&str, Option<(usize, Extent)>)], resolution: (u32, u32)) -> TestResult {
    let mut found = Vec::new();
    for (content, ink) in measured {
        let (count, extent) = ink
            .as_ref()
            .ok_or_else(|| format!("« {content} » : aucun pixel ne diffère du témoin muet"))?;
        eprintln!(
            "« {content} » : {count} pixels, boîte {}×{}, centre {:?}",
            extent.width, extent.height, extent.centre
        );
        found.push((*content, *count, extent));
    }
    let [(_, one, box_one), _, (_, eight, box_eight)] = found[..] else {
        return Err("trois mesures attendues".into());
    };
    assert!(one > 0, "un caractère n'a laissé aucune encre");
    let ratio = eight * 100 / one;
    assert!(
        (700..=900).contains(&ratio),
        "huit caractères pèsent {ratio} centièmes d'un seul, attendu 700 à 900"
    );
    assert_eq!(
        box_one.height, box_eight.height,
        "un caractère et huit ne tiennent pas sur la même hauteur"
    );
    let centre = (resolution.0 / 2, resolution.1 / 2);
    for extent in [box_one, box_eight] {
        let off = extent.centre.0.abs_diff(centre.0) + extent.centre.1.abs_diff(centre.1);
        assert!(
            off <= 4,
            "encre centrée en {:?}, image en {centre:?}",
            extent.centre
        );
    }
    Ok(())
}
