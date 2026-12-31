//! Ce que la fenêtre fait d'un clip choisi sans le prendre à la souris
//! (SV-364) : le retirer, en refermant son trou (Suppr) ou en le laissant
//! (Maj+Suppr), et changer sa vitesse, son volume et ses fondus (SV-391)
//! depuis l'inspecteur ; son image, `look.rs`.
//!
//! **Un clip nommé par son identifiant, sans garde.** `ripple_delete_clips`,
//! `lift_clips` et `set_clip` désignent le clip lui-même, non une piste et
//! un instant comme `split` : un clip que l'agent a déplacé depuis la
//! lecture est encore celui que l'humain a choisi, et un clip qu'il a
//! retiré se fait refuser par le serveur, refus montré mot pour mot.
//!
//! **Seule la piste du clip compte pour le verrou.** Le serveur ne retire
//! ni ne règle que le clip nommé, pas les membres de son groupe de liens
//! (`Timeline::ripple_delete`, `Editor::set_speed`) : un membre sur une
//! piste verrouillée n'arrête rien, au contraire d'une coupe
//! (`party.rs`). Sur la piste verrouillée du clip, rien ne part.
//!
//! **Ce que la fenêtre n'anticipe pas** : une vitesse nulle, une fin hors
//! trame, une fin qui rencontre un voisin. Le serveur juge (`zero_speed`,
//! `off_frame`, `collision`), et son refus se montre.

use svarog_timeline::{ClipSound, Edge};

use super::{Edit, Gap, Op, speed};
use crate::domain::scene::{Block, ItemId, Lane, Scene};

impl Edit {
    /// Suppr ou Maj+Suppr sur les clips `clips`, selon `gap`, en un seul
    /// pas (SV-399) ; `None` sans clip, ou si la scène n'en porte pas un,
    /// ou si la piste de l'un est verrouillée : le serveur refuserait tout.
    #[must_use]
    pub fn scrap(scene: &Scene, clips: &[ItemId], gap: Gap) -> Option<Self> {
        if clips.is_empty() || !clips.iter().all(|clip| open_clip(scene, clip).is_some()) {
            return None;
        }
        Some(Self {
            op: Op::Scrap {
                clips: clips.to_vec(),
                gap,
            },
            guard: Vec::new(),
        })
    }

    /// La vitesse du clip `clip` lue de `typed` (`speed.rs`) ; `None` si la
    /// scène ne porte pas ce clip, si sa piste est verrouillée, si `typed`
    /// ne s'écrit pas en vitesse, ou s'il dit la vitesse que le clip a.
    #[must_use]
    pub fn speed(scene: &Scene, clip: &ItemId, typed: &str) -> Option<Self> {
        let block = open_clip(scene, clip)?;
        let speed = speed::read(typed)?;
        (block.speed != Some(speed)).then(|| Self {
            op: Op::Speed {
                clip: clip.clone(),
                speed,
            },
            guard: Vec::new(),
        })
    }

    /// Le fondu du clip `clip` du côté `edge` — `In` pour l'entrée, `Out`
    /// pour la sortie —, de la durée en secondes que `typed` écrit
    /// (`speed.rs`, `read_seconds`) ; `None` comme [`Edit::sound`], ou si
    /// `typed` n'écrit pas une durée.
    #[must_use]
    pub fn fade(scene: &Scene, clip: &ItemId, edge: Edge, typed: &str) -> Option<Self> {
        let fade = speed::read_seconds(typed)?;
        let sound = match edge {
            Edge::In => ClipSound::FadeIn(fade),
            Edge::Out => ClipSound::FadeOut(fade),
        };
        Self::sound(scene, clip, sound)
    }

    /// Le réglage `sound` du clip `clip` (SV-391) ; `None` si la scène ne
    /// porte pas ce clip, si sa piste est verrouillée, ou si le clip a déjà
    /// ce réglage.
    #[must_use]
    pub fn sound(scene: &Scene, clip: &ItemId, sound: ClipSound) -> Option<Self> {
        let held = open_clip(scene, clip)?.sound.unwrap_or_default();
        let same = match sound {
            ClipSound::Volume(volume) => volume.percent() == held.volume,
            ClipSound::FadeIn(fade) => fade == held.fade_in,
            ClipSound::FadeOut(fade) => fade == held.fade_out,
            ClipSound::Pan(pan) => pan.value() == held.pan,
            ClipSound::Effects(effects) => effects == held.effects,
        };
        (!same).then(|| Self {
            op: Op::Sound {
                clip: clip.clone(),
                sound,
            },
            guard: Vec::new(),
        })
    }
}

/// Le clip `clip` de la scène, si sa piste n'est pas verrouillée.
pub(super) fn open_clip<'s>(scene: &'s Scene, clip: &ItemId) -> Option<&'s Block> {
    let open = scene.lanes().iter().filter(|lane: &&Lane| !lane.locked);
    open.flat_map(|lane| lane.clips.items())
        .find(|block| block.id == *clip)
}
