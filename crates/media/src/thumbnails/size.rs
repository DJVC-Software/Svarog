//! Ce qui se décide sur les dimensions, avant tout processus : la case
//! d'une vignette, et la largeur qu'une bande ne dépasse pas.

use std::num::NonZeroU8;
use std::path::Path;

use crate::domain::Error;
use crate::ffmpeg_frames::{geometry, video_dimensions};
use crate::frame::FrameSize;
use crate::index::MediaEntry;

/// Largeur maximale d'une bande : celle que WebP admet (16 383 pixels).
/// Gardée pour PNG aussi : au-delà de cinquante vignettes, ce n'est plus
/// un aperçu d'intervalle, et un seul plafond se lit.
const MAX_STRIP_WIDTH: u32 = 16_383;

/// Dimensions d'une vignette de `entry` : la classe `Thumbnail` appliquée
/// au premier flux vidéo, celui que `-map 0:v:0` décode.
pub(super) fn cell(entry: &MediaEntry) -> Result<(u32, u32), Error> {
    let (width, height) = video_dimensions(&entry.path, &entry.info)?;
    let layout = geometry::layout(FrameSize::Thumbnail, width, height);
    Ok((layout.width, layout.height))
}

/// `count` vignettes de `width` colonnes tiennent-elles dans
/// [`MAX_STRIP_WIDTH`] ? Décidé avant le processus : ffmpeg, lui, ne le
/// dirait qu'après avoir décodé tout le fichier.
pub(super) fn check_strip_width(media: &Path, width: u32, count: NonZeroU8) -> Result<(), Error> {
    let total = u64::from(width) * u64::from(count.get());
    if total > u64::from(MAX_STRIP_WIDTH) {
        return Err(Error::Unsupported {
            path: media.to_path_buf(),
            reason: format!(
                "bande de {count} vignettes de {width} px : {total} px de large, au plus \
                 {MAX_STRIP_WIDTH}"
            ),
        });
    }
    Ok(())
}

/// Une durée dont un dixième ou un `(2k + 1) / 2n` déborde : aucun média
/// réel n'y arrive, mais le calcul est vérifié et le refus nomme la cause.
pub(super) fn duration_error(entry: &MediaEntry, source: &svarog_timeline::Error) -> Error {
    Error::Unsupported {
        path: entry.path.clone(),
        reason: format!("durée {} : {source}", entry.info.duration),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(n: u8) -> Result<NonZeroU8, String> {
        NonZeroU8::new(n).ok_or_else(|| "compte nul".to_owned())
    }

    /// Verdict sur une bande de `count` vignettes de `width` colonnes.
    fn verdict(width: u32, n: u8) -> Result<String, String> {
        Ok(check_strip_width(Path::new("clip.mp4"), width, count(n)?)
            .map_or_else(|error| error.to_string(), |()| "acceptée".to_owned()))
    }

    #[test]
    fn a_strip_up_to_the_webp_limit_is_accepted_and_one_column_more_is_unsupported()
    -> Result<(), String> {
        // 51 × 320 = 16 320 ; 52 × 320 = 16 640.
        assert_eq!(verdict(320, 51)?, "acceptée");
        assert_eq!(
            verdict(320, 52)?,
            "média clip.mp4 non pris en charge : bande de 52 vignettes de 320 px : 16640 px \
             de large, au plus 16383"
        );
        // Une source étroite, jamais agrandie, admet plus de cases :
        // 102 × 160 = 16 320 ; 103 × 160 = 16 480.
        assert_eq!(verdict(160, 102)?, "acceptée");
        assert!(verdict(160, 103)?.starts_with("média clip.mp4 non pris en charge"));
        Ok(())
    }
}
