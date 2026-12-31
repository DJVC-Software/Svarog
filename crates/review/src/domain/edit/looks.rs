//! Copier et coller les réglages d'un clip (SV-466), comme « Coller les
//! attributs » de Premiere : Ctrl+C garde aussi les réglages de l'image du
//! clip du dernier clic, Ctrl+Alt+V les pose sur chaque clip choisi.
//!
//! **Les réglages de l'image** : transformation, couleur, mouvements de
//! caméra, effets, incrustation et masque. Ni le son, dont chaque réglage
//! part seul (`Op::Sound`), ni le temps, qui changerait la place du clip.
//!
//! **Un lot de `set_clip`**, un pas d'historique qu'un seul Ctrl+Z défait
//! (`batch.rs`). Chaque réglage part par la même écriture que sa carte de
//! l'inspecteur (`look.rs`, `cutout.rs`) : rien pour un clip qui l'a déjà,
//! ni pour un clip sur une piste verrouillée.

use svarog_timeline::{ColorGrade, Motion, Transform, VideoEffects};

use super::Edit;
use crate::domain::scene::{ItemId, Scene};

/// Les réglages de l'image d'un clip, copiés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Looks {
    transform: Transform,
    color: ColorGrade,
    motion: Motion,
    effects: VideoEffects,
}

impl Looks {
    /// Les réglages du clip `clip` ; `None` si la scène ne le porte pas.
    /// Un réglage absent vaut sa valeur neutre : coller remet donc à zéro
    /// ce que le clip copié n'avait pas touché.
    #[must_use]
    pub fn of(scene: &Scene, clip: &ItemId) -> Option<Self> {
        let block = scene
            .lanes()
            .iter()
            .flat_map(|lane| lane.clips.items())
            .find(|block| block.id == *clip)?;
        Some(Self {
            transform: block.transform.clone().unwrap_or_default(),
            color: block.color.unwrap_or_default(),
            motion: block.motion.clone().unwrap_or_default(),
            effects: block.video_effects.clone().unwrap_or_default(),
        })
    }
}

impl Edit {
    /// Les réglages `looks` posés sur chacun des clips `clips` ; `None` si
    /// aucun n'en change.
    #[must_use]
    pub fn paste_looks(scene: &Scene, looks: &Looks, clips: &[ItemId]) -> Option<Self> {
        let mut ops = Vec::new();
        for clip in clips {
            let effects = &looks.effects;
            let edits = [
                Self::transform(scene, clip, looks.transform.clone()),
                Self::color(scene, clip, looks.color),
                Self::motion(scene, clip, looks.motion.clone()),
                Self::picture(scene, clip, effects.clone()),
                Self::key(scene, clip, effects.key),
                Self::mask(scene, clip, effects.mask.clone()),
            ];
            ops.extend(edits.into_iter().flatten().map(|edit| edit.op));
        }
        (!ops.is_empty()).then(|| Self::together(ops, Vec::new()))
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::{ColorGrade, Level};

    use super::Looks;
    use crate::domain::edit::{Edit, Op};
    use crate::domain::scene::ItemId;
    use crate::domain::scene::tests::test_scene;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn clip(id: &str) -> ItemId {
        ItemId(id.to_owned())
    }

    /// Le projet de test : aucun clip n'a de réglage.
    #[test]
    fn pasting_neutral_looks_on_a_neutral_clip_writes_nothing() -> TestResult {
        let scene = test_scene()?;
        let looks = Looks::of(&scene, &clip("6")).ok_or("plan1 absent")?;
        assert_eq!(Edit::paste_looks(&scene, &looks, &[clip("7")]), None);
        Ok(())
    }

    #[test]
    fn a_changed_look_is_written_on_each_chosen_clip() -> TestResult {
        let scene = test_scene()?;
        let mut looks = Looks::of(&scene, &clip("6")).ok_or("plan1 absent")?;
        looks.color = ColorGrade {
            saturation: Level::new(150)?,
            ..ColorGrade::default()
        };
        let edit = Edit::paste_looks(&scene, &looks, &[clip("7"), clip("8")]).ok_or("rien")?;
        let Op::Batch(ops) = edit.op else {
            return Err("pas un lot".into());
        };
        assert_eq!(ops.len(), 2);
        assert!(ops.iter().all(|op| matches!(op, Op::Color { .. })));
        Ok(())
    }
}
