//! La correction d'une réplique (`correction.rs`) sur le texte corrigé à la
//! main de l'épreuve du lecteur : ce qui part, ce qui ne part pas, et la
//! garde. Chaque texte attendu est écrit à la main.

use super::{CORRECTED, TestResult};
use crate::domain::subtitles::correction::CueField;
use crate::domain::subtitles::{Rewrite, SubtitleMode, SubtitleStyle, SubtitleTrack, Subtitles};
use crate::domain::{Edit, Op};

/// La piste d'un texte livré à côté du rendu.
const SIDECAR: SubtitleTrack = SubtitleTrack {
    mode: SubtitleMode::Sidecar,
    style: None,
};

/// Les sous-titres serbes de [`CORRECTED`].
fn read() -> Result<Subtitles, Box<dyn std::error::Error>> {
    Ok(Subtitles::read(
        "sr-Cyrl".to_owned(),
        SIDECAR,
        CORRECTED.to_owned(),
    )?)
}

/// La réécriture de [`CORRECTED`] en `srt`.
fn rewrite(srt: &str) -> Edit {
    Edit {
        op: Op::Subtitles(Rewrite {
            language: "sr-Cyrl".to_owned(),
            track: SIDECAR,
            seen_track: Box::new(SIDECAR),
            srt: srt.to_owned(),
            seen: CORRECTED.to_owned(),
        }),
        guard: Vec::new(),
    }
}

/// Un texte tapé part en une réécriture de toute la langue, sous sa piste,
/// le texte lu pour garde ; un retour collé en `\r\n` s'y écrit comme les
/// autres fins de ligne de la réplique.
///
/// La mutation qu'elle tue, dans `correction.rs` : le `\r\n` collé gardé,
/// qui s'écrit `\r\r\n`.
#[test]
fn a_new_text_leaves_in_one_rewrite_of_the_whole_language() -> TestResult {
    let typed = "Une heure,\r\nplus tard.";
    let edit = Edit::recaption(&read()?, 1, CueField::Text, typed);
    let expected = concat!(
        "\u{feff}1 \r\n0:00:01,500 --> 0:00:02,750\r\nПрва линија,\r\nдруга линија.\r\n",
        "\r\n\r\n\r\n2\r\n100:00:00,000 --> 100:00:01,000\r\nUne heure,\r\nplus tard."
    );
    assert_eq!(edit, Some(rewrite(expected)));
    Ok(())
}

/// Ne part pas : un champ validé tel qu'il montrait la réplique, un instant
/// qui ne s'écrit pas `HH:MM:SS.mmm`, un instant négatif, une réplique
/// absente.
///
/// La mutation qu'elle tue, dans `correction.rs` : le texte jamais comparé
/// à celui de la réplique.
#[test]
fn what_the_field_showed_or_subrip_cannot_write_sends_nothing() -> TestResult {
    let read = read()?;
    let typed = [
        (0, CueField::Text, "Прва линија,\nдруга линија."),
        (0, CueField::Start, "00:00:01.500"),
        (0, CueField::End, "00:00:02.750"),
        (0, CueField::Start, "1,5"),
        (0, CueField::Start, "-00:00:01.000"),
        (2, CueField::Text, "Rien."),
    ];
    for (cue, field, text) in typed {
        let edit = Edit::recaption(&read, cue, field, text);
        assert_eq!(edit, None, "{cue} {field:?} {text}");
    }
    Ok(())
}

/// Une réplique en fins de ligne `\r\r\n`, que le serveur attache : chaque
/// ligne y garde son dernier `\r`, comme `str::lines` la coupe.
const DOUBLED: &str = "1\r\r\n00:00:01,000 --> 00:00:02,000\r\r\nPremière,\r\r\nseconde.\r\r\n";

/// Le texte d'une réplique dont les lignes finissent par `\r`, validé tel
/// que le champ le montre, ne part pas : ses lignes y sont jointes par
/// `\n`, chacune avec son `\r`, et rien n'y est corrigé.
///
/// La mutation qu'elle tue, dans `correction.rs` : le texte lu comparé sans
/// passer ses `\r\n` en `\n`, comme le texte tapé.
#[test]
fn a_text_whose_lines_end_in_cr_validated_as_shown_sends_nothing() -> TestResult {
    let read = Subtitles::read("fr".to_owned(), SIDECAR, DOUBLED.to_owned())?;
    let shown = "Première,\r\nseconde.\r";
    let text = read.cues().first().map(|cue| cue.text.as_str());
    assert_eq!(text, Some(shown));
    assert_eq!(Edit::recaption(&read, 0, CueField::Text, shown), None);
    Ok(())
}

/// Une fin tapée avant le début part telle quelle : c'est au serveur de la
/// refuser, et la fenêtre n'en invente pas la règle.
///
/// La mutation qu'elle tue, dans `correction.rs` : la fin écrite à la
/// place du début.
#[test]
fn an_end_typed_before_the_start_leaves_as_typed() -> TestResult {
    let edit = Edit::recaption(&read()?, 0, CueField::End, "00:00:01.000");
    let expected = CORRECTED.replacen("--> 0:00:02,750", "--> 00:00:01,000", 1);
    assert_eq!(edit, Some(rewrite(&expected)));
    Ok(())
}

/// La garde tient tant que la langue relue porte la piste et le texte lus ;
/// un texte changé, ou des sous-titres passés à l'incrustation, la font
/// tomber.
///
/// La mutation qu'elle tue, dans `correction.rs` : la piste jamais
/// comparée.
#[test]
fn the_guard_holds_on_the_track_and_the_text_read() -> TestResult {
    let read = read()?;
    let edit = Edit::recaption(&read, 1, CueField::Text, "Plus tard.").ok_or("rien ne part")?;
    let Op::Subtitles(rewrite) = edit.op else {
        return Err("autre chose qu'une réécriture".into());
    };
    assert!(rewrite.holds(&read));
    let changed = CORRECTED.replacen("Une heure", "Un jour", 1);
    let retyped = Subtitles::read("sr-Cyrl".to_owned(), SIDECAR, changed)?;
    assert!(!rewrite.holds(&retyped));
    let burnt = SubtitleTrack {
        mode: SubtitleMode::BurnIn,
        style: Some(SubtitleStyle {
            positions: Vec::new(),
            font: "Noto Sans".to_owned(),
            size: 48,
            margin: 40,
            preset: None,
            karaoke: None,
        }),
    };
    let burnt = Subtitles::read("sr-Cyrl".to_owned(), burnt, CORRECTED.to_owned())?;
    assert!(!rewrite.holds(&burnt));
    Ok(())
}
