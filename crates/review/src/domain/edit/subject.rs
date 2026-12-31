//! « Suivre le sujet » et le punch-in (SV-502), de la carte
//! Transformation : le `set_clip { transform: { follow } }` de SV-487,
//! que la fenêtre écrit comme toute transformation, en un seul appel, sous
//! les règles de `clip.rs` : un clip nommé par son identifiant, sans
//! garde, et rien sur une piste verrouillée.
//!
//! **Le serveur calcule, la fenêtre demande** : le fichier de suivi, le
//! zoom, le lissage et la réplique partent tels que l'inspecteur les
//! montre ; les images clés de `x`, `y` et `scale` viennent de lui.
//!
//! **Ce qu'il dit avoir posé reste à côté de la scène** ([`Followed`]),
//! jusqu'à l'écriture suivante : les clés comptées et les intervalles où
//! le sujet sort de sa zone ne se relisent pas de la timeline.

use std::path::PathBuf;

use svarog_timeline::{TimeRange, Timecode};

use super::clip::open_clip;
use super::{Edit, Op};
use crate::domain::Desk;
use crate::domain::scene::{ItemId, Scene};

/// Ce que « Suivre le sujet » demande.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tracking {
    /// Le fichier de suivi (SV-486), tel que l'inspecteur le montre.
    pub file: PathBuf,
    /// L'agrandissement, en centièmes de l'échelle qui couvre le cadre :
    /// de 100 à 400.
    pub zoom: u16,
    /// L'écart type du lissage, 5 s au plus.
    pub smoothing: Timecode,
    /// Le zoom vers le sujet le temps d'une réplique, s'il y en a un.
    pub punch_in: Option<PunchIn>,
}

/// Un zoom vers le sujet le temps d'une réplique des sous-titres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PunchIn {
    /// Le numéro de la réplique, compté depuis 1 comme dans le `SubRip`.
    pub cue: u32,
    /// L'agrandissement pendant la réplique, en centièmes du cadrage
    /// suivi : de 101 à 400.
    pub zoom: u16,
    /// La langue des sous-titres qui la portent.
    pub language: String,
}

/// Ce que le serveur a posé sur un clip suivi (`followed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Followed {
    /// Le clip suivi.
    pub clip: ItemId,
    /// La plus grande échelle posée, en pour cent.
    pub scale: Option<i32>,
    /// Les images clés posées : de `x`, de `y`, puis de `scale`.
    pub keys: [usize; 3],
    /// Les intervalles de la timeline où le centre du sujet sort de la
    /// zone, la garder montrant un bord noir ; vide d'ordinaire.
    pub outside: Vec<TimeRange>,
}

impl Edit {
    /// Le suivi `tracking` du sujet du clip `clip` ; `None` si la scène ne
    /// porte pas ce clip, ou si sa piste est verrouillée.
    #[must_use]
    pub fn follow(scene: &Scene, clip: &ItemId, tracking: Tracking) -> Option<Self> {
        open_clip(scene, clip)?;
        Some(Self {
            op: Op::Follow {
                clip: clip.clone(),
                tracking: Box::new(tracking),
            },
            guard: Vec::new(),
        })
    }
}

impl Desk {
    /// Ce que le dernier suivi a posé, `None` si l'écriture d'après n'en
    /// était pas un.
    #[must_use]
    pub fn followed(&self) -> Option<&Followed> {
        self.aside.followed.as_ref()
    }
}
