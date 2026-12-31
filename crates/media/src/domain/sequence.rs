//! Une suite d'images lue comme une vidéo (SV-433) : ce qu'elle est, et
//! la grammaire de son motif.
//!
//! Un rendu Blender sort `frames/00001.png…` ; ffmpeg lit une telle suite
//! par son démultiplexeur `image2`, sur un motif `printf` (`%05d.png`), à
//! la cadence qu'on lui donne avant `-i` — 25 i/s sinon, et rien dans les
//! fichiers ne dit la bonne. La cadence est donc gardée dans la
//! description du média ([`crate::MediaInfo::sequence`]), avec le numéro
//! de la première image : chaque ouverture redonne les deux à ffmpeg
//! (`input.rs`), sans quoi l'aperçu et le rendu ne liraient pas les mêmes
//! trames que l'import a comptées.
//!
//! Le motif ne connaît que `%d` et `%0Nd`, une fois, dans le nom du
//! fichier : c'est ce que ffmpeg développe, et un autre `%` dans le nom
//! serait un motif qu'il lirait autrement que nous.

use serde::{Deserialize, Serialize};
use svarog_timeline::{FrameRate, Timecode};

/// Ce qui fait d'un motif d'images une vidéo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ImageSequence {
    /// Numéro de la première image : `1` pour `00001.png`.
    pub first: u32,
    /// Nombre d'images, sans trou de la première à la dernière.
    pub frames: u32,
    /// Cadence de lecture, rationnelle : `24/1`.
    pub rate: FrameRate,
}

impl ImageSequence {
    /// La durée de la suite : ses images, à sa cadence, exactement.
    ///
    /// # Errors
    ///
    /// Celle du domaine si le compte ne tient pas en temps rationnel.
    pub fn duration(self) -> Result<Timecode, svarog_timeline::Error> {
        Timecode::from_frames(i64::from(self.frames), self.rate)
    }
}

/// Le motif d'un nom d'image : ce qui précède le numéro, sa largeur
/// minimale (`0` pour `%d`), ce qui le suit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pattern {
    prefix: String,
    width: usize,
    suffix: String,
}

impl Pattern {
    /// Le motif qu'écrit `name` (`%05d.png`, `rendu_%d.exr`) ; `None` si
    /// le nom n'en porte pas exactement un.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        let (prefix, rest) = name.split_once('%')?;
        let (spec, suffix) = rest.split_once('d')?;
        let width = match spec {
            "" => 0,
            padded if padded.starts_with('0') && padded.len() > 1 => padded[1..].parse().ok()?,
            _ => return None,
        };
        // Un `u32` s'écrit en dix chiffres au plus : une largeur au-delà
        // ne nommerait que des zéros.
        if width > 10 {
            return None;
        }
        let clean = !prefix.contains('%') && !suffix.contains('%');
        clean.then(|| Self::new(prefix, width, suffix))
    }

    /// Le motif d'un nom d'image numéroté (`00001.png` → `%05d.png`), et
    /// son numéro : la dernière suite de chiffres avant l'extension.
    pub(crate) fn of_image(name: &str) -> Option<(Self, u32)> {
        let dot = name.rfind('.')?;
        let stem = &name[..dot];
        let start = stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let digits = &stem[start..];
        let number = digits.parse().ok()?;
        let width = if digits.starts_with('0') {
            digits.len()
        } else {
            0
        };
        Some((Self::new(&stem[..start], width, &name[dot..]), number))
    }

    fn new(prefix: &str, width: usize, suffix: &str) -> Self {
        Self {
            prefix: prefix.to_owned(),
            width,
            suffix: suffix.to_owned(),
        }
    }

    /// Deux motifs d'une même famille : même avant, même après le numéro,
    /// quelle que soit sa largeur.
    pub(crate) fn same_family(&self, other: &Self) -> bool {
        self.prefix == other.prefix && self.suffix == other.suffix
    }

    /// Le nom de l'image `number`, tel que ffmpeg le développe.
    pub(crate) fn name(&self, number: u32) -> String {
        format!("{}{number:0w$}{}", self.prefix, self.suffix, w = self.width)
    }

    /// Le numéro que porte `name` s'il est une image de ce motif, écrite
    /// comme ffmpeg l'écrirait — `007.png` n'est pas une image de `%d.png`.
    pub(crate) fn number(&self, name: &str) -> Option<u32> {
        let digits = name
            .strip_prefix(self.prefix.as_str())?
            .strip_suffix(self.suffix.as_str())?;
        let all_digits = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        let number = all_digits.then(|| digits.parse().ok()).flatten()?;
        (self.name(number) == name).then_some(number)
    }

    /// Le motif écrit, `%05d.png` : ce que le chemin du média porte.
    pub(crate) fn file_name(&self) -> String {
        let spec = if self.width == 0 {
            "%d".to_owned()
        } else {
            format!("%0{}d", self.width)
        };
        format!("{}{spec}{}", self.prefix, self.suffix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_padded_pattern_names_its_images_like_ffmpeg() -> Result<(), String> {
        let pattern = Pattern::parse("%05d.png").ok_or("motif refusé")?;
        assert_eq!(pattern.name(1), "00001.png");
        assert_eq!(pattern.name(123_456), "123456.png");
        assert_eq!(pattern.file_name(), "%05d.png");
        Ok(())
    }

    #[test]
    fn a_name_is_an_image_of_the_pattern_only_as_ffmpeg_writes_it() -> Result<(), String> {
        let padded = Pattern::parse("f_%03d.exr").ok_or("motif refusé")?;
        assert_eq!(padded.number("f_042.exr"), Some(42));
        assert_eq!(padded.number("f_42.exr"), None);
        assert_eq!(padded.number("g_042.exr"), None);
        let bare = Pattern::parse("%d.png").ok_or("motif refusé")?;
        assert_eq!(bare.number("7.png"), Some(7));
        assert_eq!(bare.number("007.png"), None);
        Ok(())
    }

    #[test]
    fn a_name_without_exactly_one_number_specifier_is_no_pattern() {
        for name in [
            "00001.png",
            "%s.png",
            "%5d.png",
            "%05d_%05d.png",
            "50%_%d.png",
        ] {
            assert_eq!(Pattern::parse(name), None, "{name}");
        }
    }

    #[test]
    fn a_numbered_image_gives_its_pattern_and_number() -> Result<(), String> {
        let (pattern, number) = Pattern::of_image("rendu_0012.png").ok_or("non numéroté")?;
        assert_eq!(
            (pattern.file_name(), number),
            ("rendu_%04d.png".to_owned(), 12)
        );
        assert_eq!(Pattern::of_image("notes.txt"), None);
        assert_eq!(Pattern::of_image("sans_extension"), None);
        Ok(())
    }

    #[test]
    fn a_sequence_lasts_its_frames_at_its_rate() -> Result<(), svarog_timeline::Error> {
        let sequence = ImageSequence {
            first: 1,
            frames: 48,
            rate: FrameRate::FPS_24,
        };
        assert_eq!(sequence.duration()?, Timecode::new(2, 1)?);
        Ok(())
    }
}
