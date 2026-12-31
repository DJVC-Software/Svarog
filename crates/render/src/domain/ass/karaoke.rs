//! Les lignes `Dialogue:` de sous-titres karaoké (SV-424) : les mots par
//! groupes, et pour chaque mot prononcé le groupe à l'image où lui seul
//! porte la couleur d'accent et l'échelle ; l'entrée du groupe sur son
//! premier mot seulement.
//!
//! **Le temps d'un mot** vient des répliques (`karaoke/words.rs`), les
//! groupes de `karaoke/groups.rs`. Le mot prononcé reste surligné jusqu'au
//! début du suivant ; le dernier d'un groupe reste à l'image un tiers de
//! seconde de plus, sans mordre sur le groupe suivant : rien ne clignote
//! entre deux mots.
//!
//! **Chaque mot dit est un instant du plan** (`plan.rs`), que le script
//! écrit (`write.rs`) et que la fenêtre dessine.
//!
//! **Le mot dit grossit sans pousser les autres** (SV-478) : chaque ligne
//! du groupe est posée à sa place (`karaoke/layout.rs`), les mots à 100 %
//! du corps, le mot dit en réserve, invisible ; une seconde couche le pose
//! seul, centré sur sa réserve, à son échelle. Grossir un mot dans la ligne
//! même l'élargirait, et libass recentrerait tous les autres.

use svarog_timeline::Karaoke;

use self::words::Word;
use super::super::error::Error;
use super::super::face::FaceMetrics;
use super::super::srt::Cue;
use super::height::Heights;
use super::plan::Beat;

mod groups;
mod layout;
mod line;
mod words;

pub(super) use self::layout::best;

/// Ce que le dernier mot d'un groupe reste à l'image après sa fin, en
/// centièmes de seconde.
const LINGER: u64 = 35;

/// La place d'un groupe : l'image, le corps et la marge du bas en pixels,
/// et la police mesurée.
#[derive(Debug, Clone, Copy)]
pub(super) struct Room<'a> {
    pub(super) frame: (u32, u32),
    pub(super) size: u32,
    pub(super) margin: u32,
    pub(super) face: &'a FaceMetrics,
    /// La marge du bas de chaque réplique (SV-486).
    pub(super) heights: &'a Heights,
}

impl Room<'_> {
    /// La largeur de `text` au corps du groupe. Sans mesure de la police,
    /// une estimation : trois quarts du corps par capitale, trois
    /// cinquièmes par minuscule, un tiers par espace.
    fn width(&self, text: &str) -> u32 {
        if self.face.units_per_em > 0 {
            return self.face.width(text, self.size);
        }
        let size = self.size;
        text.chars()
            .map(|glyph| match glyph {
                ' ' => size / 3,
                glyph if glyph.is_uppercase() => size * 3 / 4,
                _ => size * 3 / 5,
            })
            .sum()
    }
}

/// Les instants de `cues` sous `karaoke`, dans `room` : un par mot dit.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si un instant ne s'écrit pas en centièmes.
pub(super) fn beats(cues: &[Cue], karaoke: Karaoke, room: &Room<'_>) -> Result<Vec<Beat>, Error> {
    let words = words::words(cues, karaoke.uppercase)?;
    let size = usize::try_from(karaoke.words_per_group.value()).unwrap_or(1);
    let groups = groups::groups(&words, size);
    let mut beats = Vec::new();
    for (rank, group) in groups.iter().enumerate() {
        let next = groups.get(rank + 1).and_then(|next| next.first());
        let last = group.last().map_or(0, |word: &Word| word.end);
        let until = next.map_or(last + LINGER, |next| next.start.min(last + LINGER));
        // Le groupe tient la hauteur de la réplique de son premier mot :
        // aucun mot ne bouge en cours de route (SV-486).
        let held = Room {
            margin: group
                .first()
                .and_then(|word| room.heights.of(word.cue))
                .unwrap_or(room.margin),
            ..*room
        };
        let shown = line::Shown {
            group,
            until: until.max(last),
            layout: layout::layout(group, &held, karaoke.line_width()),
            frame: room.frame,
        };
        beats.extend((0..group.len()).filter_map(|spoken| line::beat(&shown, spoken, karaoke)));
    }
    Ok(beats)
}

#[cfg(test)]
mod tests;
