//! Le format d'une vignette : WebP, ou PNG. C'est ce que le port
//! (`port.rs`, [`Thumbnailer::format`](crate::Thumbnailer::format)) rend
//! et ce que le cache met dans le nom de l'entrée (`cache/key.rs`) : il
//! appartient au domaine, comme [`AudioFormat`](super::AudioFormat).
//! Lequel des deux un moteur sait encoder tient à l'adaptateur
//! (`thumbnails/format.rs`), pas à l'énumération.
//!
//! WebP pèse quatre à cinq fois moins que PNG à qualité visuelle égale, et
//! un navigateur comme ffmpeg le lisent ; PNG est le repli là où
//! l'encodeur WebP manque.

/// Format d'une vignette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThumbnailFormat {
    /// WebP avec perte, à la qualité par défaut de l'encodeur : un aperçu,
    /// pas une image de référence.
    WebP,
    /// PNG sans perte : le repli quand l'encodeur WebP manque.
    Png,
}

impl ThumbnailFormat {
    /// Extension des fichiers produits : `webp` ou `png`.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::WebP => "webp",
            Self::Png => "png",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_format_names_its_extension() {
        assert_eq!(ThumbnailFormat::WebP.extension(), "webp");
        assert_eq!(ThumbnailFormat::Png.extension(), "png");
    }
}
