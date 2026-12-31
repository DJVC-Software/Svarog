//! Ce que ffmpeg sait encoder d'un [`ThumbnailFormat`] : WebP par
//! `libwebp`, ou PNG là où il manque. L'énumération est du domaine
//! (`domain/thumbnail_format.rs`) ; ce fichier n'y ajoute que ce qui tient
//! à ffmpeg — le choix et le nom de l'encodeur.
//!
//! `libwebp` est une bibliothèque externe que toutes les constructions de
//! ffmpeg n'embarquent pas, quand `png` est natif : le catalogue
//! `-encoders` lu au démarrage ([`FfmpegBinaries`]) tranche une fois, et
//! le choix arrive au générateur par construction.

use crate::domain::ThumbnailFormat;
use crate::ffmpeg_bin::FfmpegBinaries;

impl ThumbnailFormat {
    /// WebP si `binaries` sait l'encoder, PNG sinon. Le repli est
    /// journalisé : un cache de PNG pèse cinq fois plus, mieux vaut le
    /// savoir au démarrage.
    #[must_use]
    pub fn preferred(binaries: &FfmpegBinaries) -> Self {
        if binaries.has_encoder(Self::WebP.encoder()) {
            Self::WebP
        } else {
            tracing::info!(
                ffmpeg = %binaries.ffmpeg().display(),
                "encodeur libwebp absent, vignettes en PNG"
            );
            Self::Png
        }
    }

    /// Nom de l'encodeur pour `-c:v`, celui que `ffmpeg -encoders` liste.
    ///
    /// Public pour l'image d'aperçu de `render` (SV-149), qui encode dans
    /// les mêmes deux formats : le nom qui décide du format et celui qui
    /// encode doivent rester le même.
    #[must_use]
    pub const fn encoder(self) -> &'static str {
        match self {
            Self::WebP => "libwebp",
            Self::Png => "png",
        }
    }
}
