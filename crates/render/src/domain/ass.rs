//! L'écriture d'un script ASS depuis un SRT : ce que le filtre
//! `subtitles` de ffmpeg lit pour incruster des sous-titres.
//!
//! Le filtre accepte le SRT tel quel, mais rien n'y porte de style : il
//! applique alors celui que libass a par défaut, une police de 16 à une
//! hauteur de 288, mise à l'échelle de l'image. Le passage par l'ASS est
//! ce qui donne une police, une taille et une marge choisies
//! ([`AssStyle`]).
//!
//! Le script est de l'UTF-8 sans BOM, ce que libass lit sans rien
//! deviner : le cyrillique y arrive tel qu'il est écrit. `PlayResX` et
//! `PlayResY` valent la résolution du rendu, pour que la taille et la
//! marge soient des pixels de l'image plutôt que d'une hauteur de
//! référence.
//!
//! Du code pur : le fichier qu'il faut au filtre, c'est l'adaptateur
//! (SV-079) qui l'écrit, et le compilateur (`compile/subtitles.rs`) ne
//! connaît que son chemin.

use super::error::Error;
use super::face::FaceMetrics;
use super::srt;
use super::subtitles::AssStyle;

use self::height::Heights;
use self::look::{Font, Look};
use self::plan::CaptionPlan;

mod clock;
mod height;
mod karaoke;
mod look;
mod plain;
pub(super) mod plan;
mod write;

/// Les champs d'une ligne `Style:`, dans l'ordre où libass les lit.
const STYLE_FIELDS: &str = "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, \
     OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, \
     Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding";

/// Les champs d'une ligne `Dialogue:`, dans l'ordre où libass les lit.
const EVENT_FIELDS: &str =
    "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text";

/// Le script ASS qui rend `srt` sous `style`, dans une image de
/// `resolution`, la police mesurée par libass seul : le corps écrit tel
/// quel, et la largeur des mots du karaoké estimée.
///
/// Un fichier sans aucun bloc donne un script sans `Dialogue:` : libass
/// le lit et n'affiche rien, plutôt que de faire échouer le rendu.
///
/// # Errors
///
/// [`Error::SubtitleFontName`] si le nom de police porte une virgule ou
/// un saut de ligne ; [`Error::Srt`] à la première ligne du fichier qui
/// ne se lit pas ; [`Error::TimeOverflow`] si un horodatage ne s'écrit
/// pas en centièmes de seconde.
pub fn srt_to_ass(srt: &str, style: &AssStyle, resolution: (u32, u32)) -> Result<String, Error> {
    srt_to_ass_measured(srt, style, resolution, &FaceMetrics::default())
}

/// [`srt_to_ass`], la police mesurée par `face` (SV-478) : le corps
/// devient la hauteur du cadratin en pixels du cadre, comme pour un
/// calque texte, les mots du karaoké se placent à leur largeur, et une
/// réplique trop large se coupe ici (SV-479).
///
/// # Errors
///
/// Ceux de [`srt_to_ass`].
pub fn srt_to_ass_measured(
    srt: &str,
    style: &AssStyle,
    resolution: (u32, u32),
    face: &FaceMetrics,
) -> Result<String, Error> {
    let (plan, look) = planned(srt, style, resolution, face)?;
    let mut script = header(style, resolution, face, &look);
    let shade = look.shade.as_ref();
    for beat in &plan.beats {
        let lines = if beat.spot.is_some() {
            write::lines(beat, shade)
        } else {
            write::plain(beat, shade, (style.margin, resolution.1))
        };
        script.push_str(&lines);
    }
    Ok(script)
}

/// Le plan que [`srt_to_ass_measured`] écrit (SV-479) : ce que la fenêtre
/// dessine pendant la lecture, du même calcul.
///
/// # Errors
///
/// Ceux de [`srt_to_ass`].
pub fn caption_plan(
    srt: &str,
    style: &AssStyle,
    resolution: (u32, u32),
    face: &FaceMetrics,
) -> Result<CaptionPlan, Error> {
    Ok(planned(srt, style, resolution, face)?.0)
}

