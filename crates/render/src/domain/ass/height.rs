//! La marge du bas de chaque réplique (SV-486) : celle du style, ou celle
//! de la hauteur du passage où la réplique commence.
//!
//! **Une marge par réplique**, jamais par instant : un groupe du karaoké
//! prend celle de la réplique de son premier mot, si bien qu'aucun mot ne
//! bouge en cours de route. Le plan la porte dans la place de ses lignes,
//! que le script écrit et que la fenêtre dessine.

use svarog_timeline::CaptionHeight;

use super::super::srt::Cue;

/// Les marges du bas des répliques, par rang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Heights(Vec<u32>);

impl Heights {
    /// Aucune réplique : ce que les essais de la mise en page posent.
    #[cfg(test)]
    pub(super) const NONE: Self = Self(Vec::new());

    /// Les marges de `cues` sous `heights`, dans une image haute de
    /// `height` pixels ; `margin` hors de tout passage.
    pub(super) fn new(cues: &[Cue], heights: &[CaptionHeight], margin: u32, height: u32) -> Self {
        Self(
            cues.iter()
                .map(|cue| {
                    CaptionHeight::at(heights, cue.range.start())
                        .map_or(margin, |y| lifted(y, height))
                })
                .collect(),
        )
    }

    /// La marge de la réplique de rang `cue`, si elle est connue.
    pub(super) fn of(&self, cue: usize) -> Option<u32> {
        self.0.get(cue).copied()
    }
}

/// La marge qui pose le bas du texte à `y` % de `height` : au moins un
/// pixel, une marge nulle disant à libass « celle du style ».
fn lifted(y: i32, height: u32) -> u32 {
    let percent = u64::try_from(y.clamp(0, 100)).unwrap_or(0);
    let bottom = u64::from(height) * percent / 100;
    u32::try_from(u64::from(height) - bottom)
        .unwrap_or(0)
        .max(1)
}
