//! Le style de sous-titres incrustés changé depuis la fenêtre (SV-424) :
//! leur modèle (SV-423) et leur surlignage mot à mot, la langue réécrite
//! par un seul `subtitles_set`, son texte octet pour octet tel qu'il a été
//! lu, sous la même garde qu'une correction (`correction.rs`).

use svarog_timeline::TextPreset;

use super::correction::Rewrite;
use super::{SubtitleStyle, SubtitleTrack, Subtitles};
use crate::domain::{Edit, Op};

impl Edit {
    /// Les sous-titres de `subtitles` sous le style `style` ; `None` s'ils
    /// ne sont pas incrustés, ou s'ils portent déjà ce style.
    #[must_use]
    pub fn restyle(subtitles: &Subtitles, style: SubtitleStyle) -> Option<Self> {
        let held = subtitles.track.style.as_ref()?;
        if *held == style {
            return None;
        }
        let track = SubtitleTrack {
            mode: subtitles.track.mode,
            style: Some(style),
        };
        let rewrite = Rewrite {
            language: subtitles.language.clone(),
            track,
            seen_track: Box::new(subtitles.track.clone()),
            srt: subtitles.srt.clone(),
            seen: subtitles.srt.clone(),
        };
        Some(Self {
            op: Op::Subtitles(rewrite),
            guard: Vec::new(),
        })
    }
}

impl Subtitles {
    /// Le style de leur incrustation, `None` hors incrustation.
    #[must_use]
    pub fn style(&self) -> Option<&SubtitleStyle> {
        self.track.style.as_ref()
    }

    /// Le texte `SubRip` tel que lu, que la fenêtre dessine pendant la
    /// lecture (SV-479).
    #[must_use]
    pub fn srt(&self) -> &str {
        &self.srt
    }
}

/// Le nom d'un modèle dans les mots des outils.
#[must_use]
pub const fn preset_name(preset: TextPreset) -> &'static str {
    match preset {
        TextPreset::Tiktok => "tiktok",
        TextPreset::Neon => "neon",
        TextPreset::ClassicSubtitle => "classic_subtitle",
        TextPreset::YoutubeTitle => "youtube_title",
        TextPreset::Minimal => "minimal",
        TextPreset::Episode => "episode",
        TextPreset::Badge => "badge",
        TextPreset::Pill => "pill",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::SubtitleMode;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const SRT: &str = "1\r\n00:00:01,000 --> 00:00:02,000\r\nBonjour.\r\n";

    fn burnt() -> Result<Subtitles, Box<dyn std::error::Error>> {
        let style = SubtitleStyle {
            positions: Vec::new(),
            font: "Noto Sans".to_owned(),
            size: 48,
            margin: 40,
            preset: None,
            karaoke: None,
        };
        let track = SubtitleTrack {
            mode: SubtitleMode::BurnIn,
            style: Some(style),
        };
        Ok(Subtitles::read("fr".to_owned(), track, SRT.to_owned())?)
    }

    #[test]
    fn a_new_style_rewrites_the_same_text_guarded_by_the_track_read() -> TestResult {
        let read = burnt()?;
        let mut style = read.style().ok_or("pas de style")?.clone();
        style.preset = Some(preset_name(TextPreset::Tiktok).to_owned());
        let edit = Edit::restyle(&read, style.clone()).ok_or("rien ne part")?;
        let Op::Subtitles(rewrite) = edit.op else {
            return Err("pas une réécriture".into());
        };
        assert_eq!((rewrite.srt.as_str(), rewrite.seen.as_str()), (SRT, SRT));
        assert_eq!(rewrite.track.style, Some(style));
        assert!(rewrite.holds(&read), "la garde est la piste lue");
        Ok(())
    }

    #[test]
    fn the_style_already_held_sends_nothing() -> TestResult {
        let read = burnt()?;
        let style = read.style().ok_or("pas de style")?.clone();
        assert_eq!(Edit::restyle(&read, style), None);
        Ok(())
    }
}
