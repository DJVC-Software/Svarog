//! La hauteur d'une réplique réglée depuis la fenêtre (SV-486) : un
//! passage de son début à sa fin sous `style.positions`, la langue
//! réécrite par un seul `subtitles_set` comme un changement de style
//! (`restyle.rs`).
//!
//! **Une réplique, une hauteur** : un passage qui contenait déjà son début
//! est retiré, si bien que la sienne est la seule qui compte pour elle.

use svarog_timeline::Timecode;

use super::{Height, Subtitles};
use crate::domain::Edit;

impl Edit {
    /// La réplique de rang `cue` posée le bas à `y` % de la hauteur, ou
    /// remise à la marge du style sans `y` ; `None` si rien ne change ou
    /// hors incrustation.
    #[must_use]
    pub fn lift(subtitles: &Subtitles, cue: usize, y: Option<i32>) -> Option<Self> {
        let span = subtitles.cues().get(cue)?.span;
        let mut style = subtitles.style()?.clone();
        style
            .positions
            .retain(|height| !holds(height, span.start()));
        if let Some(y) = y {
            style.positions.push(Height {
                from: seconds(span.start()),
                to: seconds(span.end()),
                y: y.clamp(0, 100),
            });
        }
        Self::restyle(subtitles, style)
    }
}

impl Subtitles {
    /// La hauteur que la réplique de rang `cue` tient, en pour cent ;
    /// `None` à la marge du style.
    #[must_use]
    pub fn height_of(&self, cue: usize) -> Option<i32> {
        let start = self.cues().get(cue)?.span.start();
        let style = self.style()?;
        style
            .positions
            .iter()
            .find(|height| holds(height, start))
            .map(|height| height.y)
    }
}

/// Vrai si le passage `height` contient `at`.
fn holds(height: &Height, at: Timecode) -> bool {
    let (Some(from), Some(to)) = (instant(&height.from), instant(&height.to)) else {
        return false;
    };
    from <= at && at < to
}

/// Un instant écrit par le serveur : des secondes décimales, ou `num/den`.
fn instant(text: &str) -> Option<Timecode> {
    if text.contains('/') {
        return serde_json::from_value(serde_json::Value::String(text.to_owned())).ok();
    }
    Timecode::from_decimal(text).ok()
}

/// `at`, à la milliseconde des répliques, en secondes décimales.
fn seconds(at: Timecode) -> String {
    let millis = i128::from(at.num()) * 1000 / i128::from(at.den().get());
    format!("{}.{:03}", millis / 1000, millis % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Op, SubtitleMode, SubtitleStyle, SubtitleTrack};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const SRT: &str =
        "1\n00:00:01,000 --> 00:00:02,500\nUn.\n\n2\n00:00:03,000 --> 00:00:04,000\nDeux.\n";

    fn burnt(positions: Vec<Height>) -> Result<Subtitles, Box<dyn std::error::Error>> {
        let style = SubtitleStyle {
            font: "Noto Sans".to_owned(),
            size: 48,
            margin: 40,
            preset: None,
            karaoke: None,
            positions,
        };
        let track = SubtitleTrack {
            mode: SubtitleMode::BurnIn,
            style: Some(style),
        };
        Ok(Subtitles::read("fr".to_owned(), track, SRT.to_owned())?)
    }

    #[test]
    fn a_lifted_cue_writes_one_passage_from_its_start_to_its_end() -> TestResult {
        let read = burnt(Vec::new())?;
        let edit = Edit::lift(&read, 0, Some(45)).ok_or("rien ne part")?;
        let Op::Subtitles(rewrite) = edit.op else {
            return Err("pas une réécriture".into());
        };
        let style = rewrite.track.style.ok_or("pas de style")?;
        let written = Height {
            from: "1.000".to_owned(),
            to: "2.500".to_owned(),
            y: 45,
        };
        assert_eq!(style.positions, [written]);
        Ok(())
    }

    #[test]
    fn a_cue_put_back_drops_its_passage_and_keeps_the_others() -> TestResult {
        let held = |from: &str, to: &str| Height {
            from: from.to_owned(),
            to: to.to_owned(),
            y: 30,
        };
        let read = burnt(vec![held("1", "2.5"), held("3", "4")])?;
        assert_eq!(read.height_of(0), Some(30));
        let edit = Edit::lift(&read, 0, None).ok_or("rien ne part")?;
        let Op::Subtitles(rewrite) = edit.op else {
            return Err("pas une réécriture".into());
        };
        let style = rewrite.track.style.ok_or("pas de style")?;
        assert_eq!(style.positions, [held("3", "4")]);
        Ok(())
    }
}
