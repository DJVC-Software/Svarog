//! Les hauteurs par passage (SV-486) : le plan pose chaque réplique à la
//! sienne, le script l'écrit, et aucune ne bouge en cours de route.

use svarog_timeline::{Bottom, CaptionHeight, GroupSize, Karaoke, Rgba, Timecode, WordScale};

use super::*;

/// Trois répliques d'une seconde.
const THREE: &str = "1\n00:00:00,000 --> 00:00:01,000\nun deux trois quatre\n\n\
                     2\n00:00:01,000 --> 00:00:02,000\ncinq six sept huit\n\n\
                     3\n00:00:02,000 --> 00:00:03,000\nneuf dix onze douze\n";

/// La deuxième réplique posée le bas à 40 %.
fn lifted() -> Result<AssStyle, Box<dyn StdError>> {
    let mut style = style()?;
    style.positions = vec![CaptionHeight {
        from: Timecode::new(1, 1)?,
        to: Timecode::new(2, 1)?,
        y: Bottom::new(40)?,
    }];
    Ok(style)
}

/// Le bas de la dernière ligne de chaque instant.
fn bottoms(plan: &CaptionPlan) -> Vec<u32> {
    plan.beats
        .iter()
        .filter_map(|beat| beat.lines.last().map(|line| line.at.1))
        .collect()
}

#[test]
fn a_manual_height_poses_its_cue_and_leaves_the_others_on_the_margin() -> TestResult {
    let plan = caption_plan(THREE, &lifted()?, (1080, 1920), &latin())?;
    assert_eq!(bottoms(&plan), [1880, 768, 1880]);
    Ok(())
}

#[test]
fn the_script_writes_the_lifted_margin_of_its_cue_only() -> TestResult {
    let script = srt_to_ass_measured(THREE, &lifted()?, (1080, 1920), &latin())?;
    let margins: Vec<&str> = dialogues(&script)
        .iter()
        .filter_map(|line| line.split(',').nth(7))
        .collect();
    assert_eq!(margins, ["0", "1152", "0"]);
    Ok(())
}

#[test]
fn every_group_of_a_karaoke_cue_keeps_the_height_of_its_cue() -> TestResult {
    let mut style = lifted()?;
    style.karaoke = Some(Karaoke {
        words_per_group: GroupSize::new(2)?,
        accent: Rgba {
            r: 255,
            g: 212,
            b: 0,
            a: 255,
        },
        scale_percent: WordScale::new(100)?,
        entrance: svarog_timeline::Entrance::Cut,
        uppercase: false,
        word_pop: false,
        max_width_percent: None,
    });
    let plan = caption_plan(THREE, &style, (1080, 1920), &latin())?;
    for beat in &plan.beats {
        let expected = if beat.cues.contains(&1) { 768 } else { 1880 };
        assert!(
            beat.lines.iter().all(|line| line.at.1 <= expected)
                && beat.lines.last().is_some_and(|line| line.at.1 == expected),
            "{beat:?}"
        );
    }
    Ok(())
}
