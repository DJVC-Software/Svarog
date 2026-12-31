//! L'image que le moniteur montre et les polices de ses titres, prêtées à
//! l'aperçu de la couverture du panneau d'export (SV-488) : la trame de la
//! tête de lecture, sans seconde demande au serveur.

use std::sync::Arc;

use egui::TextureHandle;
use svarog_render::FontIndex;

use super::Screen;

impl Screen {
    /// La texture de la dernière image du moniteur, `None` avant la
    /// première.
    pub(in crate::window) fn shown(&self) -> Option<TextureHandle> {
        self.texture.as_ref().map(|(_, texture)| texture.clone())
    }

    /// Les polices des titres du moniteur, `None` si le binaire n'en a
    /// pas donné.
    pub(in crate::window) fn fonts(&self) -> Option<Arc<FontIndex>> {
        self.titles.overlay.fonts()
    }
}
