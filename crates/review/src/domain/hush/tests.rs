//! Les coupes proposées sur la scène du projet de test : la voix (clip 9)
//! en [1, 11) sur Voix, lue dans son média depuis zéro, à 24 i/s. Chaque
//! attendu est écrit en trames depuis ces nombres.

use std::error::Error as StdError;

use serde_json::Value;
use svarog_timeline::TimeRange;

use super::*;
use crate::domain::edit::tests::{TestResult, at, clip, scene};
use crate::domain::{SubtitleMode, SubtitleTrack, Subtitles};

mod applying;
mod asking;

/// `[start, end)`, en secondes (`num`, `den`).
fn span(start: (i64, u32), end: (i64, u32)) -> Result<TimeRange, Box<dyn StdError>> {
    let start = at(start.0, start.1)?;
    Ok(TimeRange::new(
        start,
        at(end.0, end.1)?.checked_sub(start)?,
    )?)
}

/// La voix et ses silences `silences`, en temps du média.
fn hushed(silences: Vec<TimeRange>) -> Hushed {
    Hushed {
        clip: clip("9"),
        silences,
    }
}

/// Des sous-titres français dont `srt` est le texte.
fn subtitles(srt: &str) -> Result<Subtitles, Box<dyn StdError>> {
    let track = SubtitleTrack {
        mode: SubtitleMode::Sidecar,
        style: None,
    };
    Ok(Subtitles::read("fr".to_owned(), track, srt.to_owned())?)
}

/// Les coupes de `hushed` sur la scène retouchée par `edit`, au plus
/// court silence d'une demi-seconde.
fn cut(
    edit: impl FnOnce(&mut Value),
    hushed: &Hushed,
    subtitles: Option<&Subtitles>,
) -> Result<Vec<Proposal>, Box<dyn StdError>> {
    Ok(proposals(&scene(edit)?, hushed, subtitles, at(1, 2)?))
}

/// La voix ne joue sa source qu'à partir d'une seconde de piste : le
/// silence [2, 3,5) du média tombe en [3, 4,5), moins un dixième de chaque
/// côté, [3,1, 4,4), rétréci aux trames : de la 75e à la 105e.
#[test]
fn a_silence_is_cut_inside_its_margins_on_whole_frames() -> TestResult {
    let found = cut(|_| {}, &hushed(vec![span((2, 1), (7, 2))?]), None)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].span, span((75, 24), (105, 24))?);
    assert_eq!(found[0].reason, Reason::Silence);
    Ok(())
}

#[test]
fn a_silence_shorter_than_the_minimum_is_not_proposed() -> TestResult {
    let short = hushed(vec![span((2, 1), (24, 10))?]);
    assert!(cut(|_| {}, &short, None)?.is_empty());
    let found = proposals(&scene(|_| {})?, &short, None, at(3, 10)?);
    assert_eq!(found.len(), 1, "0,4 s passe au seuil de 0,3 s");
    Ok(())
}

/// À vitesse 2, le silence [2, 4) du média dure une seconde sur la piste,
/// de 2 à 3 : [2,1, 2,9), de la 51e trame à la 69e.
#[test]
fn a_faster_clip_plays_its_silences_shorter_and_sooner() -> TestResult {
    let faster = |reply: &mut Value| reply["clips"][3]["speed"] = Value::from("2/1");
    let found = cut(faster, &hushed(vec![span((2, 1), (4, 1))?]), None)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].span, span((51, 24), (69, 24))?);
    Ok(())
}

/// Le silence qui court au-delà de la source n'est coupé que là où le
/// clip le joue : [10, 11) sur la piste, moins ses marges.
#[test]
fn a_silence_past_the_source_is_cut_only_where_the_clip_plays() -> TestResult {
    let found = cut(|_| {}, &hushed(vec![span((9, 1), (12, 1))?]), None)?;
    assert_eq!(found[0].span, span((243, 24), (261, 24))?);
    Ok(())
}

#[test]
fn a_reversed_clip_has_no_proposal() -> TestResult {
    let reversed = |reply: &mut Value| reply["clips"][3]["reverse"] = Value::from(true);
    let found = cut(reversed, &hushed(vec![span((2, 1), (7, 2))?]), None)?;
    assert!(found.is_empty());
    Ok(())
}

/// « Euuuh, » se lit « euh » ; « bonjour » n'est pas un mot parasite, ni
/// « euh bon », qui ne dit pas où son « euh » finit.
#[test]
fn a_filler_cue_on_the_clip_is_proposed_whole_and_a_word_is_not() -> TestResult {
    let srt = "1\n00:00:05,000 --> 00:00:05,500\nEuuuh,\n\n\
               2\n00:00:06,000 --> 00:00:06,500\nbonjour\n\n\
               3\n00:00:07,000 --> 00:00:07,500\neuh bon\n";
    let subtitles = subtitles(srt)?;
    let found = cut(|_| {}, &hushed(Vec::new()), Some(&subtitles))?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].span, span((5, 1), (11, 2))?);
    assert_eq!(found[0].reason, Reason::Filler("Euuuh,".to_owned()));
    Ok(())
}

/// Un « euh » dans un silence déjà coupé n'est pas retiré deux fois.
#[test]
fn a_filler_inside_a_silence_is_not_proposed_twice() -> TestResult {
    let subtitles = subtitles("1\n00:00:03,500 --> 00:00:03,800\neuh\n")?;
    let found = cut(
        |_| {},
        &hushed(vec![span((2, 1), (7, 2))?]),
        Some(&subtitles),
    )?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].reason, Reason::Silence);
    Ok(())
}

#[test]
fn a_clip_the_scene_no_longer_holds_has_no_proposal() -> TestResult {
    let gone = Hushed {
        clip: clip("404"),
        silences: vec![span((2, 1), (7, 2))?],
    };
    assert!(cut(|_| {}, &gone, None)?.is_empty());
    Ok(())
}
