//! Ce qu'un rendu écrit de la timeline : l'image et le son, ou l'un des
//! deux (SV-412).
//!
//! La lecture de la fenêtre (`preview` op `play`) rend l'image et le son
//! à part, pour ne réencoder que ce qu'un geste a changé : un volume ne
//! rend que le son, que la fenêtre lit sous l'image d'avant (SV-454).
//! Un champ de la tâche et non de la sortie : `render_start` ne le publie
//! pas, et une demande de rendu se relit telle qu'avant.

use super::RenderJob;

/// Les flux que la tâche écrit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Streams {
    /// L'image et le son montés : un rendu entier.
    #[default]
    Both,
    /// L'image seule, sans piste de son ; le graphe ne compile pas le son.
    Picture,
    /// Le son seul, sans piste d'image ; le graphe ne compile pas l'image.
    Sound,
}

impl RenderJob {
    /// La même tâche, qui n'écrit que `streams`.
    #[must_use]
    pub fn with_streams(self, streams: Streams) -> Self {
        Self { streams, ..self }
    }
}