/// Le plan de `srt` sous `style`, et l'apparence dont le script écrit le
/// style.
fn planned(
    srt: &str,
    style: &AssStyle,
    frame: (u32, u32),
    face: &FaceMetrics,
) -> Result<(CaptionPlan, Look), Error> {
    // La ligne `Style:` se relit champ par champ, séparés par des
    // virgules : un nom qui en porte décalerait tous les suivants.
    if style.font.contains([',', '\n', '\r']) {
        return Err(Error::SubtitleFontName);
    }
    let font = Font {
        family: &style.font,
        face,
    };
    let size = style.size.get();
    let look = look::look(style.preset, size, font);
    let cues = srt::cues(srt)?;
    let mut beats = beats(&cues, style, frame, face)?;
    for beat in &mut beats {
        beat.drawable = covered(beat, face);
    }
    let plan = CaptionPlan {
        frame,
        font: style.font.clone(),
        size,
        ass_size: face.ass_size(size),
        dress: look.dress,
        shade: look.soft,
        beats,
    };
    Ok((plan, look))
}

/// Les temps de `cues` sous `style` dans un cadre de `frame` pixels : mot
/// à mot si le style le demande, réplique par réplique sinon.
fn beats(
    cues: &[srt::Cue],
    style: &AssStyle,
    frame: (u32, u32),
    face: &FaceMetrics,
) -> Result<Vec<plan::Beat>, Error> {
    let (size, margin) = (style.size.get(), style.margin);
    let heights = Heights::new(cues, &style.positions, margin, frame.1);
    if let Some(karaoke) = style.karaoke {
        let room = karaoke::Room {
            frame,
            size,
            margin,
            face,
            heights: &heights,
        };
        return karaoke::beats(cues, karaoke, &room);
    }
    let page = plain::Page {
        frame,
        size,
        margin,
        face,
        heights: &heights,
    };
    plain::beats(cues, &page)
}

/// Vrai si `face`, mesurée, a un glyphe pour chaque caractère de `beat`.
fn covered(beat: &plan::Beat, face: &FaceMetrics) -> bool {
    let spot = beat.spot.iter().map(|spot| spot.text.as_str());
    let mut texts = beat.lines.iter().map(|line| line.text.as_str()).chain(spot);
    face.units_per_em > 0
        && texts.all(|text| {
            text.chars()
                .all(|glyph| glyph.is_whitespace() || face.advances.contains_key(&glyph))
        })
}

/// L'en-tête du script : la résolution de référence, puis le style.
///
/// `ScaledBorderAndShadow: yes` pour que le contour suive la mise à
/// l'échelle si l'image rendue n'est pas celle de `PlayRes`. Sans modèle,
/// le contour noir de 2 px : sans lui, du texte blanc disparaît sur un
/// fond clair ; un modèle (SV-423) écrit le sien (`ass/look.rs`). La
/// marge vaut pour les trois bords où le texte peut buter — libass la lit
/// en bas (`MarginV`, le texte étant aligné en bas au centre,
/// `Alignment: 2`) et sur les côtés, où elle borne le retour à la ligne.
fn header(style: &AssStyle, resolution: (u32, u32), face: &FaceMetrics, look: &Look) -> String {
    let (width, height) = resolution;
    let (font, margin) = (&style.font, style.margin);
    let size = face.ass_size(style.size.get());
    let fields = &look.fields;
    let shade = look.shade.as_ref().map_or_else(String::new, |shade| {
        let fields = &shade.fields;
        format!("Style: Shade,{font},{size},{fields},{margin},{margin},{margin},1\n")
    });
    format!(
        "[Script Info]\n\
         ScriptType: v4.00+\n\
         PlayResX: {width}\n\
         PlayResY: {height}\n\
         WrapStyle: 0\n\
         ScaledBorderAndShadow: yes\n\
         \n\
         [V4+ Styles]\n\
         {STYLE_FIELDS}\n\
         Style: Default,{font},{size},{fields},{margin},{margin},{margin},1\n\
         {shade}\
         \n\
         [Events]\n\
         {EVENT_FIELDS}\n"
    )
}

/// Le texte d'un bloc dans la convention d'une ligne `Dialogue:`.
fn dialogue_text(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            // libass lit `{…}` comme un bloc de commandes et n'affiche
            // rien de ce qu'il contient : mesuré sur ffmpeg 9, `a{b}c`
            // s'affiche « ac ». Protégées, les accolades s'affichent.
            '{' | '}' => {
                written.push('\\');
                written.push(character);
            }
            '\n' => written.push_str("\\N"),
            _ => written.push(character),
        }
    }
    written
}

#[cfg(test)]
mod tests;
