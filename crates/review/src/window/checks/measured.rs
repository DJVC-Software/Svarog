//! Un constat mesuré sur les posts de l'utilisateur (SV-436) passe devant
//! le consensus (SV-439) : pour la durée et les sous-titres, les deux
//! facteurs que le moteur compare et que le projet porte aussi.
//!
//! **Le constat du réseau visé d'abord**, puis celui de tous les réseaux :
//! un compte `TikTok` dit mieux ce qui marche sur `TikTok` que l'ensemble.
//! Le carré ne vise aucun réseau Buffer précis : seul l'ensemble y vaut.

use svarog_timeline::Timecode;

use crate::domain::{Origin, Tip, Verdict};
use crate::insight::traits::duration;
use crate::insight::{Lesson, Lessons, Taught};

/// Le réseau Buffer d'un préréglage d'export.
fn buffer(preset: &str) -> Option<&'static str> {
    match preset {
        "tiktok" => Some("tiktok"),
        "reels" => Some("instagram"),
        "shorts" => Some("youtube"),
        _ => None,
    }
}

/// `tip`, jugé par le constat qui le concerne s'il y en a un, pour le
/// préréglage `preset` et un montage de `length`.
pub(super) fn weighed(tip: &Tip, lessons: &Lessons, preset: &str, length: Timecode) -> Tip {
    let taught = match tip.code.as_str() {
        "duration" => Taught::Duration,
        "silent_text" => Taught::Subtitles,
        _ => return tip.clone(),
    };
    let Some(lesson) = lesson(lessons, taught, buffer(preset)) else {
        return tip.clone();
    };
    let mut weighed = tip.clone();
    weighed.origin = Origin::Measured;
    let (verdict, mine) = match taught {
        Taught::Duration => {
            let mine = duration(seconds(length));
            let fits = mine == lesson.level;
            (if fits { Verdict::Good } else { Verdict::Review }, mine)
        }
        Taught::Subtitles => (subtitled(tip.verdict, lesson), ""),
    };
    weighed.verdict = verdict;
    weighed.note = said(lesson, taught, mine);
    weighed
}

/// Le constat de `taught` qui vaut : sur `network` d'abord, sur tous les
/// réseaux sinon ; pour la durée, une tranche qui marche seulement.
fn lesson<'a>(lessons: &'a Lessons, taught: Taught, network: Option<&str>) -> Option<&'a Lesson> {
    let fitting = |lesson: &&Lesson| {
        lesson.factor == taught && (taught != Taught::Duration || lesson.effect > 1.0)
    };
    let mut found = lessons.0.iter().filter(fitting);
    let own = found
        .clone()
        .find(|lesson| network.is_some() && lesson.network.as_deref() == network);
    own.or_else(|| found.find(|lesson| lesson.network.is_none()))
}

/// Le verdict des sous-titres : celui du projet si les sous-titres vont
/// avec plus de vues sur ces posts, l'inverse sinon.
fn subtitled(verdict: Verdict, lesson: &Lesson) -> Verdict {
    let helps = (lesson.level == "avec") == (lesson.effect > 1.0);
    match (helps, verdict) {
        (true, verdict) | (false, verdict @ Verdict::Unknown) => verdict,
        (false, Verdict::Good) => Verdict::Review,
        (false, Verdict::Review) => Verdict::Good,
    }
}

/// « Sur tes posts `TikTok`, 15 à 30 s : ×1,8 (14 posts contre 11) ; ce
/// montage : 30 à 60 s ».
fn said(lesson: &Lesson, taught: Taught, mine: &str) -> String {
    let place = match lesson.network.as_deref() {
        None => String::new(),
        Some("tiktok") => " TikTok".to_owned(),
        Some("instagram") => " Instagram".to_owned(),
        Some("youtube") => " YouTube".to_owned(),
        Some(other) => format!(" {other}"),
    };
    let level = match taught {
        Taught::Duration => lesson.level.clone(),
        Taught::Subtitles => format!("{} sous-titres", lesson.level),
    };
    let effect = format!("{:.1}", lesson.effect).replace('.', ",");
    let mut said = format!(
        "Sur tes posts{place}, {level} : ×{effect} ({} posts contre {})",
        lesson.with, lesson.without
    );
    if !mine.is_empty() {
        said.push_str(" ; ce montage : ");
        said.push_str(mine);
    }
    said
}

/// `length` en secondes, pour la tranche de durée seulement.
#[expect(
    clippy::cast_precision_loss,
    reason = "une durée de montage en secondes tient sans perte utile dans un f64"
)]
fn seconds(length: Timecode) -> f64 {
    length.num() as f64 / f64::from(length.den().get())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesson(network: Option<&str>, factor: Taught, level: &str, effect: f64) -> Lesson {
        Lesson {
            network: network.map(str::to_owned),
            factor,
            level: level.to_owned(),
            effect,
            with: 14,
            without: 11,
        }
    }

    fn tip(code: &str, verdict: Verdict) -> Tip {
        Tip {
            code: code.to_owned(),
            verdict,
            origin: Origin::Consensus,
            note: "consensus".to_owned(),
            at: Timecode::ZERO,
            items: Vec::new(),
        }
    }

    #[test]
    fn a_measured_duration_on_the_network_wins_over_the_consensus()
    -> Result<(), Box<dyn std::error::Error>> {
        let lessons = Lessons(vec![
            lesson(None, Taught::Duration, "30 à 60 s", 1.4),
            lesson(Some("tiktok"), Taught::Duration, "15 à 30 s", 1.8),
        ]);
        let length = Timecode::new(45, 1)?;
        let weighed = weighed(&tip("duration", Verdict::Good), &lessons, "tiktok", length);
        assert_eq!(
            (weighed.origin, weighed.verdict),
            (Origin::Measured, Verdict::Review)
        );
        assert_eq!(
            weighed.note,
            "Sur tes posts TikTok, 15 à 30 s : ×1,8 (14 posts contre 11) ; ce montage : 30 à 60 s"
        );
        let reels = weighed_of(&lessons, "reels", length);
        assert_eq!(
            (reels.origin, reels.verdict),
            (Origin::Measured, Verdict::Good)
        );
        Ok(())
    }

    fn weighed_of(lessons: &Lessons, preset: &str, length: Timecode) -> Tip {
        weighed(&tip("duration", Verdict::Review), lessons, preset, length)
    }

    #[test]
    fn subtitles_that_go_with_fewer_views_turn_the_verdict() {
        let lessons = Lessons(vec![lesson(None, Taught::Subtitles, "avec", 0.7)]);
        let weighed = weighed(
            &tip("silent_text", Verdict::Good),
            &lessons,
            "shorts",
            Timecode::ZERO,
        );
        assert_eq!(
            (weighed.origin, weighed.verdict),
            (Origin::Measured, Verdict::Review)
        );
    }

    #[test]
    fn without_a_lesson_the_consensus_stays() {
        let kept = tip("opening", Verdict::Review);
        let lessons = Lessons(vec![lesson(None, Taught::Duration, "15 à 30 s", 1.8)]);
        assert_eq!(weighed(&kept, &lessons, "tiktok", Timecode::ZERO), kept);
    }
}
