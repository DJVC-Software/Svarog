use std::error::Error as StdError;
use std::num::NonZeroU32;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Deux blocs cyrilliques, le second sur deux lignes.
const TWO_CUES: &str = "1\n00:00:01,000 --> 00:00:02,500\nЗдраво, свете\n\n\
                        2\n00:01:00,250 --> 01:00:00,000\nПрви ред\nДруги ред\n";

/// Style de référence : 48 px de haut, 40 px des bords.
fn style() -> Result<AssStyle, Box<dyn StdError>> {
    Ok(AssStyle {
        positions: Vec::new(),
        font: "DejaVu Sans".to_owned(),
        size: NonZeroU32::new(48).ok_or("taille nulle")?,
        margin: 40,
        preset: None,
        karaoke: None,
    })
}

/// Les lignes `Dialogue:` du script, sans l'en-tête.
fn dialogues(script: &str) -> Vec<&str> {
    script
        .lines()
        .filter(|line| line.starts_with("Dialogue:"))
        .collect()
}

#[test]
fn a_two_cue_srt_gives_the_snapshot() -> TestResult {
    let script = srt_to_ass(TWO_CUES, &style()?, (1920, 1080))?;
    insta::assert_snapshot!("two_cues", script);
    Ok(())
}

/// La ligne `Style:` du script.
fn style_line(script: &str) -> Result<&str, Box<dyn StdError>> {
    let line = script
        .lines()
        .find(|line| line.starts_with("Style:"))
        .ok_or("aucune ligne Style:")?;
    Ok(line)
}

#[test]
fn the_header_carries_the_resolution_the_font_the_size_and_the_margin() -> TestResult {
    let script = srt_to_ass("", &style()?, (640, 360))?;
    assert!(
        script.contains("PlayResX: 640\nPlayResY: 360\n"),
        "{script}"
    );
    let line = style_line(&script)?;
    assert!(
        line.starts_with("Style: Default,DejaVu Sans,48,"),
        "la police et la taille sont celles du style : {line}"
    );
    assert!(
        line.ends_with(",40,40,40,1"),
        "la marge est la même sur les trois bords : {line}"
    );
    Ok(())
}

#[test]
fn an_srt_without_a_cue_gives_a_script_without_a_dialogue_line() -> TestResult {
    assert!(dialogues(&srt_to_ass("", &style()?, (640, 360))?).is_empty());
    Ok(())
}

#[test]
fn a_timestamp_is_written_in_hundredths_of_a_second() -> TestResult {
    let srt = "1\n00:00:00,004 --> 09:59:59,999\nx\n";
    let script = srt_to_ass(srt, &style()?, (640, 360))?;
    assert_eq!(
        dialogues(&script),
        ["Dialogue: 0,0:00:00.00,10:00:00.00,Default,,0,0,0,,x"],
        "4 ms s'arrondit à zéro centième, 999 ms au centième au-dessus"
    );
    Ok(())
}

#[test]
fn several_lines_of_a_block_become_one_dialogue_line() -> TestResult {
    let script = srt_to_ass(TWO_CUES, &style()?, (640, 360))?;
    assert_eq!(
        dialogues(&script)[1],
        "Dialogue: 0,0:01:00.25,1:00:00.00,Default,,0,0,0,,Први ред\\NДруги ред"
    );
    Ok(())
}

#[test]
fn a_comma_stays_in_the_text_and_braces_are_protected() -> TestResult {
    let srt = "1\n00:00:01,000 --> 00:00:02,000\nОво, и {оно}\n";
    let script = srt_to_ass(srt, &style()?, (640, 360))?;
    assert_eq!(
        dialogues(&script),
        [r"Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Ово, и \{оно\}"]
    );
    Ok(())
}

#[test]
fn a_font_name_that_would_split_the_style_line_is_refused() -> TestResult {
    for font in ["Arial, Bold", "Arial\nBold", "Arial\rBold"] {
        let mut style = style()?;
        style.font = font.to_owned();
        let refused = srt_to_ass("", &style, (640, 360));
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("style de sous-titre : virgule ou saut de ligne dans le nom de police".to_owned()),
            "{font:?}"
        );
    }
    Ok(())
}

#[test]
fn an_unreadable_srt_is_refused_with_its_line() -> TestResult {
    let refused = srt_to_ass("1\nmidi\nx\n", &style()?, (640, 360));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("sous-titres : ligne 2 : horodatage HH:MM:SS,mmm --> HH:MM:SS,mmm attendu".to_owned())
    );
    Ok(())
}

/// Une police mesurée dont seules les lettres latines minuscules et
/// l'espace ont un glyphe.
fn latin() -> FaceMetrics {
    let mut advances: std::collections::BTreeMap<char, u16> =
        ('a'..='z').map(|glyph| (glyph, 500)).collect();
    advances.insert(' ', 250);
    FaceMetrics {
        units_per_em: 1000,
        line_units: 1150,
        weight: 400,
        advances,
    }
}

#[test]
fn a_cue_whose_glyphs_the_font_lacks_is_not_drawable() -> TestResult {
    let srt = "1\n00:00:00,000 --> 00:00:01,000\nabc\n\n\
               2\n00:00:01,000 --> 00:00:02,000\nabc ж\n";
    let plan = caption_plan(srt, &style()?, (1920, 1080), &latin())?;
    let drawable: Vec<bool> = plan.beats.iter().map(|beat| beat.drawable).collect();
    assert_eq!(drawable, [true, false]);
    let unmeasured = caption_plan(srt, &style()?, (1920, 1080), &FaceMetrics::default())?;
    assert!(unmeasured.beats.iter().all(|beat| !beat.drawable));
    Ok(())
}

#[test]
fn a_cue_too_wide_is_broken_by_svarog_and_never_wrapped_again() -> TestResult {
    let srt = "1\n00:00:00,000 --> 00:00:01,000\naaaa bbbb cccc dddd eeee\n";
    let mut style = style()?;
    style.size = NonZeroU32::new(100).ok_or("taille nulle")?;
    style.margin = 100;
    let script = srt_to_ass_measured(srt, &style, (1000, 1000), &latin())?;
    assert_eq!(
        dialogues(&script),
        ["Dialogue: 0,0:00:00.00,0:00:01.00,Default,,0,0,0,,{\\q2}aaaa bbbb\\Ncccc dddd eeee"]
    );
    let plan = caption_plan(srt, &style, (1000, 1000), &latin())?;
    let at: Vec<(u32, u32)> = plan.beats[0].lines.iter().map(|line| line.at).collect();
    assert_eq!(
        at,
        [(500, 785), (500, 900)],
        "le plan pose ce que le script écrit"
    );
    Ok(())
}

mod heights;
