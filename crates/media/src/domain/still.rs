//! Les images fixes — png, jpeg, webp… — vues comme des médias (SV-401) :
//! un logo à poser sur une piste supérieure, pour la durée qu'on veut.
//!
//! **Une image n'a pas de durée** : ffprobe la lit par un démultiplexeur
//! d'image (`png_pipe`, `jpeg_pipe`, `webp_pipe`, `image2`…) et n'imprime
//! aucune durée, ce qui faisait refuser le fichier à l'import. Une image
//! reçoit donc une durée nominale, [`STILL_SECONDS`], qui borne la source
//! d'un clip comme pour n'importe quel média : elle dit jusqu'où le clip
//! peut s'étendre, non ce que le fichier contient.
//!
//! **Tout ce qui la lit la lit en boucle** (`-loop 1` devant `-i`) : le
//! rendu, la vignette et la trame d'aperçu demandent l'image à un instant
//! quelconque de cette durée, et ffmpeg ne la trouverait qu'à zéro sans
//! boucle. Le proxy, lui, n'est jamais fait : il réencoderait vingt-quatre
//! heures d'une image.

use super::MediaInfo;

/// La durée nominale d'une image fixe, en secondes : vingt-quatre heures,
/// au-delà de tout montage que Svarog vise.
pub const STILL_SECONDS: i64 = 86_400;

/// `container`, le nom que ffprobe donne au démultiplexeur, est-il celui
/// d'une image fixe ?
#[must_use]
pub fn is_still_container(container: &str) -> bool {
    container == "image2" || container.ends_with("_pipe")
}

impl MediaInfo {
    /// Ce média est-il une image fixe, à lire en boucle ? Une suite
    /// d'images passe par le même démultiplexeur, `image2`, et n'en est
    /// pas une (SV-433).
    #[must_use]
    pub fn is_still(&self) -> bool {
        self.sequence.is_none() && is_still_container(&self.container)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_demuxers_are_stills_and_containers_are_not() {
        for still in ["png_pipe", "jpeg_pipe", "webp_pipe", "image2"] {
            assert!(is_still_container(still), "{still}");
        }
        for moving in ["mov,mp4,m4a,3gp,3g2,mj2", "matroska,webm", "wav", "gif"] {
            assert!(!is_still_container(moving), "{moving}");
        }
    }
}
